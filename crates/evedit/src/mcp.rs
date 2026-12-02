//! `evedit mcp`: EV Edit as an MCP server, so assistants such as Claude and Gemini can open
//! plug-ins, read and change their fields, work on sprites, and look up each game's formats.
//!
//! It speaks the Model Context Protocol over standard input and output: one JSON-RPC message a
//! line. Its tools are the session's commands (`evedit_core::session`), so an assistant can do
//! what the window does, no more. Every change is an undoable step. Saving is a tool the person
//! approves like any other, and there's no tool to publish.
//!
//! Resources: each game's type table (`evedit://types/nova`, `.../override`, `.../ev`), the
//! conventions every record follows, and each open plug-in's summary.

use evedit_core::Session;
use evedit_core::session::COMMANDS;
use serde_json::{Map, Value, json};
use std::io::{BufRead, Write};

/// Protocol versions this server speaks, newest first.
const VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "EV Edit edits plug-ins for Escape Velocity, EV Override and EV Nova.
Open a plug-in with open, then read resources by type and ID (summary lists them). Before you
change a type you haven't seen, read its table (resource evedit://types/nova, or the types tool):
it says each field's meaning, size, options and the types IDs refer to.
Every change is an undoable step. Don't save unless the person asks you to: they decide when a
file is written. There is no publishing from here.
Sprites (rlëD, rlë8, PICT) come back as PNG sheets: frames left to right, then the next row.
To change one, send a sheet laid out the same way to set_sprite. HD frames (make_hd, set_hd) are
kept in .evn plug-ins only.
To build on a game, set its data with base first: new plug-ins are for its game, free_ids and add
pick IDs it doesn't use, and add can start from its records (like). Renumber rather than change
an ID by hand: it fixes every field that names the resource.
Pictures go in place with landscape (a planet's), set_picture (the title 131, main menu 8000,
any PICT), intro_picture/intro_text (a new pilot's intro) and set_text (the About screen's
scrolling text, 32767); pictures are fitted to the ones they replace. start_screen shows what the
game starts with.";

fn s(text: &str) -> Value {
    json!({ "type": "string", "description": text })
}

fn i(text: &str) -> Value {
    json!({ "type": "integer", "description": text })
}

fn n(text: &str) -> Value {
    json!({ "type": "number", "description": text })
}

fn b(text: &str) -> Value {
    json!({ "type": "boolean", "description": text })
}

/// The arguments that name a resource in an open document.
fn resource_props() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("doc".into(), i("The open document (from open); may be left out when only one is open"));
    m.insert("type".into(), s("The resource type, four characters exactly, such as shïp, wëap, rlëD, STR#"));
    m.insert("id".into(), i("The resource ID"));
    m.insert("part".into(), i("Which .rez in an .evn holds it, when more than one does (0 is the first)"));
    m
}

fn schema(props: Map<String, Value>, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required })
}

fn with(mut base: Map<String, Value>, more: &[(&str, Value)]) -> Map<String, Value> {
    for (k, v) in more {
        base.insert((*k).into(), v.clone());
    }
    base
}

/// A tool: its name, what it does, its arguments, and whether it only reads.
fn tools() -> Vec<Value> {
    let doc_only = || {
        let mut m = Map::new();
        m.insert("doc".into(), i("The open document; may be left out when only one is open"));
        m
    };
    let res = resource_props;
    let picture = || {
        [
            ("png", s("The PNG sheet, in base64")),
            ("file", s("Or the path of a PNG file to read")),
        ]
    };
    let list: Vec<(&str, &str, Value, bool)> = vec![
        ("open", "Opens a plug-in file (.rez, .evn/.evo/.ev, or a Mac plug-in in any wrapper) and answers its summary: its form, parts, and resources by type with IDs and names.",
            schema(with(Map::new(), &[("path", s("The file's path"))]), &["path"]), true),
        ("summary", "The open plug-in's file, parts and resources by type, and whether it has unsaved changes.", schema(doc_only(), &[]), true),
        ("read", "A resource's fields: each with its label, key, type, value, and where they apply its options, range, and the resource type an ID names.",
            schema(res(), &["type", "id"]), true),
        ("set", "Sets fields of a resource. Give field (a label or key, as read shows them) and value, or fields: {label: value, ...}. Each is an undoable step.",
            schema(with(res(), &[("field", s("A field's label or key")), ("value", json!({"description": "The new value: a number, true/false, text, or for flags their sum"})), ("fields", json!({"type": "object", "description": "Several fields at once: {label: value}"}))]), &["type", "id"]), false),
        ("rename", "Renames a resource. An undoable step.", schema(with(res(), &[("name", s("The new name, up to 255 characters"))]), &["type", "id", "name"]), false),
        ("undo", "Undoes the last step.", schema(doc_only(), &[]), false),
        ("redo", "Redoes the step undone last.", schema(doc_only(), &[]), false),
        ("save", "Saves over the file, in the form it came in. Only when the person asks to save.", schema(doc_only(), &[]), false),
        ("save_as", "Saves to another file, in the same form, and keeps editing that one; with evn, as an EVN-Native plug-in (.evn for Nova, .evo or .ev for EV Override or Escape Velocity) so it can keep HD frames and credits. Only when the person asks.",
            schema(with(doc_only(), &[("path", s("Where to save")), ("evn", b("Save as an EVN-Native plug-in instead of in the same form")), ("name", s("With evn: the plug-in's name (default: the file's)")), ("author", s("With evn: who made it")), ("base", s("With evn, for an EV or EV Override plug-in: the Nova Files folder of the TC it plays with (EV Override for Nova or EV Classic for Nova), to port it against"))]), &["path"]), false),
        ("close", "Closes a plug-in. Unsaved changes need force.", schema(with(doc_only(), &[("force", b("Close even with unsaved changes"))]), &[]), false),
        ("types", "A game's type table: every resource type with its fields in order, their offsets, sizes, kinds, options and the types IDs refer to, plus the conventions every record follows. Give type for one.",
            schema(with(Map::new(), &[("game", s("nova (the default), override or ev")), ("type", s("One type, such as shïp"))]), &[]), true),
        ("sprite", "A sprite's or picture's frames as a PNG sheet you can see (frames left to right, then the next row), with its frame size, count, layout, HD scales, and the spïn resources that use it.",
            schema(with(res(), &[("columns", i("Frames to a row (default: a square-ish grid)"))]), &["type", "id"]), true),
        ("set_sprite", "Replaces a sprite's frames with a PNG sheet laid out like the one sprite gives. Keeps the frame size and count unless frame_width, frame_height and count say otherwise. An undoable step.",
            schema(with(res(), &[picture()[0].clone(), picture()[1].clone(), ("frame_width", i("New frame width")), ("frame_height", i("New frame height")), ("count", i("How many frames"))]), &["type", "id"]), false),
        ("adjust_sprite", "Changes a sprite's colours: hue turned in degrees, saturation and lightness multiplied (1 leaves them). An undoable step.",
            schema(with(res(), &[("hue", n("Degrees to turn the hue, -180 to 180")), ("saturation", n("Times, such as 1.2")), ("lightness", n("Times, such as 0.9"))]), &["type", "id"]), false),
        ("make_hd", "Makes HD frames for big screens, 2, 3 or 4 times the size, from the sprite's own: smooth (Scale2x/Scale3x: edges smoothed, no new colours) or pixel (blocks). Kept in the .evn. An undoable step.",
            schema(with(res(), &[("scale", i("2, 3 or 4")), ("method", s("smooth (default) or pixel"))]), &["type", "id", "scale"]), false),
        ("set_hd", "Takes HD frames made elsewhere: a PNG sheet of the frames at 2, 3 or 4 times the size, laid out like the sprite's sheet. Kept in the .evn. An undoable step.",
            schema(with(res(), &[("scale", i("2, 3 or 4")), picture()[0].clone(), picture()[1].clone()]), &["type", "id", "scale"]), false),
        ("hd", "A sprite's HD sheet at a scale, as a picture.", schema(with(res(), &[("scale", i("2, 3 or 4"))]), &["type", "id", "scale"]), true),
        ("remove_hd", "Removes a sprite's HD frames at a scale. An undoable step.", schema(with(res(), &[("scale", i("2, 3 or 4"))]), &["type", "id", "scale"]), false),
        ("spin", "The sprite spinner: turns top-down art (a ship facing up, on a clear or plain background) into the frames a ship needs, 36 turning clockwise from up (Nova also takes 64), and packs them the way the open plug-in's game reads them: Nova an rlëD and the ship's shän (or a spïn), EV and EV Override a PICT sheet, its mask and the spïn. With preview it only shows the frames. An undoable step.",
            schema(with(doc_only(), &[picture()[0].clone(), picture()[1].clone(), ("ship", i("The ship's ID: its shän (Nova) or spïn (EV, EV Override, 128-191) gets the frames")), ("spin", i("Or a spïn's ID, for a weapon or other object")), ("sprite", i("The ID for the frames' resource (rlëD, or PICT in EV and EV Override)")), ("mask", i("EV and EV Override: the mask PICT's ID (default: sprite + 1)")), ("frames", i("Frames a turn: 36 (default) or 64 (Nova's big ships)")), ("size", i("A frame's side in pixels, a multiple of 8 for EV and EV Override (default: what the art needs at its own size, up to 128; bigger art is made smaller to fit)")), ("squash", n("How much shorter a ship facing up looks than facing sideways: Nova's camera is tilted (0.75, its default), EV and EV Override look straight down (1). Give art drawn straight from above")), ("preview", b("Only show the frames; change nothing")), ("game", s("With preview: nova (default), override or ev, for the squash"))]), &[]), false),
        ("copy_from", "Copies a resource in from another plug-in file with the art it uses (a ship brings its shän and sprites, a weapon its spïn, sprite and sound) and their HD frames. Credits the source in an .evn's credits.json. An undoable step.",
            schema(with(doc_only(), &[("path", s("The other plug-in's path")), ("type", s("Its resource type")), ("id", i("Its resource ID")), ("replace", b("Replace resources this plug-in already has"))]), &["path", "type", "id"]), false),
        ("base", "Sets the game plug-ins build on: a Nova Files folder, or a TC's folder or zip (EV Override for Nova, EV Classic for Nova, or another). New plug-ins are for its game, free IDs avoid its own, and add can start from its records. Without path, says which is in use.",
            schema(with(Map::new(), &[("path", s("The game's Nova Files folder, or a TC's folder or zip")), ("clear", b("Stop using one"))]), &[]), true),
        ("new", "Makes a new, empty plug-in for the base's game (an .evn with one .rez and its plugin.json) and opens it. With tc, a total conversion instead: a game of its own, a zip with its Nova Files, tc.json and plugin.json, starting as a copy of the base's data to change. Only when the person asks for a new file.",
            schema(with(Map::new(), &[("path", s("Where to make it: .evn for EV Nova, .evo for EV Override, .ev for Escape Velocity, a TC's own extension, or .zip for a TC")), ("name", s("The plug-in's name")), ("author", s("Who made it")), ("game", s("The game it's for, if not the base's")), ("tc", b("A total conversion: a game of its own")), ("extension", s("A TC's extension for its plug-ins (default: its name's initials)"))]), &["path", "name"]), false),
        ("free_ids", "IDs of a type free in this plug-in and in the base game, in the range the type can use (gövt 128-383, shïp 128-895...), with the resources tied to each by numbering (a ship's shän, pictures and descriptions) free too.",
            schema(with(doc_only(), &[("type", s("The resource type")), ("count", i("How many (default 1)")), ("from", i("Start here"))]), &["type"]), true),
        ("add", "Adds a new record: its type's size, each field at its default (ID fields naming nothing, -1; numbers with a None option at it; the rest 0), or a copy of like (this plug-in's, else the base's) with the resources tied to it by numbering. At id, or the first free one. An undoable step.",
            schema(with(doc_only(), &[("type", s("The resource type")), ("id", i("Its ID (default: the first free)")), ("name", s("Its name")), ("like", i("The ID of one to start from"))]), &["type"]), false),
        ("delete", "Deletes a resource, and (unless linked is false) those tied to it by numbering: a ship's shän, pictures and descriptions. Answers which fields in this plug-in still name what's gone. An undoable step.",
            schema(with(res(), &[("linked", b("Also those tied to it (default true)"))]), &["type", "id"]), false),
        ("renumber", "Gives a resource another ID, moves those tied to it by numbering with it (unless linked is false), and changes every field in this plug-in that names them, in the way each names it (a mission's Govt Stellars 10000 for gövt 128 becomes 10012 for gövt 140). Nothing changes if a field can't name the new ID. An undoable step.",
            schema(with(res(), &[("to", i("The new ID")), ("linked", b("Move those tied to it too (default true)"))]), &["type", "id", "to"]), false),
        ("references", "Every field in this plug-in that names a resource: which record, which field.",
            schema(res(), &["type", "id"]), true),
        ("picture", "A picture (PICT) as the game finds it, this plug-in's or else the base game's, shown to you with its size. The title screen is 131, the main menu 8000, the opening logo 8100.",
            schema(with(doc_only(), &[("id", i("The PICT's ID"))]), &["id"]), true),
        ("set_picture", "Puts a picture in as a PICT, fitted to the one it replaces (so a title or main menu comes out the game's size). An undoable step.",
            schema(with(doc_only(), &[("id", i("The PICT's ID: 131 title, 8000 main menu, 8100 opening logo")), picture()[0].clone(), picture()[1].clone(), ("fit", s("cover (default: fill, cropping evenly), contain (inside, on black), stretch, or keep"))]), &["id"]), false),
        ("landscape", "A planet's landscape: the picture it shows when you land (its Custom Landscape, else PICT 10000 + its Type, which planets drawn alike share) and which other planets show it. With a picture, the planet gets its own landscape, fitted to the old one's size; the others keep theirs. An undoable step.",
            schema(with(doc_only(), &[("id", i("The planet's (spöb's) ID")), picture()[0].clone(), picture()[1].clone(), ("fit", s("cover (default), contain, stretch or keep"))]), &["id"]), false),
        ("start_screen", "What the game starts with: the title, main menu and opening logo pictures, the About screen's scrolling text, and each starting character's intro: its pictures (up to four, with how long each shows) and its text.",
            schema(doc_only(), &[]), true),
        ("intro_picture", "Puts a picture in a starting character's intro, at slot 1 to 4, fitted to the intro's others. An undoable step.",
            schema(with(doc_only(), &[("id", i("The chär's ID")), ("slot", i("1 to 4")), picture()[0].clone(), picture()[1].clone(), ("fit", s("cover (default), contain, stretch or keep")), ("delay", i("How long it shows"))]), &["id", "slot"]), false),
        ("intro_text", "Sets a starting character's intro text, shown in a box after its pictures (its dësc, made if it names none). An undoable step.",
            schema(with(doc_only(), &[("id", i("The chär's ID")), ("text", s("The text"))]), &["id", "text"]), false),
        ("set_text", "Sets a description's (dësc's) text, copying the base game's in if this plug-in doesn't have it. The About screen's scrolling text is 32767 (Nova's acknowledgements 32766). An undoable step.",
            schema(with(doc_only(), &[("id", i("The dësc's ID")), ("text", s("The text"))]), &["id", "text"]), false),
    ];
    debug_assert!(list.iter().all(|(name, ..)| COMMANDS.iter().any(|(c, _)| c == name)));
    list.into_iter()
        .map(|(name, about, schema, read_only)| {
            json!({
                "name": name,
                "description": about,
                "inputSchema": schema,
                "annotations": { "readOnlyHint": read_only, "destructiveHint": matches!(name, "save" | "save_as" | "new"), "openWorldHint": false },
            })
        })
        .collect()
}

fn resources(session: &Session) -> Vec<Value> {
    let mut v = vec![
        json!({"uri": "evedit://types/nova", "name": "EV Nova type table", "description": "Every EV Nova resource type's fields: offsets, sizes, kinds, options, references", "mimeType": "application/json"}),
        json!({"uri": "evedit://types/override", "name": "EV Override type table", "description": "EV Override's own layouts (the types every game shares, until its own are written)", "mimeType": "application/json"}),
        json!({"uri": "evedit://types/ev", "name": "Escape Velocity type table", "description": "Escape Velocity's own layouts (the types every game shares, until its own are written)", "mimeType": "application/json"}),
        json!({"uri": "evedit://conventions", "name": "Record conventions", "description": "Byte order, text encoding, IDs, bit fields and keyed sections", "mimeType": "application/json"}),
    ];
    for d in session.doc_ids() {
        v.push(json!({"uri": format!("evedit://doc/{d}/summary"), "name": format!("Open plug-in {d}"), "mimeType": "application/json"}));
    }
    v
}

fn read_resource(session: &mut Session, uri: &str) -> Result<Value, String> {
    let text = if let Some(game) = uri.strip_prefix("evedit://types/") {
        session.handle(&json!({"cmd": "types", "game": game}))
    } else if uri == "evedit://conventions" {
        evedit_core::describe::conventions()
    } else if let Some(d) = uri.strip_prefix("evedit://doc/").and_then(|r| r.strip_suffix("/summary")).and_then(|d| d.parse::<u64>().ok()) {
        session.handle(&json!({"cmd": "summary", "doc": d}))
    } else {
        return Err(format!("no resource {uri}"));
    };
    if text.get("ok") == Some(&json!(false)) {
        return Err(text["error"].as_str().unwrap_or("failed").to_string());
    }
    Ok(json!({ "contents": [{ "uri": uri, "mimeType": "application/json", "text": serde_json::to_string_pretty(&text).unwrap() }] }))
}

/// Runs a tool. Pictures come back as images an assistant can see, beside their details.
fn call(session: &mut Session, name: &str, args: &Value) -> Value {
    if !tools().iter().any(|t| t["name"] == name) {
        return json!({ "content": [{"type": "text", "text": format!("no tool {name:?}")}], "isError": true });
    }
    let mut req = args.as_object().cloned().unwrap_or_default();
    req.insert("cmd".into(), json!(name));
    // an assistant gets the picture as an image, not as text
    req.remove("out");
    let mut a = session.handle(&Value::Object(req));
    if a["ok"] != json!(true) {
        return json!({ "content": [{"type": "text", "text": a["error"].as_str().unwrap_or("failed")}], "isError": true });
    }
    let mut content = Vec::new();
    let png = match name {
        "sprite" => a["sprite"]["png"].as_str().map(String::from).inspect(|_| a["sprite"]["png"] = json!("(the image above)")),
        "hd" => a["png"].as_str().map(String::from).inspect(|_| a["png"] = json!("(the image above)")),
        "picture" | "landscape" => a["picture"]["png"].as_str().map(String::from).inspect(|_| a["picture"]["png"] = json!("(the image above)")),
        "spin" => a.get("png").or(a.get("spun").and_then(|s| s.get("png"))).and_then(Value::as_str).map(String::from).inspect(|_| {
            if a.get("png").is_some() {
                a["png"] = json!("(the image above)");
            } else {
                a["spun"]["png"] = json!("(the image above)");
            }
        }),
        _ => None,
    };
    if let Some(p) = png {
        content.push(json!({"type": "image", "data": p, "mimeType": "image/png"}));
    }
    if let Some(o) = a.as_object_mut() {
        o.remove("ok");
    }
    content.push(json!({"type": "text", "text": serde_json::to_string_pretty(&a).unwrap()}));
    json!({ "content": content, "isError": false })
}

/// Answers one JSON-RPC message; `None` for notifications, which get no answer.
pub fn handle(session: &mut Session, msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or(VERSIONS[0]);
            let version = VERSIONS.iter().find(|v| **v == asked).copied().unwrap_or(VERSIONS[0]);
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": {}, "resources": {} },
                "serverInfo": { "name": "evedit", "title": "EV Edit", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            Ok(call(session, name, params.get("arguments").unwrap_or(&json!({}))))
        }
        "resources/list" => Ok(json!({ "resources": resources(session) })),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            read_resource(session, uri).map_err(|e| (-32002, e))
        }
        _ if id.is_none() => return None, // notifications/initialized and the like
        _ => Err((-32601, format!("no method {method:?}"))),
    };
    let id = id?;
    Some(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    })
}

/// Serves on standard input and output until input ends.
pub fn serve() {
    let mut session = Session::new();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let answers: Vec<Value> = batch.iter().filter_map(|m| handle(&mut session, m)).collect();
                (!answers.is_empty()).then_some(Value::Array(answers))
            }
            Ok(msg) => handle(&mut session, &msg),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("not JSON: {e}") } })),
        };
        if let Some(a) = answer {
            let _ = writeln!(out, "{}", serde_json::to_string(&a).unwrap());
            let _ = out.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rpc(s: &mut Session, id: i64, method: &str, params: Value) -> Value {
        handle(s, &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).unwrap()
    }

    #[test]
    fn handshake_and_lists() {
        let mut s = Session::new();
        let a = rpc(&mut s, 1, "initialize", json!({"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}));
        assert_eq!(a["result"]["protocolVersion"], "2025-03-26");
        assert!(handle(&mut s, &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        let t = rpc(&mut s, 2, "tools/list", json!({}));
        let names: Vec<&str> = t["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"set") && names.contains(&"make_hd") && !names.iter().any(|n| n.contains("publish")));
        let r = rpc(&mut s, 3, "resources/read", json!({"uri": "evedit://types/nova"}));
        assert!(r["result"]["contents"][0]["text"].as_str().unwrap().contains("Cargo Capacity"));
        let e = rpc(&mut s, 4, "nope", json!({}));
        assert_eq!(e["error"]["code"], -32601);
    }

    #[test]
    fn tools_edit_and_show_sprites() {
        use evfiles::{OsType, Resource, ResourceFile, rez};
        let dir = std::env::temp_dir().join(format!("evedit-mcp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.rez");
        let mut rf = ResourceFile::default();
        rf.resources.push(Resource::new(OsType::parse("shïp").unwrap(), 128, "Test", vec![0; 1860]));
        let mut f = evfiles::graphics::Image::new(4, 4);
        f.rgba.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[255, 0, 0, 255]));
        rf.resources.push(Resource::new(OsType::parse("rlëD").unwrap(), 1000, "", evedit_core::sprite::encode("rlëD", &[f]).unwrap()));
        std::fs::write(&p, rez::write(&rf)).unwrap();

        let mut s = Session::new();
        let call = |s: &mut Session, name: &str, args: Value| rpc(s, 9, "tools/call", json!({"name": name, "arguments": args}))["result"].clone();
        assert_eq!(call(&mut s, "open", json!({"path": p}))["isError"], false);
        let a = call(&mut s, "set", json!({"type": "shïp", "id": 128, "field": "Cargo Capacity", "value": 25}));
        assert_eq!(a["isError"], false, "{a}");
        let a = call(&mut s, "sprite", json!({"type": "rlëD", "id": 1000}));
        assert_eq!(a["content"][0]["type"], "image");
        assert!(a["content"][1]["text"].as_str().unwrap().contains("\"frames\": 1"));
        let a = call(&mut s, "make_hd", json!({"type": "rlëD", "id": 1000, "scale": 2}));
        assert_eq!(a["isError"], true, "a .rez can't keep HD frames");
        let a = call(&mut s, "undo", json!({}));
        assert!(a["content"][0]["text"].as_str().unwrap().contains("\"dirty\": false"));
        assert_eq!(call(&mut s, "publish", json!({}))["isError"], true);
    }
}

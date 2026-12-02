//! EV Edit's operations as JSON requests and answers: what the window, the command line
//! (`evedit json`) and, later, the MCP server all call, so each can do what the others do.
//!
//! A request is an object with `"cmd"` and its arguments; the answer is an object with `"ok": true`
//! and the results, or `"ok": false` and an `"error"`. A resource is named by `"type"` and `"id"`
//! (and `"part"` when an `.evn` holds it in more than one `.rez`), or by `"part"` and `"index"`.

use crate::doc::{Document, ResRef};
use crate::sprite;
use crate::types::Layout;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const COMMANDS: &[(&str, &str)] = &[
    ("open", "path → doc: opens a plug-in; answers its summary"),
    ("summary", "doc: the file, its parts and its resources by type"),
    ("read", "doc, type+id or part+index: a resource's fields"),
    ("set", "doc, resource, field (label or key), value; or fields: {label: value}: each an undoable step"),
    ("rename", "doc, resource, name: an undoable step"),
    ("undo", "doc: undoes the last step"),
    ("redo", "doc: redoes the step undone last"),
    ("save", "doc: saves over the file, in the same form"),
    ("save_as", "doc, path, evn?, name?, author?, base?: saves to another file, in the same form, and edits that one; with evn, as an EVN-Native plug-in (.evn/.evo/.ev) instead, with name and author for its plugin.json, and for an EV or EV Override plug-in base, its TC's Nova Files folder to port it against"),
    ("close", "doc, force?: closes it; unsaved changes need force"),
    ("docs", "the open documents"),
    ("types", "game? (nova, override, ev), type?: the type table: each type's fields, offsets, sizes, options and references"),
    ("sprite", "doc, resource (rlëD, rlë8, PICT), columns?, out?: its frames as a PNG sheet (base64 in png, or written to out), and its HD scales"),
    ("set_sprite", "doc, resource, png (base64) or file, frame_width?, frame_height?, count?: new frames from a sheet; an undoable step"),
    ("adjust_sprite", "doc, resource, hue? (degrees), saturation?, lightness? (times): colours changed; an undoable step"),
    ("make_hd", "doc, resource, scale (2-4), method? (smooth or pixel): HD frames made from the sprite's own; an undoable step (.evn only)"),
    ("set_hd", "doc, resource, scale, png or file: HD frames made elsewhere; an undoable step (.evn only)"),
    ("hd", "doc, resource, scale, out?: a sprite's HD sheet"),
    ("remove_hd", "doc, resource, scale: removes HD frames; an undoable step"),
    ("spin", "png (base64) or file, ship or spin (the ID), sprite (its frames' ID), mask?, frames? (36), size? (what the art needs, up to 128), squash? (0.75 for Nova, 1 for EV and EV Override and their TCs for Nova), preview? (with game?: nova, override or ev): top-down art turned into a ship's frames, packed the way this plug-in's game reads them; preview only shows them; an undoable step"),
    ("copy_from", "doc, path, type, id, replace?: a resource from another plug-in, with the art it uses and its HD frames; credited in an .evn; an undoable step"),
    ("base", "path? (a Nova Files folder, or a TC's folder or zip), clear?: the game plug-ins build on, for new plug-ins and free IDs; without path, the one in use"),
    ("new", "path, name, author?, game?, tc?, extension?: makes a new plug-in (an .evn for the base's game, with one empty .rez) and opens it; with tc, a total conversion of its own instead (a zip with Nova Files and tc.json), starting from the base's data when there is one"),
    ("free_ids", "doc, type, count? (1), from?: IDs free in this file and the base, with the resources tied to each by numbering free too"),
    ("add", "doc, type, id? (the first free), name?, like? (an ID: this file's, else the base's): a new record of its type's size with each field at its default, or a copy of like with the resources tied to it (a ship's shän, pictures, descriptions); an undoable step"),
    ("delete", "doc, resource, linked? (true): deletes it, and those tied to it by numbering; answers what in this file still names them; an undoable step"),
    ("renumber", "doc, resource, to, linked? (true): gives it another ID, moves those tied to it with it, and changes every field in this file that names them; an undoable step"),
    ("references", "doc, resource: every field in this file that names it"),
    ("picture", "doc, id: a PICT as the game finds it (this plug-in's, else the base game's): its size and its PNG"),
    ("set_picture", "doc, id, png or file, fit? (cover, contain, stretch or keep): the picture made from it, fitted to the one it replaces (the title is 131, the main menu 8000, the opening logo 8100); an undoable step"),
    ("landscape", "doc, id (a planet), png or file?, fit?: the landscape it shows, and which other planets show it; with a picture, the planet's own new landscape, fitted to the old one's size; an undoable step"),
    ("start_screen", "doc, png? (false): the title, main menu and opening logo pictures, the About screen's text, and each starting character's intro pictures and text, as the game finds them"),
    ("intro_picture", "doc, id (a chär), slot (1-4), png or file, fit?, delay?: an intro picture, fitted to the intro's; an undoable step"),
    ("intro_text", "doc, id (a chär), text: its intro text, shown after its pictures (a dësc, made if it names none); an undoable step"),
    ("set_text", "doc, id (a dësc), text: a description's text, the base game's copied in if need be (the About screen's text is 32767); an undoable step"),
    ("help", "these commands"),
];

#[derive(Default)]
pub struct Session {
    docs: BTreeMap<u64, Document>,
    next: u64,
    /// The game new plug-ins build on.
    base: Option<crate::create::Base>,
}

fn arg<'a>(req: &'a Value, name: &str) -> Result<&'a Value, String> {
    req.get(name).filter(|v| !v.is_null()).ok_or_else(|| format!("missing {name:?}"))
}

fn arg_str<'a>(req: &'a Value, name: &str) -> Result<&'a str, String> {
    arg(req, name)?.as_str().ok_or_else(|| format!("{name:?} should be text"))
}

fn layout(name: &str) -> Result<Layout, String> {
    match name.to_lowercase().replace(['-', '_'], " ").trim() {
        "nova" | "ev nova" | "evn" => Ok(Layout::Nova),
        "override" | "ev override" | "evo" => Ok(Layout::Override),
        "ev" | "classic" | "escape velocity" => Ok(Layout::Classic),
        _ => Err(format!("no game {name:?}: use nova, override or ev")),
    }
}

/// A picture given in a request: `png` as base64 (a PNG or JPEG), or `file` a path to one.
fn image(req: &Value) -> Result<evfiles::graphics::Image, String> {
    let bytes = if let Some(b) = req.get("png").and_then(Value::as_str) {
        sprite::unbase64(b)?
    } else {
        let f = arg_str(req, "file")?;
        std::fs::read(f).map_err(|e| format!("{f}: {e}"))?
    };
    sprite::read_picture(&bytes)
}

fn num(req: &Value, name: &str) -> Option<f64> {
    req.get(name).and_then(Value::as_f64)
}

fn size(req: &Value, name: &str) -> Option<usize> {
    req.get(name).and_then(Value::as_u64).map(|n| n as usize)
}

impl Session {
    pub fn new() -> Session {
        Session::default()
    }

    /// Answers one request.
    pub fn handle(&mut self, req: &Value) -> Value {
        match self.run(req) {
            Ok(mut v) => {
                if let Some(o) = v.as_object_mut() {
                    o.insert("ok".into(), json!(true));
                }
                v
            }
            Err(e) => json!({ "ok": false, "error": e }),
        }
    }

    /// The open documents' numbers.
    pub fn doc_ids(&self) -> Vec<u64> {
        self.docs.keys().copied().collect()
    }

    pub fn doc(&self, id: u64) -> Option<&Document> {
        self.docs.get(&id)
    }

    fn doc_id(&self, req: &Value) -> Result<u64, String> {
        match req.get("doc").and_then(Value::as_u64) {
            Some(d) if self.docs.contains_key(&d) => Ok(d),
            Some(d) => Err(format!("no open document {d}")),
            // with one document open, it needn't be named
            None if self.docs.len() == 1 => Ok(*self.docs.keys().next().unwrap()),
            None => Err("missing \"doc\"".into()),
        }
    }

    fn at(doc: &Document, req: &Value) -> Result<ResRef, String> {
        let part = req.get("part").and_then(Value::as_u64).map(|p| p as usize);
        if let Some(index) = req.get("index").and_then(Value::as_u64) {
            return Ok(ResRef { part: part.unwrap_or(0), index: index as usize });
        }
        let kind = arg_str(req, "type")?;
        let id = arg(req, "id")?
            .as_i64()
            .filter(|i| (-32768..=32767).contains(i))
            .ok_or("\"id\" should be a resource ID (-32768 to 32767)")?;
        doc.find(kind, id as i16, part)
    }

    fn id16(req: &Value, name: &str) -> Result<Option<i16>, String> {
        match req.get(name).filter(|v| !v.is_null()) {
            None => Ok(None),
            Some(v) => v.as_i64().and_then(|i| i16::try_from(i).ok()).map(Some).ok_or(format!("\"{name}\" should be a resource ID (-32768 to 32767)")),
        }
    }

    fn state(doc: &Document) -> Value {
        json!({ "dirty": doc.dirty(), "undo": doc.can_undo(), "redo": doc.can_redo() })
    }

    fn run(&mut self, req: &Value) -> Result<Value, String> {
        let cmd = arg_str(req, "cmd")?;
        match cmd {
            "help" => Ok(json!({ "commands": COMMANDS.iter().map(|(c, h)| json!({ "cmd": c, "about": h })).collect::<Vec<_>>() })),
            "open" => {
                let path = PathBuf::from(arg_str(req, "path")?);
                // when its records could be EV's or EV Override's alike, the base game's say which
                let game = self.base.as_ref().and_then(|b| layout(&b.game).ok());
                let doc = Document::open_for(&path, game)?;
                self.next += 1;
                let id = self.next;
                let summary = doc.summary();
                self.docs.insert(id, doc);
                Ok(json!({ "doc": id, "summary": summary }))
            }
            "types" => {
                let l = layout(req.get("game").and_then(Value::as_str).unwrap_or("nova"))?;
                match req.get("type").and_then(Value::as_str) {
                    Some(t) => Ok(json!({ "game": l.name(), "conventions": crate::describe::conventions(), "type": crate::describe::describe_type(l, t).ok_or_else(|| format!("no table for {t} in {}", l.name()))? })),
                    None => Ok(crate::describe::describe(l)),
                }
            }
            "spin" if req.get("preview").and_then(Value::as_bool).unwrap_or(false) => {
                let count = size(req, "frames").unwrap_or(36);
                let art = image(req)?;
                let side = size(req, "size").unwrap_or_else(|| crate::spin::fit(&art));
                let game = layout(req.get("game").and_then(Value::as_str).unwrap_or("nova"))?;
                let squash = num(req, "squash").unwrap_or(if game == Layout::Nova { crate::spin::NOVA_SQUASH } else { 1.0 });
                let f = crate::spin::spin(&art, count, side, squash)?;
                let sheet = sprite::sheet(&f, sprite::columns_for(count));
                Ok(json!({ "game": game.name(), "frames": count, "size": side, "squash": squash, "png": sprite::base64(&sheet.png()) }))
            }
            "base" => {
                if req.get("clear").and_then(Value::as_bool).unwrap_or(false) {
                    self.base = None;
                } else if let Some(p) = req.get("path").and_then(Value::as_str) {
                    self.base = Some(crate::create::Base::load(&PathBuf::from(p))?);
                }
                Ok(json!({ "base": self.base.as_ref().map(|b| b.summary()) }))
            }
            "new" => {
                let path = PathBuf::from(arg_str(req, "path")?);
                let text = |k: &str| req.get(k).and_then(Value::as_str).map(String::from);
                let how = crate::create::NewPlugin {
                    name: arg_str(req, "name")?.into(),
                    author: text("author"),
                    game: text("game"),
                    tc: req.get("tc").and_then(Value::as_bool).unwrap_or(false),
                    extension: text("extension"),
                };
                let doc = Document::create(&path, how, self.base.as_ref())?;
                self.next += 1;
                let id = self.next;
                let summary = doc.summary();
                self.docs.insert(id, doc);
                Ok(json!({ "doc": id, "summary": summary }))
            }
            "docs" => Ok(json!({
                "docs": self.docs.iter().map(|(id, d)| json!({ "doc": id, "path": d.path.display().to_string(), "dirty": d.dirty() })).collect::<Vec<_>>()
            })),
            _ => {
                let id = self.doc_id(req)?;
                let base = self.base.as_ref();
                let doc = self.docs.get_mut(&id).unwrap();
                match cmd {
                    "summary" => Ok(json!({ "doc": id, "summary": doc.summary() })),
                    "read" => {
                        let at = Self::at(doc, req)?;
                        Ok(json!({ "doc": id, "resource": doc.view(at)? }))
                    }
                    "set" => {
                        let at = Self::at(doc, req)?;
                        if let Some(fields) = req.get("fields").and_then(Value::as_object) {
                            for (k, v) in fields {
                                doc.set_field(at, k, v)?;
                            }
                        } else {
                            doc.set_field(at, arg_str(req, "field")?, arg(req, "value")?)?;
                        }
                        Ok(json!({ "doc": id, "resource": doc.view(at)?, "state": Self::state(doc) }))
                    }
                    "rename" => {
                        let at = Self::at(doc, req)?;
                        doc.rename(at, arg_str(req, "name")?)?;
                        Ok(json!({ "doc": id, "resource": doc.view(at)?, "state": Self::state(doc) }))
                    }
                    "undo" | "redo" => {
                        let changed = if cmd == "undo" { doc.undo() } else { doc.redo() };
                        Ok(json!({ "doc": id, "changed": changed, "state": Self::state(doc) }))
                    }
                    "save" => {
                        doc.save()?;
                        Ok(json!({ "doc": id, "path": doc.path.display().to_string(), "state": Self::state(doc) }))
                    }
                    "save_as" if req.get("evn").and_then(Value::as_bool).unwrap_or(false) => {
                        let text = |k: &str| req.get(k).and_then(Value::as_str).map(String::from);
                        let how = crate::convert::AsEvn { name: text("name"), author: text("author"), base: text("base").map(PathBuf::from) };
                        let converted = doc.save_as_evn(&PathBuf::from(arg_str(req, "path")?), how)?;
                        Ok(json!({ "doc": id, "path": doc.path.display().to_string(), "converted": converted, "state": Self::state(doc) }))
                    }
                    "save_as" => {
                        doc.save_as(&PathBuf::from(arg_str(req, "path")?))?;
                        Ok(json!({ "doc": id, "path": doc.path.display().to_string(), "state": Self::state(doc) }))
                    }
                    "sprite" => {
                        let at = Self::at(doc, req)?;
                        let mut v = doc.sprite(at, size(req, "columns"))?;
                        if let Some(out) = req.get("out").and_then(Value::as_str) {
                            std::fs::write(out, sprite::unbase64(&v.png)?).map_err(|e| format!("{out}: {e}"))?;
                            v.png = String::new();
                            return Ok(json!({ "doc": id, "sprite": v, "written": out }));
                        }
                        Ok(json!({ "doc": id, "sprite": v }))
                    }
                    "set_sprite" => {
                        let at = Self::at(doc, req)?;
                        let img = image(req)?;
                        let frame = match (size(req, "frame_width"), size(req, "frame_height")) {
                            (Some(w), Some(h)) => Some((w, h)),
                            (None, None) => None,
                            _ => return Err("give both frame_width and frame_height, or neither".into()),
                        };
                        doc.set_sprite(at, &img, frame, size(req, "count"))?;
                        let mut v = doc.sprite(at, None)?;
                        v.png = String::new();
                        Ok(json!({ "doc": id, "sprite": v, "state": Self::state(doc) }))
                    }
                    "adjust_sprite" => {
                        let at = Self::at(doc, req)?;
                        doc.adjust_sprite(at, num(req, "hue").unwrap_or(0.0), num(req, "saturation").unwrap_or(1.0), num(req, "lightness").unwrap_or(1.0))?;
                        Ok(json!({ "doc": id, "state": Self::state(doc) }))
                    }
                    "make_hd" | "set_hd" | "remove_hd" => {
                        let at = Self::at(doc, req)?;
                        let scale = size(req, "scale").ok_or("give a scale: 2, 3 or 4")?;
                        match cmd {
                            "make_hd" => doc.make_hd(at, scale, sprite::Method::parse(req.get("method").and_then(Value::as_str).unwrap_or("smooth"))?)?,
                            "set_hd" => doc.set_hd(at, scale, &image(req)?)?,
                            _ => doc.remove_hd(at, scale)?,
                        }
                        Ok(json!({ "doc": id, "state": Self::state(doc) }))
                    }
                    "hd" => {
                        let at = Self::at(doc, req)?;
                        let scale = size(req, "scale").ok_or("give a scale: 2, 3 or 4")?;
                        let png = doc.hd_sheet(at, scale)?.ok_or(format!("no HD frames at ×{scale}"))?;
                        if let Some(out) = req.get("out").and_then(Value::as_str) {
                            std::fs::write(out, &png).map_err(|e| format!("{out}: {e}"))?;
                            return Ok(json!({ "doc": id, "written": out }));
                        }
                        Ok(json!({ "doc": id, "png": sprite::base64(&png) }))
                    }
                    "spin" => {
                        let id16 = |name: &str| Self::id16(req, name);
                        let target = match (id16("ship")?, id16("spin")?) {
                            (Some(s), None) => crate::spin::Target::Ship(s),
                            (None, Some(s)) => crate::spin::Target::Spin(s),
                            _ => return Err("give ship (a ship's ID) or spin (a spïn's ID)".into()),
                        };
                        let sprite_id = id16("sprite")?.ok_or("give sprite: the ID for the frames")?;
                        let how = crate::spin::Turn { frames: size(req, "frames"), size: size(req, "size"), squash: num(req, "squash") };
                        let spun = doc.spin_into(&image(req)?, target, sprite_id, id16("mask")?, how)?;
                        Ok(json!({ "doc": id, "spun": spun, "state": Self::state(doc) }))
                    }
                    "copy_from" => {
                        let from = PathBuf::from(arg_str(req, "path")?);
                        let kind = arg_str(req, "type")?;
                        let rid = arg(req, "id")?.as_i64().filter(|i| (-32768..=32767).contains(i)).ok_or("\"id\" should be a resource ID")?;
                        let copied = doc.copy_from(&from, kind, rid as i16, req.get("replace").and_then(Value::as_bool).unwrap_or(false))?;
                        Ok(json!({ "doc": id, "copied": copied, "state": Self::state(doc) }))
                    }
                    "free_ids" => {
                        let kind = arg_str(req, "type")?;
                        let ids = doc.free_ids(kind, size(req, "count").unwrap_or(1).min(1000), Self::id16(req, "from")?, base);
                        let (lo, hi) = crate::ids::id_range(kind);
                        Ok(json!({ "doc": id, "type": kind, "ids": ids, "range": [lo, hi], "base": base.map(|b| b.game.clone()) }))
                    }
                    "add" => {
                        let kind = arg_str(req, "type")?;
                        let added = doc.add_resource(kind, Self::id16(req, "id")?, req.get("name").and_then(Value::as_str), Self::id16(req, "like")?, base)?;
                        Ok(json!({ "doc": id, "added": added, "resource": doc.view(added.at)?, "state": Self::state(doc) }))
                    }
                    "delete" => {
                        let at = Self::at(doc, req)?;
                        let deleted = doc.delete(at, req.get("linked").and_then(Value::as_bool).unwrap_or(true), base)?;
                        Ok(json!({ "doc": id, "deleted": deleted, "state": Self::state(doc) }))
                    }
                    "renumber" => {
                        let at = Self::at(doc, req)?;
                        let to = Self::id16(req, "to")?.ok_or("give to: the new ID")?;
                        let done = doc.renumber(at, to, req.get("linked").and_then(Value::as_bool).unwrap_or(true), base)?;
                        Ok(json!({ "doc": id, "renumbered": done, "resource": doc.view(at)?, "state": Self::state(doc) }))
                    }
                    "references" => {
                        let at = Self::at(doc, req)?;
                        let r = doc.view(at)?;
                        Ok(json!({ "doc": id, "named_by": doc.references(&[(r.kind.clone(), r.id)], base) }))
                    }
                    "picture" => {
                        let pid = Self::id16(req, "id")?.ok_or("give id: the PICT's")?;
                        let p = doc.picture(pid, base, true)?.ok_or(format!("no PICT {pid} here or in the base game"))?;
                        Ok(json!({ "doc": id, "picture": p }))
                    }
                    "set_picture" | "landscape" | "intro_picture" => {
                        let rid = Self::id16(req, "id")?.ok_or("give id")?;
                        let fit = crate::picture::Fit::parse(req.get("fit").and_then(Value::as_str).unwrap_or("cover"))?;
                        if cmd == "landscape" && req.get("png").is_none() && req.get("file").is_none() {
                            let l = doc.landscape(rid, base)?;
                            let p = doc.picture(l.id, base, true)?;
                            return Ok(json!({ "doc": id, "landscape": l, "picture": p }));
                        }
                        let img = image(req)?;
                        let placed = match cmd {
                            "set_picture" => doc.set_picture(rid, &img, fit, base)?,
                            "landscape" => doc.set_landscape(rid, &img, fit, base)?,
                            _ => {
                                let slot = size(req, "slot").ok_or("give slot: 1 to 4")?;
                                doc.set_intro_picture(rid, slot, &img, fit, req.get("delay").and_then(Value::as_i64), base)?
                            }
                        };
                        Ok(json!({ "doc": id, "placed": placed, "state": Self::state(doc) }))
                    }
                    "start_screen" => {
                        let png = req.get("png").and_then(Value::as_bool).unwrap_or(false);
                        Ok(json!({ "doc": id, "start": doc.start_screen(base, png)?, "base": base.map(|b| b.game.clone()) }))
                    }
                    "intro_text" | "set_text" => {
                        let rid = Self::id16(req, "id")?.ok_or("give id")?;
                        let text = arg_str(req, "text")?;
                        let placed = if cmd == "intro_text" { doc.set_intro_text(rid, text, base)? } else { doc.set_description(rid, text, base)? };
                        Ok(json!({ "doc": id, "placed": placed, "state": Self::state(doc) }))
                    }
                    "close" => {
                        if doc.dirty() && !req.get("force").and_then(Value::as_bool).unwrap_or(false) {
                            return Err("it has unsaved changes: save it, or close with \"force\": true".into());
                        }
                        self.docs.remove(&id);
                        Ok(json!({ "doc": id }))
                    }
                    _ => Err(format!("no command {cmd:?}; \"help\" lists them")),
                }
            }
        }
    }
}

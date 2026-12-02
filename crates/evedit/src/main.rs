//! `evedit`: EV Edit from the command line, with JSON in and out, for scripts and for assistants
//! without MCP. The same operations as the window ([`evedit_core::session`]).
//!
//!   evedit info <file>                          the file: its form, parts and resources by type
//!   evedit read <file> <type> <id> [--part N]   one resource's fields
//!   evedit set <file> <type> <id> <field>=<value>... [--part N] (--out <file> | --in-place)
//!                                               sets fields, then saves to --out, or over the
//!                                               file only with --in-place
//!   evedit types [--game G] [--type T]          the type table, as JSON
//!   evedit dump <file or game data> [--type T]... [--fields] [--lines]
//!                                               every resource by type, ID and name, at once
//!   evedit sprite export|import|hd ...          a sprite's frames as a PNG sheet, and back
//!   evedit spin ...                             the sprite spinner: art into a ship's frames
//!   evedit new|add|free-ids|renumber|delete ... new plug-ins and TCs on a base game, new
//!                                               records, IDs changed with what names them
//!   evedit mcp                                  an MCP server, for assistants
//!   evedit json                                 a session: one JSON request a line on standard
//!                                               input, one answer a line on standard output
//!
//! A field is named by its label (as `read` shows it, any case) or its key. A value is JSON if it
//! reads as JSON (`12`, `true`, `"text"`), and text otherwise.

mod mcp;

use evedit_core::Session;
use evedit_core::session::COMMANDS;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::process::ExitCode;

const USAGE: &str = "EV Edit from the command line.

  evedit info <file>                          the file: its form, parts and resources by type
  evedit read <file> <type> <id> [--part N]   one resource's fields
  evedit set <file> <type> <id> <field>=<value>... [--part N] (--out <file> | --in-place)
                                              sets fields, then saves to --out, or over the
                                              file only with --in-place
  evedit types [--game nova|override|ev] [--type <type>]
                                              the type table: every field of every type, with
                                              offsets, sizes, options and references
  evedit dump <file or game data> [--type <type>]... [--fields] [--lines]
                                              every resource of a plug-in or a game's data (a
                                              Nova Files folder, or a TC's folder or zip) by
                                              type, ID and name; --fields adds each record's
                                              fields and what they name; --lines writes one
                                              resource a line after a first line about the file
  evedit sprite export <file> <type> <id> <sheet.png>
                                              a sprite's frames as a PNG sheet
  evedit sprite import <file> <type> <id> <sheet.png> (--out <file> | --in-place)
                                              new frames from a sheet laid out the same way
  evedit sprite hd <file> <type> <id> --scale 2|3|4 [--method smooth|pixel] [--sheet <png>]
                   (--out <file> | --in-place)
                                              HD frames, made here or from --sheet (.evn only)
  evedit to-evn <file> <out.evn> [--name <name>] [--author <who>] [--base <Nova Files>]
                                              saved as an EVN-Native plug-in, so it can keep HD
                                              frames and credits; EV and EV Override plug-ins are
                                              ported against their TC's Nova Files (--base)
  evedit spin <art.png> --preview <sheet.png> [--game nova|override|ev] [--frames 36]
              [--size N] [--squash 0.75]
  evedit spin <art.png> <file> (--ship <id> | --spin <id>) --sprite <id> [--mask <id>]
              [--frames 36] [--size N] [--squash 0.75] (--out <file> | --in-place)
                                              the sprite spinner: art from straight above, facing
                                              up, turned into a ship's frames and packed for the
                                              file's game (Nova's squashed for its tilted camera)
  evedit new <out.evn> --name <name> [--author <who>] [--game <game>] [--base <game data>]
             [--tc [--extension <ext>]]
                                              a new plug-in for the base's game (--base: a Nova
                                              Files folder, or a TC's folder or zip); with --tc,
                                              a total conversion of its own, a zip starting from
                                              the base's data
  evedit free-ids <file> <type> [--count N] [--from <id>] [--base <game data>]
                                              IDs free in the file and the base, with those tied
                                              to them by numbering free too
  evedit add <file> <type> [--id <id>] [--name <name>] [--like <id>] [--base <game data>]
             (--out <file> | --in-place)
                                              a new record, each field at its default, or a copy
                                              of --like (the file's, else the base's) with its
                                              shän, pictures and descriptions
  evedit renumber <file> <type> <id> <to> [--only] [--base <game data>]
                  (--out <file> | --in-place)
                                              another ID, for it and what's tied to it (not with
                                              --only), and for every field that names them
  evedit delete <file> <type> <id> [--only] (--out <file> | --in-place)
                                              deleted with what's tied to it; says what still
                                              names it
  evedit json                                 a session: one JSON request a line in, one answer
                                              a line out ({\"cmd\": \"help\"} lists the commands)
  evedit mcp                                  an MCP server on standard input and output, for
                                              assistants such as Claude and Gemini

Answers are JSON. A field is named by its label or its key; a value is JSON if it reads as JSON,
and text otherwise.";

fn answer(v: &Value) -> ExitCode {
    println!("{}", serde_json::to_string_pretty(v).unwrap());
    if v["ok"] == json!(true) { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn fail(msg: impl Into<String>) -> ExitCode {
    answer(&json!({ "ok": false, "error": msg.into() }))
}

/// `--name value` from the arguments, removed from them.
fn take_opt(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    args.remove(i);
    (i < args.len()).then(|| args.remove(i))
}

fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    match args.iter().position(|a| a == name) {
        Some(i) => {
            args.remove(i);
            true
        }
        None => false,
    }
}

/// Runs `req` on the open file, then saves to `out` or over it; the answer, with where it went.
fn edit_and_save(s: &mut Session, req: &Value, out: &Option<String>) -> Value {
    let mut a = s.handle(req);
    if a["ok"] != json!(true) {
        return a;
    }
    let saved = match out {
        Some(o) => s.handle(&json!({ "cmd": "save_as", "path": o })),
        None => s.handle(&json!({ "cmd": "save" })),
    };
    if saved["ok"] != json!(true) {
        return saved;
    }
    a["saved"] = saved["path"].clone();
    if a.get("state").is_some() {
        a["state"] = saved["state"].clone();
    }
    a
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "help" | "-h" | "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let cmd = args.remove(0);
    let part = take_opt(&mut args, "--part").map(|p| p.parse::<u64>().ok());
    if part == Some(None) {
        return fail("--part takes a number");
    }
    let part = part.flatten();
    let mut s = Session::new();
    let open = |s: &mut Session, path: &str| -> Result<u64, Value> {
        let a = s.handle(&json!({ "cmd": "open", "path": path }));
        a["doc"].as_u64().ok_or(a)
    };
    let resource = |args: &[String]| -> Result<(String, i64), String> {
        let id = args.get(2).and_then(|i| i.parse().ok()).ok_or("give a type and an ID, such as: shïp 128")?;
        Ok((args[1].clone(), id))
    };

    match cmd.as_str() {
        "mcp" => {
            mcp::serve();
            ExitCode::SUCCESS
        }
        "json" => {
            let stdin = std::io::stdin();
            let mut out = std::io::stdout().lock();
            for line in stdin.lock().lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                let a = match serde_json::from_str::<Value>(&line) {
                    Ok(req) => s.handle(&req),
                    Err(e) => json!({ "ok": false, "error": format!("not JSON: {e}") }),
                };
                let _ = writeln!(out, "{}", serde_json::to_string(&a).unwrap());
                let _ = out.flush();
            }
            ExitCode::SUCCESS
        }
        "types" => {
            let game = take_opt(&mut args, "--game").unwrap_or_else(|| "nova".into());
            let kind = take_opt(&mut args, "--type");
            answer(&s.handle(&json!({ "cmd": "types", "game": game, "type": kind })))
        }
        "sprite" => {
            let out = take_opt(&mut args, "--out");
            let in_place = take_flag(&mut args, "--in-place");
            let scale = take_opt(&mut args, "--scale");
            let method = take_opt(&mut args, "--method");
            let sheet = take_opt(&mut args, "--sheet");
            let Some(sub) = (!args.is_empty()).then(|| args.remove(0)) else {
                return fail("sprite export, import or hd");
            };
            let Some(path) = args.first().cloned() else { return fail("give a file") };
            let (kind, id) = match resource(&args) {
                Ok(r) => r,
                Err(e) => return fail(e),
            };
            if let Err(a) = open(&mut s, &path) {
                return answer(&a);
            }
            let req = match sub.as_str() {
                "export" => {
                    let Some(png) = args.get(3) else { return fail("give the PNG to write") };
                    return answer(&s.handle(&json!({ "cmd": "sprite", "type": kind, "id": id, "part": part, "out": png })));
                }
                "import" => {
                    let Some(png) = args.get(3) else { return fail("give the PNG sheet to read") };
                    json!({ "cmd": "set_sprite", "type": kind, "id": id, "part": part, "file": png })
                }
                "hd" => {
                    let Some(scale) = scale.and_then(|n| n.parse::<u64>().ok()) else { return fail("give --scale 2, 3 or 4") };
                    match sheet {
                        Some(f) => json!({ "cmd": "set_hd", "type": kind, "id": id, "part": part, "scale": scale, "file": f }),
                        None => json!({ "cmd": "make_hd", "type": kind, "id": id, "part": part, "scale": scale, "method": method }),
                    }
                }
                _ => return fail(format!("no sprite command {sub:?}: use export, import or hd")),
            };
            if out.is_none() && !in_place {
                return fail("say where to save: --out <file>, or --in-place to save over the file");
            }
            let a = s.handle(&req);
            if a["ok"] != json!(true) {
                return answer(&a);
            }
            let saved = match &out {
                Some(o) => s.handle(&json!({ "cmd": "save_as", "path": o })),
                None => s.handle(&json!({ "cmd": "save" })),
            };
            if saved["ok"] != json!(true) {
                return answer(&saved);
            }
            let mut a = a;
            a["saved"] = saved["path"].clone();
            if a.get("state").is_some() {
                a["state"] = saved["state"].clone();
            }
            answer(&a)
        }
        "spin" => {
            let out = take_opt(&mut args, "--out");
            let in_place = take_flag(&mut args, "--in-place");
            let preview = take_opt(&mut args, "--preview");
            let mut req = json!({ "cmd": "spin" });
            for (flag, key) in [("--ship", "ship"), ("--spin", "spin"), ("--sprite", "sprite"), ("--mask", "mask"), ("--frames", "frames"), ("--size", "size")] {
                if let Some(v) = take_opt(&mut args, flag) {
                    match v.parse::<i64>() {
                        Ok(n) => req[key] = json!(n),
                        Err(_) => return fail(format!("{flag} takes a number")),
                    }
                }
            }
            if let Some(v) = take_opt(&mut args, "--squash") {
                match v.parse::<f64>() {
                    Ok(n) => req["squash"] = json!(n),
                    Err(_) => return fail("--squash takes a number: 1 for none, 0.75 for Nova's camera"),
                }
            }
            if let Some(g) = take_opt(&mut args, "--game") {
                req["game"] = json!(g);
            }
            let Some(art) = args.first().cloned() else { return fail("give the art: a PNG of the ship facing up") };
            req["file"] = json!(art);
            if let Some(png) = preview {
                req["preview"] = json!(true);
                let mut a = s.handle(&req);
                if a["ok"] == json!(true) {
                    let bytes = evedit_core::sprite::unbase64(a["png"].as_str().unwrap_or("")).unwrap_or_default();
                    if let Err(e) = std::fs::write(&png, bytes) {
                        return fail(format!("{png}: {e}"));
                    }
                    a["png"] = json!(png);
                }
                return answer(&a);
            }
            let Some(path) = args.get(1).cloned() else { return fail("give the plug-in to spin the art into, or --preview <sheet.png>") };
            if out.is_none() && !in_place {
                return fail("say where to save: --out <file>, or --in-place to save over the file");
            }
            if let Err(a) = open(&mut s, &path) {
                return answer(&a);
            }
            let mut a = s.handle(&req);
            if a["ok"] != json!(true) {
                return answer(&a);
            }
            a["spun"]["png"] = json!("(not shown: export the sprite to see it)");
            let saved = match &out {
                Some(o) => s.handle(&json!({ "cmd": "save_as", "path": o })),
                None => s.handle(&json!({ "cmd": "save" })),
            };
            if saved["ok"] != json!(true) {
                return answer(&saved);
            }
            a["saved"] = saved["path"].clone();
            if a.get("state").is_some() {
                a["state"] = saved["state"].clone();
            }
            answer(&a)
        }
        "new" => {
            let mut req = json!({ "cmd": "new", "tc": take_flag(&mut args, "--tc") });
            for (flag, key) in [("--name", "name"), ("--author", "author"), ("--game", "game"), ("--extension", "extension")] {
                if let Some(v) = take_opt(&mut args, flag) {
                    req[key] = json!(v);
                }
            }
            if let Some(b) = take_opt(&mut args, "--base") {
                let a = s.handle(&json!({ "cmd": "base", "path": b }));
                if a["ok"] != json!(true) {
                    return answer(&a);
                }
            }
            let Some(path) = args.first() else { return fail("give the file to make: evedit new <out.evn> --name <name>") };
            req["path"] = json!(path);
            answer(&s.handle(&req))
        }
        "free-ids" | "add" | "renumber" | "delete" => {
            let out = take_opt(&mut args, "--out");
            let in_place = take_flag(&mut args, "--in-place");
            let only = take_flag(&mut args, "--only");
            let mut req = json!({ "cmd": cmd.replace('-', "_"), "part": part });
            for (flag, key) in [("--count", "count"), ("--from", "from"), ("--id", "id"), ("--like", "like")] {
                if let Some(v) = take_opt(&mut args, flag) {
                    match v.parse::<i64>() {
                        Ok(n) => req[key] = json!(n),
                        Err(_) => return fail(format!("{flag} takes a number")),
                    }
                }
            }
            if let Some(n) = take_opt(&mut args, "--name") {
                req["name"] = json!(n);
            }
            if let Some(b) = take_opt(&mut args, "--base") {
                let a = s.handle(&json!({ "cmd": "base", "path": b }));
                if a["ok"] != json!(true) {
                    return answer(&a);
                }
            }
            let Some(path) = args.first().cloned() else { return fail("give a file") };
            let Some(kind) = args.get(1).cloned() else { return fail("give a type, such as shïp") };
            req["type"] = json!(kind);
            if matches!(cmd.as_str(), "renumber" | "delete") {
                let (_, id) = match resource(&args) {
                    Ok(r) => r,
                    Err(e) => return fail(e),
                };
                req["id"] = json!(id);
                req["linked"] = json!(!only);
                if cmd == "renumber" {
                    match args.get(3).and_then(|t| t.parse::<i64>().ok()) {
                        Some(to) => req["to"] = json!(to),
                        None => return fail("give the new ID: evedit renumber <file> <type> <id> <to>"),
                    }
                }
            }
            if let Err(a) = open(&mut s, &path) {
                return answer(&a);
            }
            if cmd == "free-ids" {
                return answer(&s.handle(&req));
            }
            if out.is_none() && !in_place {
                return fail("say where to save: --out <file>, or --in-place to save over the file");
            }
            answer(&edit_and_save(&mut s, &req, &out))
        }
        "to-evn" => {
            let name = take_opt(&mut args, "--name");
            let author = take_opt(&mut args, "--author");
            let base = take_opt(&mut args, "--base");
            let (Some(path), Some(out)) = (args.first().cloned(), args.get(1).cloned()) else {
                return fail("give the plug-in and the .evn to write: evedit to-evn <file> <out.evn>");
            };
            if let Err(a) = open(&mut s, &path) {
                return answer(&a);
            }
            answer(&s.handle(&json!({ "cmd": "save_as", "evn": true, "path": out, "name": name, "author": author, "base": base })))
        }
        "dump" => {
            let fields = take_flag(&mut args, "--fields");
            let lines = take_flag(&mut args, "--lines");
            let mut types = Vec::new();
            while let Some(t) = take_opt(&mut args, "--type") {
                types.extend(t.split(',').map(|t| t.to_string()).filter(|t| !t.is_empty()));
            }
            let Some(path) = args.first() else { return fail("give a plug-in, or a game's Nova Files folder or TC") };
            let d = match evedit_core::dump::dump(std::path::Path::new(path), &evedit_core::dump::DumpOptions { types, fields }) {
                Ok(d) => d,
                Err(e) => return fail(e),
            };
            let mut out = std::io::BufWriter::new(std::io::stdout().lock());
            let mut head = d.head;
            head["ok"] = json!(true);
            head["count"] = json!(d.resources.len());
            if lines {
                let _ = writeln!(out, "{}", serde_json::to_string(&head).unwrap());
                for r in &d.resources {
                    let _ = writeln!(out, "{}", serde_json::to_string(r).unwrap());
                }
            } else {
                head["resources"] = Value::Array(d.resources);
                let _ = writeln!(out, "{}", serde_json::to_string_pretty(&head).unwrap());
            }
            let _ = out.flush();
            ExitCode::SUCCESS
        }
        "info" => {
            let Some(path) = args.first() else { return fail("give a file") };
            match open(&mut s, path) {
                Ok(_) => answer(&s.handle(&json!({ "cmd": "summary" }))),
                Err(a) => answer(&a),
            }
        }
        "read" => {
            let Some(path) = args.first() else { return fail("give a file") };
            let (kind, id) = match resource(&args) {
                Ok(r) => r,
                Err(e) => return fail(e),
            };
            if let Err(a) = open(&mut s, path) {
                return answer(&a);
            }
            answer(&s.handle(&json!({ "cmd": "read", "type": kind, "id": id, "part": part })))
        }
        "set" => {
            let out = take_opt(&mut args, "--out");
            let in_place = take_flag(&mut args, "--in-place");
            let Some(path) = args.first().cloned() else { return fail("give a file") };
            let (kind, id) = match resource(&args) {
                Ok(r) => r,
                Err(e) => return fail(e),
            };
            if out.is_none() && !in_place {
                return fail("say where to save: --out <file>, or --in-place to save over the file");
            }
            let mut fields = serde_json::Map::new();
            for a in &args[3..] {
                let Some((k, v)) = a.split_once('=') else {
                    return fail(format!("{a:?}: give fields as <field>=<value>"));
                };
                let v = serde_json::from_str(v).unwrap_or_else(|_| Value::String(v.to_string()));
                fields.insert(k.to_string(), v);
            }
            if fields.is_empty() {
                return fail("give at least one <field>=<value>");
            }
            if let Err(a) = open(&mut s, &path) {
                return answer(&a);
            }
            let a = s.handle(&json!({ "cmd": "set", "type": kind, "id": id, "part": part, "fields": fields }));
            if a["ok"] != json!(true) {
                return answer(&a);
            }
            let saved = match &out {
                Some(o) => s.handle(&json!({ "cmd": "save_as", "path": o })),
                None => s.handle(&json!({ "cmd": "save" })),
            };
            if saved["ok"] != json!(true) {
                return answer(&saved);
            }
            let mut a = a;
            a["saved"] = saved["path"].clone();
            if a.get("state").is_some() {
                a["state"] = saved["state"].clone();
            }
            answer(&a)
        }
        _ => {
            let known: Vec<&str> = COMMANDS.iter().map(|(c, _)| *c).collect();
            fail(format!("no command {cmd:?}: use info, read, set, types, dump, sprite, spin, to-evn, new, free-ids, add, renumber, delete, json or mcp (whose requests are {})", known.join(", ")))
        }
    }
}

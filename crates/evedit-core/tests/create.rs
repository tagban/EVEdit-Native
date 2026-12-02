//! New plug-ins and TCs on a base game, free IDs, new records, renumbering and deleting. Made here
//! from blank records: no game data. With `EVEDIT_NOVA_FILES` (a Nova Files folder, read only),
//! the same on Nova's own.

use evedit_core::create::{Base, NewPlugin, blank_record};
use evedit_core::{Document, Session, ids};
use evfiles::{OsType, Resource, ResourceFile, evn, rez};
use serde_json::json;
use std::path::{Path, PathBuf};

fn t(s: &str) -> OsType {
    OsType::parse(s).unwrap()
}

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("evedit-create-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A game folder like Nova's: `Nova Files` with a ship, its graphics, picture and description, and a
/// government.
fn nova_like(root: &Path) -> PathBuf {
    let nf = root.join("Nova Files");
    std::fs::create_dir_all(&nf).unwrap();
    let mut rf = ResourceFile::default();
    rf.resources.push(Resource::new(t("shïp"), 128, "Shuttle", blank_record("shïp", 128).unwrap()));
    rf.resources.push(Resource::new(t("shän"), 128, "", blank_record("shän", 128).unwrap()));
    rf.resources.push(Resource::new(t("dësc"), 13000, "", b"A small ship.\0".to_vec()));
    rf.resources.push(Resource::new(t("PICT"), 3000, "", vec![0; 10]));
    rf.resources.push(Resource::new(t("gövt"), 128, "Federation", blank_record("gövt", 128).unwrap()));
    std::fs::write(nf.join("Nova Data 1.rez"), rez::write(&rf)).unwrap();
    std::fs::write(nf.join("Nova Music.mp3"), b"not really music").unwrap();
    std::fs::write(nf.join(".DS_Store"), b"").unwrap();
    root.to_path_buf()
}

fn value(doc: &Document, kind: &str, id: i16, field: &str) -> serde_json::Value {
    let at = doc.find(kind, id, None).unwrap();
    doc.view(at).unwrap().form.find(field).unwrap().value.clone()
}

fn set(doc: &mut Document, kind: &str, id: i16, field: &str, v: i64) {
    let at = doc.find(kind, id, None).unwrap();
    doc.set_field(at, field, &json!(v)).unwrap();
}

fn listing(doc: &Document) -> Vec<(usize, String, i16)> {
    doc.parts
        .iter()
        .enumerate()
        .flat_map(|(p, part)| part.resources.resources.iter().map(move |r| (p, r.kind.text(), r.id)))
        .collect()
}

#[test]
fn new_plugin_on_nova() {
    let d = dir("new");
    let root = nova_like(&d.join("EV Nova"));
    let base = Base::load(&root).unwrap();
    assert_eq!((base.game.as_str(), base.extension.as_deref()), ("EV Nova", Some("evn")));
    assert!(base.has("shïp", 128) && !base.has("shïp", 129));
    // the Nova Files folder itself works too
    assert_eq!(Base::load(&root.join("Nova Files")).unwrap().files.len(), 1);

    let out = d.join("My Ships.evn");
    let how = NewPlugin { name: "My Ships".into(), author: Some("Tester".into()), ..Default::default() };
    let mut doc = Document::create(&out, how, Some(&base)).unwrap();
    let (plugin, entries) = evn::read(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!((plugin.name.as_str(), plugin.game.as_str(), plugin.tc), ("My Ships", "EV Nova", false));
    assert_eq!((plugin.files.as_slice(), entries.len()), (&["My Ships.rez".to_string()][..], 1));

    // free of the base's ship 128, and of its tied picture and description
    assert_eq!(doc.free_ids("shïp", 2, None, Some(&base)), [129, 130]);

    let a = doc.add_resource("shïp", None, Some("Wedge"), None, Some(&base)).unwrap();
    assert_eq!((a.id, a.resources.as_slice()), (129, &["shïp 129".to_string()][..]));
    assert!(a.notes.iter().any(|n| n.contains("Spin Art")), "{:?}", a.notes);
    assert_eq!(value(&doc, "shïp", 129, "Final Explosion"), json!(-1), "a blank ship has no explosion");
    assert_eq!(doc.view(a.at).unwrap().name, "Wedge");

    // like the base's Shuttle: its graphics, picture and description come too, at the new ID's
    let b = doc.add_resource("shïp", None, None, Some(128), Some(&base)).unwrap();
    assert_eq!(b.id, 130);
    assert_eq!(b.resources, ["shïp 130", "shän 130", "PICT 3002", "dësc 13002"]);
    assert_eq!(doc.view(b.at).unwrap().name, "Shuttle");

    // the base's own ID: allowed, and said
    let c = doc.add_resource("shïp", Some(128), Some("Better Shuttle"), None, Some(&base)).unwrap();
    assert!(c.notes.iter().any(|n| n.contains("replaces EV Nova's \"Shuttle\"")), "{:?}", c.notes);
    assert!(doc.add_resource("shïp", Some(129), None, None, Some(&base)).unwrap_err().contains("already has"));
    assert!(doc.add_resource("rlëD", None, None, None, Some(&base)).unwrap_err().contains("Spin Art"));

    doc.undo();
    assert!(doc.find_last("shïp", 128).is_none());
    doc.redo();
    doc.save().unwrap();
    let back = Document::open(&out).unwrap();
    assert_eq!(back.parts[0].resources.len(), 6);
}

#[test]
fn renumber_fixes_what_names_it() {
    let d = dir("renumber");
    let mut doc = Document::create(&d.join("Govts.evn"), NewPlugin { name: "Govts".into(), ..Default::default() }, None).unwrap();
    doc.add_resource("gövt", Some(128), Some("Rebels"), None, None).unwrap();
    doc.add_resource("STR#", Some(7000), Some("Rebel greetings"), None, None).unwrap();
    doc.add_resource("mïsn", Some(128), Some("Run"), None, None).unwrap();
    doc.add_resource("shïp", Some(128), Some("Rebel Fighter"), None, None).unwrap();
    set(&mut doc, "mïsn", 128, "Available At", 10000); // Govt Stellars: gövt 128
    set(&mut doc, "mïsn", 128, "Required Ship Type", 2128); // Ship of Govt: gövt 128
    set(&mut doc, "shïp", 128, "Inherent Govt", 128);
    let named = doc.references(&[("gövt".into(), 128)], None);
    assert_eq!(named.len(), 3, "{named:?}");

    let at = doc.find("gövt", 128, None).unwrap();
    assert!(doc.renumber(at, 400, true, None).unwrap_err().contains("128 to 383"));
    let r = doc.renumber(at, 140, true, None).unwrap();
    assert_eq!(r.moved, ["gövt 128 → 140", "STR# 7000 → 7012"]);
    assert_eq!(r.fixed.len(), 3, "{:?}", r.fixed);
    assert_eq!(value(&doc, "mïsn", 128, "Available At"), json!(10012));
    assert_eq!(value(&doc, "mïsn", 128, "Required Ship Type"), json!(2140));
    assert_eq!(value(&doc, "shïp", 128, "Inherent Govt"), json!(140));
    assert!(doc.find_last("STR#", 7012).is_some());

    // one step back
    doc.undo();
    assert_eq!(value(&doc, "mïsn", 128, "Available At"), json!(10000));
    assert_eq!(value(&doc, "shïp", 128, "Inherent Govt"), json!(128));
    assert!(doc.find_last("gövt", 128).is_some() && doc.find_last("STR#", 7000).is_some());

    // a second government in the way
    doc.add_resource("gövt", Some(150), None, None, None).unwrap();
    let at = doc.find("gövt", 128, None).unwrap();
    assert!(doc.renumber(at, 150, true, None).unwrap_err().contains("already has gövt 150"));
}

#[test]
fn delete_says_what_still_names_it() {
    let d = dir("delete");
    let mut doc = Document::create(&d.join("Ships.evn"), NewPlugin { name: "Ships".into(), ..Default::default() }, None).unwrap();
    doc.add_resource("shïp", Some(128), None, None, None).unwrap();
    doc.add_resource("mïsn", Some(128), None, None, None).unwrap();
    doc.add_resource("shän", Some(128), None, None, None).unwrap();
    doc.add_resource("dësc", Some(13000), None, None, None).unwrap();
    set(&mut doc, "mïsn", 128, "Required Ship Type", 128);
    let before = listing(&doc);

    let at = doc.find("shïp", 128, None).unwrap();
    let gone = doc.delete(at, true, None).unwrap();
    assert_eq!(gone.removed, ["shïp 128", "shän 128", "dësc 13000"]);
    assert_eq!(gone.named_by.len(), 1);
    assert_eq!((gone.named_by[0].kind.as_str(), gone.named_by[0].field.as_str()), ("mïsn", "Required Ship Type"));
    assert_eq!(listing(&doc), [(0, "mïsn".to_string(), 128)]);
    doc.undo();
    assert_eq!(listing(&doc), before, "back where each was");
    doc.redo();
    assert_eq!(listing(&doc).len(), 1);
}

#[test]
fn new_tc_from_a_base() {
    let d = dir("tc");
    let base = Base::load(&nova_like(&d.join("EV Nova"))).unwrap();
    let tc = d.join("Frozen Heart.zip");
    let doc = Document::create(&tc, NewPlugin { name: "Frozen Heart".into(), tc: true, ..Default::default() }, Some(&base)).unwrap();
    assert_eq!(doc.parts.len(), 1);
    assert_eq!(doc.parts[0].name, "Nova Files/Nova Data 1.rez");
    let (plugin, entries) = evn::read(&std::fs::read(&tc).unwrap()).unwrap();
    assert!(plugin.tc);
    assert_eq!(plugin.game, "Frozen Heart");
    assert_eq!(plugin.files, ["Nova Files/Nova Data 1.rez", "Nova Files/Nova Music.mp3"], "its music comes too");
    assert_eq!(entries.iter().find(|e| e.path == "Nova Files/Nova Music.mp3").unwrap().data, b"not really music");
    let tc_json: serde_json::Value = serde_json::from_slice(&entries.iter().find(|e| e.path == "tc.json").unwrap().data).unwrap();
    assert_eq!(tc_json["extension"], json!("fh"));

    // the TC is a base of its own; its plug-ins name it
    let fh = Base::load(&tc).unwrap();
    assert_eq!((fh.game.as_str(), fh.extension.as_deref()), ("Frozen Heart", Some("fh")));
    assert_eq!(fh.summary().files, ["Nova Data 1.rez", "Nova Music.mp3"]);
    assert!(fh.has("shïp", 128));
    let p = Document::create(&d.join("Ice Ships.fh"), NewPlugin { name: "Ice Ships".into(), ..Default::default() }, Some(&fh)).unwrap();
    assert_eq!(p.plugin.as_ref().unwrap().game, "Frozen Heart");

    // from nothing: one empty data file
    let empty = Document::create(&d.join("Empty.zip"), NewPlugin { name: "Empty".into(), tc: true, ..Default::default() }, None).unwrap();
    assert_eq!(empty.parts[0].name, "Nova Files/Empty Data.rez");

    std::fs::create_dir_all(d.join("Nothing")).unwrap();
    assert!(Base::load(&d.join("Nothing")).err().unwrap().contains("no game data"));
}

#[test]
fn session_makes_and_edits() {
    let d = dir("session");
    let root = nova_like(&d.join("EV Nova"));
    let mut s = Session::new();
    let a = s.handle(&json!({ "cmd": "base", "path": root }));
    assert_eq!(a["base"]["game"], json!("EV Nova"), "{a}");
    let a = s.handle(&json!({ "cmd": "new", "path": d.join("S.evn"), "name": "S" }));
    assert_eq!(a["ok"], json!(true), "{a}");
    let a = s.handle(&json!({ "cmd": "free_ids", "type": "shïp", "count": 3 }));
    assert_eq!((a["ids"].clone(), a["range"].clone()), (json!([129, 130, 131]), json!([128, 895])));
    let a = s.handle(&json!({ "cmd": "add", "type": "shïp", "like": 128 }));
    assert_eq!(a["added"]["id"], json!(129), "{a}");
    let a = s.handle(&json!({ "cmd": "renumber", "type": "shïp", "id": 129, "to": 200 }));
    assert_eq!(a["renumbered"]["moved"][1], json!("shän 129 → 200"), "{a}");
    let a = s.handle(&json!({ "cmd": "references", "type": "shïp", "id": 200 }));
    assert_eq!(a["named_by"], json!([]));
    let a = s.handle(&json!({ "cmd": "delete", "type": "shïp", "id": 200 }));
    assert_eq!(a["deleted"]["removed"].as_array().unwrap().len(), 4, "{a}");
    assert_eq!(s.handle(&json!({ "cmd": "base", "clear": true }))["base"], json!(null));
}

/// On Nova's own data, when given (`EVEDIT_NOVA_FILES`, read only): the fields of its records
/// name resources it has, and a plug-in built on it starts from its ships.
#[test]
fn on_novas_own() {
    let Ok(nf) = std::env::var("EVEDIT_NOVA_FILES") else { return };
    let base = Base::load(Path::new(&nf)).unwrap();
    assert_eq!(base.game, "EV Nova");
    println!("{} resources in {} files", base.summary().resources, base.files.len());

    // what Nova's records name, and whether Nova has it
    let (mut found, mut missing) = (0, std::collections::BTreeMap::<String, usize>::new());
    for (_, rf) in &base.files {
        for r in &rf.resources {
            let k = r.kind.text();
            let Some(tree) = evedit_core::types::tree(evedit_core::Layout::Nova, &k) else { continue };
            for f in evedit_core::form::read(tree, &r.data, r.id).fields {
                let Some((fk, v)) = ids::names(&f) else { continue };
                let Ok(v) = i16::try_from(v) else { continue };
                let has = base.has(&fk, v) || ids::same_sprite(&fk, "rlë8") && (base.has("rlë8", v) || base.has("PICT", v));
                if has {
                    found += 1;
                } else {
                    *missing.entry(format!("{k}.{} → {fk}", f.label)).or_default() += 1;
                }
            }
        }
    }
    let lost: usize = missing.values().sum();
    let mut worst: Vec<_> = missing.into_iter().collect();
    worst.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    println!("{found} named and found, {lost} not: {:?}", &worst[..worst.len().min(15)]);
    assert!(found > 10 * lost, "most of what Nova's records name is in Nova");

    let d = dir("nova");
    let mut doc = Document::create(&d.join("On Nova.evn"), NewPlugin { name: "On Nova".into(), ..Default::default() }, Some(&base)).unwrap();
    let free = doc.free_ids("shïp", 1, None, Some(&base))[0];
    assert!(!base.has("shïp", free));
    let a = doc.add_resource("shïp", None, None, Some(128), Some(&base)).unwrap();
    println!("ship like 128 at {}: {:?} {:?}", a.id, a.resources, a.notes);
    assert!(a.resources.contains(&format!("shän {}", a.id)));
    let at = doc.find("shïp", a.id, None).unwrap();
    let r = doc.renumber(at, a.id + 1, true, Some(&base)).unwrap();
    println!("{:?} {:?}", r.moved, r.notes);
    doc.save().unwrap();
    assert_eq!(Document::open(&d.join("On Nova.evn")).unwrap().parts[0].resources.len(), a.resources.len());
}

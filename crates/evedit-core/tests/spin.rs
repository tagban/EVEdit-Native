//! The sprite spinner in a document: art spun into a Nova ship (an `rlëD` and its `shän`), a
//! Nova `spïn`, and an EV Override ship (a PICT sheet, its mask and the `spïn`), each one undoable
//! step, saved and read back. The art and plug-ins are made here: no game data.

use evedit_core::spin::{NOVA_SQUASH, Target, Turn};
use evedit_core::{Document, Layout, sprite};
use evfiles::graphics::{self, Image};
use evfiles::{MacFile, OsType, Resource, ResourceFile, evn, fork, macbinary, rez};
use serde_json::json;
use std::path::PathBuf;

fn t(s: &str) -> OsType {
    OsType::parse(s).unwrap()
}

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("evedit-spin-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A ship from above, facing up, on a clear background: a wedge, red at the nose.
fn art() -> Image {
    let (w, h) = (40, 60);
    let mut img = Image::new(w, h);
    for y in 4..56 {
        let half = (y - 4) * 16 / 52 + 2;
        for x in (20 - half)..(20 + half) {
            let o = (y * w + x) * 4;
            let red = if y < 20 { 255 } else { 90 };
            img.rgba[o..o + 4].copy_from_slice(&[red, 120, 160, 255]);
        }
    }
    img
}

fn be16(d: &[u8], o: usize) -> i16 {
    i16::from_be_bytes([d[o], d[o + 1]])
}

fn evn_file(path: &PathBuf, rf: &ResourceFile) {
    let plugin = evn::PluginJson {
        format: evn::FORMAT,
        name: "Spun".into(),
        game: "EV Nova".into(),
        category: "Plugins".into(),
        files: vec!["Data.rez".into()],
        ..Default::default()
    };
    let entries = vec![evn::Entry { path: "Data.rez".into(), data: rez::write(rf) }];
    std::fs::write(path, evn::write(&plugin, &entries).unwrap()).unwrap();
}

fn evn_resources(path: &PathBuf) -> ResourceFile {
    let (_, entries) = evn::read(&std::fs::read(path).unwrap()).unwrap();
    rez::read(&entries.iter().find(|e| e.path == "Data.rez").unwrap().data).unwrap()
}

#[test]
fn nova_ship() {
    // A ship whose shän has banking frames and an engine glow, drawn for other art.
    let mut shan = vec![0u8; 192];
    for o in [12, 14, 30, 32, 38, 40, 64, 66] {
        shan[o..o + 2].copy_from_slice(&(-1i16).to_be_bytes());
    }
    shan[0..2].copy_from_slice(&5000i16.to_be_bytes());
    shan[4..6].copy_from_slice(&3i16.to_be_bytes());
    shan[22..24].copy_from_slice(&5001i16.to_be_bytes());
    shan[46..48].copy_from_slice(&0x0041u16.to_be_bytes()); // banking, hide lights when disabled
    shan[48..50].copy_from_slice(&7i16.to_be_bytes()); // animation delay, kept
    let mut rf = ResourceFile::default();
    rf.resources.push(Resource::new(t("shïp"), 128, "Wedge", vec![0u8; 1860]));
    rf.resources.push(Resource::new(t("shän"), 128, "", shan.clone()));
    let p = dir().join("ship.evn");
    evn_file(&p, &rf);

    let mut doc = Document::open(&p).unwrap();
    let spun = doc.spin_into(&art(), Target::Ship(128), 1000, None, Turn { size: Some(48), ..Default::default() }).unwrap();
    assert_eq!((spun.frames, spun.size, spun.squash), (36, 48, NOVA_SQUASH));
    assert_eq!(spun.resources, ["rlëD 1000", "shän 128"]);
    assert!(spun.notes.iter().any(|n| n.contains("flags")), "{:?}", spun.notes);
    assert!(spun.notes.iter().any(|n| n.contains("rlëD 5001") && n.contains("engine glow")), "{:?}", spun.notes);
    let sheet = sprite::read_png(&sprite::unbase64(&spun.png).unwrap()).unwrap();
    assert_eq!((sheet.width, sheet.height), (6 * 48, 6 * 48));

    // The sprite reads back as 36 frames of 48.
    let at = doc.find("rlëD", 1000, None).unwrap();
    let v = doc.sprite(at, None).unwrap();
    assert_eq!((v.width, v.height, v.frames), (48, 48, 36));
    assert_eq!(doc.can_undo(), Some("spinning art into ship 128"));

    doc.save().unwrap();
    let rf = evn_resources(&p);
    let d = &rf.get(t("shän"), 128).unwrap().data;
    assert_eq!((be16(d, 0), be16(d, 2), be16(d, 4), be16(d, 6), be16(d, 8), be16(d, 52)), (1000, -1, 1, 48, 48, 36));
    assert_eq!(u16::from_be_bytes([d[46], d[47]]), 0x0040, "banking off, the rest kept");
    assert_eq!((be16(d, 22), be16(d, 48)), (5001, 7), "other fields kept");
    let frames = graphics::sprite_frames(&rf.get(t("rlëD"), 1000).unwrap().data).unwrap();
    assert_eq!(frames.len(), 36);
    assert!(frames.iter().all(|f| (f.width, f.height) == (48, 48)));

    // Undo takes all of it back; redo brings it again.
    doc.undo();
    assert!(doc.find("rlëD", 1000, None).is_err());
    doc.save().unwrap();
    let rf = evn_resources(&p);
    assert_eq!(rf.get(t("shän"), 128).unwrap().data, shan);
    assert!(rf.get(t("rlëD"), 1000).is_none());
    doc.redo();
    assert!(doc.find("rlëD", 1000, None).is_ok());
}

#[test]
fn override_tc_for_nova_is_seen_from_above() {
    // A plug-in for EV Override for Nova is in Nova's layout (an rlëD and its shän), but its game
    // draws ships from straight above, so the frames aren't squashed.
    let mut rf = ResourceFile::default();
    rf.resources.push(Resource::new(t("shïp"), 128, "Wedge", vec![0u8; 1860]));
    let p = dir().join("override-tc.evn");
    let plugin = evn::PluginJson {
        format: evn::FORMAT,
        name: "Spun for EVO".into(),
        game: "EV Override".into(),
        category: "Plugins".into(),
        files: vec!["Data.rez".into()],
        ..Default::default()
    };
    let entries = vec![evn::Entry { path: "Data.rez".into(), data: rez::write(&rf) }];
    std::fs::write(&p, evn::write(&plugin, &entries).unwrap()).unwrap();

    let mut doc = Document::open(&p).unwrap();
    assert_eq!(doc.layout, Layout::Nova);
    assert!(doc.seen_from_above());
    let spun = doc.spin_into(&art(), Target::Ship(128), 1000, None, Turn { size: Some(48), ..Default::default() }).unwrap();
    assert_eq!((spun.frames, spun.size, spun.squash), (36, 48, 1.0));
    assert_eq!(spun.resources, ["rlëD 1000", "shän 128"]);
}

#[test]
fn nova_new_ship_spin_and_64_frames() {
    let mut rf = ResourceFile::default();
    rf.resources.push(Resource::new(t("shïp"), 130, "New", vec![0u8; 1860]));
    let p = dir().join("new.rez");
    std::fs::write(&p, rez::write(&rf)).unwrap();
    let mut doc = Document::open(&p).unwrap();

    // No shän yet: one is made, its unused layers -1.
    let spun = doc.spin_into(&art(), Target::Ship(130), 1100, None, Turn { frames: Some(64), size: Some(64), ..Default::default() }).unwrap();
    assert!(spun.notes.is_empty(), "{:?}", spun.notes);
    // A weapon's spïn.
    doc.spin_into(&art(), Target::Spin(3000), 1200, None, Turn { size: Some(24), ..Default::default() }).unwrap();
    doc.save().unwrap();

    let rf = rez::read(&std::fs::read(&p).unwrap()).unwrap();
    let d = &rf.get(t("shän"), 130).unwrap().data;
    assert_eq!(d.len(), 192);
    assert_eq!((be16(d, 0), be16(d, 4), be16(d, 6), be16(d, 52)), (1100, 1, 64, 64));
    for o in [2, 12, 14, 22, 24, 30, 32, 38, 40, 64, 66] {
        assert_eq!(be16(d, o), -1, "offset {o}");
    }
    assert_eq!(graphics::sprite_frames(&rf.get(t("rlëD"), 1100).unwrap().data).unwrap().len(), 64);
    let s = &rf.get(t("spïn"), 3000).unwrap().data;
    let v: Vec<i16> = (0..6).map(|k| be16(s, k * 2)).collect();
    assert_eq!(v, [1200, -1, 24, 24, 6, 6]);
    assert_eq!(graphics::sprite_frames(&rf.get(t("rlëD"), 1200).unwrap().data).unwrap().len(), 36);
}

#[test]
fn new_art_goes_beside_its_ship() {
    // An .evn whose first part is optional: what a ship needs must not land there.
    let rez_of = |resources: Vec<Resource>| rez::write(&ResourceFile { resources, ..Default::default() });
    let names = ["Optional/Extra.rez", "Graphics.rez", "Ships.rez"];
    let plugin = evn::PluginJson {
        format: evn::FORMAT,
        name: "Parts".into(),
        game: "EV Nova".into(),
        category: "Plugins".into(),
        files: names.iter().map(|n| n.to_string()).collect(),
        ..Default::default()
    };
    let entries = vec![
        evn::Entry { path: names[0].into(), data: rez_of(vec![Resource::new(t("STR#"), 128, "Extra", vec![0, 0])]) },
        evn::Entry { path: names[1].into(), data: rez_of(vec![Resource::new(t("STR#"), 129, "Art", vec![0, 0])]) },
        evn::Entry { path: names[2].into(), data: rez_of(vec![Resource::new(t("shïp"), 128, "Wedge", vec![0u8; 1860])]) },
    ];
    let p = dir().join("parts.evn");
    std::fs::write(&p, evn::write(&plugin, &entries).unwrap()).unwrap();

    let mut doc = Document::open(&p).unwrap();
    doc.spin_into(&art(), Target::Ship(128), 9000, None, Turn { size: Some(48), ..Default::default() }).unwrap();
    assert_eq!(doc.find("rlëD", 9000, None).unwrap().part, 2, "beside the shïp");
    assert_eq!(doc.find("shän", 128, None).unwrap().part, 2);
    // a spïn with nothing to stand beside goes in the first part that always loads
    doc.spin_into(&art(), Target::Spin(3000), 9001, None, Turn { size: Some(24), ..Default::default() }).unwrap();
    assert_eq!(doc.find("spïn", 3000, None).unwrap().part, 1);
    assert_eq!(doc.find("rlëD", 9001, None).unwrap().part, 1);
}

fn override_file(path: &PathBuf) {
    let mut rf = ResourceFile::default();
    rf.resources.push(Resource::new(t("shïp"), 128, "Wedge", vec![0u8; 100]));
    let f = MacFile {
        name: "Spun EVO".into(),
        file_type: OsType::parse("Opïf"),
        creator: OsType::parse("EVOv"),
        data: vec![],
        rsrc: fork::write(&rf).unwrap(),
    };
    std::fs::write(path, macbinary::write(&f)).unwrap();
}

#[test]
fn override_ship() {
    let p = dir().join("ship.bin");
    override_file(&p);
    let mut doc = Document::open(&p).unwrap();
    assert_eq!(doc.layout, Layout::Override);

    // EV Override ships are 36 frames, a multiple of 8 wide, IDs 128 to 191.
    assert!(doc.spin_into(&art(), Target::Ship(128), 1000, None, Turn { frames: Some(64), size: Some(48), ..Default::default() }).unwrap_err().contains("36"));
    assert!(doc.spin_into(&art(), Target::Ship(128), 1000, None, Turn { size: Some(44), ..Default::default() }).unwrap_err().contains("multiple of 8"));
    assert!(doc.spin_into(&art(), Target::Ship(300), 1000, None, Turn { size: Some(48), ..Default::default() }).unwrap_err().contains("128 to 191"));
    assert_eq!(doc.can_undo(), None, "nothing changed by a refusal");

    let spun = doc.spin_into(&art(), Target::Ship(128), 1000, None, Turn { size: Some(48), ..Default::default() }).unwrap();
    assert_eq!(spun.resources, ["PICT 1000", "PICT 1001", "spïn 128"]);
    assert_eq!(spun.squash, 1.0, "EV Override ships are seen from straight above");
    doc.save().unwrap();

    let f = macbinary::read(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(f.file_type, OsType::parse("Opïf"));
    let rf = fork::read(&f.rsrc).unwrap();
    let s = &rf.get(t("spïn"), 128).unwrap().data;
    let v: Vec<i16> = (0..6).map(|k| be16(s, k * 2)).collect();
    assert_eq!(v, [1000, 1001, 48, 48, 6, 6]);

    // The sheet and its mask: 6 × 6 frames of 48, black in the mask where the ship shows.
    let sheet = graphics::pict(&rf.get(t("PICT"), 1000).unwrap().data).unwrap();
    let mask = graphics::pict(&rf.get(t("PICT"), 1001).unwrap().data).unwrap();
    assert_eq!((sheet.width, sheet.height), (288, 288));
    assert_eq!((mask.width, mask.height), (288, 288));
    let shown = sheet.masked(&mask);
    let opaque = shown.rgba.chunks(4).filter(|p| p[3] == 255).count();
    assert!(opaque > 36 * 200, "{opaque} pixels show");
    // Frame 0 (top left) faces up: more of it shows in its top half than its bottom.
    let alpha = |x: usize, y: usize| shown.rgba[(y * 288 + x) * 4 + 3] as usize;
    let top: usize = (0..24).flat_map(|y| (0..48).map(move |x| (x, y))).map(|(x, y)| alpha(x, y)).sum();
    let bottom: usize = (24..48).flat_map(|y| (0..48).map(move |x| (x, y))).map(|(x, y)| alpha(x, y)).sum();
    assert!(top < bottom, "the wedge is wider at its tail: {top} vs {bottom}");
    // The red nose is in the top half of frame 0.
    let red_rows: Vec<usize> = (0..48)
        .filter(|&y| (0..48).any(|x| {
            let o = (y * 288 + x) * 4;
            shown.rgba[o + 3] == 255 && shown.rgba[o] > 200
        }))
        .collect();
    assert!(!red_rows.is_empty() && red_rows.iter().all(|&y| y < 24), "{red_rows:?}");

    doc.undo();
    assert!(doc.find("PICT", 1000, None).is_err());
    assert!(doc.find("spïn", 128, None).is_err());
}

#[test]
fn session_spin() {
    let mut rf = ResourceFile::default();
    rf.resources.push(Resource::new(t("shïp"), 140, "S", vec![0u8; 1860]));
    let p = dir().join("session.rez");
    std::fs::write(&p, rez::write(&rf)).unwrap();
    let png = sprite::base64(&art().png());

    let mut s = evedit_core::session::Session::new();
    let a = s.handle(&json!({ "cmd": "spin", "png": png, "preview": true, "frames": 36, "size": 32 }));
    assert_eq!(a["ok"], json!(true), "{a}");
    let sheet = sprite::read_png(&sprite::unbase64(a["png"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!((sheet.width, sheet.height), (192, 192));
    // Left out, the size is what the art needs to turn at its own size (the wedge reaches 31
    // pixels from its middle: 63, up to 64), and the squash is the game's.
    let a = s.handle(&json!({ "cmd": "spin", "png": png, "preview": true }));
    assert_eq!((a["size"].as_u64(), a["squash"].as_f64(), a["game"].as_str()), (Some(64), Some(NOVA_SQUASH), Some("EV Nova")), "{a}");
    let a = s.handle(&json!({ "cmd": "spin", "png": png, "preview": true, "game": "override" }));
    assert_eq!(a["squash"].as_f64(), Some(1.0), "{a}");

    let a = s.handle(&json!({ "cmd": "open", "path": p }));
    assert_eq!(a["ok"], json!(true), "{a}");
    let bad = s.handle(&json!({ "cmd": "spin", "png": png, "sprite": 1000 }));
    assert_eq!(bad["ok"], json!(false));
    let a = s.handle(&json!({ "cmd": "spin", "png": png, "ship": 140, "sprite": 1000, "size": 32 }));
    assert_eq!(a["ok"], json!(true), "{a}");
    assert_eq!(a["spun"]["resources"], json!(["rlëD 1000", "shän 140"]));
    let a = s.handle(&json!({ "cmd": "read", "type": "shän", "id": 140 }));
    assert_eq!(a["ok"], json!(true), "{a}");
}

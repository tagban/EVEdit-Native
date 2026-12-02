//! Save As `.evn` from any form: a Nova `.rez` and a Nova Mac plug-in become EVN-Native plug-ins
//! and editing goes on in them (with HD frames, which only an `.evn` holds); an EV Override plug-in
//! is ported against its TC's records, or refused without them. Made here: no game data.

use evedit_core::convert::AsEvn;
use evedit_core::{Document, Format, Layout, sprite};
use evfiles::graphics::Image;
use evfiles::{MacFile, OsType, Resource, ResourceFile, evn, fork, macbinary, rez};
use serde_json::json;
use std::path::PathBuf;

fn t(s: &str) -> OsType {
    OsType::parse(s).unwrap()
}

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("evedit-convert-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn frames() -> Vec<Image> {
    (0..4)
        .map(|k| {
            let mut f = Image::new(8, 8);
            for (i, p) in f.rgba.chunks_exact_mut(4).enumerate() {
                if (i + k) % 3 != 0 {
                    p.copy_from_slice(&[(i * 4) as u8, 90, 200, 255]);
                }
            }
            f
        })
        .collect()
}

fn nova_resources() -> ResourceFile {
    let mut ship = vec![0u8; 1860];
    ship[0..2].copy_from_slice(&20i16.to_be_bytes()); // cargo
    let mut rf = ResourceFile::default();
    rf.resources.push(Resource::new(t("shïp"), 128, "Test Ship", ship));
    rf.resources.push(Resource::new(t("rlëD"), 9000, "Art", sprite::encode("rlëD", &frames()).unwrap()));
    rf
}

#[test]
fn rez_to_evn() {
    let src = dir().join("Plain.rez");
    let original = rez::write(&nova_resources());
    std::fs::write(&src, &original).unwrap();
    let out = dir().join("Plain.evn");

    let mut doc = Document::open(&src).unwrap();
    let at = doc.find("shïp", 128, None).unwrap();
    doc.set_field(at, "Cargo Capacity", &json!(40)).unwrap();
    let c = doc
        .save_as_evn(&out, AsEvn { name: Some("Plain Ships".into()), author: Some("Tester".into()), base: None })
        .unwrap();
    assert_eq!((c.game.as_str(), c.files.as_slice(), c.ported), ("EV Nova", &["Plain.rez".to_string()][..], false));

    // Editing goes on in the new file, undo history and all, and it takes HD frames now.
    assert_eq!(doc.format, Format::Native);
    assert_eq!(doc.path, out);
    assert!(!doc.dirty());
    assert!(doc.can_undo().is_some());
    let art = doc.find("rlëD", 9000, None).unwrap();
    doc.make_hd(art, 2, sprite::Method::Pixel).unwrap();
    doc.save().unwrap();

    let (plugin, entries) = evn::read(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!((plugin.name.as_str(), plugin.author.as_deref(), plugin.game.as_str()), ("Plain Ships", Some("Tester"), "EV Nova"));
    assert_eq!(plugin.files, ["Plain.rez"]);
    let conv = plugin.converted.unwrap();
    assert_eq!((conv.from.as_str(), conv.status.as_str()), ("rez", "converted"));
    assert!(conv.by.starts_with("EV Edit"));
    let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["Plain.rez", "hd/rleD-9000@2x.png"]);
    let rf = rez::read(&entries[0].data).unwrap();
    let ship = &rf.get(t("shïp"), 128).unwrap().data;
    assert_eq!(&ship[0..2], &40i16.to_be_bytes());

    // The original is as it was.
    assert_eq!(std::fs::read(&src).unwrap(), original);
    // And the new file opens as an EVN-Native plug-in.
    let back = Document::open(&out).unwrap();
    assert_eq!((back.format, back.parts.len()), (Format::Native, 1));
}

fn mac_file(file_type: &str, name: &str, rf: &ResourceFile) -> Vec<u8> {
    macbinary::write(&MacFile {
        name: name.into(),
        file_type: OsType::parse(file_type),
        creator: None,
        data: vec![],
        rsrc: fork::write(rf).unwrap(),
    })
}

#[test]
fn macbinary_to_evn() {
    let src = dir().join("ships.bin");
    std::fs::write(&src, mac_file("Npïf", "My: Ships", &nova_resources())).unwrap();
    let out = dir().join("ships.evn");
    let mut doc = Document::open(&src).unwrap();
    let c = doc.save_as_evn(&out, AsEvn::default()).unwrap();
    assert_eq!(c.files, ["My- Ships.rez"]);
    let (plugin, _) = evn::read(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(plugin.name, "ships");
    let conv = plugin.converted.unwrap();
    assert_eq!((conv.from.as_str(), conv.via.as_slice()), ("mac-resource-fork", &["macbinary".to_string()][..]));
}

#[test]
fn override_needs_its_tc() {
    // An EV Override plug-in: a ship in EV Override's own layout, and its name.
    let mut evo = ResourceFile::default();
    let mut ship = vec![0u8; 100];
    ship[0..2].copy_from_slice(&15i16.to_be_bytes());
    evo.resources.push(Resource::new(t("shïp"), 128, "Wedge", ship));
    let src = dir().join("evo.bin");
    std::fs::write(&src, mac_file("Opïf", "Wedge", &evo)).unwrap();
    let out = dir().join("Wedge.evo");

    let mut doc = Document::open(&src).unwrap();
    assert_eq!(doc.layout, Layout::Override);
    let e = doc.save_as_evn(&out, AsEvn::default()).unwrap_err();
    assert!(e.contains("EV Override for Nova") && e.contains("Nova Files"), "{e}");
    assert_eq!((doc.format, doc.path.clone()), (Format::MacBinary, src.clone()), "nothing changed");
    assert!(!out.exists());

    // A folder with no game data is no TC.
    let empty = dir().join("Empty Nova Files");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(doc.save_as_evn(&out, AsEvn { base: Some(empty), ..Default::default() }).unwrap_err().contains("no game data"));

    // The TC's own ship 128, in Nova's layout, for the port to start from.
    let tc = dir().join("Nova Files");
    std::fs::create_dir_all(&tc).unwrap();
    let mut base = ResourceFile::default();
    base.resources.push(Resource::new(t("shïp"), 128, "TC Ship", vec![0u8; 1860]));
    std::fs::write(tc.join("Override Data.rez"), rez::write(&base)).unwrap();

    let c = doc.save_as_evn(&out, AsEvn { base: Some(tc), ..Default::default() }).unwrap();
    assert!(c.ported);
    assert_eq!(c.game, "EV Override");
    assert_eq!((doc.format, doc.layout), (Format::Native, Layout::Nova));
    assert!(doc.can_undo().is_none(), "porting starts the history again");
    let (plugin, entries) = evn::read(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(plugin.game, "EV Override");
    let conv = plugin.converted.unwrap();
    assert_eq!((conv.from.as_str(), conv.status.as_str()), ("evo", "ported"));
    let rf = rez::read(&entries[0].data).unwrap();
    let ported = &rf.get(t("shïp"), 128).unwrap().data;
    assert!(ported.len() >= 1860, "a Nova ship record now: {} bytes", ported.len());
}

#[test]
fn session_save_as_evn() {
    let src = dir().join("Session.rez");
    std::fs::write(&src, rez::write(&nova_resources())).unwrap();
    let out = dir().join("Session.evn");
    let mut s = evedit_core::Session::new();
    let a = s.handle(&json!({ "cmd": "open", "path": src }));
    assert_eq!(a["ok"], json!(true), "{a}");
    let a = s.handle(&json!({ "cmd": "save_as", "path": out, "evn": true, "author": "Tester" }));
    assert_eq!(a["ok"], json!(true), "{a}");
    assert_eq!(a["converted"]["game"], json!("EV Nova"));
    let a = s.handle(&json!({ "cmd": "make_hd", "type": "rlëD", "id": 9000, "scale": 2 }));
    assert_eq!(a["ok"], json!(true), "HD frames work once it's an .evn: {a}");
}

/// On real files, when given: an original EV Override (or Escape Velocity) plug-in's resources (`EVEDIT_EVO_REZ`, a
/// `.rez` of its resource fork), the TC's Nova Files (`EVEDIT_EVO_BASE`), and what EVN-Native's
/// converter made of it (`EVEDIT_EVO_EXPECT`, an `.evo`). Saved as an `.evo` here, every
/// resource should match the converter's.
#[test]
fn override_matches_the_converter() {
    let (Ok(src), Ok(base), Ok(expect)) =
        (std::env::var("EVEDIT_EVO_REZ"), std::env::var("EVEDIT_EVO_BASE"), std::env::var("EVEDIT_EVO_EXPECT"))
    else {
        return;
    };
    let rf = rez::read(&std::fs::read(&src).unwrap()).unwrap();
    let bin = dir().join("real-evo.bin");
    // EVEDIT_EVO_GAME=ev for an Escape Velocity plug-in
    let kind = if std::env::var("EVEDIT_EVO_GAME").is_ok_and(|g| g == "ev") { "Mpïf" } else { "Opïf" };
    std::fs::write(&bin, mac_file(kind, "Real", &rf)).unwrap();
    let out = dir().join("real.evo");
    let mut doc = Document::open(&bin).unwrap();
    let c = doc.save_as_evn(&out, AsEvn { base: Some(base.into()), ..Default::default() }).unwrap();
    println!("ported: {} notes", c.notes.len());

    let mine = rez::read(&evn::read(&std::fs::read(&out).unwrap()).unwrap().1[0].data).unwrap();
    let (_, theirs) = evn::read(&std::fs::read(&expect).unwrap()).unwrap();
    // by type and ID, copies in order (a few plug-ins have the same ID twice)
    let mut want: std::collections::BTreeMap<(String, i16), std::collections::VecDeque<Vec<u8>>> = Default::default();
    for e in theirs.iter().filter(|e| e.path.to_lowercase().ends_with(".rez")) {
        for r in rez::read(&e.data).unwrap().resources {
            want.entry((r.kind.text(), r.id)).or_default().push_back(r.data);
        }
    }
    let mut same = 0;
    let mut differ = Vec::new();
    for r in &mine.resources {
        match want.get_mut(&(r.kind.text(), r.id)).and_then(|q| q.pop_front()) {
            Some(d) if d == r.data => same += 1,
            Some(_) => differ.push(format!("{} {} differs", r.kind.text(), r.id)),
            None => differ.push(format!("{} {} only here", r.kind.text(), r.id)),
        }
    }
    differ.extend(want.iter().filter(|(_, q)| !q.is_empty()).map(|((k, id), _)| format!("{k} {id} only in the converter's")));
    println!("{same} the same; {} not: {:?}", differ.len(), &differ[..differ.len().min(20)]);
    assert!(differ.is_empty());
}

//! Each form a plug-in comes in opens, takes an edit, saves in the same form, and reopens with the
//! edit and nothing else changed. The resources are made here: no game data.

use evedit_core::{Document, Format, Layout};
use evfiles::{MacFile, OsType, Resource, ResourceFile, applefile, binhex, fork, macbinary, rez};
use serde_json::json;
use std::path::PathBuf;

fn resources() -> ResourceFile {
    let t = |s| OsType::parse(s).unwrap();
    let mut ship = vec![0u8; 1860];
    ship[0..2].copy_from_slice(&20i16.to_be_bytes()); // cargo
    let mut rf = ResourceFile::default();
    rf.resources.push(Resource::new(t("shïp"), 128, "Test Ship", ship));
    rf.resources.push(Resource::new(t("STR#"), 128, "Names", vec![0, 1, 3, b'o', b'n', b'e']));
    rf.resources.push(Resource::new(t("PICT"), 5000, "", vec![1, 2, 3, 4]));
    rf
}

fn nova_file(rsrc: Vec<u8>) -> MacFile {
    MacFile {
        name: "Test Plug".into(),
        file_type: OsType::parse("Npïf"),
        creator: OsType::parse("Növä"),
        data: vec![],
        rsrc,
    }
}

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("evedit-formats-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Opens `path`, sets the ship's cargo, saves, and checks what comes back.
fn edit_and_check(path: &PathBuf, format: Format) {
    let mut doc = Document::open(path).unwrap_or_else(|e| panic!("{format:?}: {e}"));
    assert_eq!(doc.format, format);
    assert_eq!(doc.layout, Layout::Nova);
    let ship = doc.find("shïp", 128, None).unwrap();
    assert_eq!(doc.view(ship).unwrap().form.find("Cargo Capacity").unwrap().value, json!(20));
    doc.set_field(ship, "Cargo Capacity", &json!(45)).unwrap();
    doc.rename(ship, "Test Ship Mk II").unwrap();
    assert!(doc.dirty());
    doc.undo();
    doc.redo();
    doc.save().unwrap_or_else(|e| panic!("{format:?}: {e}"));
    assert!(!doc.dirty());

    let back = Document::open(path).unwrap();
    assert_eq!(back.format, format);
    let v = back.view(back.find("shïp", 128, None).unwrap()).unwrap();
    assert_eq!(v.form.find("Cargo Capacity").unwrap().value, json!(45), "{format:?}");
    assert_eq!(v.name, "Test Ship Mk II");
    let mut want = resources();
    want.resources[0].data[0..2].copy_from_slice(&45i16.to_be_bytes());
    want.resources[0].name = b"Test Ship Mk II".to_vec();
    want.compare(&back.parts[0].resources).unwrap_or_else(|e| panic!("{format:?}: {e}"));
}

#[test]
fn rez() {
    let p = dir().join("test.rez");
    std::fs::write(&p, rez::write(&resources())).unwrap();
    edit_and_check(&p, Format::Rez);
}

#[test]
fn resource_file() {
    let p = dir().join("test.rsrc");
    std::fs::write(&p, fork::write(&resources()).unwrap()).unwrap();
    edit_and_check(&p, Format::ResourceFile);
}

#[test]
fn macbinary() {
    let p = dir().join("test.bin");
    std::fs::write(&p, macbinary::write(&nova_file(fork::write(&resources()).unwrap()))).unwrap();
    edit_and_check(&p, Format::MacBinary);
    let f = macbinary::read(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!((f.file_type, f.creator), (OsType::parse("Npïf"), OsType::parse("Növä")));
}

#[test]
fn binhex() {
    let p = dir().join("test.hqx");
    std::fs::write(&p, binhex::write(&nova_file(fork::write(&resources()).unwrap()))).unwrap();
    edit_and_check(&p, Format::BinHex);
}

#[test]
fn apple_double() {
    let p = dir().join("._Test Plug");
    std::fs::write(&p, applefile::write_double(&nova_file(fork::write(&resources()).unwrap()))).unwrap();
    edit_and_check(&p, Format::AppleDouble);
}

#[test]
fn evn() {
    let p = dir().join("test.evn");
    let plugin = evfiles::evn::PluginJson {
        format: evfiles::evn::FORMAT,
        name: "Test".into(),
        game: "EV Nova".into(),
        category: "Plugins".into(),
        files: vec!["Test.rez".into()],
        ..Default::default()
    };
    let entries = vec![
        evfiles::evn::Entry { path: "Test.rez".into(), data: rez::write(&resources()) },
        evfiles::evn::Entry { path: "Read Me.txt".into(), data: b"hello".to_vec() },
    ];
    std::fs::write(&p, evfiles::evn::write(&plugin, &entries).unwrap()).unwrap();
    edit_and_check(&p, Format::Native);
    let (p2, e2) = evfiles::evn::read(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(p2, plugin);
    assert_eq!(e2[1], entries[1]);
}

#[cfg(target_os = "macos")]
#[test]
fn mac_resource_fork() {
    let p = dir().join("Test Plug");
    std::fs::write(&p, b"").unwrap();
    xattr::set(&p, "com.apple.ResourceFork", &fork::write(&resources()).unwrap()).unwrap();
    let mut info = vec![0u8; 32];
    info[0..4].copy_from_slice(&OsType::parse("Npïf").unwrap().0);
    info[4..8].copy_from_slice(&OsType::parse("Növä").unwrap().0);
    xattr::set(&p, "com.apple.FinderInfo", &info).unwrap();
    edit_and_check(&p, Format::MacFork);
    let info = xattr::get(&p, "com.apple.FinderInfo").unwrap().unwrap();
    assert_eq!(&info[0..4], &OsType::parse("Npïf").unwrap().0);
}

#[test]
fn ev_override_plugins_read_in_its_layouts() {
    let p = dir().join("evo.bin");
    let mut rf = resources();
    rf.resources[0].data = vec![0u8; 114]; // an EV Override ship
    let mut f = nova_file(fork::write(&rf).unwrap());
    f.file_type = OsType::parse("Opïf");
    std::fs::write(&p, macbinary::write(&f)).unwrap();
    let doc = Document::open(&p).unwrap();
    // the Finder type says whose it is, with no need to guess from its sizes
    assert_eq!(doc.layout, Layout::Override);
    assert!(doc.warnings.is_empty(), "{:?}", doc.warnings);
    let ship = doc.view(doc.find("shïp", 128, None).unwrap()).unwrap();
    assert!(ship.template);
    assert!(doc.view(doc.find("STR#", 128, None).unwrap()).unwrap().template);
}

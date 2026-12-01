//! Sprites in a document: new frames from a sheet, colours, HD frames, and art copied in from
//! another plug-in with its credit. The plug-ins and frames are made here: no game data.

use evedit_core::{Document, sprite};
use evfiles::graphics::Image;
use evfiles::{OsType, Resource, ResourceFile, evn, rez};
use serde_json::json;
use std::path::PathBuf;

fn c5(n: usize) -> u8 {
    let n = (n % 32) as u8;
    (n << 3) | (n >> 2)
}

fn frames(n: usize, w: usize, h: usize, tint: usize) -> Vec<Image> {
    (0..n)
        .map(|k| {
            let mut f = Image::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    if (x + y + k) % 4 != 0 {
                        let o = (y * w + x) * 4;
                        f.rgba[o..o + 4].copy_from_slice(&[c5(x + k), c5(y + tint), c5(tint), 255]);
                    }
                }
            }
            f
        })
        .collect()
}

fn evn_file(path: &PathBuf, name: &str, author: &str, rf: &ResourceFile) {
    let plugin = evn::PluginJson {
        format: evn::FORMAT,
        name: name.into(),
        author: Some(author.into()),
        game: "EV Nova".into(),
        category: "Plugins".into(),
        files: vec!["Data.rez".into()],
        ..Default::default()
    };
    let entries = vec![evn::Entry { path: "Data.rez".into(), data: rez::write(rf) }];
    std::fs::write(path, evn::write(&plugin, &entries).unwrap()).unwrap();
}

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("evedit-sprites-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn t(s: &str) -> OsType {
    OsType::parse(s).unwrap()
}

/// A plug-in with a ship whose shän uses rlëD 1000, and an unrelated string list.
fn source() -> ResourceFile {
    let mut shan = vec![0u8; 192];
    shan[0..2].copy_from_slice(&1000i16.to_be_bytes());
    let mut ship = vec![0u8; 1860];
    ship[0..2].copy_from_slice(&30i16.to_be_bytes());
    let mut rf = ResourceFile::default();
    rf.resources.push(Resource::new(t("shïp"), 200, "Raven", ship));
    rf.resources.push(Resource::new(t("shän"), 200, "", shan));
    rf.resources.push(Resource::new(t("rlëD"), 1000, "Raven", sprite::encode("rlëD", &frames(4, 9, 7, 3)).unwrap()));
    rf.resources.push(Resource::new(t("STR#"), 128, "Other", vec![0, 0]));
    rf
}

#[test]
fn frames_colours_and_hd() {
    let p = dir().join("frames.evn");
    evn_file(&p, "Frames", "Tester", &source());
    let mut doc = Document::open(&p).unwrap();
    let at = doc.find("rlëD", 1000, None).unwrap();

    let v = doc.sprite(at, None).unwrap();
    assert_eq!((v.width, v.height, v.frames, v.columns), (9, 7, 4, 2));
    let sheet = sprite::read_png(&sprite::unbase64(&v.png).unwrap()).unwrap();
    assert_eq!((sheet.width, sheet.height), (18, 14));

    // new frames of another size
    let new = frames(6, 5, 5, 20);
    doc.set_sprite(at, &sprite::sheet(&new, 3), Some((5, 5)), Some(6)).unwrap();
    assert_eq!(sprite::frames("rlëD", &doc.parts[0].resources.resources[at.index].data).unwrap(), new);

    doc.adjust_sprite(at, 180.0, 1.0, 1.0).unwrap();
    doc.make_hd(at, 2, sprite::Method::Smooth).unwrap();
    assert_eq!(doc.sprite(at, None).unwrap().hd, vec![2]);
    let hd = sprite::read_png(&doc.hd_sheet(at, 2).unwrap().unwrap()).unwrap();
    assert_eq!((hd.width, hd.height), (30, 20));

    // a sheet made elsewhere must be the right size
    assert!(doc.set_hd(at, 3, &Image::new(10, 10)).is_err());
    doc.set_hd(at, 3, &sprite::sheet(&frames(6, 15, 15, 1), 3)).unwrap();
    assert_eq!(doc.sprite(at, None).unwrap().hd, vec![2, 3]);

    // undo takes back the HD frames, redo brings them again
    doc.undo();
    assert_eq!(doc.sprite(at, None).unwrap().hd, vec![2]);
    doc.redo();
    doc.save().unwrap();

    let back = Document::open(&p).unwrap();
    let at = back.find("rlëD", 1000, None).unwrap();
    let v = back.sprite(at, None).unwrap();
    assert_eq!((v.width, v.frames, v.hd.clone()), (5, 6, vec![2, 3]));
    assert!(back.entry_paths().contains(&"hd/rleD-1000@2x.png"));

    // a plain .rez has nowhere to keep HD frames
    let r = dir().join("plain.rez");
    std::fs::write(&r, rez::write(&source())).unwrap();
    let mut plain = Document::open(&r).unwrap();
    let at = plain.find("rlëD", 1000, None).unwrap();
    assert!(plain.make_hd(at, 2, sprite::Method::Smooth).unwrap_err().contains(".evn"));
}

#[test]
fn copying_art_in() {
    let src = dir().join("source.evn");
    evn_file(&src, "Raven Pack", "Ada", &source());
    // its sprite has HD frames too
    {
        let mut d = Document::open(&src).unwrap();
        let at = d.find("rlëD", 1000, None).unwrap();
        d.make_hd(at, 2, sprite::Method::Pixel).unwrap();
        d.save().unwrap();
    }
    let dst = dir().join("mine.evn");
    let mut mine = ResourceFile::default();
    mine.resources.push(Resource::new(t("STR#"), 128, "Mine", vec![0, 0]));
    evn_file(&dst, "Mine", "Me", &mine);

    let mut doc = Document::open(&dst).unwrap();
    let c = doc.copy_from(&src, "shïp", 200, false).unwrap();
    assert_eq!(c.resources, vec!["shïp 200", "shän 200", "rlëD 1000"]);
    assert_eq!(c.hd, vec!["hd/rleD-1000@2x.png"]);
    assert_eq!(c.credit.as_ref().unwrap()["author"], json!("Ada"));
    // the string list it didn't need stayed behind, and mine is untouched
    assert_eq!(doc.view(doc.find("STR#", 128, None).unwrap()).unwrap().name, "Mine");
    // a second copy is refused unless it replaces
    assert!(doc.copy_from(&src, "shïp", 200, false).is_err());

    doc.undo();
    assert!(doc.find("shïp", 200, None).is_err());
    assert!(doc.entry(sprite::CREDITS).is_none());
    doc.redo();
    doc.save().unwrap();

    let back = Document::open(&dst).unwrap();
    assert!(back.find("rlëD", 1000, None).is_ok());
    let credits: serde_json::Value = serde_json::from_slice(back.entry(sprite::CREDITS).unwrap()).unwrap();
    assert_eq!(credits[0]["plugin"], json!("Raven Pack"));
    assert_eq!(credits[0]["resources"][2], json!("rlëD 1000"));
}

#[test]
fn session_commands() {
    let p = dir().join("session.evn");
    evn_file(&p, "Session", "Tester", &source());
    let mut s = evedit_core::Session::new();
    assert_eq!(s.handle(&json!({"cmd": "open", "path": p}))["ok"], json!(true));
    let a = s.handle(&json!({"cmd": "sprite", "type": "rlëD", "id": 1000}));
    assert_eq!(a["sprite"]["frames"], json!(4));
    let png = a["sprite"]["png"].as_str().unwrap().to_string();
    let a = s.handle(&json!({"cmd": "set_sprite", "type": "rlëD", "id": 1000, "png": png}));
    assert_eq!(a["ok"], json!(true), "{a}");
    let a = s.handle(&json!({"cmd": "adjust_sprite", "type": "rlëD", "id": 1000, "hue": 90}));
    assert_eq!(a["state"]["undo"], json!("colours of rlëD 1000"));
    let a = s.handle(&json!({"cmd": "make_hd", "type": "rlëD", "id": 1000, "scale": 4}));
    assert_eq!(a["ok"], json!(true), "{a}");
    let a = s.handle(&json!({"cmd": "types", "game": "nova", "type": "wëap"}));
    assert!(a.to_string().contains("\"id_is_value_plus\":3000"), "{a}");
}

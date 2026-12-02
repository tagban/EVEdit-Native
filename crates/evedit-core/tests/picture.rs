//! Pictures in place: a planet's own landscape, the title and main menu, and a starting
//! character's intro pictures and text, each fitted to what it replaces and written as a 32-bit
//! PICT. Made here from blank records and drawn pictures: no game data.

use evedit_core::create::{Base, NewPlugin, blank_record};
use evedit_core::picture::{Fit, fitted, pict32, resize};
use evedit_core::types::{self, Layout};
use evedit_core::{Document, Session, form};
use evfiles::graphics::{self, Image};
use evfiles::{OsType, Resource, ResourceFile, rez};
use serde_json::json;
use std::path::PathBuf;

fn t(s: &str) -> OsType {
    OsType::parse(s).unwrap()
}

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("evedit-picture-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A picture with something in every corner: a gradient, opaque.
fn drawn(w: usize, h: usize) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 4;
            img.rgba[o..o + 4].copy_from_slice(&[(x * 255 / w.max(1)) as u8, (y * 255 / h.max(1)) as u8, 120, 255]);
        }
    }
    img
}

fn record(kind: &str, id: i16, fields: &[(&str, serde_json::Value)]) -> Vec<u8> {
    let tree = types::tree(Layout::Nova, kind).unwrap();
    let mut data = blank_record(kind, id).unwrap();
    for (f, v) in fields {
        data = form::write(tree, &data, id, f, v).unwrap();
    }
    data
}

fn value(doc: &Document, kind: &str, id: i16, field: &str) -> serde_json::Value {
    let at = doc.find(kind, id, None).unwrap();
    doc.view(at).unwrap().form.find(field).unwrap().value.clone()
}

/// A game like Nova: two planets drawn with graphic 36 (so both show PICT 10036), the title,
/// the main menu, and a starting character with two intro pictures and no text.
fn base(root: &std::path::Path) -> Base {
    let nf = root.join("Nova Files");
    std::fs::create_dir_all(&nf).unwrap();
    let mut rf = ResourceFile::default();
    let p = |id: i16, w, h| Resource::new(t("PICT"), id, "", pict32(&drawn(w, h)).unwrap());
    for (id, name) in [(128, "Earth"), (129, "Mars")] {
        let spob = record("spöb", id, &[("Type", json!(36)), ("Custom Landscape", json!(-1))]);
        rf.resources.push(Resource::new(t("spöb"), id, name, spob));
    }
    rf.resources.push(Resource::new(t("spïn"), 1036, "Planet", blank_record("spïn", 1036).unwrap()));
    rf.resources.push(Resource::new(t("spïn"), 1040, "Other planet", blank_record("spïn", 1040).unwrap()));
    rf.resources.push(p(10036, 61, 28));
    rf.resources.push(p(131, 83, 62));
    rf.resources.push(p(8000, 102, 76));
    rf.resources.push(p(8200, 102, 76));
    rf.resources.push(p(8201, 102, 76));
    let chr = record("chär", 128, &[("Picts 1", json!(8200)), ("Picts 2", json!(8201)), ("Picts 3", json!(-1)), ("Delays 1", json!(45)), ("Intro Text", json!(-1))]);
    rf.resources.push(Resource::new(t("chär"), 128, ".Trader", chr));
    std::fs::write(nf.join("Nova Data 1.rez"), rez::write(&rf)).unwrap();
    Base::load(root).unwrap()
}

#[test]
fn pictures_read_back() {
    let img = drawn(300, 7);
    let back = graphics::pict(&pict32(&img).unwrap()).unwrap();
    assert_eq!(back, img, "a 32-bit PICT keeps every pixel");
    // clear pixels are black, as Nova's backgrounds are
    let mut clear = Image::new(3, 3);
    clear.rgba[3] = 0;
    assert_eq!(&graphics::pict(&pict32(&clear).unwrap()).unwrap().rgba[0..3], &[0, 0, 0]);
    assert!(pict32(&Image::new(5000, 2)).is_err());

    let big = drawn(1200, 600);
    assert_eq!((resize(&big, 612, 285).width, resize(&big, 612, 285).height), (612, 285));
    let c = fitted(&big, 612, 285, Fit::Cover);
    assert_eq!((c.width, c.height), (612, 285));
    // contained: a 2:1 picture in a square box has black above and below
    let s = fitted(&big, 100, 100, Fit::Contain);
    assert_eq!((s.width, s.height), (100, 100));
    assert_eq!(&s.rgba[0..4], &[0, 0, 0, 255]);
    assert_eq!(fitted(&big, 10, 10, Fit::Keep), big);
}

#[test]
fn a_planet_gets_its_own_landscape() {
    let d = dir("land");
    let b = base(&d.join("Game"));
    let out = d.join("Lands.evn");
    let mut doc = Document::create(&out, NewPlugin { name: "Lands".into(), ..Default::default() }, Some(&b)).unwrap();

    // Earth is the base game's, showing the default for its graphic, as Mars does
    let l = doc.landscape(128, Some(&b)).unwrap();
    assert_eq!((l.id, l.custom, l.exists, l.own, l.width, l.height), (10036, false, true, false, Some(61), Some(28)));
    assert_eq!(l.shared_with, [129]);

    let placed = doc.set_landscape(128, &drawn(400, 400), Fit::Cover, Some(&b)).unwrap();
    // its own picture: free, and not 10040, which a planet drawn with graphic 40 would show
    assert!(placed.id != 10036 && placed.id != 10040 && placed.id >= 10000, "{placed:?}");
    assert_eq!((placed.width, placed.height), (Some(61), Some(28)));
    assert!(placed.notes.iter().any(|n| n.contains("copy of EV Nova's") || n.contains("copy of")), "{:?}", placed.notes);
    assert!(placed.notes.iter().any(|n| n.contains("1 other planets")), "{:?}", placed.notes);
    assert_eq!(value(&doc, "spöb", 128, "Custom Landscape"), json!(placed.id));
    let pic = doc.picture(placed.id, Some(&b), false).unwrap().unwrap();
    assert_eq!((pic.width, pic.height, pic.own), (61, 28, true));
    // Mars keeps the old one
    assert_eq!(doc.landscape(129, Some(&b)).unwrap().id, 10036);

    // again: the planet's own picture is replaced where it is, not another made
    let again = doc.set_landscape(128, &drawn(10, 10), Fit::Stretch, Some(&b)).unwrap();
    assert_eq!(again.id, placed.id);
    assert_eq!(again.resources, [format!("PICT {}", placed.id)]);

    // each was one step
    doc.undo();
    doc.undo();
    assert!(doc.find("spöb", 128, None).is_err() && doc.find("PICT", placed.id, None).is_err());
    doc.redo();
    assert_eq!(doc.landscape(128, Some(&b)).unwrap().id, placed.id);
}

#[test]
fn start_screen_and_intro() {
    let d = dir("start");
    let b = base(&d.join("Game"));
    let out = d.join("Start.evn");
    let mut doc = Document::create(&out, NewPlugin { name: "Start".into(), ..Default::default() }, Some(&b)).unwrap();

    let s = doc.start_screen(Some(&b), false).unwrap();
    let title = s.screens.iter().find(|x| x.key == "title").unwrap().picture.as_ref().unwrap();
    assert_eq!((title.id, title.width, title.height, title.own), (131, 83, 62, false));
    assert!(s.screens.iter().find(|x| x.key == "logo").unwrap().picture.is_none());
    let intro = &s.intros[0];
    assert_eq!((intro.id, intro.own, intro.text.is_none()), (128, false, true));
    assert_eq!(intro.pictures.iter().map(|p| p.id).collect::<Vec<_>>(), [8200, 8201, -1, -1]);

    // the main menu, fitted to the game's
    let m = doc.set_picture(8000, &drawn(1920, 1080), Fit::Cover, Some(&b)).unwrap();
    assert_eq!((m.width, m.height), (Some(102), Some(76)));
    assert!(m.notes[0].contains("replaces EV Nova's"));
    assert!(doc.picture(8000, Some(&b), false).unwrap().unwrap().own);

    // a picture in an empty slot: a new PICT, and the character comes in to name it
    let p3 = doc.set_intro_picture(128, 3, &drawn(50, 50), Fit::Contain, None, Some(&b)).unwrap();
    assert!(p3.id > 8201, "{p3:?}");
    assert_eq!(value(&doc, "chär", 128, "Picts 3"), json!(p3.id));
    assert_eq!(value(&doc, "chär", 128, "Delays 3"), json!(45), "as long as the first");
    assert_eq!((p3.width, p3.height), (Some(102), Some(76)), "the size of the intro's others");
    // a picture in a used slot replaces it where it is
    let p1 = doc.set_intro_picture(128, 1, &drawn(50, 50), Fit::Cover, Some(90), Some(&b)).unwrap();
    assert_eq!(p1.id, 8200);
    assert_eq!(value(&doc, "chär", 128, "Delays 1"), json!(90));

    // text where there was none: a new dësc, named in the character
    let t = doc.set_intro_text(128, "In the year 1177, the war...", Some(&b)).unwrap();
    assert_eq!(value(&doc, "chär", 128, "Intro Text"), json!(t.id));
    assert_eq!(value(&doc, "dësc", t.id, "Description"), json!("In the year 1177, the war..."));
    let again = doc.set_intro_text(128, "Shorter.", Some(&b)).unwrap();
    assert_eq!((again.id, again.resources.clone()), (t.id, vec![format!("dësc {}", t.id)]));
    let s = doc.start_screen(Some(&b), true).unwrap();
    assert_eq!(s.intros[0].text.as_ref().unwrap().text, "Shorter.");
    assert!(s.intros[0].own);
    assert!(!s.screens[0].picture.as_ref().unwrap().png.is_empty());

    // the About screen's text: none in this game, so a new one
    assert!(!s.texts[0].exists);
    let about = doc.set_description(32767, "Made with EV Edit.", Some(&b)).unwrap();
    assert_eq!(about.resources, ["dësc 32767"]);
    assert_eq!(doc.start_screen(Some(&b), false).unwrap().texts[0].text, "Made with EV Edit.");
    // lines break with a carriage return, as the games' own text does, however they come in
    doc.set_description(32767, "Made with\nEV Edit.\r\nThanks!", Some(&b)).unwrap();
    assert_eq!(doc.start_screen(Some(&b), false).unwrap().texts[0].text, "Made with\rEV Edit.\rThanks!");

    // saved and opened again, it's all there
    doc.save().unwrap();
    let back = Document::open(&out).unwrap();
    assert_eq!(value(&back, "chär", 128, "Picts 3"), json!(p3.id));
    assert!(back.find("PICT", 8000, None).is_ok());
}

#[test]
fn session_commands() {
    let d = dir("session");
    let b = d.join("Game");
    base(&b);
    let mut s = Session::new();
    assert_eq!(s.handle(&json!({ "cmd": "base", "path": b }))["ok"], json!(true));
    let a = s.handle(&json!({ "cmd": "new", "path": d.join("S.evn"), "name": "S" }));
    assert_eq!(a["ok"], json!(true), "{a}");
    let a = s.handle(&json!({ "cmd": "landscape", "id": 128 }));
    assert_eq!((a["landscape"]["id"].as_i64(), a["picture"]["width"].as_i64()), (Some(10036), Some(61)), "{a}");
    assert!(a["picture"]["png"].as_str().is_some_and(|p| !p.is_empty()));
    let png = evedit_core::sprite::base64(&drawn(20, 20).png());
    let a = s.handle(&json!({ "cmd": "landscape", "id": 128, "png": png, "fit": "contain" }));
    assert_eq!(a["ok"], json!(true), "{a}");
    assert_eq!(a["state"]["dirty"], json!(true));
    let a = s.handle(&json!({ "cmd": "set_picture", "id": 131, "png": png }));
    assert_eq!(a["placed"]["width"], json!(83), "{a}");
    let a = s.handle(&json!({ "cmd": "intro_text", "id": 128, "text": "Hello." }));
    assert_eq!(a["ok"], json!(true), "{a}");
    let a = s.handle(&json!({ "cmd": "start_screen" }));
    assert_eq!(a["start"]["intros"][0]["text"]["text"], json!("Hello."), "{a}");
    assert_eq!(s.handle(&json!({ "cmd": "landscape", "id": 128, "png": png, "fit": "sideways" }))["ok"], json!(false));
}

#[test]
fn photos_too() {
    // a JPEG of a picture drawn for these tests (96 wide), read like a PNG
    let jpg = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/drawn.jpg")).unwrap();
    let img = evedit_core::sprite::read_picture(&jpg).unwrap();
    assert_eq!((img.width, img.height), (96, 44));
    assert!(img.rgba.chunks_exact(4).all(|p| p[3] == 255));
    assert!(evedit_core::sprite::read_picture(b"neither").is_err());
}

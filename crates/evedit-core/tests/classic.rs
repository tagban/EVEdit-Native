//! Escape Velocity's and EV Override's own layouts: records made here (no game data) read through
//! EV Edit's templates for them, and a file's layout comes from its records' sizes when its Finder
//! type doesn't say. Nova's sÿst names its dude types and probabilities.
//!
//! With EVEDIT_UNPORTED naming a folder of EV and EV Override plug-ins kept as `.rez` files, in
//! `ev/` and `evo/` (as evn-convert's --keep-unported leaves them), `unported_plugins` also reads
//! every record of them. Plug-ins never come into this repository.
//!
//!   EVEDIT_UNPORTED=<folder> cargo test --release -p evedit-core --test classic -- --nocapture

use evedit_core::doc::{BySizes, layout_by_sizes};
use evedit_core::{Document, Layout, describe, form, tmpl::Node, types};
use evfiles::{OsType, Resource, ResourceFile, rez};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn t(s: &str) -> OsType {
    OsType::parse(s).unwrap()
}

fn words(w: &[i16]) -> Vec<u8> {
    w.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// A system as Escape Velocity stores it, made up here: Con1-5, Nav1-4, four dude types (the
/// third a fleet) and their probabilities, ships, government, buoy, asteroids, interference,
/// visibility, Con6-16. Its Nav1 is 133, as in Star Wars-ANA's sÿst 128, which Nova's layout
/// called its sixth hyperlink.
fn ev_system() -> Vec<u8> {
    let mut w = vec![40, -12, 129, 130, 131, 140, 141, 133, 134, -1, -1, 128, 131, -129, -1, 50, 30, 20, 0, 6, 130, -1, 3, 10, -1];
    w.extend([-1; 11]);
    let d = words(&w);
    assert_eq!(d.len(), 72);
    d
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("evedit-classic-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

fn rez_file(name: &str, records: &[(&str, i16, Vec<u8>)]) -> PathBuf {
    let mut rf = ResourceFile::default();
    for (kind, id, data) in records {
        rf.resources.push(Resource::new(t(kind), *id, "", data.clone()));
    }
    let p = tmp(name);
    std::fs::write(&p, rez::write(&rf)).unwrap();
    p
}

fn fields(layout: Layout, kind: &str, data: &[u8]) -> BTreeMap<String, (usize, Value)> {
    let f = form::read(types::tree(layout, kind).unwrap(), data, 128);
    assert!(f.notes.is_empty(), "{kind} in {}: {:?}", layout.name(), f.notes);
    f.fields.into_iter().map(|f| (f.label, (f.offset, f.value))).collect()
}

#[test]
fn ev_system_reads_in_evs_layout() {
    let f = fields(Layout::Classic, "sÿst", &ev_system());
    assert_eq!(f["Position on Map"], (0, json!([40, -12])));
    assert_eq!(f["Hyperlinks 5"], (12, json!(141)));
    assert_eq!(f["Nav Defaults 1"], (14, json!(133)));
    assert_eq!(f["Dude Types 1"], (22, json!(128)));
    assert_eq!(f["Dude Types 3"], (26, json!(-129)));
    assert_eq!(f["Dude Probabilities 2"], (32, json!(30)));
    assert_eq!(f["Average Ship Count"], (38, json!(6)));
    assert_eq!(f["Government"], (40, json!(130)));
    assert_eq!(f["Asteroids"], (44, json!(3)));
    assert_eq!(f["Visibility Bit"], (48, json!(-1)));
    assert_eq!(f["Hyperlinks 6"], (50, json!(-1)));
    assert_eq!(f["Hyperlinks 16"], (70, json!(-1)));
    assert!(!f.contains_key("Hyperlinks 17"));
}

#[test]
fn an_ev_rez_opens_in_evs_layout() {
    let ship = vec![0u8; 74];
    let p = rez_file("ev.rez", &[("sÿst", 128, ev_system()), ("shïp", 128, ship), ("dësc", 128, b"Home.\0".to_vec())]);
    let doc = Document::open(&p).unwrap();
    assert_eq!(doc.layout, Layout::Classic);
    let v = doc.view(doc.find_last("sÿst", 128).unwrap()).unwrap();
    let nav = v.form.find("Nav Defaults 1").unwrap();
    assert_eq!((nav.offset, nav.value.clone(), nav.reference.as_deref()), (14, json!(133), Some("spöb")));
    assert!(v.form.notes.is_empty(), "{:?}", v.form.notes);
    // and in Nova's it would have read as a hyperlink
    let nova = form::read(types::tree(Layout::Nova, "sÿst").unwrap(), &ev_system(), 128);
    assert_eq!(nova.find("Hyperlinks 6").unwrap().value, json!(133));
}

#[test]
fn override_records_are_found_by_their_sizes() {
    // EV Override 1.0.1's ship: EV's fields, its flags, then default outfits and the rest
    let mut ship = vec![0u8; 114];
    ship[74..76].copy_from_slice(&0x0040u16.to_be_bytes());
    ship[78..80].copy_from_slice(&150i16.to_be_bytes());
    ship[86..88].copy_from_slice(&2i16.to_be_bytes());
    let p = rez_file("evo.rez", &[("sÿst", 128, ev_system()), ("shïp", 128, ship.clone())]);
    let doc = Document::open(&p).unwrap();
    assert_eq!(doc.layout, Layout::Override);
    let f = fields(Layout::Override, "shïp", &ship);
    assert_eq!(f["Flags"], (74, json!(0x0040)));
    assert_eq!(f["Outfits 1"], (78, json!(150)));
    assert_eq!(f["Outfit Counts 1"], (86, json!(2)));
    // its first ships were 76 bytes, and it reads Escape Velocity's 74: both read whole
    for size in [74, 76] {
        let f = form::read(types::tree(Layout::Override, "shïp").unwrap(), &ship[..size], 128);
        assert!(f.notes.is_empty(), "{size}: {:?}", f.notes);
        assert!(f.find("Outfits 1").is_err());
    }
}

#[test]
fn records_both_older_games_share_go_by_the_base_game() {
    let p = rez_file("either.rez", &[("sÿst", 128, ev_system()), ("spöb", 128, vec![0; 32])]);
    assert_eq!(Document::open(&p).unwrap().layout, Layout::Classic);
    assert_eq!(Document::open_for(&p, Some(Layout::Override)).unwrap().layout, Layout::Override);
    assert_eq!(Document::open_for(&p, Some(Layout::Nova)).unwrap().layout, Layout::Classic);
    // Nova's sizes stay Nova's, whatever the base
    let nova = rez_file("nova.rez", &[("sÿst", 128, vec![0; 428]), ("spöb", 128, vec![0; 1118])]);
    assert_eq!(Document::open_for(&nova, Some(Layout::Override)).unwrap().layout, Layout::Nova);
    // nothing to go by: Nova's
    let pics = rez_file("pics.rez", &[("PICT", 128, vec![0; 10])]);
    assert_eq!(Document::open(&pics).unwrap().layout, Layout::Nova);
}

#[test]
fn sizes_say_whose_records_they_are() {
    let r = |kind: &str, size: usize| Resource::new(t(kind), 128, "", vec![0; size]);
    assert_eq!(layout_by_sizes(&[r("shïp", 74), r("wëap", 30)]), BySizes::Older(Layout::Classic));
    assert_eq!(layout_by_sizes(&[r("shïp", 76), r("mïsn", 96), r("shïp", 74)]), BySizes::Older(Layout::Override));
    assert_eq!(layout_by_sizes(&[r("yëä®", 2)]), BySizes::Older(Layout::Override));
    assert_eq!(layout_by_sizes(&[r("sÿst", 72), r("përs", 52)]), BySizes::EitherOlder);
    assert_eq!(layout_by_sizes(&[r("sÿst", 428), r("shïp", 1860), r("shïp", 74)]), BySizes::Nova);
    assert_eq!(layout_by_sizes(&[r("PICT", 72)]), BySizes::Nova);
}

/// The sizes each older game's records come in, from the records in Ambrosia's archive: each one
/// reads whole, with nothing left over.
const SIZES: &[(Layout, &str, &[usize])] = &[
    (Layout::Classic, "sÿst", &[48, 50, 72]),
    (Layout::Classic, "spöb", &[32]),
    (Layout::Classic, "shïp", &[74]),
    (Layout::Classic, "wëap", &[30]),
    (Layout::Classic, "oütf", &[18]),
    (Layout::Classic, "düde", &[24]),
    (Layout::Classic, "gövt", &[22]),
    (Layout::Classic, "mïsn", &[82]),
    (Layout::Classic, "përs", &[52]),
    (Layout::Classic, "öops", &[12]),
    (Layout::Classic, "nëbu", &[8]),
    (Layout::Classic, "flët", &[30, 48]),
    (Layout::Classic, "jünk", &[8]),
    (Layout::Classic, "spïn", &[12]),
    (Layout::Classic, "spït", &[2]),
    (Layout::Classic, "dsïg", &[2]),
    (Layout::Override, "sÿst", &[48, 50, 72, 80, 96]),
    (Layout::Override, "spöb", &[32, 48]),
    (Layout::Override, "shïp", &[74, 76, 112, 114]),
    (Layout::Override, "wëap", &[30, 32, 52]),
    (Layout::Override, "oütf", &[18, 38]),
    (Layout::Override, "düde", &[24, 48]),
    (Layout::Override, "gövt", &[22, 38]),
    (Layout::Override, "mïsn", &[82, 96, 112]),
    (Layout::Override, "përs", &[52, 68]),
    (Layout::Override, "öops", &[12, 28]),
    (Layout::Override, "nëbu", &[8]),
    (Layout::Override, "flët", &[30, 48]),
    (Layout::Override, "jünk", &[8]),
    (Layout::Override, "spïn", &[12]),
    (Layout::Override, "spït", &[2]),
    (Layout::Override, "dsïg", &[2]),
    (Layout::Override, "dëqt", &[2]),
    (Layout::Override, "yëä®", &[2, 18]),
];

#[test]
fn each_size_reads_whole() {
    for (layout, kind, sizes) in SIZES {
        let tree = types::tree(*layout, kind).unwrap_or_else(|| panic!("{kind}: no template in {}", layout.name()));
        for &size in *sizes {
            // every keyed choice: a weapon's guidance and an outfit's type pick its fields
            for key in [-1i16, 0, 1, 3, 10, 17, 21, 99] {
                let mut d = vec![0u8; size];
                for at in [8, 6] {
                    if at + 2 <= size {
                        d[at..at + 2].copy_from_slice(&key.to_be_bytes());
                    }
                }
                let f = form::read(tree, &d, 128);
                assert!(f.notes.is_empty(), "{kind} of {size} in {}: {:?}", layout.name(), f.notes);
                let mut keys: Vec<&str> = f.fields.iter().map(|f| f.key.as_str()).collect();
                keys.sort();
                keys.dedup();
                assert_eq!(keys.len(), f.fields.len(), "{kind}: keys repeat");
                assert!(f.fields.iter().all(|f| !f.label.ends_with(" (2)")), "{kind}: a label repeats: {:?}", f.fields.iter().map(|f| &f.label).collect::<Vec<_>>());
            }
        }
    }
}

#[test]
fn the_type_tables_have_the_older_games() {
    let size = |l: Layout, k: &str| describe::describe_type(l, k).unwrap()["size"].clone();
    assert_eq!(size(Layout::Classic, "sÿst"), json!(72));
    assert_eq!(size(Layout::Classic, "mïsn"), json!(82));
    assert_eq!(size(Layout::Override, "shïp"), json!(114));
    assert_eq!(size(Layout::Override, "mïsn"), json!(112));
    let kinds = describe::kinds(Layout::Override);
    for k in ["sÿst", "shïp", "dëqt", "yëä®", "STR#"] {
        assert!(kinds.iter().any(|x| x == k), "{k}");
    }
    assert!(!describe::kinds(Layout::Classic).iter().any(|x| x == "dëqt"));
    // no element EV Edit can't read
    fn no_unknown(nodes: &[Node], ty: &str) {
        for n in nodes {
            match n {
                Node::Unknown { code, label } => panic!("{ty}: unknown element {code} {label:?}"),
                Node::Repeat { body, .. } | Node::List { body, .. } => no_unknown(body, ty),
                Node::Keyed(s) => s.iter().for_each(|s| no_unknown(&s.body, ty)),
                _ => {}
            }
        }
    }
    for l in [Layout::Classic, Layout::Override] {
        for k in describe::kinds(l) {
            no_unknown(types::tree(l, &k).unwrap(), &k);
        }
    }
}

#[test]
fn index_fields_name_the_ids_they_mean() {
    // EV counts a weapon's graphic, sound and ammo from 0
    let mut w = vec![0u8; 30];
    w[8..10].copy_from_slice(&(-1i16).to_be_bytes()); // unguided
    w[12..14].copy_from_slice(&3i16.to_be_bytes());
    w[14..16].copy_from_slice(&5i16.to_be_bytes());
    w[18..20].copy_from_slice(&2i16.to_be_bytes());
    let f = form::read(types::tree(Layout::Classic, "wëap").unwrap(), &w, 128);
    let names: Vec<(String, i64)> = f.fields.iter().filter_map(evedit_core::ids::names).collect();
    for want in [("wëap", 131), ("spïn", 205), ("snd ", 202)] {
        assert!(names.iter().any(|(k, v)| k == want.0 && *v == want.1), "{want:?} in {names:?}");
    }
    // a beam's colour isn't a graphic
    w[8..10].copy_from_slice(&0i16.to_be_bytes());
    w[14..16].copy_from_slice(&(-3i16).to_be_bytes());
    let f = form::read(types::tree(Layout::Classic, "wëap").unwrap(), &w, 128);
    assert_eq!(f.find("Beam Colour").unwrap().value, json!(-3));
    assert!(f.find("Graphic").is_err());
}

#[test]
fn novas_system_names_its_dude_types() {
    let f = form::read(types::tree(Layout::Nova, "sÿst").unwrap(), &vec![0u8; 428], 128);
    assert!(f.notes.is_empty(), "{:?}", f.notes);
    let at = |l: &str| f.find(l).unwrap_or_else(|e| panic!("{e}")).offset;
    assert_eq!(at("Nav Defaults 16"), 66);
    assert_eq!(at("Dude Types 1"), 68);
    assert_eq!(at("Dude Types 8"), 82);
    assert_eq!(at("Dude Probabilities 1"), 84);
    assert_eq!(at("Dude Probabilities 8"), 98);
    assert_eq!(at("Pers 1"), 110);
    assert_eq!(at("Pers Probabilities 1"), 126);
    assert_eq!(at("Asteroid Types 136-143"), 148);
    assert_eq!(at("Asteroid Types 128-135"), 149);
    // no label is another's with " (2)" after it
    let labels: Vec<&str> = f.fields.iter().map(|f| f.label.as_str()).collect();
    let repeated = |l: &&str| l.rsplit_once(" (").is_some_and(|(_, n)| n.trim_end_matches(')').parse::<u32>().is_ok());
    assert!(!labels.iter().any(repeated), "{labels:?}");
    // the dude types still name dudes and fleets
    let dude = f.find("Dude Types 1").unwrap();
    assert!(dude.options.iter().any(|o| o.value.contains("'flët'")), "{:?}", dude.options);
    // and the type table lists no empty repeats
    let t = describe::describe_type(Layout::Nova, "sÿst").unwrap();
    for r in t["fields"].as_array().unwrap().iter().filter(|f| f.get("repeat").is_some()) {
        assert!(!r["fields"].as_array().unwrap().is_empty(), "{r}");
    }
}

fn rez_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            rez_files(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rez")) {
            out.push(p);
        }
    }
}

#[test]
fn unported_plugins() {
    let Some(dir) = std::env::var_os("EVEDIT_UNPORTED") else {
        eprintln!("EVEDIT_UNPORTED not set: skipped");
        return;
    };
    let dir = PathBuf::from(dir);
    for (game, want) in [("ev", Layout::Classic), ("evo", Layout::Override)] {
        let mut paths = Vec::new();
        rez_files(&dir.join(game), &mut paths);
        paths.sort();
        let (mut files, mut as_want, mut records, mut whole) = (0, 0, 0, 0);
        let mut layouts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut odd: BTreeMap<(String, usize, String), usize> = BTreeMap::new();
        for p in &paths {
            let Ok(doc) = Document::open(p) else { continue };
            files += 1;
            *layouts.entry(doc.layout.name()).or_default() += 1;
            if doc.layout == want {
                as_want += 1;
            }
            if doc.layout == Layout::Nova {
                continue;
            }
            for part in &doc.parts {
                for r in &part.resources.resources {
                    let kind = r.kind.text();
                    if kind == "dësc" || kind == "STR#" || kind == "STR " {
                        continue;
                    }
                    let Some(tree) = types::tree(doc.layout, &kind) else { continue };
                    records += 1;
                    let f = form::read(tree, &r.data, r.id);
                    if f.notes.is_empty() {
                        whole += 1;
                    } else {
                        *odd.entry((kind, r.data.len(), doc.layout.name().to_string())).or_default() += 1;
                    }
                }
            }
        }
        eprintln!("{game}: {files} files, {as_want} in {}'s layouts ({layouts:?}); {whole} of {records} records read whole", want.name());
        for ((kind, size, layout), n) in &odd {
            eprintln!("  {n} {kind} of {size} bytes in {layout}'s layouts don't");
        }
        assert!(files > 0, "no .rez files in {}", dir.join(game).display());
        assert!(whole * 100 >= records * 98, "{game}: only {whole} of {records} records read whole");
    }
    // Star Wars-ANA's system, as Escape Velocity reads it
    let ana = dir.join("ev/1053/00 Star Wars-ANA Data Plug.rez");
    if ana.exists() {
        let doc = Document::open(&ana).unwrap();
        assert_eq!(doc.layout, Layout::Classic);
        let v = doc.view(doc.find_last("sÿst", 128).unwrap()).unwrap();
        assert_eq!(v.form.find("Nav Defaults 1").unwrap().value, json!(133));
        assert_eq!(v.form.find("Dude Types 1").unwrap().value, json!(128));
    }
}

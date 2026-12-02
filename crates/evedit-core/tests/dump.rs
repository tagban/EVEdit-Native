//! Every resource at once: a game's data folder (with a later file replacing an earlier one's
//! resource) and a plug-in, with fields and what they name. Made here: no game data.

use evedit_core::dump::{DumpOptions, dump};
use evfiles::{OsType, Resource, ResourceFile, rez};
use serde_json::json;

fn t(s: &str) -> OsType {
    OsType::parse(s).unwrap()
}

#[test]
fn dumps_game_data_and_plugins() {
    let dir = std::env::temp_dir().join(format!("evedit-dump-{}", std::process::id()));
    let data = dir.join("My TC").join("Nova Files");
    std::fs::create_dir_all(&data).unwrap();
    let mut ship = vec![0u8; 1860];
    let mut a = ResourceFile::default();
    a.resources.push(Resource::new(t("shïp"), 128, "Shuttle", ship.clone()));
    a.resources.push(Resource::new(t("dësc"), 128, "Old", vec![0u8; 37]));
    std::fs::write(data.join("Nova Data 1.rez"), rez::write(&a)).unwrap();
    let mut b = ResourceFile::default();
    b.resources.push(Resource::new(t("dësc"), 128, "New", vec![0u8; 37]));
    std::fs::write(data.join("Nova Data 2.rez"), rez::write(&b)).unwrap();

    let d = dump(&dir.join("My TC"), &DumpOptions::default()).unwrap();
    assert_eq!(d.head["files"], json!(["Nova Data 1.rez", "Nova Data 2.rez"]));
    assert_eq!(d.resources.len(), 3);
    let old = d.resources.iter().find(|r| r["name"] == "Old").unwrap();
    assert_eq!(old["used"], json!(false), "Nova Data 2's dësc 128 replaces it");
    assert!(d.resources.iter().find(|r| r["name"] == "New").unwrap().get("used").is_none());
    assert!(old.get("fields").is_none(), "no fields unless asked");

    // only ships, with their fields and what they name
    let ships = dump(&data, &DumpOptions { types: vec!["shïp".into()], fields: true }).unwrap();
    assert_eq!(ships.resources.len(), 1);
    let s = &ships.resources[0];
    assert_eq!((s["type"].as_str(), s["id"].as_i64(), s["name"].as_str()), (Some("shïp"), Some(128), Some("Shuttle")));
    assert_eq!(s["fields"]["Cargo Capacity"], json!(0));

    // a plug-in: a .rez whose ship names wëap 130 as its first weapon
    let doc_path = dir.join("Plug.rez");
    let at = |label: &str| {
        let mut rf = ResourceFile::default();
        rf.resources.push(Resource::new(t("shïp"), 200, "Mine", ship.clone()));
        std::fs::write(&doc_path, rez::write(&rf)).unwrap();
        let doc = evedit_core::Document::open(&doc_path).unwrap();
        doc.view(doc.find("shïp", 200, None).unwrap()).unwrap().form.find(label).unwrap().offset
    };
    let w = at("Weapons 1");
    ship[w..w + 2].copy_from_slice(&130i16.to_be_bytes());
    let mut rf = ResourceFile::default();
    rf.resources.push(Resource::new(t("shïp"), 200, "Mine", ship));
    std::fs::write(&doc_path, rez::write(&rf)).unwrap();
    let p = dump(&doc_path, &DumpOptions { types: vec![], fields: true }).unwrap();
    assert_eq!(p.head["form"], json!("EV Nova .rez"));
    assert!(p.resources[0]["names"].as_array().unwrap().contains(&json!({ "field": "Weapons 1", "type": "wëap", "id": 130 })));
}

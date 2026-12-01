//! Forms on records made here (no game data): every Nova type reads at its own size, and fields
//! write and read back.

use evedit_core::form;
use evedit_core::types::{self, Layout};
use serde_json::json;

#[test]
fn every_nova_type_reads_at_its_size() {
    for (ty, size) in evfiles::nova::DATA_TYPES {
        let tree = types::tree(Layout::Nova, ty).unwrap();
        let size = if size == 0 { 40 } else { size }; // dësc: text, then its fixed fields
        let data = vec![0u8; size];
        let f = form::read(tree, &data, 128);
        if ty != "dësc" {
            assert!(f.notes.is_empty(), "{ty}: {:?}", f.notes);
        }
        assert!(f.fields.len() > 1, "{ty}: {} fields", f.fields.len());
        let mut keys: Vec<&str> = f.fields.iter().map(|f| f.key.as_str()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), f.fields.len(), "{ty}: keys repeat");
    }
}

#[test]
fn outfit_mod_value_follows_its_type() {
    let tree = types::tree(Layout::Nova, "oütf").unwrap();
    let mut data = vec![0u8; 1028];
    // Primary Mod Type 1 (weapon): the next word is the weapon's ID
    data[6..8].copy_from_slice(&1i16.to_be_bytes());
    data[8..10].copy_from_slice(&130i16.to_be_bytes());
    let f = form::read(tree, &data, 128);
    let w = f.find("Weapon").unwrap();
    assert_eq!((w.offset, w.value.clone(), w.reference.as_deref()), (8, json!(130), Some("wëap")));
    assert_eq!(f.find("Cost").unwrap().offset, 14);
    // type 2 (cargo space): the same word is tons
    let data = form::write(tree, &data, 128, "Primary Mod Type", &json!(2)).unwrap();
    let f = form::read(tree, &data, 128);
    assert_eq!(f.find("Cargo Space").unwrap().value, json!(130));
    assert!(f.find("Weapon").is_err());
}

#[test]
fn fields_write_and_read_back() {
    let tree = types::tree(Layout::Nova, "shïp").unwrap();
    let data = vec![0u8; 1860];
    let cases = [
        ("Cost", json!(123456)),
        ("Shipyard Name", json!("Kestrel Mk II")),
        ("Top Speed", json!(-1)),
        ("Weapons 2", json!(131)),
        ("Flags", json!(0x8001)),
        ("Contribute", json!("0x0000000000000101")),
    ];
    for (field, value) in cases {
        let out = form::write(tree, &data, 128, field, &value).unwrap_or_else(|e| panic!("{field}: {e}"));
        assert_eq!(out.len(), data.len());
        assert_eq!(form::read(tree, &out, 128).find(field).unwrap().value, value, "{field}");
    }
    assert!(form::write(tree, &data, 128, "Top Speed", &json!(40000)).is_err());
    assert!(form::write(tree, &data, 128, "Shipyard Name", &json!("x".repeat(64))).is_err());
}

#[test]
fn bits_are_highest_first() {
    // oütf mod type 17, a cloaking device: area cloak is 0x1000, shield drain 0x0F00, fuel drain
    // 0x00F0, then four flags down to 0x0001
    let tree = types::tree(Layout::Nova, "oütf").unwrap();
    let mut data = vec![0u8; 1028];
    data[6..8].copy_from_slice(&17i16.to_be_bytes());
    data[8..10].copy_from_slice(&0x1A31u16.to_be_bytes());
    let f = form::read(tree, &data, 128);
    let v = |l: &str| f.find(l).unwrap().value.clone();
    assert_eq!(v("Cloak Flags: Area cloak"), json!(true));
    assert_eq!(v("Shield Drain"), json!(0xA));
    assert_eq!(v("Fuel Drain"), json!(3));
    assert_eq!(v("Faster fading"), json!(true));
    assert_eq!(v("Visible on radar"), json!(false));
}

#[test]
fn description_text_grows_and_shrinks() {
    let tree = types::tree(Layout::Nova, "dësc").unwrap();
    let mut data = b"Hello\0".to_vec();
    data.extend_from_slice(&[0x01, 0x80]); // graphic 384
    data.extend_from_slice(&[0; 32]);
    data.extend_from_slice(&[0, 2]);
    let out = form::write(tree, &data, 128, "Description", &json!("A longer description")).unwrap();
    let f = form::read(tree, &out, 128);
    assert_eq!(f.find("Description").unwrap().value, json!("A longer description"));
    assert_eq!(f.find("Graphic").unwrap().value, json!(384));
    assert_eq!(f.find("Flags").unwrap().value, json!(2));
    assert!(f.notes.is_empty());
}

#[test]
fn string_lists() {
    let tree = types::tree(Layout::Nova, "STR#").unwrap();
    let data = [0, 2, 3, b'o', b'n', b'e', 3, b't', b'w', b'o'];
    let f = form::read(tree, &data, 128);
    assert_eq!(f.find("String 2").unwrap().value, json!("two"));
    let out = form::write(tree, &data, 128, "String 1", &json!("first")).unwrap();
    assert_eq!(form::read(tree, &out, 128).find("String 2").unwrap().value, json!("two"));
    assert_eq!(out.len(), data.len() + 2);
}

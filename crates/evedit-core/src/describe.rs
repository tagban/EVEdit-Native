//! The type table written out for people and programs: for each resource type a game uses, its
//! fields in order, with offsets, sizes, kinds, options and the types their IDs name.
//!
//! This is what `evedit types` prints, what an assistant reads before it edits, and what evedit.net
//! can publish as the reference for each game's formats. It comes from the same templates the
//! forms use, so the editor and the reference can't disagree.
//!
//! Offsets count from the record's start. After a field whose size varies (text of any length,
//! a list) later offsets aren't fixed, so they're left out. Inside a repeat or a list item they
//! count from the item's start. A keyed choice lists every section, each with the key values
//! that pick it.

use crate::form::{reference, reference_base};
use crate::tmpl::{FieldDef, KeyMatch, Kind, ListCount, Node};
use crate::types::{self, Layout};
use serde_json::{Map, Value, json};

/// How every record in every game is stored.
pub fn conventions() -> Value {
    json!({
        "byte_order": "big-endian: the highest byte first, as on the 68k and PowerPC Macs the games were made for",
        "text": "Mac OS Roman, one byte a character. Fixed-size text is zero-terminated (C) or length-byte first (Pascal) within its bytes",
        "type_codes": "four Mac OS Roman characters, such as shïp (73 68 95 70 in bytes). Case and accents matter",
        "ids": "resource IDs are 16-bit signed. Nova's own data uses 128 and up; plug-ins usually pick IDs the game leaves free",
        "none": "many ID fields use -1 (sometimes 0) for none; each field's note says which",
        "offsets": "fields are listed in order with their byte offset from the record's start where it's fixed",
        "bits": "bit fields count from the highest bit of their unit: shift is how far the field's lowest bit sits from the unit's lowest bit",
        "keyed": "a keyed choice: the key field's value picks which section of fields follows",
    })
}

/// The table for one game, every type EV Edit has a layout for.
pub fn describe(layout: Layout) -> Value {
    let mut out = Vec::new();
    for kind in kinds(layout) {
        if let Some(t) = describe_type(layout, &kind) {
            out.push(t);
        }
    }
    json!({
        "game": layout.name(),
        "about": match layout {
            Layout::Nova => "EV Nova's resource types, from ResForge's Nova templates (MIT) as EV Edit reads them",
            Layout::Override => "EV Override's resource types in its own layouts, from EV Edit's templates written from its Resource Bible. Its plug-ins can be ported to Nova's layouts",
            Layout::Classic => "Escape Velocity's resource types in its own layouts, from EV Edit's templates written from its Resource Bible. Its plug-ins can be ported to Nova's layouts",
        },
        "conventions": conventions(),
        "types": out,
    })
}

/// The resource types a game's table has.
pub fn kinds(layout: Layout) -> Vec<String> {
    let mut v: Vec<String> = types::templates(layout).names().into_iter().filter(|n| n.chars().count() == 4).map(String::from).collect();
    for k in ["STR#", "STR "] {
        if !v.iter().any(|x| x == k) {
            v.push(k.into());
        }
    }
    v.sort_by_key(|k| k.to_lowercase());
    v
}

/// One type's fields.
pub fn describe_type(layout: Layout, kind: &str) -> Option<Value> {
    let tree = types::tree(layout, kind)?;
    let mut d = Describer::default();
    let mut off = Some(0);
    let fields = d.seq(tree, &mut off);
    let mut t = Map::new();
    t.insert("type".into(), json!(kind));
    t.insert("bytes".into(), json!(evfiles::OsType::parse(kind).map(|o| hex(&o.0))));
    if let Some(a) = types::about(kind) {
        t.insert("about".into(), json!(a));
    }
    // a fixed size when no field's size varies
    t.insert("size".into(), json!(off));
    t.insert("fields".into(), Value::Array(fields));
    Some(Value::Object(t))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}

#[derive(Default)]
struct Describer {
    heading: String,
    /// The bit unit being filled: its size in bits, bits used, its offset.
    bits: Option<(u8, u8, Option<usize>)>,
    packs: std::collections::HashMap<String, std::collections::VecDeque<String>>,
    /// The label of the repeat being described, as forms number its fields ("Weapons 1").
    repeat: Option<String>,
    /// A `TAIL` was noted: a type that grew twice (EV's systems, then EV Override's) says it once.
    tail: bool,
}

impl Describer {
    fn seq(&mut self, nodes: &[Node], off: &mut Option<usize>) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        for n in nodes {
            match n {
                Node::Field(def) => {
                    if let Some(f) = self.field(def, off) {
                        out.push(f);
                    }
                }
                Node::Options(opts) => {
                    if let Some(Value::Object(f)) = out.last_mut() {
                        let list: Vec<Value> = opts
                            .iter()
                            .map(|o| if o.range { json!({"range": o.value, "label": o.label}) } else { json!({"value": o.value, "label": o.label}) })
                            .collect();
                        match f.get_mut("options") {
                            Some(Value::Array(have)) => have.extend(list),
                            _ => {
                                f.insert("options".into(), Value::Array(list));
                            }
                        }
                    }
                }
                Node::Heading(h) => {
                    self.heading = h.clone();
                    out.push(json!({"heading": h}));
                }
                Node::Pack { label, names } => {
                    let parts: Vec<&str> = label.split('/').map(|s| s.trim()).collect();
                    for (i, name) in names.iter().enumerate() {
                        let l = if parts.len() == names.len() {
                            parts[i].to_string()
                        } else if i == 0 {
                            label.clone()
                        } else {
                            format!("{label} ({name})")
                        };
                        self.packs.entry(name.clone()).or_default().push_back(l);
                    }
                }
                Node::Repeat { label, start, count, body } => {
                    self.bits = None;
                    let at = *off;
                    let mut item = Some(0);
                    let outer = self.repeat.replace(label.clone());
                    let fields = self.seq(body, &mut item);
                    self.repeat = outer;
                    self.bits = None;
                    *off = match (at, item) {
                        (Some(a), Some(s)) => Some(a + s * count),
                        _ => None,
                    };
                    // a repeat of display rows only (ResForge's PACKs) has no fields of its own
                    if fields.is_empty() && item == Some(0) {
                        continue;
                    }
                    out.push(json!({
                        "repeat": label,
                        "offset": at,
                        "count": count,
                        "first": start,
                        "item_size": item,
                        "fields": fields,
                    }));
                }
                Node::List { label, count, body } => {
                    self.bits = None;
                    let at = *off;
                    let (how, count_size) = match count {
                        ListCount::Fixed(n) => (format!("{n} items"), 0),
                        ListCount::ToEnd => ("items until the record ends".to_string(), 0),
                        ListCount::ZeroEnd => ("items until a zero byte".to_string(), 0),
                        ListCount::Counted { size, zero_based: false } => (format!("a {size}-byte count, then that many items"), *size as usize),
                        ListCount::Counted { size, zero_based: true } => (format!("a {size}-byte count one less than the items, then the items"), *size as usize),
                    };
                    let mut item = Some(0);
                    let fields = self.seq(body, &mut item);
                    self.bits = None;
                    *off = match (count, at, item) {
                        (ListCount::Fixed(n), Some(a), Some(s)) => Some(a + s * n),
                        _ => None,
                    };
                    let mut l = json!({"list": label, "offset": at, "count": how, "item_size": item, "fields": fields});
                    if count_size > 0 {
                        l["count_size"] = json!(count_size);
                    }
                    out.push(l);
                }
                Node::Keyed(sections) => {
                    self.bits = None;
                    let at = *off;
                    let mut ends = Vec::new();
                    let mut list = Vec::new();
                    for s in sections {
                        let mut o = at;
                        let saved = self.packs.clone();
                        let fields = self.seq(&s.body, &mut o);
                        self.packs = saved;
                        self.bits = None;
                        ends.push(o);
                        let values: Vec<String> = s
                            .values
                            .iter()
                            .map(|v| match v {
                                KeyMatch::Any => "any other".to_string(),
                                KeyMatch::Value(v) => v.to_string(),
                                KeyMatch::Range(a, b) => format!("{a} to {b}"),
                            })
                            .collect();
                        list.push(json!({"section": s.name, "when": values, "fields": fields}));
                    }
                    // the offset goes on only when every section ends at the same place
                    *off = if ends.windows(2).all(|w| w[0] == w[1]) { ends.first().copied().flatten() } else { None };
                    out.push(json!({"keyed": list, "offset": at}));
                }
                Node::KeyIsId => out.push(json!({"note": "the sections below go by the resource's own ID"})),
                Node::Tail if !self.tail => {
                    self.tail = true;
                    out.push(json!({"note": "a record may end before any field below: the game's earlier versions made shorter ones"}));
                }
                Node::Tail => {}
                Node::Unknown { code, label } => {
                    *off = None;
                    out.push(json!({"unread": code, "label": label}));
                }
            }
        }
        out
    }

    fn label(&mut self, def: &FieldDef) -> String {
        let name = &def.name;
        if matches!(def.kind, Kind::Bits { .. }) && !def.meta.is_empty() && !def.meta.starts_with('#') {
            return if name.is_empty() { def.meta.clone() } else { format!("{name}: {}", def.meta) };
        }
        if let Some(p) = self.packs.get_mut(name).and_then(|q| q.pop_front()) {
            p
        } else if let Some(rl) = self.repeat.as_ref().filter(|rl| !rl.is_empty() && !name.contains('*')) {
            // a repeat's field, as forms label it without its number
            rl.clone()
        } else if !name.is_empty() && !(name.starts_with('\'') && name.chars().count() == 6) {
            name.clone()
        } else if !self.heading.is_empty() {
            self.heading.clone()
        } else {
            def.code.clone()
        }
    }

    fn field(&mut self, def: &FieldDef, off: &mut Option<usize>) -> Option<Value> {
        let kind = def.kind;
        if !matches!(kind, Kind::Bits { .. }) {
            self.bits = None;
        }
        let at = *off;
        let mut f = Map::new();
        let size: Option<usize>;
        let (ty, extra): (&str, Value) = match kind {
            Kind::Fill(n) => {
                *off = off.map(|o| o + n);
                return None;
            }
            Kind::Bits { unit, count, fill } => {
                let bytes = unit as usize / 8;
                if !matches!(self.bits, Some((u, _, _)) if u == unit) {
                    self.bits = Some((unit, 0, *off));
                    *off = off.map(|o| o + bytes);
                }
                let (u, used, start) = self.bits.unwrap();
                let shift = u.saturating_sub(used).saturating_sub(count);
                let used = used + count;
                self.bits = if used >= u { None } else { Some((u, used, start)) };
                if fill {
                    return None;
                }
                f.insert("label".into(), json!(self.label(def)));
                f.insert("offset".into(), json!(start));
                f.insert("size".into(), json!(bytes));
                f.insert("bits".into(), json!({"shift": shift, "count": count}));
                f.insert("code".into(), json!(def.code));
                f.insert("kind".into(), json!(if count == 1 { "flag" } else { "int" }));
                self.finish(def, &mut f);
                return Some(Value::Object(f));
            }
            Kind::Int { size: s, signed, hex, key } => {
                size = Some(s as usize);
                let mut e = json!({"signed": signed});
                if hex {
                    e["shown"] = json!("hex");
                }
                if key {
                    e["key"] = json!(true);
                }
                ("int", e)
            }
            Kind::Flag(s) => {
                size = Some(s as usize);
                ("flag", json!({"values": "0 off, 1 on"}))
            }
            Kind::Bool => {
                size = Some(2);
                ("flag", json!({"values": "first byte 1 on, 0 off"}))
            }
            Kind::OrFlags(s) => {
                size = Some(s as usize);
                ("flags", json!({"values": "the options' bits OR'd together"}))
            }
            Kind::Rsid => {
                size = Some(2);
                ("id", json!({"signed": true}))
            }
            Kind::Point => {
                size = Some(4);
                ("point", json!({"parts": "vertical, horizontal: 16-bit signed each"}))
            }
            Kind::Rect => {
                size = Some(8);
                ("rect", json!({"parts": "top, left, bottom, right: 16-bit signed each"}))
            }
            Kind::Lcol => {
                size = Some(4);
                ("color", json!({"stored": "0x00RRGGBB"}))
            }
            Kind::Wcol => {
                size = Some(2);
                ("color", json!({"stored": "15-bit: 0RRRRRGGGGGBBBBB"}))
            }
            Kind::Colr => {
                size = Some(6);
                ("color", json!({"stored": "red, green, blue: 16-bit each"}))
            }
            Kind::CText(n) => {
                size = Some(n);
                ("text", json!({"stored": "zero-terminated in a fixed size", "max_chars": n.saturating_sub(1)}))
            }
            Kind::PText(n) => {
                size = Some(n);
                ("text", json!({"stored": "length byte, then the text, in a fixed size", "max_chars": n.saturating_sub(1).min(255)}))
            }
            Kind::Cstr => {
                size = None;
                ("text", json!({"stored": "zero-terminated, any length"}))
            }
            Kind::Pstr => {
                size = None;
                ("text", json!({"stored": "length byte, then up to 255 characters"}))
            }
            Kind::Hex(n) => {
                size = n;
                ("bytes", json!({"stored": if n.is_some() { "raw bytes" } else { "raw bytes to the record's end" }}))
            }
        };
        *off = match (*off, size) {
            (Some(o), Some(s)) => Some(o + s),
            _ => None,
        };
        f.insert("label".into(), json!(self.label(def)));
        f.insert("offset".into(), json!(at));
        f.insert("size".into(), json!(size));
        f.insert("code".into(), json!(def.code));
        f.insert("kind".into(), json!(ty));
        if let Value::Object(m) = extra {
            f.extend(m);
        }
        self.finish(def, &mut f);
        Some(Value::Object(f))
    }

    fn finish(&self, def: &FieldDef, f: &mut Map<String, Value>) {
        if let Some(r) = reference(def) {
            f.insert("refers_to".into(), json!(r));
            if let Some(b) = reference_base(def) {
                f.insert("id_is_value_plus".into(), json!(b));
            }
            if f.get("kind") == Some(&json!("int")) {
                f.insert("kind".into(), json!("id"));
            }
        }
        if !def.note.is_empty() {
            f.insert("note".into(), json!(def.note));
        }
        if !def.meta.is_empty() && !matches!(def.kind, Kind::Bits { .. }) && reference(def).is_none() {
            f.insert("meta".into(), json!(def.meta));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nova_table() {
        let t = describe(Layout::Nova);
        let types = t["types"].as_array().unwrap();
        assert!(types.len() >= 25, "{} types", types.len());
        let ship = types.iter().find(|t| t["type"] == "shïp").unwrap();
        assert_eq!(ship["bytes"], "73 68 95 70");
        let cargo = &ship["fields"][0];
        assert_eq!((cargo["label"].as_str(), cargo["offset"].as_u64(), cargo["size"].as_u64()), (Some("Cargo Capacity"), Some(0), Some(2)));
        // every field the form reads at a fixed offset is where the table says
        let zero = vec![0u8; ship["size"].as_u64().unwrap() as usize];
        let form = crate::form::read(types::tree(Layout::Nova, "shïp").unwrap(), &zero, 128);
        let flat: Vec<&Value> = ship["fields"].as_array().unwrap().iter().filter(|f| f.get("label").is_some()).collect();
        let mut compared = 0;
        for f in &form.fields {
            let hit = flat.iter().find(|d| d["label"] == f.label.as_str());
            if let Some(d) = hit {
                assert_eq!(d["offset"].as_u64(), Some(f.offset as u64), "{}", f.label);
                compared += 1;
            }
        }
        assert!(compared > 40, "{compared} fields compared");
        // outfits: a keyed choice of mod types
        let outf = types.iter().find(|t| t["type"] == "oütf").unwrap();
        assert!(outf.to_string().contains("\"keyed\""));
    }
}

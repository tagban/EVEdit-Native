//! Templates: `TMPL` resources, as ResEdit made them and ResForge extended them.
//!
//! A template is a list of elements, each a label and a four-letter kind. Most kinds are a field of
//! the record (`DWRD` a 16-bit number, `C040` 64 bytes of text). The rest shape the form: options
//! for the field before them (`CASE`, `CASR`), headings (`DVDR`), repeats (`R004`), lists (`FCNT`
//! with `LSTC` ... `LSTE`), parts of other templates (`TMPL`), and keyed sections (`KEYB` ... `KEYE`)
//! that apply only when a key field before them has one of their values.
//!
//! [`parse`] reads one `TMPL` resource into elements; [`Templates::tree`] turns a type's elements
//! into [`Node`]s, with includes, repeats, lists and keyed sections worked out. Reading a record
//! with a tree is [`crate::form`]'s job.

use evfiles::{ResourceFile, macroman};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elem {
    pub label: String,
    pub kind: String,
}

/// One `TMPL` resource: a Pascal string label and a four-byte kind, over and over.
pub fn parse(d: &[u8]) -> Result<Vec<Elem>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < d.len() {
        let n = d[i] as usize;
        let end = i + 1 + n + 4;
        if end > d.len() {
            return Err(format!("template ends inside an element at byte {i}"));
        }
        out.push(Elem {
            label: macroman::decode(&d[i + 1..i + 1 + n]),
            kind: macroman::decode(&d[i + 1 + n..end]),
        });
        i = end;
    }
    Ok(out)
}

/// A label's parts: `Name=meta` on its first line; any further lines are a note.
pub fn split_label(label: &str) -> (String, String, String) {
    let text = label.replace('\r', "\n");
    let (first, note) = text.split_once('\n').unwrap_or((&text, ""));
    let (name, meta) = first.split_once('=').unwrap_or((first, ""));
    (
        name.trim().to_string(),
        meta.trim().to_string(),
        note.split_whitespace().collect::<Vec<_>>().join(" "),
    )
}

/// What a field element holds in the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A whole number of 1, 2, 4 or 8 bytes. `key`: keyed sections after it go by its value.
    Int { size: u8, signed: bool, hex: bool, key: bool },
    /// Bytes the template skips (`FBYT`, `F010`...): kept as they are, not shown.
    Fill(usize),
    /// A checkbox stored in 1, 2 or 4 bytes (`BFLG`, `WFLG`, `LFLG`): 0 or 1.
    Flag(u8),
    /// `BOOL`: two bytes, true when the first is 1.
    Bool,
    /// Flags OR'd together (`BORV`, `WORV`, `LORV`, `QORV`); its options are the bits.
    OrFlags(u8),
    /// Bits of an 8, 16, 32 or 64-bit unit, first field in the highest bits (`WBIT`, `BB04`,
    /// `QB64`). `fill`: unused bits (`WF03`), not shown.
    Bits { unit: u8, count: u8, fill: bool },
    /// `RSID`: a resource ID, 2 bytes.
    Rsid,
    /// `PNT `: two 16-bit numbers.
    Point,
    /// `RECT`: four 16-bit numbers.
    Rect,
    /// `LCOL`: a colour as 0x00RRGGBB in 4 bytes.
    Lcol,
    /// `WCOL`: a 15-bit colour in 2 bytes.
    Wcol,
    /// `COLR`: a QuickDraw colour, three 16-bit parts.
    Colr,
    /// `Cnnn` (and Nova's `nnnn` for control bit text): text in a fixed nnn bytes, zero-terminated.
    CText(usize),
    /// `Pnnn`: a Pascal string in a fixed nnn bytes, length byte first.
    PText(usize),
    /// `CSTR`: zero-terminated text of any length.
    Cstr,
    /// `PSTR`: a Pascal string of any length up to 255.
    Pstr,
    /// `Hnnn`: nnn bytes shown as hex. `HEXD` is the rest of the record.
    Hex(Option<usize>),
}

fn hex3(s: &str) -> Option<usize> {
    if s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b)) {
        usize::from_str_radix(s, 16).ok()
    } else {
        None
    }
}

impl Kind {
    /// The kind of a field element, or `None` for elements that aren't fields or that EV Edit
    /// doesn't know.
    pub fn of(code: &str) -> Option<Kind> {
        use Kind::*;
        let int = |size, signed, hex, key| Some(Int { size, signed, hex, key });
        match code {
            "DBYT" => int(1, true, false, false),
            "UBYT" => int(1, false, false, false),
            "HBYT" => int(1, false, true, false),
            "KBYT" => int(1, true, false, true),
            "KUBT" => int(1, false, false, true),
            "KHBT" => int(1, false, true, true),
            "DWRD" => int(2, true, false, false),
            "UWRD" => int(2, false, false, false),
            "HWRD" => int(2, false, true, false),
            "KWRD" => int(2, true, false, true),
            "KUWD" => int(2, false, false, true),
            "KHWD" => int(2, false, true, true),
            "DLNG" => int(4, true, false, false),
            "ULNG" => int(4, false, false, false),
            "HLNG" => int(4, false, true, false),
            "KLNG" => int(4, true, false, true),
            "KULG" => int(4, false, false, true),
            "KHLG" => int(4, false, true, true),
            "DQWD" => int(8, true, false, false),
            "UQWD" => int(8, false, false, false),
            "HQWD" => int(8, false, true, false),
            "FBYT" => Some(Fill(1)),
            "FWRD" => Some(Fill(2)),
            "FLNG" => Some(Fill(4)),
            "FQWD" => Some(Fill(8)),
            "BFLG" => Some(Flag(1)),
            "WFLG" => Some(Flag(2)),
            "LFLG" => Some(Flag(4)),
            "BOOL" => Some(Bool),
            "BORV" => Some(OrFlags(1)),
            "WORV" => Some(OrFlags(2)),
            "LORV" => Some(OrFlags(4)),
            "QORV" => Some(OrFlags(8)),
            "BBIT" => Some(Bits { unit: 8, count: 1, fill: false }),
            "WBIT" => Some(Bits { unit: 16, count: 1, fill: false }),
            "LBIT" => Some(Bits { unit: 32, count: 1, fill: false }),
            "QBIT" => Some(Bits { unit: 64, count: 1, fill: false }),
            "RSID" => Some(Rsid),
            "PNT " => Some(Point),
            "RECT" => Some(Rect),
            "LCOL" => Some(Lcol),
            "WCOL" => Some(Wcol),
            "COLR" => Some(Colr),
            "CSTR" => Some(Cstr),
            "PSTR" => Some(Pstr),
            "HEXD" => Some(Hex(None)),
            _ => {
                let (head, tail) = code.split_at(code.char_indices().nth(1).map_or(0, |(i, _)| i));
                if let Some(n) = hex3(tail).filter(|&n| n > 0) {
                    match head {
                        "C" | "n" => return Some(CText(n)),
                        "P" => return Some(PText(n)),
                        "H" => return Some(Hex(Some(n))),
                        "F" => return Some(Fill(n)),
                        _ => {}
                    }
                }
                // BB04, WF03, QB64: bit fields, the count in decimal.
                if code.len() == 4 && code.is_ascii() {
                    let unit = match &code[..1] {
                        "B" => 8,
                        "W" => 16,
                        "L" => 32,
                        "Q" => 64,
                        _ => return None,
                    };
                    let fill = match &code[1..2] {
                        "B" => false,
                        "F" => true,
                        _ => return None,
                    };
                    let count: u8 = code[2..].parse().ok()?;
                    if count == 0 || count > unit {
                        return None;
                    }
                    return Some(Bits { unit, count, fill });
                }
                None
            }
        }
    }
}

/// A field element, ready to read.
#[derive(Clone, Debug)]
pub struct FieldDef {
    pub code: String,
    pub kind: Kind,
    pub name: String,
    pub meta: String,
    pub note: String,
}

/// An option for the field before it: `CASE` a value, `CASR` a range.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Opt {
    pub label: String,
    pub value: String,
    pub range: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum KeyMatch {
    Any,
    Value(i64),
    Range(i64, i64),
}

#[derive(Clone, Debug)]
pub struct Section {
    pub name: String,
    pub values: Vec<KeyMatch>,
    pub body: Vec<Node>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListCount {
    /// `FCNT`: a count written in the template.
    Fixed(usize),
    /// `LSTB`: items until the record ends.
    ToEnd,
    /// `LSTZ`: items until a zero byte.
    ZeroEnd,
    /// `OCNT`/`ZCNT`/`BCNT`/`LCNT`: the count is in the record, `size` bytes; `zero_based` counts
    /// one less than there are.
    Counted { size: u8, zero_based: bool },
}

#[derive(Clone, Debug)]
pub enum Node {
    Field(FieldDef),
    /// Options for the field read last.
    Options(Vec<Opt>),
    Heading(String),
    /// `PACK`: shows named fields together under one label. EV Edit uses it for their labels.
    Pack { label: String, names: Vec<String> },
    Repeat { label: String, start: i64, count: usize, body: Vec<Node> },
    List { label: String, count: ListCount, body: Vec<Node> },
    /// Consecutive keyed sections: the one matching the last key's value applies.
    Keyed(Vec<Section>),
    /// `KRID`: keyed sections after it go by the resource's own ID.
    KeyIsId,
    /// `TAIL`, EV Edit's own: the fields after it came in a later version of the game, so a record
    /// may end before any of them (EV Override's from 1.0.1 on are longer than its first ones).
    Tail,
    /// An element EV Edit doesn't read: the form stops there and shows the rest as bytes.
    Unknown { code: String, label: String },
}

fn key_values(text: &str) -> Vec<KeyMatch> {
    text.split(',')
        .filter_map(|v| {
            let v = v.trim();
            if v == "*" {
                return Some(KeyMatch::Any);
            }
            if let Some((a, b)) = v.split_once("..") {
                return Some(KeyMatch::Range(a.trim().parse().ok()?, b.trim().parse().ok()?));
            }
            parse_int(v).map(KeyMatch::Value)
        })
        .collect()
}

/// A number as templates write them: decimal, `0x` or `$` hex, maybe negative.
pub fn parse_int(s: &str) -> Option<i64> {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let v = if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).or_else(|| s.strip_prefix('$')) {
        i64::from_str_radix(h, 16).ok()?
    } else {
        s.parse().ok()?
    };
    Some(if neg { -v } else { v })
}

/// A set of templates by name: a type's own (`shïp`) and parts others include (`oütf.ModTypes`).
#[derive(Default)]
pub struct Templates {
    by_name: HashMap<String, Vec<Elem>>,
    trees: HashMap<String, Vec<Node>>,
}

impl Templates {
    /// The `TMPL` resources of a resource file, by name.
    pub fn from_resources(rf: &ResourceFile) -> Templates {
        Templates::from_elems(elems_of(rf).into_iter().collect())
    }

    pub fn from_elems(list: Vec<(String, Vec<Elem>)>) -> Templates {
        let mut t = Templates { by_name: list.into_iter().collect(), trees: HashMap::new() };
        t.build();
        t
    }

    /// ResForge's EV Nova templates (third_party/resforge), with sÿst's fields named.
    pub fn nova() -> &'static Templates {
        static NOVA: OnceLock<Templates> = OnceLock::new();
        NOVA.get_or_init(|| {
            let bytes = include_bytes!("../../../third_party/resforge/NovaTemplates.rsrc");
            let rf = evfiles::fork::read(bytes).expect("ResForge's Nova templates read");
            let mut by_name = elems_of(&rf);
            if let Some(syst) = by_name.get_mut("sÿst") {
                name_syst_fields(syst);
            }
            Templates::from_elems(by_name.into_iter().collect())
        })
    }

    /// EV Edit's own templates for Escape Velocity's and EV Override's records
    /// (`templates/classic.tmpl`): the types both games share, and each game's own where they
    /// differ.
    pub fn classic(override_: bool) -> &'static Templates {
        static EV: OnceLock<Templates> = OnceLock::new();
        static EVO: OnceLock<Templates> = OnceLock::new();
        let (cell, game) = if override_ { (&EVO, "evo") } else { (&EV, "ev") };
        cell.get_or_init(|| {
            let all = read_text(include_str!("../templates/classic.tmpl")).expect("EV Edit's EV and EV Override templates read");
            let mut mine: HashMap<String, Vec<Elem>> = HashMap::new();
            // shared ones first, so a game's own replaces one of the same name
            for (name, elems) in &all {
                if !name.contains(':') {
                    mine.insert(name.clone(), elems.clone());
                }
            }
            for (name, elems) in all {
                if let Some((g, own)) = name.split_once(':')
                    && g == game
                {
                    mine.insert(own.to_string(), elems);
                }
            }
            Templates::from_elems(mine.into_iter().collect())
        })
    }

    fn build(&mut self) {
        let names: Vec<String> = self.by_name.keys().cloned().collect();
        for n in names {
            let elems = self.by_name[&n].clone();
            let mut i = 0;
            let tree = self.seq(&elems, &mut i, &[], 0);
            self.trees.insert(n, tree);
        }
    }

    pub fn names(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.trees.keys().map(|s| s.as_str()).collect();
        v.sort();
        v
    }

    pub fn tree(&self, name: &str) -> Option<&[Node]> {
        self.trees.get(name).map(|v| v.as_slice())
    }

    pub fn elems(&self, name: &str) -> Option<&[Elem]> {
        self.by_name.get(name).map(|v| v.as_slice())
    }

    /// Nodes until one of `stop`'s kinds (left for the caller) or the end.
    fn seq(&self, e: &[Elem], i: &mut usize, stop: &[&str], depth: usize) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::new();
        while *i < e.len() && !stop.contains(&e[*i].kind.as_str()) {
            for n in self.one(e, i, depth) {
                // Keyed sections next to each other are one choice, even when some come from an
                // included template (oütf's own sections after oütf.ModTypes'): a `*` section
                // applies only when none of them matches.
                match (out.last_mut(), n) {
                    (Some(Node::Keyed(have)), Node::Keyed(more)) => have.extend(more),
                    (_, n) => out.push(n),
                }
            }
        }
        out
    }

    /// The node(s) at `e[*i]`, moving `i` past them. A `TMPL` include gives its template's nodes.
    fn one(&self, e: &[Elem], i: &mut usize, depth: usize) -> Vec<Node> {
        let el = &e[*i];
        *i += 1;
        let (name, meta, note) = split_label(&el.label);
        let code = el.kind.as_str();
        if depth > 16 {
            return vec![Node::Unknown { code: code.into(), label: "(templates include each other too deeply)".into() }];
        }
        match code {
            "TMPL" => match self.by_name.get(&name) {
                Some(inc) => {
                    let mut j = 0;
                    self.seq(inc, &mut j, &[], depth + 1)
                }
                None => vec![Node::Unknown { code: code.into(), label: format!("template {name:?} not found") }],
            },
            "CASE" | "CASR" => {
                let mut opts = vec![opt(&el.label, code == "CASR")];
                while *i < e.len() && matches!(e[*i].kind.as_str(), "CASE" | "CASR") {
                    opts.push(opt(&e[*i].label, e[*i].kind == "CASR"));
                    *i += 1;
                }
                vec![Node::Options(opts)]
            }
            "DVDR" => vec![Node::Heading(if note.is_empty() { name } else { format!("{name} {note}").trim().to_string() })],
            "PACK" => vec![Node::Pack {
                label: name,
                names: meta.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            }],
            // links to related resources, and endings handled by their openers
            "RREF" | "KEYE" | "LSTE" => vec![],
            "KRID" => vec![Node::KeyIsId],
            "TAIL" => vec![Node::Tail],
            "KEYB" => {
                *i -= 1;
                let mut sections = Vec::new();
                while *i < e.len() && e[*i].kind == "KEYB" {
                    let (sname, smeta, _) = split_label(&e[*i].label);
                    let values = if smeta.is_empty() { key_values(&sname) } else { key_values(&smeta) };
                    *i += 1;
                    let body = self.seq(e, i, &["KEYE"], depth + 1);
                    if *i < e.len() {
                        *i += 1; // KEYE
                    }
                    sections.push(Section { name: if smeta.is_empty() { String::new() } else { sname }, values, body });
                }
                vec![Node::Keyed(sections)]
            }
            "FCNT" | "OCNT" | "ZCNT" | "BCNT" | "LCNT" | "LSTB" | "LSTZ" | "LSTC" => {
                let count = match code {
                    "FCNT" => {
                        let n = parse_int(name.split_whitespace().next().unwrap_or(""))
                            .or_else(|| parse_int(&meta))
                            .unwrap_or(0);
                        ListCount::Fixed(n.max(0) as usize)
                    }
                    "OCNT" => ListCount::Counted { size: 2, zero_based: false },
                    "ZCNT" => ListCount::Counted { size: 2, zero_based: true },
                    "BCNT" => ListCount::Counted { size: 1, zero_based: false },
                    "LCNT" => ListCount::Counted { size: 4, zero_based: false },
                    "LSTZ" => ListCount::ZeroEnd,
                    _ => ListCount::ToEnd,
                };
                // a count comes before the list's own LSTC/LSTB, which names it
                let mut label = name.clone();
                if matches!(code, "FCNT" | "OCNT" | "ZCNT" | "BCNT" | "LCNT") {
                    if *i < e.len() && matches!(e[*i].kind.as_str(), "LSTC" | "LSTB") {
                        label = split_label(&e[*i].label).0;
                        *i += 1;
                    } else {
                        return vec![Node::Unknown { code: code.into(), label: el.label.clone() }];
                    }
                }
                let body = self.seq(e, i, &["LSTE"], depth + 1);
                if *i < e.len() {
                    *i += 1; // LSTE
                }
                vec![Node::List { label, count, body }]
            }
            _ if code.len() == 4 && code.starts_with('R') && hex3(&code[1..]).is_some() => {
                let count = hex3(&code[1..]).unwrap();
                let start = parse_int(&meta).unwrap_or(1);
                let mut body = if *i < e.len() { self.one(e, i, depth + 1) } else { vec![] };
                // the repeated element's options are part of it, as in ResForge
                if *i < e.len() && matches!(e[*i].kind.as_str(), "CASE" | "CASR") {
                    body.extend(self.one(e, i, depth + 1));
                }
                vec![Node::Repeat { label: name, start, count, body }]
            }
            _ => match Kind::of(code) {
                Some(kind) => vec![Node::Field(FieldDef { code: code.into(), kind, name, meta, note })],
                None => vec![Node::Unknown { code: code.into(), label: el.label.clone() }],
            },
        }
    }
}

/// A resource file's `TMPL` resources' elements, by name.
fn elems_of(rf: &ResourceFile) -> HashMap<String, Vec<Elem>> {
    let tmpl = evfiles::OsType(*b"TMPL");
    let mut by_name = HashMap::new();
    for r in rf.resources.iter().filter(|r| r.kind == tmpl) {
        if let Ok(elems) = parse(&r.data) {
            by_name.insert(r.name_text(), elems);
        }
    }
    by_name
}

/// ResForge's sÿst names its dude types and its pers only in display rows (repeated `PACK`s, which
/// EV Edit doesn't show) and both lists of probabilities "Probs". Named here as the fields they
/// are, so a form doesn't show the dude types as more "Nav Defaults", and the rows left out.
fn name_syst_fields(elems: &mut Vec<Elem>) {
    let rows: Vec<usize> = (0..elems.len().saturating_sub(1))
        .filter(|&i| {
            let k = &elems[i].kind;
            k.starts_with('R') && k[1..].chars().all(|c| c.is_ascii_hexdigit())
                && elems[i + 1].kind == "PACK"
                && elems[i + 1].label.starts_with("*)")
        })
        .collect();
    for &i in rows.iter().rev() {
        elems.drain(i..i + 2);
    }
    let mut dudes = 0;
    let mut probs = 0;
    for el in elems.iter_mut() {
        match (el.kind.as_str(), el.label.as_str()) {
            ("DWRD", "'düde'=-1") => {
                dudes += 1;
                el.label = format!("Dude Types {dudes}='düde'");
            }
            ("R008", "Probs") => {
                probs += 1;
                el.label = if probs == 1 { "Dude Probabilities" } else { "Pers Probabilities" }.into();
            }
            ("DWRD", "prob") => el.label = "prob\n%".into(),
            // its two bytes: types 136-143 first, then 128-135
            ("PACK", "Asteroid Types=roidTypes2,roidTypes1") => {
                el.label = "Asteroid Types 128-135/Asteroid Types 136-143=roidTypes2,roidTypes1".into()
            }
            _ => {}
        }
    }
}

/// Templates written as text, one element a line: its four-character kind, a space, then its
/// label, with ` | ` where a `TMPL` label's note starts. `== name` starts a template; `#` lines
/// are comments.
pub fn read_text(text: &str) -> Result<Vec<(String, Vec<Elem>)>, String> {
    let mut out: Vec<(String, Vec<Elem>)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix("== ") {
            out.push((name.trim().to_string(), Vec::new()));
            continue;
        }
        let kind: String = line.chars().take(4).collect();
        if kind.chars().count() < 4 {
            return Err(format!("line {}: {line:?} is too short for an element", n + 1));
        }
        let label = line.chars().skip(5).collect::<String>().replace(" | ", "\n");
        let label = label.strip_prefix("| ").map(|note| format!("\n{note}")).unwrap_or(label);
        let Some((_, elems)) = out.last_mut() else {
            return Err(format!("line {}: an element before any `== name`", n + 1));
        };
        elems.push(Elem { label, kind });
    }
    Ok(out)
}

fn opt(label: &str, range: bool) -> Opt {
    let (name, meta, note) = split_label(label);
    let (label, value) = if meta.is_empty() && !label.contains('=') {
        (name.clone(), name)
    } else {
        (name.trim_end_matches(':').trim().to_string(), meta)
    };
    let label = if note.is_empty() { label } else { format!("{label} ({note})") };
    Opt { label, value, range }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(Kind::of("DWRD"), Some(Kind::Int { size: 2, signed: true, hex: false, key: false }));
        assert_eq!(Kind::of("C040"), Some(Kind::CText(64)));
        assert_eq!(Kind::of("n0FF"), Some(Kind::CText(255)));
        assert_eq!(Kind::of("F010"), Some(Kind::Fill(16)));
        assert_eq!(Kind::of("WB04"), Some(Kind::Bits { unit: 16, count: 4, fill: false }));
        assert_eq!(Kind::of("WF03"), Some(Kind::Bits { unit: 16, count: 3, fill: true }));
        assert_eq!(Kind::of("QB64"), Some(Kind::Bits { unit: 64, count: 64, fill: false }));
        assert_eq!(Kind::of("CASE"), None);
        assert_eq!(Kind::of("R004"), None);
    }

    #[test]
    fn labels() {
        assert_eq!(
            split_label("Shield Recharge Rate=shieldRecharge\n1000 = 1 point per frame"),
            ("Shield Recharge Rate".into(), "shieldRecharge".into(), "1000 = 1 point per frame".into())
        );
        assert_eq!(key_values("-1,11,13,*"), vec![KeyMatch::Value(-1), KeyMatch::Value(11), KeyMatch::Value(13), KeyMatch::Any]);
    }

    #[test]
    fn nova_templates_load() {
        let t = Templates::nova();
        for ty in evfiles::nova::DATA_TYPES.iter().map(|(t, _)| *t) {
            let tree = t.tree(ty).unwrap_or_else(|| panic!("no template for {ty}"));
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
            no_unknown(tree, ty);
        }
    }
}

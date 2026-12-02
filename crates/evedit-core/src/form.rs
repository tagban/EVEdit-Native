//! A record read through its template: the fields a form shows, and one field written back.
//!
//! [`read`] walks the template over the record's bytes, as ResForge does, so a keyed section is the
//! one this record's key picks and a list has as many items as this record holds. Each [`Field`]
//! says where its bytes are, so [`write`] changes only those bytes: everything else in the record,
//! including bytes the template calls unused, stays as it was.

use crate::tmpl::{FieldDef, KeyMatch, Kind, ListCount, Node, Opt, parse_int};
use evfiles::macroman;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Debug, Serialize)]
pub struct Field {
    /// Where the field is: its byte offset, and for bit fields `offset:shift`. Unique in a form.
    pub key: String,
    /// Its name, unique in a form (a second "Flags" is "Flags (2)").
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The template's kind for it, such as `DWRD`.
    pub code: String,
    /// How to show and edit it: `int`, `hex`, `bool`, `flags`, `id`, `text`, `color`, `point`,
    /// `rect` or `bytes`.
    #[serde(rename = "type")]
    pub ty: &'static str,
    pub offset: usize,
    pub size: usize,
    /// For bit fields: `[shift, count]` within the `size`-byte unit at `offset`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bits: Option<[u8; 2]>,
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    /// For text: the most characters it holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_len: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Opt>,
    /// For IDs: the resource type the ID names, such as `wëap`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// For IDs counted from a base: the ID is the value plus this (a weapon's graphic 0 is
    /// `spïn` 3000).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_base: Option<i64>,
    /// The template's heading above it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub section: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub readonly: bool,
    /// Its value picks the fields after it: changing it changes the form.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keyed: bool,
    #[serde(skip)]
    kind: Option<Kind>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Form {
    pub fields: Vec<Field>,
    /// What didn't fit: a record shorter or longer than its template, or an element EV Edit
    /// doesn't read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Form {
    /// A field by its key or its label (labels match ignoring case).
    pub fn find(&self, which: &str) -> Result<&Field, String> {
        if let Some(f) = self.fields.iter().find(|f| f.key == which) {
            return Ok(f);
        }
        let low = which.trim().to_lowercase();
        if let Some(f) = self.fields.iter().find(|f| f.label.to_lowercase() == low) {
            return Ok(f);
        }
        Err(format!("no field {which:?}: give a field's label or its key"))
    }
}

/// Reads a record through its template. `id` is the resource's ID (some templates key on it).
pub fn read(tree: &[Node], data: &[u8], id: i16) -> Form {
    let mut w = Walker {
        d: data,
        pos: 0,
        id,
        out: Vec::new(),
        notes: Vec::new(),
        bits: None,
        key: None,
        heading: String::new(),
        section: String::new(),
        packs: HashMap::new(),
        last_shown: false,
        stopped: false,
        tail: false,
    };
    w.walk(tree, &Ctx::default());
    w.bits = None;
    if !w.stopped && w.pos < data.len() {
        let rest = &data[w.pos..];
        w.notes.push(format!(
            "The record has {} bytes more than its template reads; they're kept as they are.",
            rest.len()
        ));
        w.emit_raw("Extra bytes", rest);
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for f in &mut w.out {
        let n = seen.entry(f.label.to_lowercase()).or_insert(0);
        *n += 1;
        if *n > 1 {
            f.label = format!("{} ({})", f.label, n);
        }
    }
    Form { fields: w.out, notes: w.notes }
}

/// The form for a resource with no template: its bytes.
pub fn raw(data: &[u8]) -> Form {
    let mut f = raw_field("Data", 0, data);
    f.readonly = true;
    Form { fields: vec![f], notes: vec!["No template for this type yet: its bytes are shown.".into()] }
}

/// Writes one field. Returns the record's new bytes, or why the value doesn't fit the field.
pub fn write(tree: &[Node], data: &[u8], id: i16, which: &str, value: &Value) -> Result<Vec<u8>, String> {
    let form = read(tree, data, id);
    let f = form.find(which)?;
    if f.readonly {
        return Err(format!("{} can't be changed here", f.label));
    }
    let kind = f.kind.ok_or_else(|| format!("{} can't be changed here", f.label))?;
    let bytes = encode(f, kind, value, &data[f.offset..f.offset + f.size])?;
    let mut out = Vec::with_capacity(data.len() + bytes.len());
    out.extend_from_slice(&data[..f.offset]);
    out.extend_from_slice(&bytes);
    out.extend_from_slice(&data[f.offset + f.size..]);
    // what was written must read back as what was given
    let back = read(tree, &out, id);
    let g = back.fields.iter().find(|g| g.key == f.key);
    let want = normalize(f, kind, value)?;
    match g {
        Some(g) if g.value == want => Ok(out),
        Some(g) => Err(format!("{} would read back as {} instead of {}", f.label, g.value, want)),
        None => Err(format!("{} would no longer be in the record", f.label)),
    }
}

#[derive(Clone, Default)]
struct Ctx {
    /// "Secondary Function 2: " inside a list's second item.
    prefix: String,
    /// Inside a repeat: its label and this item's number.
    repeat: Option<(String, i64)>,
}

struct Walker<'a> {
    d: &'a [u8],
    pos: usize,
    id: i16,
    out: Vec<Field>,
    notes: Vec<String>,
    /// A bit unit being filled: its bits, how many are used, where it starts.
    bits: Option<(u8, u8, usize)>,
    key: Option<i64>,
    /// The last heading or packed label, for fields with no name of their own.
    heading: String,
    /// The last `DVDR` heading.
    section: String,
    /// Labels `PACK` gives to fields by name, in order.
    packs: HashMap<String, VecDeque<String>>,
    /// Whether the last field read was shown (options after a hidden one belong to nothing).
    last_shown: bool,
    stopped: bool,
    /// Past a `TAIL`: the record may end between fields.
    tail: bool,
}

fn be(d: &[u8]) -> u64 {
    d.iter().fold(0u64, |a, &b| (a << 8) | b as u64)
}

fn sign(v: u64, size: usize) -> i64 {
    let bits = size * 8;
    if bits >= 64 {
        v as i64
    } else if v >> (bits - 1) & 1 == 1 {
        (v as i64) - (1i64 << bits)
    } else {
        v as i64
    }
}

fn hex_bytes(d: &[u8]) -> String {
    let mut s = String::with_capacity(d.len() * 3);
    for (i, b) in d.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(&format!("{b:02X}"));
    }
    s
}

fn is_quoted_type(s: &str) -> bool {
    s.starts_with('\'') && s.ends_with('\'') && s.chars().count() == 6
}

/// The resource type in a label's meta (`'wëap'`, `'snd ' 300+63`), or the name if it's one.
pub(crate) fn reference(def: &FieldDef) -> Option<String> {
    for text in [&def.meta, &def.name] {
        let mut it = text.char_indices().filter(|(_, c)| *c == '\'');
        if let (Some((a, _)), Some((b, _))) = (it.next(), it.next()) {
            let inner = &text[a + 1..b];
            if inner.chars().count() == 4 {
                return Some(inner.to_string());
            }
        }
    }
    None
}

/// The base an ID counts from, written after the type in the meta: `'spïn' 3000`, `'snd ' 300+63`.
pub(crate) fn reference_base(def: &FieldDef) -> Option<i64> {
    let text = &def.meta;
    let mut it = text.char_indices().filter(|(_, c)| *c == '\'');
    let (_, (b, _)) = (it.next()?, it.next()?);
    let rest = text[b + 1..].trim_start();
    let n: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
    n.parse().ok().filter(|n| *n != 0)
}

fn raw_field(label: &str, offset: usize, d: &[u8]) -> Field {
    Field {
        key: offset.to_string(),
        label: label.into(),
        note: String::new(),
        code: "HEXD".into(),
        ty: "bytes",
        offset,
        size: d.len(),
        bits: None,
        value: Value::String(hex_bytes(d)),
        min: None,
        max: None,
        max_len: None,
        options: vec![],
        reference: None,
        reference_base: None,
        section: String::new(),
        readonly: true,
        keyed: false,
        kind: Some(Kind::Hex(None)),
    }
}

impl Walker<'_> {
    fn walk(&mut self, nodes: &[Node], ctx: &Ctx) {
        for n in nodes {
            if self.stopped {
                return;
            }
            match n {
                Node::Field(def) => self.field(def, ctx),
                Node::Options(opts) => {
                    if self.last_shown
                        && let Some(f) = self.out.last_mut()
                    {
                        f.options.extend(opts.iter().cloned());
                    }
                }
                Node::Heading(h) => {
                    self.section = h.clone();
                    self.heading = h.clone();
                }
                Node::Pack { label, names } => {
                    if ctx.repeat.is_some() || label.is_empty() {
                        continue;
                    }
                    self.heading = label.clone();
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
                    for k in 0..*count as i64 {
                        let c = Ctx { prefix: ctx.prefix.clone(), repeat: Some((label.clone(), start + k)) };
                        self.walk(body, &c);
                        if self.stopped {
                            return;
                        }
                    }
                }
                Node::List { label, count, body } => self.list(label, *count, body, ctx),
                Node::Keyed(sections) => {
                    let key = self.key;
                    let hit = |m: &KeyMatch| match (m, key) {
                        (KeyMatch::Value(v), Some(k)) => *v == k,
                        (KeyMatch::Range(a, b), Some(k)) => (*a..=*b).contains(&k),
                        _ => false,
                    };
                    let chosen = sections
                        .iter()
                        .find(|s| s.values.iter().any(hit))
                        .or_else(|| sections.iter().find(|s| s.values.contains(&KeyMatch::Any)));
                    if let Some(s) = chosen {
                        self.walk(&s.body, ctx);
                    }
                }
                Node::KeyIsId => self.key = Some(self.id as i64),
                Node::Tail => self.tail = true,
                Node::Unknown { code, label } => {
                    self.bits = None;
                    self.notes.push(format!(
                        "EV Edit doesn't read the template's {code} element ({label:?}) yet; the rest of the record is shown as bytes."
                    ));
                    let rest = &self.d[self.pos.min(self.d.len())..];
                    if !rest.is_empty() {
                        self.emit_raw("Rest of the record", rest);
                    }
                    self.stopped = true;
                }
            }
        }
    }

    fn list(&mut self, label: &str, count: ListCount, body: &[Node], ctx: &Ctx) {
        self.bits = None;
        let item = |k: usize| Ctx { prefix: format!("{}{label} {k}: ", ctx.prefix), repeat: ctx.repeat.clone() };
        match count {
            ListCount::Fixed(n) => {
                for k in 1..=n {
                    self.walk(body, &item(k));
                    if self.stopped {
                        return;
                    }
                }
            }
            ListCount::ToEnd | ListCount::ZeroEnd => {
                let mut k = 1;
                while self.pos < self.d.len() && !self.stopped {
                    if count == ListCount::ZeroEnd && self.d[self.pos] == 0 {
                        self.pos += 1;
                        return;
                    }
                    let before = self.pos;
                    self.walk(body, &item(k));
                    if self.pos == before {
                        return;
                    }
                    k += 1;
                }
            }
            ListCount::Counted { size, zero_based } => {
                let size = size as usize;
                let Some(b) = self.take(size) else { return };
                let v = be(b);
                let n = if zero_based {
                    if v == (1u64 << (8 * size)) - 1 { 0 } else { v + 1 }
                } else {
                    v
                };
                let mut f = self.base(&format!("{}{label}: count", ctx.prefix), "", "OCNT", "int", self.pos - size, size);
                f.value = json!(n);
                f.readonly = true;
                self.out.push(f);
                for k in 1..=n as usize {
                    self.walk(body, &item(k));
                    if self.stopped {
                        return;
                    }
                }
            }
        }
    }

    /// The next `n` bytes, or `None` (and the form stops) if the record ends first.
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.pos + n > self.d.len() {
            // past a TAIL, a record that ends between fields is a whole one from an earlier version
            if !(self.tail && self.pos == self.d.len()) {
                self.notes.push(format!(
                    "The record ends at byte {}, before its template does; the fields after that aren't shown.",
                    self.d.len()
                ));
            }
            self.stopped = true;
            return None;
        }
        let s = &self.d[self.pos..self.pos + n];
        self.pos += n;
        Some(s)
    }

    fn label(&mut self, def: &FieldDef, ctx: &Ctx) -> String {
        let name = &def.name;
        // a bit's own text is its meta: "Cloak Flags=Area cloak", "=Deactivates when hit"
        if matches!(def.kind, Kind::Bits { .. }) && !def.meta.is_empty() && !def.meta.starts_with('#') {
            let own = if name.is_empty() { def.meta.clone() } else { format!("{name}: {}", def.meta) };
            return format!("{}{}", ctx.prefix, own);
        }
        let base = if let Some((rl, idx)) = &ctx.repeat {
            if name.contains('*') {
                name.replace('*', &idx.to_string())
            } else if !rl.is_empty() {
                format!("{rl} {idx}")
            } else {
                format!("{} {idx}", self.heading).trim().to_string()
            }
        } else if let Some(p) = self.packs.get_mut(name).and_then(|q| q.pop_front()) {
            p
        } else if name.is_empty() && !ctx.prefix.is_empty() {
            // a list item's only field: "String 3"
            return ctx.prefix.trim_end_matches([':', ' ']).to_string();
        } else if !name.is_empty() && !is_quoted_type(name) {
            name.clone()
        } else if !self.heading.is_empty() {
            self.heading.clone()
        } else {
            def.code.clone()
        };
        format!("{}{}", ctx.prefix, base)
    }

    fn base(&self, label: &str, note: &str, code: &str, ty: &'static str, offset: usize, size: usize) -> Field {
        Field {
            key: offset.to_string(),
            label: label.into(),
            note: note.into(),
            code: code.into(),
            ty,
            offset,
            size,
            bits: None,
            value: Value::Null,
            min: None,
            max: None,
            max_len: None,
            options: vec![],
            reference: None,
            reference_base: None,
            section: self.section.clone(),
            readonly: false,
            keyed: false,
            kind: None,
        }
    }

    fn emit_raw(&mut self, label: &str, d: &[u8]) {
        let mut f = raw_field(label, self.pos, d);
        f.section = self.section.clone();
        self.pos += d.len();
        self.out.push(f);
    }

    fn field(&mut self, def: &FieldDef, ctx: &Ctx) {
        let kind = def.kind;
        if !matches!(kind, Kind::Bits { .. }) {
            self.bits = None;
        }
        let at = self.pos;
        let ty: &'static str;
        let size;
        let value;
        let (mut min, mut max, mut max_len) = (None, None, None);
        let mut bits = None;
        let mut offset = at;
        match kind {
            Kind::Fill(n) => {
                // short records often stop inside trailing unused bytes: that's fine
                self.pos = (self.pos + n).min(self.d.len());
                self.last_shown = false;
                return;
            }
            Kind::Bits { unit, count, fill } => {
                let bytes = unit as usize / 8;
                if !matches!(self.bits, Some((u, _, _)) if u == unit) {
                    if self.take(bytes).is_none() {
                        return;
                    }
                    self.bits = Some((unit, 0, at));
                }
                let (u, used, start) = self.bits.unwrap();
                let shift = u.saturating_sub(used).saturating_sub(count);
                let word = be(&self.d[start..start + bytes]);
                let mask = if count >= 64 { u64::MAX } else { (1u64 << count) - 1 };
                let v = (word >> shift) & mask;
                let used = used + count;
                self.bits = if used >= u { None } else { Some((u, used, start)) };
                if fill {
                    self.last_shown = false;
                    return;
                }
                offset = start;
                size = bytes;
                bits = Some([shift, count]);
                if count == 1 {
                    ty = "bool";
                    value = json!(v == 1);
                } else if count > 32 {
                    ty = "hex";
                    value = json!(format!("0x{v:0width$X}", width = (count as usize).div_ceil(4)));
                } else {
                    ty = "int";
                    value = json!(v);
                    min = Some(0);
                    max = Some(mask as i64);
                }
            }
            _ => {
                size = match kind {
                    Kind::Int { size, .. } | Kind::Flag(size) | Kind::OrFlags(size) => size as usize,
                    Kind::Bool | Kind::Rsid | Kind::Wcol => 2,
                    Kind::Point | Kind::Lcol => 4,
                    Kind::Colr => 6,
                    Kind::Rect => 8,
                    Kind::CText(n) | Kind::PText(n) => n,
                    Kind::Hex(Some(n)) => n,
                    Kind::Hex(None) => self.d.len().saturating_sub(self.pos),
                    Kind::Cstr => match self.d[self.pos.min(self.d.len())..].iter().position(|&b| b == 0) {
                        Some(n) => n + 1,
                        None => self.d.len().saturating_sub(self.pos),
                    },
                    Kind::Pstr => 1 + *self.d.get(self.pos).unwrap_or(&0) as usize,
                    Kind::Fill(_) | Kind::Bits { .. } => unreachable!(),
                };
                let Some(b) = self.take(size) else { return };
                let b = b.to_vec();
                (ty, value) = match kind {
                    Kind::Int { size, signed, hex, .. } => {
                        let raw = be(&b);
                        let bits = size as u32 * 8;
                        if size == 8 {
                            (if hex { "hex" } else { "int" }, json!(if signed { (raw as i64).to_string() } else { raw.to_string() }))
                        } else {
                            if signed {
                                min = Some(-(1i64 << (bits - 1)));
                                max = Some((1i64 << (bits - 1)) - 1);
                            } else {
                                min = Some(0);
                                max = Some((1i64 << bits) - 1);
                            }
                            let v = if signed { sign(raw, size as usize) } else { raw as i64 };
                            (if hex { "hex" } else { "int" }, json!(v))
                        }
                    }
                    Kind::Flag(_) => ("bool", json!(be(&b) != 0)),
                    Kind::Bool => ("bool", json!(b[0] != 0)),
                    Kind::OrFlags(n) => {
                        if n == 8 {
                            ("flags", json!(format!("0x{:016X}", be(&b))))
                        } else {
                            min = Some(0);
                            max = Some((1i64 << (n as u32 * 8)) - 1);
                            ("flags", json!(be(&b)))
                        }
                    }
                    Kind::Rsid => {
                        min = Some(-32768);
                        max = Some(32767);
                        ("id", json!(sign(be(&b), 2)))
                    }
                    Kind::Point => ("point", json!([sign(be(&b[0..2]), 2), sign(be(&b[2..4]), 2)])),
                    Kind::Rect => (
                        "rect",
                        json!([sign(be(&b[0..2]), 2), sign(be(&b[2..4]), 2), sign(be(&b[4..6]), 2), sign(be(&b[6..8]), 2)]),
                    ),
                    Kind::Lcol => ("color", json!(format!("#{:06x}", be(&b) & 0xFF_FFFF))),
                    Kind::Wcol => {
                        let v = be(&b);
                        let c = |s: u32| {
                            let x = ((v >> s) & 31) as u32;
                            (x << 3) | (x >> 2)
                        };
                        ("color", json!(format!("#{:02x}{:02x}{:02x}", c(10), c(5), c(0))))
                    }
                    Kind::Colr => ("color", json!(format!("#{:02x}{:02x}{:02x}", b[0], b[2], b[4]))),
                    Kind::CText(n) => {
                        max_len = Some(n - 1);
                        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
                        ("text", json!(macroman::decode(&b[..end])))
                    }
                    Kind::PText(n) => {
                        max_len = Some((n - 1).min(255));
                        let len = (b[0] as usize).min(n - 1);
                        ("text", json!(macroman::decode(&b[1..1 + len])))
                    }
                    Kind::Cstr => {
                        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
                        ("text", json!(macroman::decode(&b[..end])))
                    }
                    Kind::Pstr => {
                        max_len = Some(255);
                        ("text", json!(macroman::decode(&b[1..])))
                    }
                    Kind::Hex(_) => ("bytes", json!(hex_bytes(&b))),
                    Kind::Fill(_) | Kind::Bits { .. } => unreachable!(),
                };
            }
        }
        let label = self.label(def, ctx);
        let mut f = self.base(&label, &def.note, &def.code, ty, offset, size);
        if let Some([shift, _]) = bits {
            f.key = format!("{offset}:{shift}");
            f.bits = bits;
        }
        f.value = value;
        (f.min, f.max, f.max_len) = (min, max, max_len);
        f.kind = Some(kind);
        if kind == Kind::Rsid {
            f.reference = reference(def);
            f.reference_base = reference_base(def);
        }
        if let Kind::Int { key: true, .. } = kind {
            f.keyed = true;
            self.key = f.value.as_i64();
        }
        if ty == "bytes" && matches!(kind, Kind::Hex(None)) {
            f.readonly = true;
        }
        self.out.push(f);
        self.last_shown = true;
    }
}

// --- writing -------------------------------------------------------------------------------------

fn as_u64(v: &Value, what: &str) -> Result<u64, String> {
    match v {
        Value::Bool(b) => Ok(*b as u64),
        Value::Number(n) => n
            .as_u64()
            .or_else(|| n.as_i64().map(|i| i as u64))
            .ok_or_else(|| format!("{what}: {n} isn't a whole number")),
        Value::String(s) => {
            let t = s.trim();
            if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")).or_else(|| t.strip_prefix('$')) {
                return u64::from_str_radix(&h.replace('_', ""), 16).map_err(|_| format!("{what}: {s:?} isn't a number"));
            }
            match t.to_ascii_lowercase().as_str() {
                "true" | "yes" | "on" => return Ok(1),
                "false" | "no" | "off" => return Ok(0),
                _ => {}
            }
            parse_int(t).map(|i| i as u64).ok_or_else(|| format!("{what}: {s:?} isn't a number"))
        }
        _ => Err(format!("{what}: {v} isn't a number")),
    }
}

fn as_i64(v: &Value, what: &str) -> Result<i64, String> {
    match v {
        Value::Number(n) => n.as_i64().ok_or_else(|| format!("{what}: {n} isn't a whole number in range")),
        Value::String(s) if !s.trim().starts_with("0x") && !s.trim().starts_with('$') => {
            parse_int(s).ok_or_else(|| format!("{what}: {s:?} isn't a number"))
        }
        _ => as_u64(v, what).map(|u| u as i64),
    }
}

fn in_range(f: &Field, v: i64) -> Result<(), String> {
    if let (Some(lo), Some(hi)) = (f.min, f.max)
        && !(lo..=hi).contains(&v)
    {
        return Err(format!("{} holds {lo} to {hi}; {v} doesn't fit", f.label));
    }
    Ok(())
}

fn ints(v: &Value, n: usize, f: &Field) -> Result<Vec<i64>, String> {
    let list: Vec<i64> = match v {
        Value::Array(a) => a.iter().map(|x| as_i64(x, &f.label)).collect::<Result<_, _>>()?,
        Value::String(s) => s
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .map(|x| parse_int(x).ok_or_else(|| format!("{}: {x:?} isn't a number", f.label)))
            .collect::<Result<_, _>>()?,
        _ => return Err(format!("{}: give {n} numbers", f.label)),
    };
    if list.len() != n {
        return Err(format!("{}: give {n} numbers, not {}", f.label, list.len()));
    }
    for &x in &list {
        if !(-32768..=32767).contains(&x) {
            return Err(format!("{}: {x} doesn't fit in 16 bits", f.label));
        }
    }
    Ok(list)
}

fn rgb(v: &Value, f: &Field) -> Result<(u8, u8, u8), String> {
    let s = v.as_str().ok_or_else(|| format!("{}: give a colour as #rrggbb", f.label))?;
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return Err(format!("{}: give a colour as #rrggbb", f.label));
    }
    let x = u32::from_str_radix(h, 16).map_err(|_| format!("{}: give a colour as #rrggbb", f.label))?;
    Ok(((x >> 16) as u8, (x >> 8) as u8, x as u8))
}

fn text(v: &Value, f: &Field) -> Result<Vec<u8>, String> {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return Err(format!("{}: give text", f.label)),
    };
    // the games break lines with a carriage return, as Mac text does; text from a window, a file
    // or an assistant may come with \n or \r\n instead
    let s = if s.contains('\n') { s.replace("\r\n", "\r").replace('\n', "\r") } else { s };
    let b = macroman::encode(&s).ok_or_else(|| format!("{}: some characters can't be written in the games' Mac Roman text", f.label))?;
    // a Pascal string can hold a zero byte (some plug-ins' do); zero-terminated text can't
    let counted = matches!(f.kind, Some(Kind::PText(_) | Kind::Pstr));
    if !counted && b.contains(&0) {
        return Err(format!("{}: text can't hold a zero character", f.label));
    }
    if let Some(max) = f.max_len
        && b.len() > max
    {
        return Err(format!("{} holds {max} characters; this is {}", f.label, b.len()));
    }
    Ok(b)
}

/// The value as the field will read back.
fn normalize(f: &Field, kind: Kind, v: &Value) -> Result<Value, String> {
    let bytes = encode(f, kind, v, &vec![0; f.size])?;
    Ok(match kind {
        Kind::Int { size: 8, signed, .. } => {
            let raw = be(&bytes);
            json!(if signed { (raw as i64).to_string() } else { raw.to_string() })
        }
        Kind::Int { size, signed, .. } => json!(if signed { sign(be(&bytes), size as usize) } else { be(&bytes) as i64 }),
        Kind::Flag(_) => json!(be(&bytes) != 0),
        Kind::Bool => json!(bytes[0] != 0),
        Kind::OrFlags(8) => json!(format!("0x{:016X}", be(&bytes))),
        Kind::OrFlags(_) => json!(be(&bytes)),
        Kind::Bits { count, .. } => {
            let v = as_u64(v, &f.label)?;
            if count == 1 {
                json!(v == 1)
            } else if count > 32 {
                json!(format!("0x{v:0width$X}", width = (count as usize).div_ceil(4)))
            } else {
                json!(v)
            }
        }
        Kind::Rsid => json!(sign(be(&bytes), 2)),
        Kind::Point | Kind::Rect => json!(bytes.chunks(2).map(|c| sign(be(c), 2)).collect::<Vec<_>>()),
        Kind::Lcol => json!(format!("#{:06x}", be(&bytes) & 0xFF_FFFF)),
        Kind::Wcol => {
            let w = be(&bytes);
            let c = |s: u32| {
                let x = ((w >> s) & 31) as u32;
                (x << 3) | (x >> 2)
            };
            json!(format!("#{:02x}{:02x}{:02x}", c(10), c(5), c(0)))
        }
        Kind::Colr => json!(format!("#{:02x}{:02x}{:02x}", bytes[0], bytes[2], bytes[4])),
        Kind::CText(_) | Kind::PText(_) | Kind::Cstr | Kind::Pstr => json!(macroman::decode(&text(v, f)?)),
        Kind::Hex(_) => json!(hex_bytes(&bytes)),
        Kind::Fill(_) => Value::Null,
    })
}

/// The bytes that replace the field's `old` bytes.
fn encode(f: &Field, kind: Kind, v: &Value, old: &[u8]) -> Result<Vec<u8>, String> {
    let put = |x: u64, n: usize| -> Vec<u8> { (0..n).rev().map(|i| (x >> (8 * i)) as u8).collect() };
    Ok(match kind {
        Kind::Int { size, signed, .. } => {
            let n = size as usize;
            if n == 8 {
                let x = if signed { as_i64(v, &f.label)? as u64 } else { as_u64(v, &f.label)? };
                put(x, 8)
            } else {
                let x = if signed { as_i64(v, &f.label)? } else { as_u64(v, &f.label)? as i64 };
                in_range(f, x)?;
                put(x as u64, n)
            }
        }
        // a checkbox's word may hold something other than 1 for on (0x0100...): left as it is
        // unless it's switched
        Kind::Flag(n) => {
            let x = as_u64(v, &f.label)?;
            if x > 1 {
                return Err(format!("{} is on or off (true or false)", f.label));
            }
            if (x == 1) == (be(old) != 0) { old.to_vec() } else { put(x, n as usize) }
        }
        Kind::Bool => {
            let x = as_u64(v, &f.label)?;
            if x > 1 {
                return Err(format!("{} is on or off (true or false)", f.label));
            }
            if (x == 1) == (old.first().is_some_and(|&b| b != 0)) { old.to_vec() } else { vec![x as u8, *old.get(1).unwrap_or(&0)] }
        }
        Kind::OrFlags(n) => {
            let x = as_u64(v, &f.label)?;
            if n < 8 && x >> (8 * n as u32) != 0 {
                return Err(format!("{}: 0x{x:X} doesn't fit in {} bits", f.label, 8 * n));
            }
            put(x, n as usize)
        }
        Kind::Bits { count, .. } => {
            let [shift, _] = f.bits.unwrap_or([0, count]);
            let x = as_u64(v, &f.label)?;
            let mask = if count >= 64 { u64::MAX } else { (1u64 << count) - 1 };
            if x & !mask != 0 {
                return Err(format!("{} holds 0 to {mask}; {x} doesn't fit", f.label));
            }
            let word = be(old);
            let word = (word & !(mask << shift)) | (x << shift);
            put(word, old.len())
        }
        Kind::Rsid => {
            let x = as_i64(v, &f.label)?;
            in_range(f, x)?;
            put(x as u64, 2)
        }
        Kind::Point => ints(v, 2, f)?.iter().flat_map(|&x| put(x as u64, 2)).collect(),
        Kind::Rect => ints(v, 4, f)?.iter().flat_map(|&x| put(x as u64, 2)).collect(),
        Kind::Lcol => {
            let (r, g, b) = rgb(v, f)?;
            let top = be(old) & 0xFF00_0000;
            put(top | (r as u64) << 16 | (g as u64) << 8 | b as u64, 4)
        }
        Kind::Wcol => {
            let (r, g, b) = rgb(v, f)?;
            let top = be(old) & 0x8000;
            put(top | ((r as u64 >> 3) << 10) | ((g as u64 >> 3) << 5) | (b as u64 >> 3), 2)
        }
        Kind::Colr => {
            let (r, g, b) = rgb(v, f)?;
            [r, g, b].iter().flat_map(|&c| put(c as u64 * 257, 2)).collect()
        }
        Kind::CText(n) => {
            let mut b = text(v, f)?;
            b.resize(n, 0);
            b
        }
        Kind::PText(n) => {
            let t = text(v, f)?;
            let mut b = vec![t.len() as u8];
            b.extend_from_slice(&t);
            b.resize(n, 0);
            b
        }
        Kind::Cstr => {
            let mut b = text(v, f)?;
            b.push(0);
            b
        }
        Kind::Pstr => {
            let t = text(v, f)?;
            let mut b = vec![t.len() as u8];
            b.extend_from_slice(&t);
            b
        }
        Kind::Hex(n) => {
            let s = v.as_str().ok_or_else(|| format!("{}: give bytes as hex", f.label))?;
            let h: String = s.chars().filter(|c| !c.is_whitespace()).collect();
            if h.len() % 2 != 0 {
                return Err(format!("{}: give whole bytes, two hex digits each", f.label));
            }
            let b: Vec<u8> = (0..h.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&h[i..i + 2], 16))
                .collect::<Result<_, _>>()
                .map_err(|_| format!("{}: give bytes as hex", f.label))?;
            if let Some(n) = n
                && b.len() != n
            {
                return Err(format!("{} is {n} bytes; this is {}", f.label, b.len()));
            }
            b
        }
        Kind::Fill(_) => return Err(format!("{} can't be changed here", f.label)),
    })
}

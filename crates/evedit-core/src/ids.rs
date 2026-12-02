//! Resource IDs: which resource each field of a record names, the IDs each of Nova's types can
//! use, the resources Nova ties to another by numbering, and free IDs.
//!
//! A field names a resource in one of two ways, both from ResForge's templates:
//! - an ID field (`RSID`): `'wëap'`, or counted from a base, `'spïn' 3000` (a weapon's graphic
//!   0 is `spïn` 3000);
//! - a coded range among a number's options (`CASR`): `Govt Stellars: = 10000..10255 ~128 'gövt'`
//!   means 10000 names `gövt` 128, 10001 `gövt` 129, and so on. A range written high to low
//!   (`-128..-383 ~128 'flët'`) counts the other way: -128 is `flët` 128.
//!
//! Values a field names in its options (`None = -1`, `Any System = -1`) name nothing, and nor
//! does ResForge's `'STR ' 9100+99`, which is a string in one of Nova's `STR#` lists.

use crate::form::Field;
use crate::tmpl::{Node, Opt, Templates, parse_int};
use std::collections::HashMap;
use std::sync::OnceLock;

/// A coded range: values from `start` to `end` (either way) name `kind` IDs from `off`.
#[derive(Clone, Debug, PartialEq)]
pub struct Coded {
    pub start: i64,
    pub end: Option<i64>,
    pub off: i64,
    pub kind: Option<String>,
}

impl Coded {
    /// Reads an option's value: `128..2175 'sÿst'`, `10000..10255 ~128 'gövt'`, `1000.. ~128 'jünk'`.
    pub fn parse(value: &str) -> Option<Coded> {
        let (range, rest) = value.split_once("..")?;
        let start = parse_int(range)?;
        let rest = rest.trim_start();
        let num: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-' || *c == 'x' || *c == '$').collect();
        let end = if num.is_empty() { None } else { parse_int(&num) };
        let mut after = rest[num.len()..].trim();
        let mut off = start;
        if let Some(t) = after.strip_prefix('~') {
            let n: String = t.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
            off = parse_int(&n)?;
            after = t[n.len()..].trim();
        }
        let kind = after
            .strip_prefix('\'')
            .and_then(|t| t.split_once('\''))
            .map(|(k, _)| k.to_string())
            .filter(|k| k.chars().count() == 4);
        Some(Coded { start, end, off, kind })
    }

    /// Whether it counts down: written high to low, or open-ended from a negative start (`-1..`).
    fn down(&self) -> bool {
        match self.end {
            Some(e) => e < self.start,
            None => self.start < 0,
        }
    }

    /// The values it covers, low to high; an open end goes to the field's own limit.
    fn span(&self, lo: i64, hi: i64) -> (i64, i64) {
        let end = self.end.unwrap_or(if self.down() { lo } else { hi });
        (self.start.min(end), self.start.max(end))
    }

    pub fn contains(&self, v: i64, lo: i64, hi: i64) -> bool {
        let (a, b) = self.span(lo, hi);
        (a..=b).contains(&v)
    }

    /// The ID value `v` names.
    pub fn id(&self, v: i64) -> i64 {
        if self.down() { self.off + (self.start - v) } else { self.off + (v - self.start) }
    }

    /// The value that names `id`, if the range reaches it.
    pub fn value(&self, id: i64, lo: i64, hi: i64) -> Option<i64> {
        let v = if self.down() { self.start - (id - self.off) } else { self.start + (id - self.off) };
        self.contains(v, lo, hi).then_some(v)
    }

    /// The IDs it can name, low to high, if it has an end.
    fn ids(&self) -> Option<(i64, i64)> {
        let end = self.end?;
        let (a, b) = (self.id(self.start), self.id(end));
        Some((a.min(b), a.max(b)))
    }
}

fn limits(f: &Field) -> (i64, i64) {
    (f.min.unwrap_or(i32::MIN as i64), f.max.unwrap_or(i32::MAX as i64))
}

/// A single value an option names (`None = -1`), as opposed to a range.
pub fn option_value(o: &Opt) -> Option<i64> {
    if o.value.contains("..") { None } else { parse_int(&o.value) }
}

/// A value the field's options name (`None = -1`): it names no resource.
fn is_named_value(options: &[Opt], v: i64) -> bool {
    options.iter().any(|o| option_value(o) == Some(v))
}

/// The resource a field names, as (type, ID), if it names one.
pub fn names(f: &Field) -> Option<(String, i64)> {
    let v = f.value.as_i64()?;
    if is_named_value(&f.options, v) {
        return None;
    }
    if f.ty == "id" {
        // ResForge's 'STR ' 9100+99 is a string in an STR# list, not a resource
        let kind = f.reference.clone().filter(|k| k != "STR ")?;
        // -1 and 0 are "none" in most ID fields; IDs counted from a base start at the base
        return match f.reference_base {
            None if v < 128 => None,
            Some(_) if v < 0 => None,
            base => Some((kind, v + base.unwrap_or(0))),
        };
    }
    let (lo, hi) = limits(f);
    f.options
        .iter()
        .filter_map(|o| Coded::parse(&o.value))
        .find(|c| c.contains(v, lo, hi))
        .and_then(|c| Some((c.kind.clone()?, c.id(v))))
}

/// The value that makes `f` name `id` of the type it names now, the same way (the same coded
/// range); or why it can't.
pub fn value_for(f: &Field, id: i64) -> Result<i64, String> {
    let v = f.value.as_i64().ok_or("not a number")?;
    if f.ty == "id" {
        let nv = id - f.reference_base.unwrap_or(0);
        return match (f.min, f.max) {
            (Some(lo), Some(hi)) if !(lo..=hi).contains(&nv) => Err(format!("{} holds {lo} to {hi}", f.label)),
            _ => Ok(nv),
        };
    }
    let (lo, hi) = limits(f);
    let c = f
        .options
        .iter()
        .filter_map(|o| Coded::parse(&o.value))
        .find(|c| c.contains(v, lo, hi))
        .ok_or("names nothing")?;
    c.value(id, lo, hi).ok_or_else(|| {
        let (a, b) = c.ids().unwrap_or((c.off, c.off));
        format!("{} names {} {a} to {b} only", f.label, c.kind.as_deref().unwrap_or("IDs"))
    })
}

/// Limits the Nova Bible gives where no template's range does: outfit and mission descriptions
/// (`dësc` 3000-3511 and 4000-4999), nebula pictures (`PICT` 9500-9724, seven each), and the
/// descriptions it reserves (13999, 32760-32767).
const BIBLE: &[(&str, i64, i64)] = &[("oütf", 128, 639), ("mïsn", 128, 1127), ("nëbu", 128, 159), ("röid", 128, 143), ("dësc", 128, 32759)];

/// The IDs a Nova data type can use: the IDs every coded range naming it reaches (`gövt` 128 to
/// 383: "Govt Stellars" holds 256 of them), and the Nova Bible's limits. Others use 128 to 32767.
pub fn id_range(kind: &str) -> (i16, i16) {
    static RANGES: OnceLock<HashMap<String, (i64, i64)>> = OnceLock::new();
    let ranges = RANGES.get_or_init(|| {
        let mut out: HashMap<String, (i64, i64)> = HashMap::new();
        fn walk(nodes: &[Node], out: &mut HashMap<String, (i64, i64)>) {
            for n in nodes {
                match n {
                    Node::Options(opts) => {
                        for c in opts.iter().filter_map(|o| Coded::parse(&o.value)) {
                            let (Some(k), Some((a, b))) = (c.kind.clone(), c.ids()) else { continue };
                            // only Nova's own data types: a STR# range is one list's, not the type's
                            if !evfiles::nova::DATA_TYPES.iter().any(|(t, _)| *t == k) || a < 128 {
                                continue;
                            }
                            let e = out.entry(k).or_insert((a, b));
                            *e = (e.0.max(a), e.1.min(b));
                        }
                    }
                    Node::Repeat { body, .. } | Node::List { body, .. } => walk(body, out),
                    Node::Keyed(sections) => sections.iter().for_each(|s| walk(&s.body, out)),
                    _ => {}
                }
            }
        }
        let t = Templates::nova();
        for name in t.names() {
            if let Some(tree) = t.tree(name) {
                walk(tree, &mut out);
            }
        }
        for (k, a, b) in BIBLE {
            let e = out.entry(k.to_string()).or_insert((*a, *b));
            *e = (e.0.max(*a), e.1.min(*b));
        }
        out
    });
    match ranges.get(kind) {
        Some(&(a, b)) if a <= b => (a.clamp(-32768, 32767) as i16, b.clamp(-32768, 32767) as i16),
        _ => (128, 32767),
    }
}

/// Resources Nova ties to another by numbering (docs/plugin-format.md in EVN-Native, from
/// ResForge's templates): (type, the tied type, its ID less the first's, what it is).
pub const LINKED: &[(&str, &str, i16, &str)] = &[
    ("shïp", "shän", 0, "graphics"),
    ("shïp", "PICT", 2872, "target picture"),
    ("shïp", "PICT", 4872, "shipyard picture"),
    ("shïp", "dësc", 12872, "shipyard text"),
    ("shïp", "dësc", 13872, "text when hired as an escort"),
    ("oütf", "PICT", 5872, "outfitter picture"),
    ("oütf", "dësc", 2872, "outfitter text"),
    ("mïsn", "dësc", 3872, "offer text"),
    ("spöb", "dësc", 0, "spaceport text"),
    ("spöb", "dësc", 9872, "bar text"),
    ("gövt", "STR#", 6872, "ship greetings"),
];

/// The resources tied to `kind id` by numbering: (type, ID, what it is).
pub fn linked(kind: &str, id: i16) -> Vec<(&'static str, i16, &'static str)> {
    LINKED
        .iter()
        .filter(|(k, ..)| *k == kind)
        .filter_map(|(_, t, off, what)| id.checked_add(*off).map(|i| (*t, i, *what)))
        .collect()
}

/// The resources `kind id` is tied to by numbering, the other way: a `dësc` 13000 is ship 128's.
pub fn owners(kind: &str, id: i16) -> Vec<(&'static str, i16)> {
    LINKED
        .iter()
        .filter(|(_, t, ..)| *t == kind)
        .filter_map(|(k, _, off, _)| id.checked_sub(*off).map(|i| (*k, i)))
        .filter(|(k, i)| {
            let (lo, hi) = id_range(k);
            (lo..=hi).contains(i)
        })
        .collect()
}

/// Sprite types: a field naming a `rlëD` can mean a `rlë8` or, failing both, a `PICT`.
pub fn same_sprite(field_kind: &str, kind: &str) -> bool {
    field_kind == kind || matches!(field_kind, "rlëD" | "rlë8") && matches!(kind, "rlëD" | "rlë8")
}

/// The first `count` IDs of `kind`, from `from` (or the type's first) up, that `taken` says are
/// free, with the resources tied to each free too.
pub fn free(kind: &str, count: usize, from: Option<i16>, taken: impl Fn(&str, i16) -> bool) -> Vec<i16> {
    let (lo, hi) = id_range(kind);
    let start = from.unwrap_or(lo).clamp(lo, hi);
    (start..=hi)
        .filter(|&id| !taken(kind, id) && linked(kind, id).iter().all(|(t, i, _)| !taken(t, *i)))
        .take(count)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coded_ranges() {
        let c = Coded::parse("10000..10255 ~128 'gövt'").unwrap();
        assert_eq!((c.id(10000), c.id(10255), c.kind.as_deref()), (128, 383, Some("gövt")));
        assert_eq!(c.value(130, -32768, 32767), Some(10002));
        assert_eq!(c.value(400, -32768, 32767), None, "past the range's end");

        let f = Coded::parse("-128..-383 ~128 'flët'").unwrap();
        assert_eq!((f.id(-128), f.id(-129)), (128, 129));
        assert_eq!(f.value(200, -32768, 32767), Some(-200));

        let s = Coded::parse("128..2175 'spöb'").unwrap();
        assert_eq!((s.id(300), s.value(300, -32768, 32767)), (300, Some(300)));

        let j = Coded::parse("1000.. ~128 'jünk'").unwrap();
        assert!(j.contains(1005, -32768, 32767));
        assert_eq!(j.id(1005), 133);

        let p = Coded::parse("-1.. ~1").unwrap();
        assert!(p.contains(-50, -32768, 32767) && !p.contains(0, -32768, 32767));
        assert_eq!((p.id(-50), p.kind), (50, None));
    }

    #[test]
    fn ranges_of_types() {
        assert_eq!(id_range("gövt"), (128, 383));
        assert_eq!(id_range("shïp"), (128, 895));
        assert_eq!(id_range("bööm"), (128, 191));
        assert_eq!(id_range("sÿst"), (128, 2175));
        assert_eq!(id_range("rlëD"), (128, 32767));
        assert_eq!(id_range("oütf"), (128, 639));
        assert_eq!(id_range("mïsn"), (128, 1127));
    }

    #[test]
    fn free_skips_taken_and_tied() {
        // ship 128 is taken; ship 129's target picture is someone else's
        let taken = |k: &str, id: i16| (k, id) == ("shïp", 128) || (k, id) == ("PICT", 3001);
        assert_eq!(free("shïp", 2, None, taken), [130, 131]);
        assert_eq!(free("gövt", 1, Some(383), |_, _| false), [383]);
        assert!(free("gövt", 1, Some(383), |_, i| i == 383).is_empty());
        assert_eq!(owners("dësc", 13000), [("shïp", 128)]);
    }
}

//! Making plug-ins: a new plug-in or TC built on a base game, new records from a type's table,
//! and deleting and renumbering with what names them fixed.
//!
//! - A **base** is a game's data that plug-ins build on: EV Nova's `Nova Files`, or a TC's (EV
//!   Override for Nova, EV Classic for Nova, or another the player has), as a folder or a zip.
//!   New IDs are picked free of it, and new records can start from its own.
//! - A **new plug-in** is an `.evn` (or `.evo`, `.ev`, or a TC's own extension) with one empty
//!   `.rez`, for the base's game. A **new TC** is a zip with its own `Nova Files`, `tc.json` and
//!   `plugin.json`: empty, or the base's data (with its movies, music and fonts) copied in to
//!   change.
//! - A **new record** is its type's size, each field at its default: an ID field that names
//!   nothing (-1), a number with a "none" option at that option, everything else 0. Or it starts
//!   as a copy of another (`like`), with the resources tied to it by numbering (a ship's `shän`,
//!   pictures and descriptions).
//! - **Renumbering** moves a resource and those tied to it, and changes every field in the file
//!   that names them, in the way that field names them; when one can't hold the new ID, nothing
//!   changes. **Deleting** says what still names what's gone.

use crate::convert::clean;
use crate::doc::{Change, Document, Format, Part, ResRef, Step};
use crate::form::{self, Field};
use crate::ids;
use crate::sprite::{hd_path, is_sprite};
use crate::types::{self, Layout};
use evfiles::{OsType, Resource, ResourceFile, evn, macroman, rez};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

// --- the base game -------------------------------------------------------------------------------

/// A game's data that plug-ins build on.
pub struct Base {
    pub path: PathBuf,
    /// The game a plug-in for it names in its `plugin.json`.
    pub game: String,
    /// The extension its plug-ins use: `evn`, `evo`, `ev`, or a TC's from its `tc.json`.
    pub extension: Option<String>,
    /// Its `.rez` files, in the order the game reads them.
    pub files: Vec<(String, ResourceFile)>,
    /// The other files beside them (its intro movie, music, fonts), which a TC made from it
    /// takes too: from a folder, where they are; from a zip, their bytes.
    others: Vec<(String, Other)>,
    /// Where each type and ID is: the last file that has it, which is the one the game uses.
    index: HashMap<(OsType, i16), (usize, usize)>,
}

#[derive(Debug, Serialize)]
pub struct BaseSummary {
    pub path: String,
    pub game: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extension: Option<String>,
    pub files: Vec<String>,
    pub resources: usize,
    /// How many of each type.
    pub types: BTreeMap<String, usize>,
}

enum Other {
    Path(PathBuf),
    Bytes(Vec<u8>),
}

/// An entry of `dir` named `name`, any case.
fn child(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
    })
}

fn is_rez_name(name: &str) -> bool {
    name.to_lowercase().ends_with(".rez")
}

fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

impl Base {
    /// Reads a base: a `Nova Files` folder, a folder holding one (a TC's), or a TC's zip.
    pub fn load(path: &Path) -> Result<Base, String> {
        let shown = path.display().to_string();
        let mut rez: Vec<(String, Vec<u8>)> = Vec::new();
        let mut others: Vec<(String, Other)> = Vec::new();
        let mut tc_json: Option<Value> = None;
        let named: String;
        if path.is_dir() {
            let data = child(path, "Nova Files").filter(|p| p.is_dir()).unwrap_or_else(|| path.to_path_buf());
            for p in std::fs::read_dir(&data).map_err(|e| format!("{shown}: {e}"))?.flatten().map(|e| e.path()) {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if !p.is_file() || name.starts_with('.') {
                    continue;
                }
                if is_rez_name(&name) {
                    rez.push((name, std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?));
                } else {
                    others.push((name, Other::Path(p)));
                }
            }
            // a TC names itself in tc.json beside its Nova Files
            let top = if data == path { path.parent().unwrap_or(path) } else { path };
            tc_json = child(top, "tc.json").and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok());
            let folder = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            named = if folder(path).eq_ignore_ascii_case("Nova Files") { path.parent().map(folder).unwrap_or_default() } else { folder(path) };
        } else {
            let bytes = std::fs::read(path).map_err(|e| format!("{shown}: {e}"))?;
            let zip = evfiles::unpack::read_zip(&bytes, 2 << 30).map_err(|e| format!("{shown}: not a folder or a zip of a game's data ({e})"))?;
            for f in zip.files {
                let name = base_name(&f.path).to_string();
                let in_data = f.path.to_lowercase().split('/').any(|d| d == "nova files");
                if is_rez_name(&name) {
                    rez.push((name, f.file.data));
                } else if name.eq_ignore_ascii_case("tc.json") {
                    tc_json = serde_json::from_slice(&f.file.data).ok();
                } else if in_data && !name.starts_with('.') {
                    others.push((name, Other::Bytes(f.file.data)));
                }
            }
            named = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }
        // the game reads a folder's files sorted by name, as Windows lists them
        rez.sort_by_key(|(n, _)| n.to_lowercase());
        if rez.is_empty() {
            return Err(format!("{shown}: no game data here. Give a Nova Files folder (with its .rez files), or a TC's folder or zip."));
        }
        let mut files = Vec::new();
        for (name, bytes) in rez {
            let (rf, _) = rez::read_repairing(&bytes).map_err(|e| format!("{name}: {e}"))?;
            files.push((name, rf));
        }
        let starts = |p: &str| files.iter().any(|(n, _)| n.to_lowercase().starts_with(p));
        let tc_text = |k: &str| tc_json.as_ref().and_then(|t| t.get(k)).and_then(Value::as_str).map(String::from);
        // a TC's tc.json says what it is (EV Override for Nova's plug-ins are EV Override's);
        // else the games' own data files do, else the folder's name
        let known = |ext: &str| match ext {
            "evn" => Some("EV Nova"),
            "evo" => Some("EV Override"),
            "ev" => Some("Escape Velocity"),
            _ => None,
        };
        let (game, extension) = if let Some(ext) = tc_text("extension").map(|e| e.trim_start_matches('.').to_lowercase()) {
            (known(&ext).map(String::from).or(tc_text("name")).unwrap_or(named), Some(ext))
        } else if starts("nova data") {
            ("EV Nova".to_string(), Some("evn".to_string()))
        } else if starts("override data") {
            ("EV Override".into(), Some("evo".into()))
        } else if starts("ev data") {
            ("Escape Velocity".into(), Some("ev".into()))
        } else {
            (tc_text("name").unwrap_or(named), None)
        };
        let mut index = HashMap::new();
        for (f, (_, rf)) in files.iter().enumerate() {
            for (i, r) in rf.resources.iter().enumerate() {
                index.insert((r.kind, r.id), (f, i));
            }
        }
        others.sort_by_key(|(n, _)| n.to_lowercase());
        Ok(Base { path: path.to_path_buf(), game, extension, files, others, index })
    }

    pub fn has(&self, kind: &str, id: i16) -> bool {
        OsType::parse(kind).is_some_and(|t| self.index.contains_key(&(t, id)))
    }

    /// The resource the game uses for `kind id`.
    pub fn get(&self, kind: &str, id: i16) -> Option<&Resource> {
        let (f, i) = self.index.get(&(OsType::parse(kind)?, id))?;
        Some(&self.files[*f].1.resources[*i])
    }

    /// The other files in its `Nova Files`, by name: movies, music, fonts.
    pub fn other_files(&self) -> Result<Vec<(String, Vec<u8>)>, String> {
        self.others
            .iter()
            .map(|(n, o)| match o {
                Other::Path(p) => std::fs::read(p).map(|d| (n.clone(), d)).map_err(|e| format!("{}: {e}", p.display())),
                Other::Bytes(b) => Ok((n.clone(), b.clone())),
            })
            .collect()
    }

    pub fn summary(&self) -> BaseSummary {
        let mut types = BTreeMap::new();
        for (t, _) in self.index.keys() {
            *types.entry(t.text()).or_insert(0) += 1;
        }
        BaseSummary {
            path: self.path.display().to_string(),
            game: self.game.clone(),
            extension: self.extension.clone(),
            files: self.files.iter().map(|(n, _)| n.clone()).chain(self.others.iter().map(|(n, _)| n.clone())).collect(),
            resources: self.index.len(),
            types,
        }
    }
}

// --- new plug-ins and TCs ------------------------------------------------------------------------

/// What a new plug-in is.
#[derive(Clone, Debug, Default)]
pub struct NewPlugin {
    pub name: String,
    pub author: Option<String>,
    /// The game it's for; else the base's, else EV Nova.
    pub game: Option<String>,
    /// A total conversion: a game of its own, with its own `Nova Files`. With a base, it starts as
    /// a copy of the base's data.
    pub tc: bool,
    /// A TC's extension for its plug-ins, in its `tc.json`; else from its name's initials.
    pub extension: Option<String>,
}

/// A TC's extension from its name: its words' initials ("Frozen Heart": `fh`), or a one-word
/// name's first four letters.
fn extension_for(name: &str) -> String {
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    match words.as_slice() {
        [] => "tc".into(),
        [one] => one.chars().take(4).collect(),
        many => many.iter().filter_map(|w| w.chars().next()).collect(),
    }
}

impl Document {
    /// Makes a new plug-in or TC at `path` (an EVN-Native zip), writes it, and opens it.
    pub fn create(path: &Path, how: NewPlugin, base: Option<&Base>) -> Result<Document, String> {
        let name = how.name.trim().to_string();
        if name.is_empty() {
            return Err("give the plug-in a name".into());
        }
        let author = how.author.clone().filter(|a| !a.trim().is_empty());
        let mut doc = Document::blank(path, Format::Native);
        let mut entries = Vec::new();
        let plugin = if how.tc {
            let files: Vec<(String, ResourceFile)> = match base {
                Some(b) => b.files.iter().map(|(n, rf)| (format!("Nova Files/{n}"), rf.clone())).collect(),
                None => vec![(format!("Nova Files/{} Data.rez", clean(&name)), ResourceFile::default())],
            };
            let extension = how.extension.clone().filter(|e| !e.trim().is_empty()).unwrap_or_else(|| extension_for(&name));
            let tc_json = json!({ "format": 1, "name": name, "version": "0.1", "extension": extension.trim_start_matches('.') });
            entries.push(evn::Entry { path: "tc.json".into(), data: serde_json::to_vec_pretty(&tc_json).map_err(|e| e.to_string())? });
            for (i, (n, rf)) in files.into_iter().enumerate() {
                entries.push(evn::Entry { path: n.clone(), data: Vec::new() });
                doc.parts.push(Part::new(n, rf, Some(i + 1)));
            }
            // its movies, music and fonts, as the base has them
            let others = match base {
                Some(b) => b.other_files()?,
                None => Vec::new(),
            };
            let other_names: Vec<String> = others.iter().map(|(n, _)| format!("Nova Files/{n}")).collect();
            for (n, data) in others {
                entries.push(evn::Entry { path: format!("Nova Files/{n}"), data });
            }
            evn::PluginJson {
                format: evn::FORMAT,
                name: name.clone(),
                author,
                // a TC is a game of its own: its plug-ins name it
                game: name.clone(),
                category: "Total Conversions".into(),
                tc: true,
                files: doc.parts.iter().map(|p| p.name.clone()).chain(other_names).collect(),
                ..Default::default()
            }
        } else {
            let file = format!("{}.rez", clean(&name));
            entries.push(evn::Entry { path: file.clone(), data: Vec::new() });
            doc.parts.push(Part::new(file.clone(), ResourceFile::default(), Some(0)));
            evn::PluginJson {
                format: evn::FORMAT,
                name,
                author,
                game: how.game.clone().filter(|g| !g.trim().is_empty()).or_else(|| base.map(|b| b.game.clone())).unwrap_or_else(|| "EV Nova".into()),
                category: "Plugins".into(),
                files: vec![file],
                ..Default::default()
            }
        };
        doc.plugin = Some(plugin);
        doc.entries = entries;
        doc.write_to(path)?;
        Ok(doc)
    }
}

// --- new records ---------------------------------------------------------------------------------

/// A field's default in a new record: -1 for an ID field naming nothing, or for a number whose
/// options name -1 (None, Any, Doesn't Use Ammo); else it stays 0.
fn default_value(f: &Field) -> Option<i64> {
    let none = f.options.iter().any(|o| ids::option_value(o) == Some(-1));
    match f.ty {
        "id" if none || f.options.is_empty() => Some(-1),
        "int" if none => Some(-1),
        _ => None,
    }
}

/// A new record of `kind`: its type's size, each field at its default.
pub fn blank_record(kind: &str, id: i16) -> Result<Vec<u8>, String> {
    let size = evfiles::nova::DATA_TYPES.iter().find(|(t, _)| *t == kind).map(|(_, s)| *s);
    let mut data = match (kind, size) {
        // the text, then its picture (none), movie (none) and flags
        ("dësc", _) => [&[0u8, 0xFF, 0xFF][..], &[0u8; 34]].concat(),
        (_, Some(n)) if n > 0 => vec![0; n],
        ("STR#", _) => vec![0, 0],
        ("STR ", _) => vec![0],
        _ => return Err(format!("EV Edit can't make a blank {kind}: start from one (like), copy one in, or use Spin Art for a ship's frames")),
    };
    if let Some(tree) = types::tree(Layout::Nova, kind) {
        // a field set to -1 can open another keyed section: go again until nothing changes
        for _ in 0..4 {
            let form = form::read(tree, &data, id);
            let mut changed = false;
            for f in &form.fields {
                if f.readonly || f.keyed || f.bits.is_some() {
                    continue;
                }
                if let Some(want) = default_value(f)
                    && f.value.as_i64() != Some(want)
                {
                    data = form::write(tree, &data, id, &f.key, &json!(want))?;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }
    Ok(data)
}

/// A type's name in words, from its line in the type table: `shïp` is "ship".
fn noun(kind: &str) -> String {
    types::about(kind)
        .and_then(|a| a.split(':').next())
        .map(|a| a.trim_start_matches("a ").trim_start_matches("an ").to_string())
        .unwrap_or_else(|| kind.to_string())
}

/// What adding a resource did.
#[derive(Debug, Serialize)]
pub struct Added {
    pub at: ResRef,
    #[serde(rename = "type")]
    pub kind: String,
    pub id: i16,
    /// Each resource added: the new one, then those tied to it that came with it.
    pub resources: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// What renumbering did.
#[derive(Debug, Serialize)]
pub struct Renumbered {
    /// Each resource moved: "shïp 128 → 200".
    pub moved: Vec<String>,
    /// Each field changed to name the new IDs: "mïsn 130 Special Ship: shïp 200".
    pub fixed: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// What deleting did.
#[derive(Debug, Serialize)]
pub struct Deleted {
    pub removed: Vec<String>,
    /// Fields in this file that still name what's gone.
    pub named_by: Vec<Naming>,
}

/// A field naming a resource.
#[derive(Clone, Debug, Serialize)]
pub struct Naming {
    pub part: usize,
    pub index: usize,
    #[serde(rename = "type")]
    pub kind: String,
    pub id: i16,
    pub name: String,
    pub field: String,
    pub key: String,
    /// What it names: "gövt 128".
    pub names: String,
}

impl Document {
    /// The first `count` IDs of `kind` free in this file and in its base, with the resources tied
    /// to each (a ship's `shän`, pictures and descriptions) free too.
    pub fn free_ids(&self, kind: &str, count: usize, from: Option<i16>, base: Option<&Base>) -> Vec<i16> {
        let taken = |k: &str, id: i16| self.find_last(k, id).is_some() || base.is_some_and(|b| b.has(k, id));
        ids::free(kind, count, from, taken)
    }

    pub(crate) fn need_nova(&self) -> Result<(), String> {
        match self.layout {
            Layout::Nova => Ok(()),
            l => Err(format!(
                "this works in Nova's layouts only, and this file's records are {}'s: save it as an EVN-Native plug-in (.{}) first, which ports it onto Nova",
                l.name(),
                if l == Layout::Override { "evo" } else { "ev" }
            )),
        }
    }

    /// Adds a new `kind`: at `id` (else the first free one), named `name`, blank or a copy of
    /// `like` (this file's, else the base's) with the resources tied to it. One undoable step.
    pub fn add_resource(&mut self, kind: &str, id: Option<i16>, name: Option<&str>, like: Option<i16>, base: Option<&Base>) -> Result<Added, String> {
        self.need_nova()?;
        let t = OsType::parse(kind).ok_or_else(|| format!("{kind:?} isn't a resource type (four characters)"))?;
        let mut notes = Vec::new();
        let id = match id {
            Some(id) => {
                if self.find_last(kind, id).is_some() {
                    return Err(format!("this file already has {kind} {id}"));
                }
                if let Some(r) = base.and_then(|b| b.get(kind, id)) {
                    notes.push(format!("{kind} {id} replaces {}'s \"{}\"", base.unwrap().game, r.name_text()));
                }
                id
            }
            None => *self.free_ids(kind, 1, None, base).first().ok_or_else(|| {
                let (lo, hi) = ids::id_range(kind);
                format!("no free {kind} IDs left ({lo} to {hi})")
            })?,
        };
        let source = |k: &str, i: i16| -> Option<Resource> {
            self.find_last(k, i).and_then(|at| self.res(at).ok().cloned()).or_else(|| base.and_then(|b| b.get(k, i)).cloned())
        };
        let mut adds: Vec<Resource> = Vec::new();
        match like {
            Some(l) => {
                let from = source(kind, l).ok_or_else(|| format!("no {kind} {l} here or in the base game to start from"))?;
                let mut r = from.clone();
                r.id = id;
                if let Some(n) = name {
                    r.name = macroman::encode(n).ok_or("the name has characters Mac Roman can't hold")?;
                }
                adds.push(r);
                for (lt, lid, what) in ids::linked(kind, l) {
                    let Some(src) = source(lt, lid) else { continue };
                    let Some(to) = (id as i32 + (lid as i32 - l as i32)).try_into().ok() else { continue };
                    if self.find_last(lt, to).is_some() {
                        notes.push(format!("{lt} {to} ({what}) is already here: kept as it is"));
                        continue;
                    }
                    let mut r = src.clone();
                    r.id = to;
                    adds.push(r);
                }
            }
            None => {
                let mut r = Resource::new(t, id, "", blank_record(kind, id)?);
                let n = name.map(String::from).unwrap_or_else(|| format!("New {}", noun(kind)));
                r.name = macroman::encode(&n).ok_or("the name has characters Mac Roman can't hold")?;
                adds.push(r);
                if kind == "shïp" && self.find_last("shän", id).is_none() {
                    notes.push(format!("Nova draws a ship with its shän {id}: Spin Art makes it from a picture"));
                }
            }
        }
        // beside the resource it belongs to, if this file has it (a dësc beside its ship)
        let mut near: Vec<(&str, i16)> = vec![(kind, id)];
        near.extend(ids::owners(kind, id));
        let part = self.home_part(&near);
        let resources: Vec<String> = adds.iter().map(|r| format!("{} {}", r.kind.text(), r.id)).collect();
        let changes: Vec<Change> = adds.into_iter().map(|res| Change::Add { part, res }).collect();
        for c in &changes {
            self.apply(c, true);
        }
        self.push(Step { label: format!("adding {kind} {id}"), changes });
        let at = self.find_last(kind, id).ok_or("added, but not found")?;
        Ok(Added { at, kind: kind.into(), id, resources, notes })
    }

    /// Whether a field naming `field_kind v` means `kind v`: the same type, the other sprite type,
    /// or a PICT where no sprite has that ID (Nova falls back to a PICT sheet).
    fn means(&self, field_kind: &str, v: i16, kind: &str, base: Option<&Base>) -> bool {
        if ids::same_sprite(field_kind, kind) {
            return true;
        }
        matches!(field_kind, "rlëD" | "rlë8")
            && kind == "PICT"
            && ["rlëD", "rlë8"].iter().all(|s| self.find_last(s, v).is_none() && !base.is_some_and(|b| b.has(s, v)))
    }

    /// Every field in this file that names one of `targets`.
    pub fn references(&self, targets: &[(String, i16)], base: Option<&Base>) -> Vec<Naming> {
        let mut out = Vec::new();
        if self.layout != Layout::Nova {
            return out;
        }
        for (p, part) in self.parts.iter().enumerate() {
            for (i, r) in part.resources.resources.iter().enumerate() {
                let rk = r.kind.text();
                let Some(tree) = types::tree(self.layout, &rk) else { continue };
                for f in form::read(tree, &r.data, r.id).fields {
                    let Some((fk, v)) = ids::names(&f) else { continue };
                    let Ok(v) = i16::try_from(v) else { continue };
                    for (tk, tid) in targets {
                        if *tid == v && self.means(&fk, v, tk, base) {
                            out.push(Naming {
                                part: p,
                                index: i,
                                kind: rk.clone(),
                                id: r.id,
                                name: r.name_text(),
                                field: f.label.clone(),
                                key: f.key.clone(),
                                names: format!("{tk} {v}"),
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// The resources a change to `at` takes with it: itself, then those tied to it by numbering
    /// that this file has.
    fn with_linked(&self, at: ResRef, linked: bool) -> Result<Vec<(ResRef, String, i16)>, String> {
        let r = self.res(at)?;
        let (kind, id) = (r.kind.text(), r.id);
        let mut out = vec![(at, kind.clone(), id)];
        if linked {
            for (t, i, _) in ids::linked(&kind, id) {
                if let Some(a) = self.find_last(t, i)
                    && !out.iter().any(|(x, ..)| *x == a)
                {
                    out.push((a, t.to_string(), i));
                }
            }
        }
        Ok(out)
    }

    /// Deletes a resource, and with `linked` those tied to it by numbering (a ship's `shän`,
    /// pictures and descriptions), and their HD frames. Says what in this file still names them.
    /// One undoable step.
    pub fn delete(&mut self, at: ResRef, linked: bool, base: Option<&Base>) -> Result<Deleted, String> {
        let mut gone = self.with_linked(at, linked)?;
        let targets: Vec<(String, i16)> = gone.iter().map(|(_, k, i)| (k.clone(), *i)).collect();
        let named_by: Vec<Naming> = self
            .references(&targets, base)
            .into_iter()
            .filter(|n| !gone.iter().any(|(a, ..)| (a.part, a.index) == (n.part, n.index)))
            .collect();
        // from the end of each part, so each index still holds as the ones before it go
        gone.sort_by_key(|(a, ..)| std::cmp::Reverse((a.part, a.index)));
        let mut changes = Vec::new();
        for (a, k, i) in &gone {
            changes.push(Change::Remove { part: a.part, index: a.index, res: self.res(*a)?.clone() });
            if is_sprite(k) && self.format == Format::Native {
                for s in 2..=4 {
                    let p = hd_path(k, *i, s);
                    if let Some(d) = self.entry(&p) {
                        changes.push(Change::Entry { path: p, before: Some(d.to_vec()), after: None });
                    }
                }
            }
        }
        for c in &changes {
            self.apply(c, true);
        }
        let (kind, id) = (targets[0].0.clone(), targets[0].1);
        self.push(Step { label: format!("deleting {kind} {id}"), changes });
        Ok(Deleted { removed: targets.iter().map(|(k, i)| format!("{k} {i}")).collect(), named_by })
    }

    /// Gives a resource the ID `to`, with `linked` those tied to it too (a ship's `shän` moves to
    /// the same ID, its pictures and descriptions by the same step), and changes every field in
    /// this file that names them. Nothing changes if a field can't name the new ID, or this file
    /// already has it. One undoable step.
    pub fn renumber(&mut self, at: ResRef, to: i16, linked: bool, base: Option<&Base>) -> Result<Renumbered, String> {
        self.need_nova()?;
        let movers = self.with_linked(at, linked)?;
        let (kind, from) = (movers[0].1.clone(), movers[0].2);
        if to == from {
            return Err(format!("it's {kind} {to} already"));
        }
        let (lo, hi) = ids::id_range(&kind);
        if !(lo..=hi).contains(&to) {
            return Err(format!("{kind} IDs run {lo} to {hi}"));
        }
        let step = to as i32 - from as i32;
        let mut moves: Vec<(ResRef, String, i16, i16)> = Vec::new();
        let mut notes = Vec::new();
        for (a, k, i) in &movers {
            let n = i16::try_from(*i as i32 + step).map_err(|_| format!("{k} {i} would move past 32767"))?;
            moves.push((*a, k.clone(), *i, n));
        }
        for (_, k, old, new) in &moves {
            if let Some(here) = self.find_last(k, *new)
                && !moves.iter().any(|(m, ..)| *m == here)
            {
                return Err(format!("this file already has {k} {new}"));
            }
            if let Some(b) = base {
                if let Some(r) = b.get(k, *new) {
                    notes.push(format!("{k} {new} replaces {}'s \"{}\"", b.game, r.name_text()));
                }
                if b.has(k, *old) {
                    notes.push(format!("{} has its own {k} {old}: with this one moved, the game's shows again", b.game));
                }
            }
        }

        // every field naming one of them, rewritten the way it names it
        let mut fixed = Vec::new();
        let mut problems = Vec::new();
        let mut changes = Vec::new();
        for (p, part) in self.parts.iter().enumerate() {
            for (i, r) in part.resources.resources.iter().enumerate() {
                let rk = r.kind.text();
                let Some(tree) = types::tree(self.layout, &rk) else { continue };
                let mut data = r.data.clone();
                for f in form::read(tree, &r.data, r.id).fields {
                    let Some((fk, v)) = ids::names(&f) else { continue };
                    let Ok(v) = i16::try_from(v) else { continue };
                    let Some((_, mk, _, new)) = moves.iter().find(|(_, mk, old, _)| *old == v && self.means(&fk, v, mk, base)) else { continue };
                    match ids::value_for(&f, *new as i64) {
                        Ok(nv) => {
                            data = form::write(tree, &data, r.id, &f.key, &json!(nv))?;
                            fixed.push(format!("{rk} {} {}: {mk} {new}", r.id, f.label));
                        }
                        Err(e) => problems.push(format!("{rk} {} ({}): {e}", r.id, r.name_text())),
                    }
                }
                if data != r.data {
                    changes.push(Change::Data { at: ResRef { part: p, index: i }, before: r.data.clone(), after: data });
                }
            }
        }
        if !problems.is_empty() {
            return Err(format!("{kind} {to} can't be named everywhere {kind} {from} is, so nothing changed. {}", problems.join("; ")));
        }
        for (a, k, old, new) in &moves {
            changes.push(Change::Id { at: *a, before: *old, after: *new });
            if is_sprite(k) && self.format == Format::Native {
                for s in 2..=4 {
                    let (po, pn) = (hd_path(k, *old, s), hd_path(k, *new, s));
                    if let Some(d) = self.entry(&po) {
                        changes.push(Change::Entry { path: po, before: Some(d.to_vec()), after: None });
                        changes.push(Change::Entry { path: pn.clone(), before: self.entry(&pn).map(<[u8]>::to_vec), after: Some(d.to_vec()) });
                    }
                }
            }
        }
        for c in &changes {
            self.apply(c, true);
        }
        self.push(Step { label: format!("renumbering {kind} {from} to {to}"), changes });
        Ok(Renumbered { moved: moves.iter().map(|(_, k, o, n)| format!("{k} {o} → {n}")).collect(), fixed, notes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_from_names() {
        assert_eq!(extension_for("Frozen Heart"), "fh");
        assert_eq!(extension_for("Ares"), "ares");
        assert_eq!(extension_for("Starbridge"), "star");
        assert_eq!(extension_for("!!"), "tc");
    }

    #[test]
    fn blank_records_name_nothing() {
        let d = blank_record("shïp", 128).unwrap();
        assert_eq!(d.len(), 1860);
        let form = form::read(types::tree(Layout::Nova, "shïp").unwrap(), &d, 128);
        let names: Vec<_> = form.fields.iter().filter_map(ids::names).collect();
        assert!(names.is_empty(), "a blank ship names nothing: {names:?}");
        assert_eq!(blank_record("dësc", 128).unwrap().len(), 37);
        assert!(blank_record("rlëD", 128).is_err());
        assert_eq!(noun("shïp"), "ship");
        assert_eq!(noun("oütf"), "outfit");
    }
}

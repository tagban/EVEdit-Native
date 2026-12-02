//! An open plug-in file: its resources, the edits made to them (each one undoable), and saving it
//! in the form it came in.

use crate::form::{self, Form};
use crate::types::{self, Layout};
use evfiles::plugin::Game;
use evfiles::{MacFile, OsType, ResourceFile, applefile, binhex, evn, fork, macbinary, macroman, rez};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The forms a plug-in comes in. A file is saved in the form it was opened in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Format {
    /// EV Nova's Windows `.rez`.
    Rez,
    /// EVN-Native's `.evn`, `.evo` or `.ev`: a zip of `.rez` files with `plugin.json`.
    Native,
    /// A Mac file's own resource fork (on macOS).
    MacFork,
    MacBinary,
    BinHex,
    /// An AppleDouble file (`._Name`): a Mac file's resource fork, as zips and other systems keep it.
    AppleDouble,
    /// A resource fork kept as a file's data (`.rsrc`).
    ResourceFile,
}

impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Format::Rez => "EV Nova .rez",
            Format::Native => "EVN-Native plug-in",
            Format::MacFork => "Mac resource fork",
            Format::MacBinary => "MacBinary",
            Format::BinHex => "BinHex",
            Format::AppleDouble => "AppleDouble",
            Format::ResourceFile => "resource file",
        }
    }
}

/// One set of resources in the file. An `.evn` can hold several `.rez` files; other files hold one.
pub struct Part {
    pub name: String,
    pub resources: ResourceFile,
    /// Its entry in an `.evn`.
    entry: Option<usize>,
}

impl Part {
    pub(crate) fn new(name: String, resources: ResourceFile, entry: Option<usize>) -> Part {
        Part { name, resources, entry }
    }
}

/// A resource in a document: which part, and where in that part's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResRef {
    pub part: usize,
    pub index: usize,
}

#[derive(Clone, Debug)]
pub(crate) enum Change {
    Data { at: ResRef, before: Vec<u8>, after: Vec<u8> },
    Name { at: ResRef, before: Vec<u8>, after: Vec<u8> },
    /// A resource added at the end of a part.
    Add { part: usize, res: evfiles::Resource },
    /// A resource taken out of a part, from `index`.
    Remove { part: usize, index: usize, res: evfiles::Resource },
    /// A resource's ID changed.
    Id { at: ResRef, before: i16, after: i16 },
    /// A file in an `.evn` beside its `.rez` files (HD frames, credits): added, changed or removed.
    Entry { path: String, before: Option<Vec<u8>>, after: Option<Vec<u8>> },
}

impl Change {
    fn at(&self, doc: &Document) -> Option<ResRef> {
        match self {
            Change::Data { at, .. } | Change::Name { at, .. } | Change::Id { at, .. } => Some(*at),
            Change::Add { part, res } | Change::Remove { part, res, .. } => doc.parts.get(*part).and_then(|p| {
                p.resources.resources.iter().position(|r| r.kind == res.kind && r.id == res.id).map(|index| ResRef { part: *part, index })
            }),
            Change::Entry { .. } => None,
        }
    }
}

/// One undoable step: what the Undo menu names, and the changes it made.
#[derive(Clone, Debug)]
pub(crate) struct Step {
    pub(crate) label: String,
    pub(crate) changes: Vec<Change>,
}

pub struct Document {
    pub path: PathBuf,
    pub format: Format,
    pub layout: Layout,
    pub parts: Vec<Part>,
    /// An `.evn`'s `plugin.json`.
    pub plugin: Option<evn::PluginJson>,
    /// An `.evn`'s entries, the `.rez` files among them rewritten when saved.
    pub(crate) entries: Vec<evn::Entry>,
    /// A Mac file's name, Finder type and creator, and data fork.
    mac: Option<MacFile>,
    history: Vec<Step>,
    /// Steps done: `history[..cursor]`. Undone ones after it can be redone.
    cursor: usize,
    /// `cursor` when last saved, or `None` if that step was undone and replaced.
    saved: Option<usize>,
    /// What opening it found: repairs made to read it, layouts guessed.
    pub warnings: Vec<String>,
    /// Whether its Finder type named its layout (else its records' sizes did, or nothing did).
    typed: bool,
}

#[derive(Serialize)]
pub struct Summary {
    pub path: String,
    pub name: String,
    pub format: &'static str,
    /// Whose record layouts the forms use.
    pub layout: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<Value>,
    pub parts: Vec<String>,
    pub resources: usize,
    pub types: Vec<TypeGroup>,
    pub dirty: bool,
    pub undo: Option<String>,
    pub redo: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Serialize)]
pub struct TypeGroup {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<&'static str>,
    /// Whether EV Edit has a template for it (a form), or shows its bytes.
    pub template: bool,
    pub resources: Vec<ResRow>,
}

#[derive(Serialize)]
pub struct ResRow {
    pub part: usize,
    pub index: usize,
    pub id: i16,
    pub name: String,
    pub size: usize,
}

#[derive(Serialize)]
pub struct ResourceView {
    pub part: usize,
    pub index: usize,
    #[serde(rename = "type")]
    pub kind: String,
    pub id: i16,
    pub name: String,
    pub size: usize,
    pub template: bool,
    #[serde(flatten)]
    pub form: Form,
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The layout a Mac file's Finder type names, if it names a game's plug-in.
fn layout_of(t: Option<OsType>) -> Option<Layout> {
    Game::from_finder_type(t).map(|g| match g {
        Game::Nova => Layout::Nova,
        Game::Override => Layout::Override,
        Game::Classic => Layout::Classic,
    })
}

/// What a file's records' sizes say about whose layouts they're in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BySizes {
    /// Nova's, or nothing to go by: none of the types whose sizes differ between the games.
    Nova,
    /// Escape Velocity's or EV Override's, and which.
    Older(Layout),
    /// Escape Velocity's or EV Override's, which store these records alike.
    EitherOlder,
}

/// Whether a record of `kind` and `size` is one Escape Velocity's editors made, EV Override's, or
/// either's: (EV, EV Override). EV Override reads EV's records, but made its own ships, weapons
/// and missions longer, and from 1.0.1 on every record longer still.
fn older_fit(kind: &str, size: usize) -> Option<(bool, bool)> {
    Some(match (kind, size) {
        ("shïp", 74) | ("wëap", 30) | ("mïsn", 82) => (true, false),
        ("shïp", 76 | 112 | 114) | ("wëap", 32 | 52) | ("mïsn", 96 | 112) => (false, true),
        ("sÿst", 80 | 96) | ("spöb", 48) | ("oütf", 38) | ("düde", 48) | ("gövt", 38) | ("përs", 68) | ("öops", 28) => (false, true),
        ("dëqt", 2) | ("yëä®", 2 | 18) => (false, true),
        ("sÿst", 72) | ("spöb", 32) | ("oütf", 18) | ("düde", 24) | ("gövt", 22) | ("përs", 52) | ("öops", 12) => (true, true),
        ("flët", 30 | 48) | ("jünk", 8) | ("nëbu", 8) => (true, true),
        _ => return None,
    })
}

/// Whose layouts records are in, by their sizes: Nova's records are several times the size of
/// Escape Velocity's and EV Override's, so whichever more of them fit says. Between the older two,
/// the records only one of them made.
pub fn layout_by_sizes<'a>(resources: impl IntoIterator<Item = &'a evfiles::Resource>) -> BySizes {
    let (mut nova, mut older, mut ev, mut evo) = (0usize, 0usize, 0usize, 0usize);
    for r in resources {
        let kind = r.kind.text();
        let size = r.data.len();
        if evfiles::nova::DATA_TYPES.iter().any(|(t, s)| *t == kind && *s > 0 && *s == size) {
            nova += 1;
        } else if let Some((e, o)) = older_fit(&kind, size) {
            older += 1;
            ev += usize::from(e && !o);
            evo += usize::from(o && !e);
        }
    }
    if older == 0 || nova >= older {
        BySizes::Nova
    } else if evo > ev {
        BySizes::Older(Layout::Override)
    } else if ev > evo {
        BySizes::Older(Layout::Classic)
    } else {
        BySizes::EitherOlder
    }
}

impl Document {
    /// A document with nothing in it yet, in `format`, to be filled and written.
    pub(crate) fn blank(path: &Path, format: Format) -> Document {
        Document {
            path: path.to_path_buf(),
            format,
            layout: Layout::Nova,
            parts: Vec::new(),
            plugin: None,
            entries: Vec::new(),
            mac: None,
            history: Vec::new(),
            cursor: 0,
            saved: Some(0),
            warnings: Vec::new(),
            typed: false,
        }
    }

    /// Opens a plug-in: a `.rez`, an `.evn`/`.evo`/`.ev`, or a Mac file with a resource fork (its
    /// own on macOS, or in MacBinary, BinHex or AppleDouble), or a resource file. Its layout is
    /// the one its Finder type names, else the one its records' sizes say.
    pub fn open(path: &Path) -> Result<Document, String> {
        Document::open_for(path, None)
    }

    /// [`Document::open`], against a base game: when a file's records could be Escape Velocity's
    /// or EV Override's alike, `game`'s layout (if it's one of those) says which.
    pub fn open_for(path: &Path, game: Option<Layout>) -> Result<Document, String> {
        let mut doc = Document::read(path)?;
        if doc.typed {
            return Ok(doc);
        }
        let layout = match layout_by_sizes(doc.parts.iter().flat_map(|p| p.resources.resources.iter())) {
            BySizes::Nova => return Ok(doc),
            BySizes::Older(l) => l,
            BySizes::EitherOlder => game.filter(|l| *l != Layout::Nova).unwrap_or(Layout::Classic),
        };
        doc.layout = layout;
        doc.warnings.push(format!(
            "Its records are {}'s, by their sizes, not Nova's: EV Edit shows them in that game's own layouts.",
            layout.name()
        ));
        Ok(doc)
    }

    fn read(path: &Path) -> Result<Document, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = file_name(path);
        let mut doc = Document::blank(path, Format::Rez);
        let shown = name.clone();
        let bad = |e: evfiles::Error| format!("{shown}: {e}");

        if bytes.starts_with(b"PK\x03\x04") {
            let (plugin, entries) = evn::read(&bytes).map_err(|e| {
                format!("{name}: a zip, but not an EVN-Native plug-in ({e}). Unzip it and open the plug-in inside.")
            })?;
            doc.format = Format::Native;
            for (i, e) in entries.iter().enumerate() {
                if rez::is_rez(&e.data) {
                    let (rf, repairs) = rez::read_repairing(&e.data).map_err(|err| format!("{}: {err}", e.path))?;
                    doc.warnings.extend(repairs.into_iter().map(|r| format!("{}: {r}", e.path)));
                    doc.parts.push(Part { name: e.path.clone(), resources: rf, entry: Some(i) });
                }
            }
            if doc.parts.is_empty() {
                return Err(format!("{name} holds no .rez files"));
            }
            doc.plugin = Some(plugin);
            doc.entries = entries;
            return Ok(doc);
        }

        if rez::is_rez(&bytes) {
            let (rf, repairs) = rez::read_repairing(&bytes).map_err(bad)?;
            doc.warnings = repairs;
            doc.parts.push(Part { name, resources: rf, entry: None });
            return Ok(doc);
        }

        #[cfg(target_os = "macos")]
        if let Some((rsrc, file_type, creator)) = mac::read(path)
            && fork::looks_like_fork(&rsrc)
        {
            let rf = fork::read(&rsrc).map_err(bad)?;
            doc.format = Format::MacFork;
            doc.take_type(file_type);
            doc.mac = Some(MacFile { name: name.clone(), file_type, creator, data: bytes, rsrc: Vec::new() });
            doc.parts.push(Part { name, resources: rf, entry: None });
            return Ok(doc);
        }

        let mac = if binhex::detect(&bytes) {
            let (f, notes) = binhex::read(&bytes).map_err(bad)?;
            doc.warnings.extend(notes);
            Some((Format::BinHex, f))
        } else if applefile::is_apple_double(&bytes) {
            let a = applefile::read(&bytes).map_err(bad)?;
            let mut f = MacFile::plain(name.strip_prefix("._").unwrap_or(&name), Vec::new());
            a.apply_to(&mut f);
            Some((Format::AppleDouble, f))
        } else if macbinary::detect(&bytes) {
            Some((Format::MacBinary, macbinary::read(&bytes).map_err(bad)?))
        } else {
            None
        };
        if let Some((format, mut f)) = mac {
            if f.rsrc.is_empty() {
                return Err(format!("{name}: a {} file with no resource fork", format.label()));
            }
            let rf = fork::read(&f.rsrc).map_err(bad)?;
            f.rsrc = Vec::new();
            doc.format = format;
            doc.take_type(f.file_type);
            doc.parts.push(Part { name: f.name.clone(), resources: rf, entry: None });
            doc.mac = Some(f);
            return Ok(doc);
        }

        if fork::looks_like_fork(&bytes) {
            doc.format = Format::ResourceFile;
            doc.parts.push(Part { name, resources: fork::read(&bytes).map_err(bad)? , entry: None });
            return Ok(doc);
        }

        Err(format!(
            "{name}: EV Edit can't open this. It opens .rez files, .evn/.evo/.ev files, and Mac plug-ins (a resource fork, MacBinary, BinHex or AppleDouble)."
        ))
    }

    /// The layout a Finder type names, when it names one.
    fn take_type(&mut self, t: Option<OsType>) {
        if let Some(l) = layout_of(t) {
            self.layout = l;
            self.typed = true;
        }
    }

    pub fn dirty(&self) -> bool {
        self.saved != Some(self.cursor)
    }

    /// The Mac file's name, Finder info and data fork, taken out (when it stops being one).
    pub(crate) fn take_mac(&mut self) -> Option<MacFile> {
        self.mac.take()
    }

    pub(crate) fn put_mac(&mut self, mac: Option<MacFile>) {
        self.mac = mac;
    }

    /// No steps to undo or redo: what's open now is a new start (as after porting).
    pub(crate) fn forget_history(&mut self) {
        self.history.clear();
        self.cursor = 0;
    }

    pub(crate) fn mark_saved(&mut self) {
        self.saved = Some(self.cursor);
    }

    pub fn can_undo(&self) -> Option<&str> {
        self.cursor.checked_sub(1).map(|i| self.history[i].label.as_str())
    }

    pub fn can_redo(&self) -> Option<&str> {
        self.history.get(self.cursor).map(|s| s.label.as_str())
    }

    pub fn summary(&self) -> Summary {
        let mut groups: Vec<TypeGroup> = Vec::new();
        for (p, part) in self.parts.iter().enumerate() {
            for (i, r) in part.resources.resources.iter().enumerate() {
                let kind = r.kind.text();
                let row = ResRow { part: p, index: i, id: r.id, name: r.name_text(), size: r.data.len() };
                match groups.iter_mut().find(|g| g.kind == kind) {
                    Some(g) => g.resources.push(row),
                    None => groups.push(TypeGroup {
                        template: types::tree(self.layout, &kind).is_some(),
                        about: types::about(&kind),
                        kind,
                        resources: vec![row],
                    }),
                }
            }
        }
        groups.sort_by_key(|g| g.kind.to_lowercase());
        for g in &mut groups {
            g.resources.sort_by_key(|r| (r.id, r.part));
        }
        Summary {
            path: self.path.display().to_string(),
            name: file_name(&self.path),
            format: self.format.label(),
            layout: self.layout.name(),
            plugin: self.plugin.as_ref().and_then(|p| serde_json::to_value(p).ok()),
            parts: self.parts.iter().map(|p| p.name.clone()).collect(),
            resources: self.parts.iter().map(|p| p.resources.len()).sum(),
            types: groups,
            dirty: self.dirty(),
            undo: self.can_undo().map(String::from),
            redo: self.can_redo().map(String::from),
            warnings: self.warnings.clone(),
        }
    }

    pub(crate) fn res(&self, at: ResRef) -> Result<&evfiles::Resource, String> {
        self.parts
            .get(at.part)
            .and_then(|p| p.resources.resources.get(at.index))
            .ok_or_else(|| format!("no resource at part {} index {}", at.part, at.index))
    }

    pub(crate) fn res_mut(&mut self, at: ResRef) -> &mut evfiles::Resource {
        &mut self.parts[at.part].resources.resources[at.index]
    }

    /// A resource by type and ID. With more than one part, `part` says which.
    pub fn find(&self, kind: &str, id: i16, part: Option<usize>) -> Result<ResRef, String> {
        let t = OsType::parse(kind).ok_or_else(|| format!("{kind:?} isn't a resource type (four characters)"))?;
        let hits: Vec<ResRef> = self
            .parts
            .iter()
            .enumerate()
            .filter(|(p, _)| part.is_none_or(|want| want == *p))
            .flat_map(|(p, part)| {
                part.resources
                    .resources
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.kind == t && r.id == id)
                    .map(move |(i, _)| ResRef { part: p, index: i })
            })
            .collect();
        match hits.as_slice() {
            [one] => Ok(*one),
            [] => Err(format!("no {kind} {id}")),
            many => Err(format!(
                "{kind} {id} is in more than one part ({}): say which part",
                many.iter().map(|r| r.part.to_string()).collect::<Vec<_>>().join(", ")
            )),
        }
    }

    /// A resource by type and ID in whichever part has it; when several do, the last, which the
    /// game loads last, so it's the one that shows.
    pub fn find_last(&self, kind: &str, id: i16) -> Option<ResRef> {
        let t = OsType::parse(kind)?;
        self.parts.iter().enumerate().rev().find_map(|(p, part)| {
            part.resources.resources.iter().rposition(|r| r.kind == t && r.id == id).map(|index| ResRef { part: p, index })
        })
    }

    /// The part new resources go in: the part of the first of `near` this file has (a ship's
    /// sprite goes beside its ship), else the first part that isn't in an "Optional" folder, so
    /// what's added loads whether or not the player picks the options.
    pub fn home_part(&self, near: &[(&str, i16)]) -> usize {
        near.iter()
            .find_map(|(k, id)| self.find_last(k, *id))
            .map(|at| at.part)
            .or_else(|| self.parts.iter().position(|p| !p.name.to_lowercase().split(['/', '\\']).any(|d| d.starts_with("optional"))))
            .unwrap_or(0)
    }

    /// A resource as its form: its fields from the template, or its bytes.
    pub fn view(&self, at: ResRef) -> Result<ResourceView, String> {
        let r = self.res(at)?;
        let kind = r.kind.text();
        let tree = types::tree(self.layout, &kind);
        Ok(ResourceView {
            part: at.part,
            index: at.index,
            id: r.id,
            name: r.name_text(),
            size: r.data.len(),
            template: tree.is_some(),
            form: match tree {
                Some(t) => form::read(t, &r.data, r.id),
                None => form::raw(&r.data),
            },
            kind,
        })
    }

    pub(crate) fn push(&mut self, step: Step) {
        self.history.truncate(self.cursor);
        if self.saved.is_some_and(|s| s > self.cursor) {
            self.saved = None;
        }
        self.history.push(step);
        self.cursor += 1;
    }

    /// Sets one field of a resource (by its label or key). One undoable step.
    pub fn set_field(&mut self, at: ResRef, which: &str, value: &Value) -> Result<(), String> {
        let r = self.res(at)?;
        let kind = r.kind.text();
        let tree = types::tree(self.layout, &kind).ok_or_else(|| format!("EV Edit has no template for {kind} yet"))?;
        let before = r.data.clone();
        let after = form::write(tree, &before, r.id, which, value)?;
        if after == before {
            return Ok(());
        }
        let label = form::read(tree, &before, r.id).find(which).map(|f| f.label.clone()).unwrap_or_else(|_| which.into());
        let step = Step { label: format!("{label} of {kind} {}", r.id), changes: vec![Change::Data { at, before, after: after.clone() }] };
        self.res_mut(at).data = after;
        self.push(step);
        Ok(())
    }

    /// Renames a resource. One undoable step.
    pub fn rename(&mut self, at: ResRef, name: &str) -> Result<(), String> {
        let r = self.res(at)?;
        let after = macroman::encode(name).ok_or("the name has characters the games' Mac Roman text can't hold")?;
        if after.len() > 255 || after.contains(&0) {
            return Err("a name holds up to 255 characters, with no zero character".into());
        }
        if after == r.name {
            return Ok(());
        }
        let step = Step {
            label: format!("name of {} {}", r.kind.text(), r.id),
            changes: vec![Change::Name { at, before: r.name.clone(), after: after.clone() }],
        };
        self.res_mut(at).name = after;
        self.push(step);
        Ok(())
    }

    pub(crate) fn apply(&mut self, c: &Change, forward: bool) {
        match c {
            Change::Data { at, before, after } => self.res_mut(*at).data = if forward { after } else { before }.clone(),
            Change::Name { at, before, after } => self.res_mut(*at).name = if forward { after } else { before }.clone(),
            Change::Add { part, res } => {
                let list = &mut self.parts[*part].resources.resources;
                if forward {
                    list.push(res.clone());
                } else if let Some(i) = list.iter().rposition(|r| r.kind == res.kind && r.id == res.id) {
                    list.remove(i);
                }
            }
            Change::Remove { part, index, res } => {
                let list = &mut self.parts[*part].resources.resources;
                if forward {
                    list.remove(*index);
                } else {
                    list.insert(*index, res.clone());
                }
            }
            Change::Id { at, before, after } => self.res_mut(*at).id = if forward { *after } else { *before },
            Change::Entry { path, before, after } => {
                let want = if forward { after } else { before };
                let have = self.entries.iter().position(|e| &e.path == path);
                match (have, want) {
                    (Some(i), Some(d)) => self.entries[i].data = d.clone(),
                    (None, Some(d)) => self.entries.push(evn::Entry { path: path.clone(), data: d.clone() }),
                    (Some(i), None) => {
                        self.entries.remove(i);
                        for p in &mut self.parts {
                            if let Some(e) = p.entry.as_mut().filter(|e| **e > i) {
                                *e -= 1;
                            }
                        }
                    }
                    (None, None) => {}
                }
            }
        }
    }

    /// An `.evn` entry's bytes.
    pub fn entry(&self, path: &str) -> Option<&[u8]> {
        self.entries.iter().find(|e| e.path == path).map(|e| e.data.as_slice())
    }

    /// The paths of an `.evn`'s entries.
    pub fn entry_paths(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.path.as_str()).collect()
    }

    /// Undoes the last step. Returns the resource it changed.
    pub fn undo(&mut self) -> Option<ResRef> {
        let i = self.cursor.checked_sub(1)?;
        let step = self.history[i].clone();
        for c in step.changes.iter().rev() {
            self.apply(c, false);
        }
        self.cursor = i;
        step.changes.iter().find_map(|c| c.at(self))
    }

    pub fn redo(&mut self) -> Option<ResRef> {
        let step = self.history.get(self.cursor)?.clone();
        for c in &step.changes {
            self.apply(c, true);
        }
        self.cursor += 1;
        step.changes.iter().find_map(|c| c.at(self))
    }

    /// The file's bytes as they'd be saved, checked by reading them back. (A Mac resource fork's
    /// bytes are the fork's.)
    fn encode(&self) -> Result<Vec<u8>, String> {
        let check = |what: &str, back: Result<ResourceFile, String>, want: &ResourceFile| -> Result<(), String> {
            let back = back.map_err(|e| format!("{what} didn't read back: {e}"))?;
            want.compare(&back).map_err(|e| format!("{what} didn't read back the same: {e}"))
        };
        let part = &self.parts[0];
        Ok(match self.format {
            Format::Rez => {
                let b = rez::write(&part.resources);
                check(&part.name, rez::read(&b).map_err(|e| e.to_string()), &part.resources)?;
                b
            }
            Format::Native => {
                let mut entries = self.entries.clone();
                for p in &self.parts {
                    let b = rez::write(&p.resources);
                    check(&p.name, rez::read(&b).map_err(|e| e.to_string()), &p.resources)?;
                    entries[p.entry.unwrap()].data = b;
                }
                let plugin = self.plugin.as_ref().ok_or("no plugin.json")?;
                let z = evn::write(plugin, &entries).map_err(|e| e.to_string())?;
                let (_, back) = evn::read(&z).map_err(|e| format!("the saved file didn't read back: {e}"))?;
                if back != entries {
                    return Err("the saved file didn't read back the same".into());
                }
                z
            }
            Format::MacFork | Format::ResourceFile => {
                let b = fork::write(&part.resources).map_err(|e| e.to_string())?;
                check(&part.name, fork::read(&b).map_err(|e| e.to_string()), &part.resources)?;
                b
            }
            Format::MacBinary | Format::BinHex | Format::AppleDouble => {
                let mut f = self.mac.clone().ok_or("no Mac file")?;
                f.rsrc = fork::write(&part.resources).map_err(|e| e.to_string())?;
                check(&part.name, fork::read(&f.rsrc).map_err(|e| e.to_string()), &part.resources)?;
                match self.format {
                    Format::MacBinary => macbinary::write(&f),
                    Format::BinHex => binhex::write(&f),
                    _ => applefile::write_double(&f),
                }
            }
        })
    }

    /// Saves over the file it came from, in the same form.
    pub fn save(&mut self) -> Result<(), String> {
        let path = self.path.clone();
        self.write_to(&path)?;
        self.saved = Some(self.cursor);
        Ok(())
    }

    /// Saves to another file, in the same form, and keeps editing that one.
    pub fn save_as(&mut self, path: &Path) -> Result<(), String> {
        self.write_to(path)?;
        self.path = path.to_path_buf();
        self.saved = Some(self.cursor);
        Ok(())
    }

    pub(crate) fn write_to(&self, path: &Path) -> Result<(), String> {
        let bytes = self.encode()?;
        if self.format == Format::MacFork {
            #[cfg(target_os = "macos")]
            {
                let f = self.mac.as_ref().ok_or("no Mac file")?;
                if path != self.path {
                    write_atomic(path, &f.data)?;
                }
                return mac::write(path, &bytes, f.file_type, f.creator);
            }
            #[cfg(not(target_os = "macos"))]
            return Err("a Mac resource fork can only be saved on macOS".into());
        }
        write_atomic(path, &bytes)
    }
}

/// Writes a file whole or not at all: to a temporary file beside it, then renamed over it.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".{}.evedit-saving", file_name(path)));
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

#[cfg(target_os = "macos")]
mod mac {
    //! A Mac file's resource fork and Finder info, which macOS keeps as extended attributes.
    use evfiles::OsType;
    use std::path::Path;

    const FORK: &str = "com.apple.ResourceFork";
    const FINDER: &str = "com.apple.FinderInfo";

    pub fn read(path: &Path) -> Option<(Vec<u8>, Option<OsType>, Option<OsType>)> {
        let rsrc = xattr::get(path, FORK).ok().flatten().filter(|r| !r.is_empty())?;
        let info = xattr::get(path, FINDER).ok().flatten().unwrap_or_default();
        let code = |at: usize| {
            info.get(at..at + 4).map(|b| OsType(b.try_into().unwrap())).filter(|t| t.0 != [0; 4])
        };
        Some((rsrc, code(0), code(4)))
    }

    pub fn write(path: &Path, rsrc: &[u8], file_type: Option<OsType>, creator: Option<OsType>) -> Result<(), String> {
        let err = |e: std::io::Error| format!("{}: {e}", path.display());
        xattr::set(path, FORK, rsrc).map_err(err)?;
        if file_type.is_some() || creator.is_some() {
            let mut info = xattr::get(path, FINDER).ok().flatten().unwrap_or_default();
            info.resize(32, 0);
            info[0..4].copy_from_slice(&file_type.unwrap_or_default().0);
            info[4..8].copy_from_slice(&creator.unwrap_or_default().0);
            xattr::set(path, FINDER, &info).map_err(err)?;
        }
        match xattr::get(path, FORK) {
            Ok(Some(back)) if back == rsrc => Ok(()),
            _ => Err(format!("{}: the resource fork didn't read back the same", path.display())),
        }
    }
}

//! Every resource of a plug-in or a game's data at once, by type, ID and name, and with `fields`
//! each record's fields and what they name: for an ID database such as evedit.net's, in one run
//! instead of one `read` per resource.

use crate::create::Base;
use crate::doc::Document;
use crate::form;
use crate::ids;
use crate::types::{self, Layout};
use evfiles::ResourceFile;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct DumpOptions {
    /// Only these types (empty: all).
    pub types: Vec<String>,
    /// Each record's fields (`label: value`) and the resources they name.
    pub fields: bool,
}

/// What was read: its game and layout, its files, and one entry per resource.
pub struct Dump {
    pub head: Value,
    pub resources: Vec<Value>,
}

/// A file's name and its resources, in the order the game reads them.
type Files = Vec<(String, ResourceFile)>;

/// A plug-in in any form EV Edit opens, or a game's data: a `Nova Files` folder, a folder holding
/// one (a TC's), or a TC's zip. Resources come in the order the game reads them; one a later file
/// replaces says `"used": false`.
pub fn dump(path: &Path, opts: &DumpOptions) -> Result<Dump, String> {
    let (head, layout, files) = if path.is_dir() {
        base(path)?
    } else {
        match Document::open(path) {
            Ok(doc) => {
                let head = json!({
                    "path": path.display().to_string(),
                    "form": doc.format.label(),
                    "game": doc.plugin.as_ref().map(|p| p.game.clone()).unwrap_or_else(|| doc.layout.name().to_string()),
                    "layout": doc.layout.name(),
                    "files": doc.parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
                });
                let layout = doc.layout;
                (head, layout, doc.parts.into_iter().map(|p| (p.name, p.resources)).collect())
            }
            Err(e) => base(path).map_err(|_| e)?,
        }
    };
    let want = |k: &str| opts.types.is_empty() || opts.types.iter().any(|t| t == k);
    // the game uses the last file's copy of a type and ID
    let mut last: HashMap<(String, i16), usize> = HashMap::new();
    for (f, (_, rf)) in files.iter().enumerate() {
        for r in &rf.resources {
            last.insert((r.kind.text(), r.id), f);
        }
    }
    let mut resources = Vec::new();
    for (f, (file, rf)) in files.iter().enumerate() {
        for r in &rf.resources {
            let kind = r.kind.text();
            if !want(&kind) {
                continue;
            }
            let mut e = json!({ "file": file, "type": kind, "id": r.id, "name": r.name_text(), "size": r.data.len() });
            if last.get(&(kind.clone(), r.id)) != Some(&f) {
                e["used"] = json!(false);
            }
            if let Some(tree) = types::tree(layout, &kind).filter(|_| opts.fields) {
                let form = form::read(tree, &r.data, r.id);
                let mut fields = Map::new();
                let mut names = Vec::new();
                for fl in &form.fields {
                    fields.insert(fl.label.clone(), fl.value.clone());
                    if let Some((t, id)) = ids::names(fl) {
                        names.push(json!({ "field": fl.label, "type": t, "id": id }));
                    }
                }
                e["fields"] = Value::Object(fields);
                if !names.is_empty() {
                    e["names"] = json!(names);
                }
                if !form.notes.is_empty() {
                    e["notes"] = json!(form.notes);
                }
            }
            resources.push(e);
        }
    }
    Ok(Dump { head, resources })
}

fn base(path: &Path) -> Result<(Value, Layout, Files), String> {
    let b = Base::load(path)?;
    let head = json!({
        "path": path.display().to_string(),
        "form": "game data",
        "game": b.game,
        // a TC for Nova is in Nova's layout, whatever game it plays as
        "layout": Layout::Nova.name(),
        "files": b.files.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
    });
    Ok((head, Layout::Nova, b.files))
}

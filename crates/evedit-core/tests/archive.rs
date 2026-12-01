//! Every plug-in in a folder of converted files (EVN-Native's `generated/plugins`), read as forms.
//! Runs only when EVEDIT_ARCHIVE names the folder; plug-ins never come into this repository.
//!
//!   EVEDIT_ARCHIVE=<folder> cargo test --release -p evedit-core --test archive -- --nocapture
//!
//! For each file: it opens; every resource with a template reads as a form; and for the first
//! records of each type, every field written back with its own value leaves the record unchanged.
//! EVEDIT_ARCHIVE_SAVE=1 also edits one field in each file, saves a copy to a temporary folder,
//! and checks the copy holds that edit and nothing else changed.

use evedit_core::{Document, form, types};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            files(&p, out);
        } else if matches!(p.extension().and_then(|e| e.to_str()), Some("evn" | "evo" | "ev" | "rez")) {
            out.push(p);
        }
    }
}

#[test]
fn archive_forms() {
    let Some(dir) = std::env::var_os("EVEDIT_ARCHIVE") else {
        eprintln!("EVEDIT_ARCHIVE not set: skipped");
        return;
    };
    let save = std::env::var_os("EVEDIT_ARCHIVE_SAVE").is_some();
    let mut list = Vec::new();
    files(Path::new(&dir), &mut list);
    assert!(!list.is_empty(), "no plug-ins under {dir:?}");
    let tmp = std::env::temp_dir().join(format!("evedit-archive-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();

    let (mut opened, mut no_rez, mut records, mut checked_fields, mut saved) = (0, 0, 0usize, 0usize, 0);
    let mut failures: Vec<String> = Vec::new();
    // per type: records that read exactly, and notes by kind
    let mut by_type: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut notes: BTreeMap<String, usize> = BTreeMap::new();

    for path in &list {
        let doc = match Document::open(path) {
            Ok(d) => d,
            // music or movies only: nothing to edit
            Err(e) if e.ends_with("holds no .rez files") => {
                no_rez += 1;
                continue;
            }
            Err(e) => {
                failures.push(format!("open {}: {e}", path.display()));
                continue;
            }
        };
        opened += 1;
        let mut first_of: BTreeMap<String, usize> = BTreeMap::new();
        let mut edit: Option<(evedit_core::ResRef, String, serde_json::Value)> = None;
        for (pi, part) in doc.parts.iter().enumerate() {
            for (ri, r) in part.resources.resources.iter().enumerate() {
                let kind = r.kind.text();
                let Some(tree) = types::tree(doc.layout, &kind) else { continue };
                records += 1;
                let f = form::read(tree, &r.data, r.id);
                let e = by_type.entry(kind.clone()).or_default();
                e.0 += 1;
                if f.notes.is_empty() {
                    e.1 += 1;
                }
                for n in &f.notes {
                    let key = format!("{kind}: {}", n.split(';').next().unwrap_or(n).chars().take(70).collect::<String>());
                    *notes.entry(key).or_default() += 1;
                }
                let seen = first_of.entry(kind.clone()).or_default();
                *seen += 1;
                if *seen > 3 {
                    continue;
                }
                for fld in f.fields.iter().filter(|f| !f.readonly) {
                    checked_fields += 1;
                    match form::write(tree, &r.data, r.id, &fld.key, &fld.value) {
                        // text keeps what's after its end only until it's edited, so only its
                        // value need come back; everything else must be byte for byte
                        Ok(out) if fld.ty == "text" || out == r.data => {}
                        Ok(_) => failures.push(format!("{}: {kind} {} {:?} rewrote other bytes", path.display(), r.id, fld.label)),
                        Err(e) => failures.push(format!("{}: {kind} {} {:?}: {e}", path.display(), r.id, fld.label)),
                    }
                    if edit.is_none() && fld.ty == "int" && fld.max.is_some_and(|m| m > 1000) {
                        let v = fld.value.as_i64().unwrap();
                        let nv = if v < fld.max.unwrap() { v + 1 } else { v - 1 };
                        edit = Some((evedit_core::ResRef { part: pi, index: ri }, fld.key.clone(), json!(nv)));
                    }
                }
            }
        }
        if save && let Some((at, key, value)) = edit {
            let mut doc = doc;
            let before: Vec<_> = doc.parts.iter().map(|p| p.resources.clone()).collect();
            let out = tmp.join(path.file_name().unwrap());
            let r = doc.set_field(at, &key, &value).and_then(|_| doc.save_as(&out));
            match r.and_then(|_| Document::open(&out)) {
                Err(e) => failures.push(format!("save {}: {e}", path.display())),
                Ok(back) => {
                    let got = back.view(at).unwrap().form.find(&key).unwrap().value.clone();
                    if got != value {
                        failures.push(format!("save {}: {key} reads {got}, not {value}", path.display()));
                    }
                    for (pi, (a, b)) in before.iter().zip(back.parts.iter()).enumerate() {
                        let mut a = a.clone();
                        if pi == at.part {
                            a.resources[at.index].data = doc.parts[pi].resources.resources[at.index].data.clone();
                        }
                        if let Err(e) = a.compare(&b.resources) {
                            failures.push(format!("save {}: {e}", path.display()));
                        }
                    }
                    saved += 1;
                }
            }
            let _ = std::fs::remove_file(&out);
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);

    eprintln!("{opened} of {} files opened ({no_rez} hold no .rez files); {records} records read as forms; {checked_fields} fields written back; {saved} saved and reopened", list.len());
    for (t, (n, exact)) in &by_type {
        eprintln!("  {t}: {n} records, {exact} read exactly by the template");
    }
    for (n, c) in &notes {
        eprintln!("  note x{c}: {n}");
    }
    for f in failures.iter().take(40) {
        eprintln!("FAIL {f}");
    }
    assert!(failures.is_empty(), "{} failures", failures.len());
}

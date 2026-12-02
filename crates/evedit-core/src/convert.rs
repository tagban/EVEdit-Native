//! Saving any plug-in as an EVN-Native plug-in: a zip of `.rez` files with `plugin.json`
//! (`evfiles::evn`), `.evn` for EV Nova, `.evo` and `.ev` for EV Override and Escape Velocity
//! played on Nova. Then it can keep HD frames and credits, which only an `.evn` has room for.
//!
//! - A Nova plug-in in any form (`.rez`, a Mac resource fork, MacBinary, BinHex, AppleDouble)
//!   becomes one `.rez` in the new file, its resources as they are. Editing goes on in the new
//!   file, with its undo history.
//! - An EV or EV Override plug-in in its own layout is ported onto Nova first, by `evfiles`'
//!   porter, the way EVN-Native's converter does it: against the records of the TC it plays
//!   with (*EV Override for Nova* or *EV Classic for Nova*), read from that TC's `Nova Files`.
//!   Without them it isn't saved: records in EV Override's layout mean nothing to Nova.
//!   Porting rewrites every record, so the undo history starts again.
//!
//! The original file is never changed.

use crate::doc::{Document, Format, Part};
use crate::types::Layout;
use evfiles::plugin::Game;
use evfiles::{ResourceFile, evn, port, rez};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// What Save As `.evn` needs beyond the file: the plug-in's name and author for its
/// `plugin.json`, and for an EV or EV Override plug-in, its TC's `Nova Files` folder.
#[derive(Clone, Debug, Default)]
pub struct AsEvn {
    pub name: Option<String>,
    pub author: Option<String>,
    pub base: Option<PathBuf>,
}

/// What saving as `.evn` did.
#[derive(Debug, Serialize)]
pub struct Converted {
    /// The game in its `plugin.json`, which the launcher goes by.
    pub game: String,
    /// The `.rez` files in it, in load order.
    pub files: Vec<String>,
    /// Whether its records were ported onto Nova (and the undo history started again).
    pub ported: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// A name that's safe as a path in the zip and as a file on any system.
pub(crate) fn clean(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '-' } else { c })
        .collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() { "Plug-in".into() } else { s }
}

/// A TC's records, strings and sprites from the `.rez` files in its `Nova Files` folder.
fn load_base(dir: &Path) -> Result<port::Base, String> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rez")))
        .collect();
    paths.sort();
    let mut base = port::Base::default();
    for p in paths {
        let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let (rf, _) = rez::read_repairing(&bytes).map_err(|e| format!("{}: {e}", p.display()))?;
        base.add(&rf);
    }
    if base.is_empty() {
        return Err(format!("{}: no game data here. Give the TC's Nova Files folder, the one with its .rez files.", dir.display()));
    }
    Ok(base)
}

impl Document {
    /// Saves as an EVN-Native plug-in at `path`, and keeps editing that file. See the module's
    /// notes for what happens to each kind of plug-in. An `.evn` already is one: it's saved as
    /// it is.
    pub fn save_as_evn(&mut self, path: &Path, how: AsEvn) -> Result<Converted, String> {
        if self.format == Format::Native {
            self.save_as(path)?;
            let p = self.plugin.as_ref().ok_or("no plugin.json")?;
            return Ok(Converted { game: p.game.clone(), files: p.files.clone(), ported: false, notes: Vec::new() });
        }
        let part = self.parts.first().ok_or("nothing to save")?;
        let stem = part.name.strip_suffix(".rez").or(part.name.strip_suffix(".REZ")).unwrap_or(&part.name);
        let rez_name = format!("{}.rez", clean(stem));
        let file_stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();

        let (game, from, ported, notes, resources) = match self.layout {
            Layout::Nova => (Game::Nova, "nova", false, Vec::new(), part.resources.clone()),
            Layout::Override | Layout::Classic => {
                let game = if self.layout == Layout::Override { Game::Override } else { Game::Classic };
                let tc = if game == Game::Override { "EV Override for Nova" } else { "EV Classic for Nova" };
                let dir = how.base.as_ref().ok_or(format!(
                    "{} plug-ins are saved as EVN-Native plug-ins by porting them onto Nova, against {tc}'s own records. Give its Nova Files folder.",
                    game.name()
                ))?;
                let base = load_base(dir)?;
                let out = port::port(game, std::slice::from_ref(&part.resources), &base);
                let rf: ResourceFile = out.files.into_iter().next().unwrap_or_default();
                if rf.resources.is_empty() {
                    return Err("nothing left once ported: Nova has no use for any of its resources".into());
                }
                (game, if game == Game::Override { "evo" } else { "ev" }, true, out.notes, rf)
            }
        };
        let via = match self.format {
            Format::MacBinary => vec!["macbinary".to_string()],
            Format::BinHex => vec!["binhex".into()],
            Format::AppleDouble => vec!["appledouble".into()],
            _ => Vec::new(),
        };
        let plugin = evn::PluginJson {
            format: evn::FORMAT,
            name: how.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| file_stem.clone()),
            author: how.author.clone().filter(|a| !a.trim().is_empty()),
            game: game.name().into(),
            category: "Plugins".into(),
            files: vec![rez_name.clone()],
            converted: Some(evn::Converted {
                from: match (from, self.format) {
                    ("nova", Format::Rez) => "rez".into(),
                    ("nova", _) => "mac-resource-fork".into(),
                    (f, _) => f.into(),
                },
                by: format!("EV Edit {}", env!("CARGO_PKG_VERSION")),
                status: if ported { "ported" } else { "converted" }.into(),
                via,
            }),
            ..Default::default()
        };

        // Become the new file, write it, and go back to the old if writing fails.
        let old = (
            self.format,
            self.path.clone(),
            self.layout,
            std::mem::take(&mut self.parts),
            self.plugin.take(),
            std::mem::take(&mut self.entries),
            self.take_mac(),
        );
        self.format = Format::Native;
        self.path = path.to_path_buf();
        self.layout = Layout::Nova;
        self.parts = vec![Part::new(rez_name.clone(), resources, Some(0))];
        self.plugin = Some(plugin);
        self.entries = vec![evn::Entry { path: rez_name.clone(), data: Vec::new() }];
        if let Err(e) = self.write_to(path) {
            (self.format, self.path, self.layout, self.parts, self.plugin, self.entries) = (old.0, old.1, old.2, old.3, old.4, old.5);
            self.put_mac(old.6);
            return Err(e);
        }
        if ported {
            self.forget_history();
        }
        self.mark_saved();
        Ok(Converted { game: game.name().into(), files: vec![rez_name], ported, notes })
    }
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn names_are_safe() {
        assert_eq!(clean("My: Plug/in?"), "My- Plug-in-");
        assert_eq!(clean("  .. "), "Plug-in");
        assert_eq!(clean("Ships 2"), "Ships 2");
    }
}

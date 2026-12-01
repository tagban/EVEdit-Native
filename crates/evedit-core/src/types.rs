//! The type table: which template reads each resource type, for each game's layout, and a line on
//! what each type is.

use crate::tmpl::{Elem, Node, Templates};
use serde::Serialize;
use std::sync::OnceLock;

/// Whose record layouts a file uses. EV and EV Override use some of Nova's type codes with other
/// layouts; `.evo` and `.ev` files are already ported to Nova's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Layout {
    #[serde(rename = "EV Nova")]
    Nova,
    #[serde(rename = "EV Override")]
    Override,
    #[serde(rename = "Escape Velocity")]
    Classic,
}

impl Layout {
    pub fn name(self) -> &'static str {
        match self {
            Layout::Nova => "EV Nova",
            Layout::Override => "EV Override",
            Layout::Classic => "Escape Velocity",
        }
    }
}

/// Templates EV Edit brings for types any game uses.
fn common() -> &'static Templates {
    static COMMON: OnceLock<Templates> = OnceLock::new();
    COMMON.get_or_init(|| {
        let e = |label: &str, kind: &str| Elem { label: label.into(), kind: kind.into() };
        Templates::from_elems(vec![
            ("STR#".into(), vec![e("Number of strings", "OCNT"), e("String", "LSTC"), e("", "PSTR"), e("", "LSTE")]),
            ("STR ".into(), vec![e("String", "PSTR")]),
        ])
    })
}

/// The template tree for a type in a layout, if EV Edit has one.
pub fn tree(layout: Layout, kind: &str) -> Option<&'static [Node]> {
    let own = match layout {
        Layout::Nova => Templates::nova().tree(kind),
        // EV's and EV Override's own layouts: still to write (docs/PLAN.md, milestone 3)
        Layout::Override | Layout::Classic => None,
    };
    own.or_else(|| common().tree(kind))
}

/// A line on what a type is.
pub fn about(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "bööm" => "an explosion: its sprite, sound and frame rate",
        "chär" => "a starting character: ship, money, date, location, opening text",
        "cölr" => "interface colours and fonts",
        "crön" => "a timed event: when it can happen, what it changes, news it posts",
        "dësc" => "a description: text shown for a ship, outfit, planet, mission and more",
        "düde" => "a mix of ships that appear together, with their government and AI",
        "flët" => "a fleet: a lead ship, escorts, government, where it appears",
        "gövt" => "a government: its allies, enemies, behaviour and crimes",
        "ïntf" => "the status bar's layout",
        "jünk" => "a commodity sold only in some places",
        "mïsn" => "a mission: where it's offered, its goals, cargo, ships and results",
        "nëbu" => "a nebula: its area of the map and its pictures",
        "öops" => "a planetary event: a price change or disaster on a stellar object",
        "oütf" => "an outfit: anything that can be bought and fitted to a ship",
        "përs" => "a named person: a unique ship with its own pilot and messages",
        "ränk" => "a rank with a government: pay, title and what it unlocks",
        "röid" => "an asteroid type: strength, debris and sprite",
        "shän" => "a ship's graphics: sprites and layers (lights, engines, shields), exit points",
        "shïp" => "a ship: its performance, defences, weapons, price and availability",
        "spïn" => "a sprite: which rlëD (or PICT) it uses, frame size and grid",
        "spöb" => "a stellar object: a planet or station, what it offers, its defences",
        "sÿst" => "a star system: position, links, stellar objects, traffic",
        "wëap" => "a weapon: damage, speed, guidance, graphics, sounds",
        "rlëD" | "rlë8" => "a sprite's frames",
        "PICT" => "a picture",
        "snd " => "a sound",
        "STR#" => "a list of strings",
        "STR " => "a string",
        "cicn" => "a colour icon",
        "TMPL" => "a template: how an editor shows a resource type",
        _ => return None,
    })
}

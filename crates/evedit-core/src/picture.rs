//! Pictures in place: a planet's landscape, the title screen, the main menu, and a new pilot's
//! intro (its pictures and the text that scrolls over them). Each comes from a picture fitted to
//! the one it replaces and is written as a 32-bit PICT, the way the games' own are.
//!
//! What the games show, from their data (EV Nova, and EV Override and Escape Velocity as their
//! TCs for Nova have them):
//!
//! - **Landscapes.** A planet (`spöb`) whose Custom Landscape is -1 shows `PICT` 10000 plus its
//!   Type, the number of the graphic it's drawn with (`spïn` 1000 + Type): so planets that look
//!   alike share one. All 147 of Nova's landable, inhabited planets on -1 have that picture. A
//!   landscape imported here is the planet's own: a new `PICT`, named in its Custom Landscape.
//!   Nova's are 612×285; EV's and EV Override's 333×271.
//! - **The start screen.** `PICT` 131 is the title shown while the game loads (832×624 in all
//!   three), `PICT` 8000 the main menu behind its buttons (Nova 1024×768, EV and EV Override
//!   832×760), and `PICT` 8100 the opening logo (Ambrosia's).
//! - **The intro.** A starting character (`chär`) names up to four pictures (`Picts 1`..`4`,
//!   shown `Delays` apart) and a description (`dësc`) as its Intro Text. Nova's pictures are
//!   8200-8202 at 1024×768 with no text; EV's and EV Override's one picture, 8200 at 640×480,
//!   with dësc 20000's text (empty in both). EVN-Native shows a character's text in a box after
//!   the pictures.
//! - **The About screen** scrolls `dësc` 32767's text; Nova's acknowledgements are 32766.

use crate::create::Base;
use crate::doc::{Change, Document, Step};
use crate::form;
use crate::spin::{pict_end, pict_rows, pict_start, rects};
use crate::sprite;
use crate::types::{self, Layout};
use evfiles::graphics::{self, Image};
use evfiles::{OsType, Resource, macroman};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};

pub const TITLE: i16 = 131;
pub const MENU: i16 = 8000;
pub const LOGO: i16 = 8100;
/// The About screen's text, which scrolls (all three games), and the text after it (Nova's
/// acknowledgements; EV's and EV Override's haikus, left empty).
pub const ABOUT: i16 = 32767;
pub const THANKS: i16 = 32766;
/// A planet on its default landscape shows this plus its Type.
pub const LANDSCAPES: i16 = 10000;

// --- pictures ------------------------------------------------------------------------------------

/// How a picture takes another's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Scaled to fill it, the overflow cut off evenly on both sides.
    Cover,
    /// Scaled to fit inside it, on black.
    Contain,
    /// Scaled to it, out of proportion if need be.
    Stretch,
    /// As it is.
    Keep,
}

impl Fit {
    pub fn parse(s: &str) -> Result<Fit, String> {
        match s {
            "cover" | "fill" | "crop" => Ok(Fit::Cover),
            "contain" | "fit" => Ok(Fit::Contain),
            "stretch" => Ok(Fit::Stretch),
            "keep" | "none" => Ok(Fit::Keep),
            _ => Err(format!("fit is cover, contain, stretch or keep, not {s:?}")),
        }
    }
}

/// For each output position along a line of `n_out`, the input positions it takes and their
/// weights: a tent as wide as one output step, so shrinking averages and growing blends.
fn weights(n_in: usize, n_out: usize) -> Vec<Vec<(usize, f32)>> {
    let scale = n_out as f32 / n_in as f32;
    let support = if scale < 1.0 { 1.0 / scale } else { 1.0 };
    (0..n_out)
        .map(|o| {
            let c = (o as f32 + 0.5) / scale - 0.5;
            let lo = (c - support).floor().max(0.0) as usize;
            let hi = ((c + support).ceil() as usize).min(n_in - 1);
            let mut w: Vec<(usize, f32)> = (lo..=hi).map(|i| (i, (1.0 - (i as f32 - c).abs() / support).max(0.0))).filter(|(_, w)| *w > 0.0).collect();
            if w.is_empty() {
                w.push((c.round().clamp(0.0, (n_in - 1) as f32) as usize, 1.0));
            }
            let sum: f32 = w.iter().map(|(_, w)| w).sum();
            w.iter_mut().for_each(|(_, x)| *x /= sum);
            w
        })
        .collect()
}

/// `img` resampled to `w`×`h`, colours weighted by their alpha so clear pixels don't darken edges.
pub fn resize(img: &Image, w: usize, h: usize) -> Image {
    if (img.width, img.height) == (w, h) || img.width == 0 || img.height == 0 {
        return img.clone();
    }
    let (iw, ih) = (img.width, img.height);
    let px: Vec<[f32; 4]> = img
        .rgba
        .chunks_exact(4)
        .map(|p| {
            let a = p[3] as f32 / 255.0;
            [p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a, p[3] as f32]
        })
        .collect();
    let wx = weights(iw, w);
    let mut mid = vec![[0f32; 4]; w * ih];
    for y in 0..ih {
        for (x, ws) in wx.iter().enumerate() {
            let mut acc = [0f32; 4];
            for &(i, k) in ws {
                let p = px[y * iw + i];
                (0..4).for_each(|c| acc[c] += p[c] * k);
            }
            mid[y * w + x] = acc;
        }
    }
    let wy = weights(ih, h);
    let mut out = Image::new(w, h);
    for (y, ws) in wy.iter().enumerate() {
        for x in 0..w {
            let mut acc = [0f32; 4];
            for &(i, k) in ws {
                let p = mid[i * w + x];
                (0..4).for_each(|c| acc[c] += p[c] * k);
            }
            let a = acc[3] / 255.0;
            let o = (y * w + x) * 4;
            for (v, s) in out.rgba[o..o + 3].iter_mut().zip(&acc) {
                *v = if a > 0.0 { (s / a).round().clamp(0.0, 255.0) as u8 } else { 0 };
            }
            out.rgba[o + 3] = acc[3].round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// `img` made `w`×`h` as `fit` says.
pub fn fitted(img: &Image, w: usize, h: usize, fit: Fit) -> Image {
    let (iw, ih) = (img.width as f64, img.height as f64);
    match fit {
        Fit::Keep => img.clone(),
        Fit::Stretch => resize(img, w, h),
        Fit::Cover => {
            let s = (w as f64 / iw).max(h as f64 / ih);
            let (sw, sh) = (((iw * s).round() as usize).max(w), ((ih * s).round() as usize).max(h));
            resize(img, sw, sh).crop((sw - w) / 2, (sh - h) / 2, w, h)
        }
        Fit::Contain => {
            let s = (w as f64 / iw).min(h as f64 / ih);
            let (sw, sh) = (((iw * s).round() as usize).clamp(1, w), ((ih * s).round() as usize).clamp(1, h));
            let small = resize(img, sw, sh);
            let mut out = Image::new(w, h);
            out.rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            let (ox, oy) = ((w - sw) / 2, (h - sh) / 2);
            for y in 0..sh {
                let d = ((oy + y) * w + ox) * 4;
                out.rgba[d..d + sw * 4].copy_from_slice(&small.rgba[y * sw * 4..(y + 1) * sw * 4]);
            }
            out
        }
    }
}

/// A picture in millions of colours: a 32-bit `DirectBitsRect`, each row's red, green and blue
/// packed, as Nova's own pictures are (and as Photoshop wrote them). Clear pixels are black.
pub fn pict32(img: &Image) -> Result<Vec<u8>, String> {
    let (w, h) = (img.width, img.height);
    if w == 0 || h == 0 || w > 4095 || h > 4095 {
        return Err(format!("a {w}×{h} picture won't fit a PICT (4095 on a side at most)"));
    }
    let row_bytes = w * 4;
    let mut d = pict_start(w, h);
    d.extend([0x00, 0x9A]);
    d.extend([0, 0, 0, 0xFF]); // baseAddr, as QuickDraw writes it for direct pixels
    d.extend((0x8000u16 | row_bytes as u16).to_be_bytes());
    for v in [0u16, 0, h as u16, w as u16] {
        d.extend(v.to_be_bytes());
    }
    // pmVersion, packType 4 (each component packed), packSize, hRes, vRes, pixelType (RGBDirect),
    // pixelSize 32, cmpCount 3, cmpSize 8, planeBytes, pmTable, pmReserved
    d.extend([0, 0, 0, 4, 0, 0, 0, 0, 0, 0x48, 0, 0, 0, 0x48, 0, 0, 0, 0x10, 0, 32, 0, 3, 0, 8]);
    d.extend([0; 12]);
    rects(&mut d, w, h);
    d.extend([0x00, 0x40]); // ditherCopy, as Nova's own
    let rows = (0..h).map(|y| {
        let mut row = vec![0u8; w * 3];
        for x in 0..w {
            let p = &img.rgba[(y * w + x) * 4..(y * w + x) * 4 + 4];
            let a = p[3] as u32;
            for c in 0..3 {
                row[c * w + x] = ((p[c] as u32 * a + 127) / 255) as u8;
            }
        }
        row
    });
    pict_rows(&mut d, rows, row_bytes);
    Ok(pict_end(d))
}

// --- in a plug-in --------------------------------------------------------------------------------

/// A picture as the game would find it: this plug-in's, else the base game's.
#[derive(Clone, Debug, Serialize)]
pub struct PictureView {
    pub id: i16,
    pub name: String,
    pub width: usize,
    pub height: usize,
    /// This plug-in's own (else the base game's).
    pub own: bool,
    /// The picture as a PNG (base64), when asked for.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub png: String,
}

/// What putting a picture in place made or changed.
#[derive(Debug, Serialize)]
pub struct Placed {
    /// The `PICT` the game now shows there (or the `dësc` for intro text).
    pub id: i16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<usize>,
    /// The resources made or changed, such as `PICT 10064`, `spöb 128`.
    pub resources: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// A planet's landscape: which picture it shows, and who else shows it.
#[derive(Debug, Serialize)]
pub struct Landscape {
    pub planet: i16,
    pub name: String,
    /// The `PICT` it shows.
    pub id: i16,
    /// Named in its Custom Landscape (else the default for its Type).
    pub custom: bool,
    /// The picture is there, in this plug-in or the base game.
    pub exists: bool,
    /// This plug-in has the picture.
    pub own: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<usize>,
    /// Other planets (this plug-in's, else the base game's) that show the same picture.
    pub shared_with: Vec<i16>,
}

/// The pictures and text a game starts with.
#[derive(Debug, Serialize)]
pub struct StartScreen {
    /// `title` (131), `menu` (8000) and `logo` (8100): each as the game finds it, if it has it.
    pub screens: Vec<Screen>,
    /// The About screen's scrolling text (32767) and the one after it (32766).
    pub texts: Vec<Text>,
    /// Each starting character's intro.
    pub intros: Vec<Intro>,
}

#[derive(Debug, Serialize)]
pub struct Screen {
    pub key: &'static str,
    pub label: &'static str,
    pub id: i16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<PictureView>,
}

#[derive(Debug, Serialize)]
pub struct Text {
    pub key: &'static str,
    pub label: &'static str,
    /// The `dësc`.
    pub id: i16,
    pub name: String,
    pub text: String,
    /// The game or this plug-in has it.
    pub exists: bool,
    /// This plug-in has it.
    pub own: bool,
}

#[derive(Debug, Serialize)]
pub struct Intro {
    /// The `chär`'s ID and name.
    pub id: i16,
    pub name: String,
    /// This plug-in has the `chär` (else it's the base game's).
    pub own: bool,
    /// Slots 1-4: the picture's ID (-1: none), how long it shows, and the picture.
    pub pictures: Vec<IntroPicture>,
    /// The `dësc` scrolled over them, if it names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<IntroText>,
}

#[derive(Debug, Serialize)]
pub struct IntroPicture {
    pub slot: usize,
    pub id: i16,
    pub delay: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<PictureView>,
}

#[derive(Debug, Serialize)]
pub struct IntroText {
    pub id: i16,
    pub text: String,
    pub own: bool,
}

fn tree(kind: &str) -> Result<&'static [crate::tmpl::Node], String> {
    types::tree(Layout::Nova, kind).ok_or_else(|| format!("no template for {kind}"))
}

fn value(kind: &str, r: &Resource, label: &str) -> Result<i64, String> {
    let f = form::read(tree(kind)?, &r.data, r.id);
    f.find(label)?.value.as_i64().ok_or_else(|| format!("{kind} {}'s {label} isn't a number", r.id))
}

fn text(kind: &str, r: &Resource, label: &str) -> Result<String, String> {
    let f = form::read(tree(kind)?, &r.data, r.id);
    Ok(f.find(label)?.value.as_str().unwrap_or_default().to_string())
}

fn with(kind: &str, r: &Resource, label: &str, v: Value) -> Result<Vec<u8>, String> {
    form::write(tree(kind)?, &r.data, r.id, label, &v)
}

/// The landscape a planet record shows, and whether its Custom Landscape names it.
fn landscape_of(r: &Resource) -> Result<(i16, bool), String> {
    let custom = value("spöb", r, "Custom Landscape")?;
    if custom > 0 {
        return Ok((custom as i16, true));
    }
    let ty = value("spöb", r, "Type")?;
    Ok(((LANDSCAPES as i64 + ty).clamp(i16::MIN as i64, i16::MAX as i64) as i16, false))
}

/// A picture's size from its frame, without reading its pixels.
fn size_of(r: &Resource) -> Option<(usize, usize)> {
    let v = |i: usize| r.data.get(i..i + 2).map(|b| i16::from_be_bytes([b[0], b[1]]) as i64);
    let (w, h) = (v(8)? - v(4)?, v(6)? - v(2)?);
    (w > 0 && h > 0).then_some((w as usize, h as usize))
}

impl Document {
    /// This file's `kind id`, else the base game's, and whether it's this file's.
    fn either<'a>(&'a self, kind: &str, id: i16, base: Option<&'a Base>) -> Option<(&'a Resource, bool)> {
        match self.find_last(kind, id).and_then(|at| self.res(at).ok()) {
            Some(r) => Some((r, true)),
            None => base.and_then(|b| b.get(kind, id)).map(|r| (r, false)),
        }
    }

    /// Every record of `kind` as the game will have them: this file's, and the base's it doesn't
    /// replace.
    fn all_of<'a>(&'a self, kind: &str, base: Option<&'a Base>) -> Vec<&'a Resource> {
        let Some(t) = OsType::parse(kind) else { return vec![] };
        let mut out: Vec<&Resource> = self.parts.iter().flat_map(|p| p.resources.resources.iter()).filter(|r| r.kind == t).collect();
        let mine: BTreeSet<i16> = out.iter().map(|r| r.id).collect();
        if let Some(b) = base {
            out.extend(b.files.iter().flat_map(|(_, f)| f.resources.iter()).filter(|r| r.kind == t && !mine.contains(&r.id)));
        }
        out
    }

    /// A `PICT` as the game would find it, with its PNG if `png`.
    pub fn picture(&self, id: i16, base: Option<&Base>, png: bool) -> Result<Option<PictureView>, String> {
        let Some((r, own)) = self.either("PICT", id, base) else { return Ok(None) };
        let img = graphics::pict(&r.data).map_err(|e| format!("PICT {id} doesn't read: {e}"))?;
        Ok(Some(PictureView {
            id,
            name: r.name_text(),
            width: img.width,
            height: img.height,
            own,
            png: if png { sprite::base64(&img.png()) } else { String::new() },
        }))
    }

    /// A change that makes `PICT id` hold `data`: replaced if this file has it, else added beside
    /// `near`.
    fn put_pict(&self, id: i16, name: &str, data: Vec<u8>, near: &[(&str, i16)]) -> Result<Change, String> {
        Ok(match self.find_last("PICT", id) {
            Some(at) => Change::Data { at, before: self.res(at)?.data.clone(), after: data },
            None => {
                let mut res = Resource::new(OsType::parse("PICT").unwrap(), id, "", data);
                res.name = macroman::encode(name).unwrap_or_default();
                Change::Add { part: self.home_part(near), res }
            }
        })
    }

    /// A change that makes this file's `kind id` hold `data`: its own changed, or the base
    /// game's copied in with it (and a note that it replaces the game's).
    fn put_record(&self, kind: &str, from: &Resource, own: bool, data: Vec<u8>, base: Option<&Base>, notes: &mut Vec<String>) -> Result<Change, String> {
        if own {
            let at = self.find_last(kind, from.id).ok_or("not found")?;
            return Ok(Change::Data { at, before: from.data.clone(), after: data });
        }
        let mut res = from.clone();
        res.data = data;
        notes.push(format!(
            "{kind} {} \"{}\" is in this plug-in now: a copy of {}'s, changed",
            from.id,
            from.name_text(),
            base.map(|b| b.game.as_str()).unwrap_or("the game")
        ));
        Ok(Change::Add { part: self.home_part(&[(kind, from.id)]), res })
    }

    fn step(&mut self, label: String, changes: Vec<Change>) {
        for c in &changes {
            self.apply(c, true);
        }
        self.push(Step { label, changes });
    }

    fn made(changes: &[Change], doc: &Document) -> Vec<String> {
        changes
            .iter()
            .filter_map(|c| match c {
                Change::Add { res, .. } => Some(format!("{} {}", res.kind.text(), res.id)),
                Change::Data { at, .. } => doc.res(*at).ok().map(|r| format!("{} {}", r.kind.text(), r.id)),
                _ => None,
            })
            .collect()
    }

    /// A `PICT` ID free in this file and the base, from `from` up, that no planet's Type would
    /// make its default landscape.
    fn free_pict(&self, from: i16, base: Option<&Base>) -> Result<i16, String> {
        let types: BTreeSet<i16> = (1000..2000).filter(|i| self.find_last("spïn", *i).is_some() || base.is_some_and(|b| b.has("spïn", *i))).map(|i| i - 1000).collect();
        let taken = |k: &str, id: i16| {
            self.find_last(k, id).is_some() || base.is_some_and(|b| b.has(k, id)) || (k == "PICT" && types.contains(&(id - LANDSCAPES)))
        };
        crate::ids::free("PICT", 1, Some(from), taken).first().copied().ok_or_else(|| "no free PICT IDs left".to_string())
    }

    /// The landscape planet `id` shows.
    pub fn landscape(&self, id: i16, base: Option<&Base>) -> Result<Landscape, String> {
        let (r, _) = self.either("spöb", id, base).ok_or_else(|| format!("no planet (spöb) {id} here or in the base game"))?;
        let (pict, custom) = landscape_of(r)?;
        let pic = self.either("PICT", pict, base);
        let shared_with = self
            .all_of("spöb", base)
            .into_iter()
            .filter(|o| o.id != id && landscape_of(o).is_ok_and(|(p, _)| p == pict))
            .map(|o| o.id)
            .collect();
        let size = pic.and_then(|(r, _)| size_of(r));
        Ok(Landscape {
            planet: id,
            name: r.name_text(),
            id: pict,
            custom,
            exists: pic.is_some(),
            own: pic.is_some_and(|(_, own)| own),
            width: size.map(|s| s.0),
            height: size.map(|s| s.1),
            shared_with,
        })
    }

    /// The game's usual landscape size: its most common, else Nova's.
    fn landscape_size(&self, base: Option<&Base>) -> (usize, usize) {
        let mut count: std::collections::HashMap<(usize, usize), usize> = Default::default();
        for r in self.all_of("PICT", base).into_iter().filter(|r| (LANDSCAPES..13000).contains(&r.id)) {
            if let Some(s) = size_of(r) {
                *count.entry(s).or_default() += 1;
            }
        }
        count.into_iter().max_by_key(|(s, n)| (*n, *s)).map(|(s, _)| s).unwrap_or((612, 285))
    }

    /// `img` as planet `id`'s landscape, fitted to the picture it shows now (or the game's usual
    /// size): the planet's own picture, so others that looked the same keep theirs. One undoable
    /// step; the planet comes into this plug-in if it was only the base game's.
    pub fn set_landscape(&mut self, id: i16, img: &Image, fit: Fit, base: Option<&Base>) -> Result<Placed, String> {
        self.need_nova()?;
        let now = self.landscape(id, base)?;
        let (w, h) = match (now.width, now.height) {
            (Some(w), Some(h)) => (w, h),
            _ => self.landscape_size(base),
        };
        let pic = fitted(img, w, h, fit);
        let data = pict32(&pic)?;
        let (r, own) = self.either("spöb", id, base).ok_or("no planet")?;
        let r = r.clone();
        let mut notes = Vec::new();
        let mut changes = Vec::new();
        let pict = if now.custom && now.own && now.shared_with.is_empty() {
            now.id
        } else {
            let p = self.free_pict(LANDSCAPES, base)?;
            let rec = with("spöb", &r, "Custom Landscape", json!(p))?;
            changes.push(self.put_record("spöb", &r, own, rec, base, &mut notes)?);
            if !now.shared_with.is_empty() {
                notes.push(format!("PICT {} stays as it was for the {} other planets that show it", now.id, now.shared_with.len()));
            }
            p
        };
        changes.insert(0, self.put_pict(pict, &format!("{} landscape", r.name_text()), data, &[("spöb", id)])?);
        let resources = Self::made(&changes, self);
        self.step(format!("a landscape for {}", r.name_text()), changes);
        Ok(Placed { id: pict, width: Some(w), height: Some(h), resources, notes })
    }

    /// The title, main menu, opening logo and each starting character's intro, as the game finds
    /// them, with PNGs if `png`.
    pub fn start_screen(&self, base: Option<&Base>, png: bool) -> Result<StartScreen, String> {
        // each character's intro shows the same few pictures: each is read once
        let mut seen: HashMap<i16, Option<PictureView>> = HashMap::new();
        let mut picture = |id: i16| seen.entry(id).or_insert_with(|| self.picture(id, base, png).unwrap_or(None)).clone();
        let mut screens = Vec::new();
        for (key, label, id) in [("title", "Title (while it loads)", TITLE), ("menu", "Main menu", MENU), ("logo", "Opening logo", LOGO)] {
            screens.push(Screen { key, label, id, picture: picture(id) });
        }
        let mut texts = Vec::new();
        for (key, label, id) in [("about", "About screen (scrolls)", ABOUT), ("thanks", "Acknowledgements", THANKS)] {
            let (name, text, exists, own) = match self.either("dësc", id, base) {
                Some((d, own)) => (d.name_text(), self::text("dësc", d, "Description")?, true, own),
                None => (String::new(), String::new(), false, false),
            };
            texts.push(Text { key, label, id, name, text, exists, own });
        }
        let mut intros = Vec::new();
        let mut chars = self.all_of("chär", base);
        chars.sort_by_key(|r| r.id);
        for r in chars {
            let own = self.find_last("chär", r.id).is_some();
            let mut pictures = Vec::new();
            for slot in 1..=4 {
                let id = value("chär", r, &format!("Picts {slot}"))? as i16;
                let delay = value("chär", r, &format!("Delays {slot}"))?;
                let picture = if id > 0 { picture(id) } else { None };
                pictures.push(IntroPicture { slot, id, delay, picture });
            }
            let t = value("chär", r, "Intro Text")? as i16;
            let text = if t > 0 {
                match self.either("dësc", t, base) {
                    Some((d, own)) => Some(IntroText { id: t, text: text("dësc", d, "Description")?, own }),
                    None => Some(IntroText { id: t, text: String::new(), own: false }),
                }
            } else {
                None
            };
            intros.push(Intro { id: r.id, name: r.name_text(), own, pictures, text });
        }
        Ok(StartScreen { screens, texts, intros })
    }

    /// `img` as `PICT id` (the title, the main menu, the logo, any picture), fitted to the one it
    /// replaces. One undoable step.
    pub fn set_picture(&mut self, id: i16, img: &Image, fit: Fit, base: Option<&Base>) -> Result<Placed, String> {
        self.need_nova()?;
        let now = self.picture(id, base, false)?;
        let pic = match &now {
            Some(p) => fitted(img, p.width, p.height, fit),
            None => img.clone(),
        };
        let name = now.as_ref().map(|p| p.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| match id {
            TITLE => "Title".into(),
            MENU => "Main menu".into(),
            LOGO => "Opening logo".into(),
            _ => String::new(),
        });
        let mut notes = Vec::new();
        if let (Some(p), Some(b)) = (&now, base)
            && !p.own
        {
            notes.push(format!("PICT {id} replaces {}'s", b.game));
        }
        let c = self.put_pict(id, &name, pict32(&pic)?, &[("PICT", id)])?;
        self.step(format!("picture {id}"), vec![c]);
        Ok(Placed { id, width: Some(pic.width), height: Some(pic.height), resources: vec![format!("PICT {id}")], notes })
    }

    /// `img` as picture `slot` (1-4) of starting character `id`'s intro: the picture it names
    /// replaced (fitted to it), or a new one named there, shown for `delay` (else as long as its
    /// first). One undoable step; the character comes into this plug-in if it must change.
    pub fn set_intro_picture(&mut self, id: i16, slot: usize, img: &Image, fit: Fit, delay: Option<i64>, base: Option<&Base>) -> Result<Placed, String> {
        self.need_nova()?;
        if !(1..=4).contains(&slot) {
            return Err("an intro has pictures 1 to 4".into());
        }
        let (r, own) = self.either("chär", id, base).ok_or_else(|| format!("no starting character (chär) {id} here or in the base game"))?;
        let r = r.clone();
        let now = value("chär", &r, &format!("Picts {slot}"))? as i16;
        let mut notes = Vec::new();
        let mut changes = Vec::new();
        // the size the game's intro pictures are, else the main menu's
        let like = [now, value("chär", &r, "Picts 1")? as i16, MENU].into_iter().filter(|p| *p > 0).find_map(|p| self.picture(p, base, false).ok().flatten());
        let pic = match &like {
            Some(p) => fitted(img, p.width, p.height, fit),
            None => img.clone(),
        };
        let data = pict32(&pic)?;
        let pict = if now > 0 {
            let users: Vec<i16> = self
                .all_of("chär", base)
                .into_iter()
                .filter(|o| o.id != id && (1..=4).any(|s| value("chär", o, &format!("Picts {s}")).is_ok_and(|v| v == now as i64)))
                .map(|o| o.id)
                .collect();
            if !users.is_empty() {
                notes.push(format!("PICT {now} is in the intros of chär {users:?} too"));
            }
            if let Some(d) = delay {
                let rec = with("chär", &r, &format!("Delays {slot}"), json!(d))?;
                changes.push(self.put_record("chär", &r, own, rec, base, &mut notes)?);
            }
            now
        } else {
            let p = self.free_pict(8200, base)?;
            let first = value("chär", &r, "Delays 1")?;
            let d = delay.unwrap_or(if first > 0 { first } else { 45 });
            let mut rec = r.clone();
            rec.data = with("chär", &rec, &format!("Picts {slot}"), json!(p))?;
            rec.data = with("chär", &rec, &format!("Delays {slot}"), json!(d))?;
            changes.push(self.put_record("chär", &r, own, rec.data, base, &mut notes)?);
            p
        };
        changes.insert(0, self.put_pict(pict, &format!("Intro {slot}"), data, &[("chär", id)])?);
        let resources = Self::made(&changes, self);
        self.step(format!("intro picture {slot}"), changes);
        Ok(Placed { id: pict, width: Some(pic.width), height: Some(pic.height), resources, notes })
    }

    /// `text` as description `id` (the About screen's is 32767): this plug-in's changed, or the
    /// base game's copied in and changed, or a new one. One undoable step.
    pub fn set_description(&mut self, id: i16, text: &str, base: Option<&Base>) -> Result<Placed, String> {
        self.need_nova()?;
        let mut notes = Vec::new();
        let change = match self.either("dësc", id, base) {
            Some((d, own)) => {
                let d = d.clone();
                let rec = with("dësc", &d, "Description", json!(text))?;
                self.put_record("dësc", &d, own, rec, base, &mut notes)?
            }
            None => {
                let mut d = Resource::new(OsType::parse("dësc").unwrap(), id, "", crate::create::blank_record("dësc", id)?);
                d.data = with("dësc", &d, "Description", json!(text))?;
                if id == ABOUT {
                    d.name = macroman::encode("About text").unwrap_or_default();
                }
                Change::Add { part: self.home_part(&[("dësc", id)]), res: d }
            }
        };
        let changes = vec![change];
        let resources = Self::made(&changes, self);
        self.step(format!("text {id}"), changes);
        Ok(Placed { id, width: None, height: None, resources, notes })
    }

    /// `text` as starting character `id`'s intro text: the description it names changed, or a
    /// new one named there. One undoable step.
    pub fn set_intro_text(&mut self, id: i16, text: &str, base: Option<&Base>) -> Result<Placed, String> {
        self.need_nova()?;
        let (r, own) = self.either("chär", id, base).ok_or_else(|| format!("no starting character (chär) {id} here or in the base game"))?;
        let r = r.clone();
        let now = value("chär", &r, "Intro Text")? as i16;
        let mut notes = Vec::new();
        let mut changes = Vec::new();
        let desc = if now > 0 && let Some((d, own)) = self.either("dësc", now, base) {
            let d = d.clone();
            let rec = with("dësc", &d, "Description", json!(text))?;
            changes.push(self.put_record("dësc", &d, own, rec, base, &mut notes)?);
            now
        } else {
            let taken = |k: &str, i: i16| self.find_last(k, i).is_some() || base.is_some_and(|b| b.has(k, i));
            let n = if now > 0 { now } else { *crate::ids::free("dësc", 1, Some(20000), taken).first().ok_or("no free dësc IDs left")? };
            let mut d = Resource::new(OsType::parse("dësc").unwrap(), n, "", crate::create::blank_record("dësc", n)?);
            d.name = macroman::encode(&format!("{} intro", r.name_text().trim_start_matches('.'))).unwrap_or_default();
            d.data = with("dësc", &d, "Description", json!(text))?;
            changes.push(Change::Add { part: self.home_part(&[("chär", id)]), res: d });
            if now <= 0 {
                let rec = with("chär", &r, "Intro Text", json!(n))?;
                changes.push(self.put_record("chär", &r, own, rec, base, &mut notes)?);
            }
            n
        };
        let resources = Self::made(&changes, self);
        self.step("intro text".into(), changes);
        Ok(Placed { id: desc, width: None, height: None, resources, notes })
    }
}

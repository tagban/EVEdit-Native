//! The sprite spinner: one top-down picture of a ship (or a weapon, an asteroid) turned into the
//! frames a game draws it with, and packed the way that game reads them.
//!
//! What the games want, checked against their own data and EVN-Native's `evfiles`:
//!
//! - **Frames turn clockwise from facing up.** Frame 0 faces up; each next frame is turned
//!   clockwise by a full turn over the frame count (10° for 36). Nova's ships and the EV and EV
//!   Override TCs' all run this way.
//! - **EV Nova:** ships take 36 frames a turn (64 for the big ones), in 1, 3 or 6 sets, square
//!   frames from 24 to 192 pixels. The frames are an `rlëD` (or `rlë8`); a ship's `shän` names
//!   it (Base Sprite, Base Set Count, Base Frame Size, Frames Per Rotation); weapons and other
//!   objects use a `spïn` (Sprite, Mask, Frame Size, Grid Size).
//! - **The camera.** EV and EV Override ships are seen from straight above: a long ship facing
//!   up is as long as facing right (median 1.0 over 160 EV and 116 EV Override ships). Nova's
//!   are rendered from a tilted camera: facing up they're about three quarters as long (median
//!   0.745 over 19 long ships in Nova Ships 1 and 2, quartiles 0.70 and 0.77). So for Nova the
//!   turned frames are squashed top to bottom by [`NOVA_SQUASH`]: flat art then looks like it
//!   was seen by Nova's camera. Art should be drawn straight from above.
//! - **Escape Velocity and EV Override:** every ship sprite is a 6 × 6 grid of 36 square frames,
//!   row by row, in a `PICT`, with a mask `PICT` the same size that is black where the sprite
//!   shows. A `spïn` names both: SpritesID, MasksID, xSize, ySize, xTiles, yTiles (the Bibles).
//!   Ships' `spïn`s are 128-191, one a ship. The Bibles ask for frame widths that are a multiple
//!   of 8, and for no more than 10 rows or columns.
//!
//! The art keeps its own size unless it's too big for the frame (then it's made smaller), so
//! pixel art stays pixel for pixel and a big render shrinks to fit. Frames are drawn by sampling
//! the picture 16 times a pixel, so turned edges are smooth; then each pixel either shows or
//! doesn't, as the games draw them. The picture's own shading turns with
//! it: a light that stays put needs a 3D model, which is for later.

use crate::doc::{Change, Document, Step};
use crate::sprite;
use crate::types::Layout;
use evfiles::graphics::{self, Image};
use evfiles::{OsType, Resource};
use serde::Serialize;

/// How finely each frame pixel samples the picture, a side.
const SUPERSAMPLE: usize = 4;

/// How Nova's camera shortens a ship facing up or down, against facing sideways.
pub const NOVA_SQUASH: f64 = 0.75;

/// How a picture is turned: frames a turn, the frame's side, and the squash top to bottom.
/// Left out, each is the game's own: 36 frames, the size the art needs ([`fit`]), and
/// [`NOVA_SQUASH`] for Nova or none (1) for EV and EV Override.
#[derive(Clone, Copy, Debug, Default)]
pub struct Turn {
    pub frames: Option<usize>,
    pub size: Option<usize>,
    pub squash: Option<f64>,
}

/// The frame size [`fit`] picks at most: bigger art is made smaller unless a size is asked for.
pub const FIT_MAX: usize = 128;

/// What shows of a picture: its box, its middle, and how far it reaches from that middle.
struct Shape {
    cx: f64,
    cy: f64,
    reach: f64,
}

fn shape(art: &Image, pivot: Option<(f64, f64)>) -> Option<Shape> {
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for y in 0..art.height {
        for x in 0..art.width {
            if art.rgba[(y * art.width + x) * 4 + 3] >= 128 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x0 == usize::MAX {
        return None;
    }
    let (cx, cy) = pivot.unwrap_or(((x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0));
    let mut reach: f64 = 0.0;
    for y in y0..y1 {
        for x in x0..x1 {
            if art.rgba[(y * art.width + x) * 4 + 3] >= 128 {
                for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    reach = reach.max(((x as f64 + dx - cx).powi(2) + (y as f64 + dy - cy).powi(2)).sqrt());
                }
            }
        }
    }
    Some(Shape { cx, cy, reach })
}

/// The frame size a picture needs to turn at its own size without touching the frame's edge: a
/// multiple of 8 (as EV and EV Override ask), from 8 up to [`FIT_MAX`].
pub fn fit(art: &Image) -> usize {
    match shape(&keyed(art), None) {
        Some(s) => ((2.0 * s.reach + 1.0).ceil() as usize).div_ceil(8).clamp(1, FIT_MAX / 8) * 8,
        None => 8,
    }
}

/// The frames of `art` turning: `count` frames of `size` × `size`, frame 0 as drawn (facing up),
/// each next one turned clockwise about the middle of what shows, then squashed top to bottom
/// by `squash` (1 for none). The picture keeps its own size, pixel for pixel in frame 0 when
/// there's no squash, unless it's too big to turn in the frame; then it's made smaller to fit.
/// A picture with nothing see-through has the colour of its top-left corner taken as
/// background.
pub fn spin(art: &Image, count: usize, size: usize, squash: f64) -> Result<Vec<Image>, String> {
    if !(1..=256).contains(&count) {
        return Err(format!("{count} frames: a turn takes 1 to 256"));
    }
    if !(0.25..=1.0).contains(&squash) {
        return Err(format!("a squash of {squash}: it's 0.25 to 1 (1 for none, {NOVA_SQUASH} for Nova's camera)"));
    }
    if !(8..=640).contains(&size) {
        return Err(format!("frames of {size} pixels: they're 8 to 640"));
    }
    let mut art = keyed(art);
    let half = size as f64 / 2.0;
    let room = half - 0.5;
    let s = shape(&art, None).ok_or("the picture has nothing that shows")?;
    // Much bigger art is first made smaller by whole steps, averaging, so no detail is skipped.
    let step = (s.reach / room).floor() as usize;
    if step >= 2 {
        art = shrink(&art, step);
    }
    let s = shape(&art, None).ok_or("the picture has nothing that shows")?;
    // The middle on the pixel grid, so art that fits lands in frame 0 pixel for pixel.
    let snap = |c: f64| (c - half).round() + half;
    let s = shape(&art, Some((snap(s.cx), snap(s.cy)))).unwrap();
    let scale = (room / s.reach).min(1.0);
    let n = (SUPERSAMPLE * SUPERSAMPLE) as f64;
    let mut frames = Vec::with_capacity(count);
    for k in 0..count {
        let t = (k as f64) * std::f64::consts::TAU / count as f64;
        let (sin, cos) = t.sin_cos();
        let mut f = Image::new(size, size);
        for py in 0..size {
            for px in 0..size {
                let mut acc = [0.0f64; 4];
                for sy in 0..SUPERSAMPLE {
                    for sx in 0..SUPERSAMPLE {
                        let ox = px as f64 + (sx as f64 + 0.5) / SUPERSAMPLE as f64 - half;
                        let oy = (py as f64 + (sy as f64 + 0.5) / SUPERSAMPLE as f64 - half) / squash;
                        // turned back by t (the frame is turned clockwise by t), then into the picture
                        let ax = (ox * cos + oy * sin) / scale + s.cx;
                        let ay = (-ox * sin + oy * cos) / scale + s.cy;
                        let c = sample(&art, ax, ay);
                        for i in 0..4 {
                            acc[i] += c[i];
                        }
                    }
                }
                if acc[3] / n >= 0.5 {
                    let o = (py * size + px) * 4;
                    for i in 0..3 {
                        f.rgba[o + i] = (acc[i] / acc[3]).round().clamp(0.0, 255.0) as u8;
                    }
                    f.rgba[o + 3] = 255;
                }
            }
        }
        frames.push(f);
    }
    Ok(frames)
}

/// The picture with its background see-through, if it has none.
fn keyed(art: &Image) -> Image {
    if art.rgba.chunks_exact(4).any(|p| p[3] < 255) || art.rgba.len() < 4 {
        return art.clone();
    }
    let key: [u8; 3] = art.rgba[0..3].try_into().unwrap();
    let mut out = art.clone();
    for p in out.rgba.chunks_exact_mut(4) {
        if (0..3).all(|i| (p[i] as i32 - key[i] as i32).abs() <= 8) {
            p[3] = 0;
        }
    }
    out
}

/// The picture `step` times smaller each way, each pixel the average of the ones it covers
/// (colours weighted by how much each shows).
fn shrink(img: &Image, step: usize) -> Image {
    let (w, h) = (img.width.div_ceil(step), img.height.div_ceil(step));
    let mut out = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f64; 4];
            for sy in y * step..((y + 1) * step).min(img.height) {
                for sx in x * step..((x + 1) * step).min(img.width) {
                    let o = (sy * img.width + sx) * 4;
                    let a = img.rgba[o + 3] as f64;
                    for (i, v) in acc.iter_mut().take(3).enumerate() {
                        *v += img.rgba[o + i] as f64 * a;
                    }
                    acc[3] += a;
                }
            }
            let o = (y * w + x) * 4;
            if acc[3] > 0.0 {
                for i in 0..3 {
                    out.rgba[o + i] = (acc[i] / acc[3]).round() as u8;
                }
                out.rgba[o + 3] = (acc[3] / (step * step) as f64).round() as u8;
            }
        }
    }
    out
}

/// The picture's pixel at a point (each frame pixel takes 16 of these, so edges come out
/// smooth while art at its own size stays sharp). Returns red, green and blue times alpha, and
/// alpha, from 0 to 1 for alpha.
fn sample(img: &Image, x: f64, y: f64) -> [f64; 4] {
    let (sx, sy) = (x.floor(), y.floor());
    if sx < 0.0 || sy < 0.0 || sx as usize >= img.width || sy as usize >= img.height {
        return [0.0; 4];
    }
    let o = (sy as usize * img.width + sx as usize) * 4;
    let a = img.rgba[o + 3] as f64 / 255.0;
    [img.rgba[o] as f64 * a, img.rgba[o + 1] as f64 * a, img.rgba[o + 2] as f64 * a, a]
}

// --- QuickDraw pictures, for EV and EV Override ------------------------------------------------

/// PackBits, as QuickDraw packs a row: runs of 2 or more equal bytes, literals between.
fn pack_bits(row: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < row.len() {
        let mut run = 1;
        while i + run < row.len() && run < 128 && row[i + run] == row[i] {
            run += 1;
        }
        if run >= 2 {
            out.push((257 - run) as u8);
            out.push(row[i]);
            i += run;
        } else {
            let start = i;
            while i < row.len() && i - start < 128 && !(i + 1 < row.len() && row[i + 1] == row[i]) {
                i += 1;
            }
            if i == start {
                i += 1;
            }
            out.push((i - start - 1) as u8);
            out.extend_from_slice(&row[start..i]);
        }
    }
    out
}

/// A version 2 picture's start: its size and frame, the version, and the header (72 dpi).
pub(crate) fn pict_start(w: usize, h: usize) -> Vec<u8> {
    let mut d = vec![0, 0];
    for v in [0u16, 0, h as u16, w as u16] {
        d.extend(v.to_be_bytes());
    }
    d.extend([0x00, 0x11, 0x02, 0xFF, 0x0C, 0x00]);
    d.extend([0xFF, 0xFE, 0, 0, 0, 0x48, 0, 0, 0, 0x48, 0, 0]);
    for v in [0u16, 0, h as u16, w as u16] {
        d.extend(v.to_be_bytes());
    }
    d.extend([0, 0, 0, 0]);
    d.extend([0x00, 0x1E]); // DefHilite
    d.extend([0x00, 0x01, 0x00, 0x0A, 0, 0, 0, 0]); // the clip region: the frame
    d.extend((h as u16).to_be_bytes());
    d.extend((w as u16).to_be_bytes());
    d
}

/// The rows of a bitmap or pixel map, packed when they're 8 bytes or more.
pub(crate) fn pict_rows(d: &mut Vec<u8>, rows: impl Iterator<Item = Vec<u8>>, row_bytes: usize) {
    for row in rows {
        if row_bytes < 8 {
            d.extend(row);
        } else {
            let p = pack_bits(&row);
            if row_bytes > 250 {
                d.extend((p.len() as u16).to_be_bytes());
            } else {
                d.push(p.len() as u8);
            }
            d.extend(p);
        }
    }
}

pub(crate) fn pict_end(mut d: Vec<u8>) -> Vec<u8> {
    if d.len() % 2 == 1 {
        d.push(0);
    }
    d.extend([0x00, 0xFF]);
    let n = (d.len() & 0xFFFF) as u16;
    d[0..2].copy_from_slice(&n.to_be_bytes());
    d
}

/// The source and destination rectangles: the whole picture, drawn where it is.
pub(crate) fn rects(d: &mut Vec<u8>, w: usize, h: usize) {
    for _ in 0..2 {
        for v in [0u16, 0, h as u16, w as u16] {
            d.extend(v.to_be_bytes());
        }
    }
}

/// A picture in the Mac's 256 colours (an 8-bit `PackBitsRect`, as ResEdit and Photoshop wrote
/// sprite sheets). Clear pixels are black, as the sheets' backgrounds are.
pub fn pict8(img: &Image) -> Vec<u8> {
    let (w, h) = (img.width, img.height);
    let mut d = pict_start(w, h);
    let row_bytes = (w + 1) & !1;
    d.extend([0x00, 0x98]);
    d.extend((0x8000u16 | row_bytes as u16).to_be_bytes());
    for v in [0u16, 0, h as u16, w as u16] {
        d.extend(v.to_be_bytes());
    }
    // pmVersion, packType, packSize, hRes, vRes, pixelType, pixelSize, cmpCount, cmpSize,
    // planeBytes, pmTable, pmReserved
    d.extend([0, 0, 0, 0, 0, 0, 0, 0, 0, 0x48, 0, 0, 0, 0x48, 0, 0, 0, 0, 0, 8, 0, 1, 0, 8]);
    d.extend([0; 12]);
    // the colour table: the Mac's 256 colours, by position
    d.extend([0, 0, 0, 0, 0x80, 0x00, 0, 255]);
    for i in 0..=255u8 {
        let c = graphics::mac_colour(i);
        d.extend((i as u16).to_be_bytes());
        for &v in &c[..3] {
            d.extend([v, v]);
        }
    }
    rects(&mut d, w, h);
    d.extend([0, 0]); // srcCopy
    let near = sprite::nearest_colours(img);
    let rows = (0..h).map(|y| {
        let mut row: Vec<u8> = (0..w).map(|x| if img.rgba[(y * w + x) * 4 + 3] >= 128 { near[y * w + x] } else { 255 }).collect();
        row.resize(row_bytes, 0);
        row
    });
    pict_rows(&mut d, rows, row_bytes);
    pict_end(d)
}

/// A mask picture: a 1-bit bitmap, black where the image shows.
pub fn pict_mask(img: &Image) -> Vec<u8> {
    let (w, h) = (img.width, img.height);
    let mut d = pict_start(w, h);
    let row_bytes = (w.div_ceil(8) + 1) & !1;
    d.extend([0x00, 0x98]);
    d.extend((row_bytes as u16).to_be_bytes());
    for v in [0u16, 0, h as u16, w as u16] {
        d.extend(v.to_be_bytes());
    }
    rects(&mut d, w, h);
    d.extend([0, 0]);
    let rows = (0..h).map(|y| {
        let mut row = vec![0u8; row_bytes];
        for x in 0..w {
            if img.rgba[(y * w + x) * 4 + 3] >= 128 {
                row[x / 8] |= 0x80 >> (x % 8);
            }
        }
        row
    });
    pict_rows(&mut d, rows, row_bytes);
    pict_end(d)
}

// --- into a plug-in ----------------------------------------------------------------------------

/// What the spinner makes: frames for a ship (its sprite and `shän` in Nova, its `spïn` in EV and
/// EV Override), or for anything else a `spïn` draws (weapons, asteroids, explosions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Ship(i16),
    Spin(i16),
}

/// What spinning made or changed.
#[derive(Debug, Serialize)]
pub struct Spun {
    pub frames: usize,
    pub size: usize,
    pub squash: f64,
    /// The resources made or changed, such as `rlëD 1000`, `shän 128`.
    pub resources: Vec<String>,
    /// The frames as a PNG sheet (base64), as the game will draw them.
    pub png: String,
    /// Things to look at after: layers of an old `shän` drawn for the old art.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// `shän` flags that say what a base sprite's extra sets are: banking, folding, a second set
/// for a carried key, animation, and unfolding to fire.
const EXTRA_SETS: u16 = 0x0001 | 0x0002 | 0x0004 | 0x0008 | 0x0080;

fn be(v: i16) -> [u8; 2] {
    v.to_be_bytes()
}

impl Document {
    fn ty_id(&self, kind: &str, id: i16) -> Option<crate::doc::ResRef> {
        self.find_last(kind, id)
    }

    /// A change that makes `kind id` hold `data` (and `name` if it's new): its data replaced if
    /// it's there, else it's added to `part`.
    #[allow(clippy::too_many_arguments)]
    fn put(&self, part: usize, kind: &str, id: i16, name: &str, data: Vec<u8>, changes: &mut Vec<Change>, made: &mut Vec<String>) -> Result<(), String> {
        match self.ty_id(kind, id) {
            Some(at) => changes.push(Change::Data { at, before: self.res(at)?.data.clone(), after: data }),
            None => {
                let t = OsType::parse(kind).ok_or("bad type")?;
                let mut r = Resource::new(t, id, "", data);
                r.name = evfiles::macroman::encode(name).unwrap_or_default();
                changes.push(Change::Add { part, res: r });
            }
        }
        made.push(format!("{kind} {id}"));
        Ok(())
    }

    /// Whether this plug-in's game draws its ships from straight above: EV and EV Override do, in
    /// their own files and in their TCs for Nova (which are in Nova's layout); Nova's camera tilts.
    pub fn seen_from_above(&self) -> bool {
        self.layout != Layout::Nova || self.plugin.as_ref().is_some_and(|p| p.game == "EV Override" || p.game == "Escape Velocity")
    }

    /// Spins `art` into frames and packs them into this plug-in for `target`, in its game's way.
    /// `sprite` is the ID for the frames (and, in EV and EV Override, `sprite + 1` for the mask
    /// unless `mask` says). `how` is the game's own unless it says (see [`Turn`]); Nova also
    /// takes 64 frames. One undoable step.
    pub fn spin_into(&mut self, art: &Image, target: Target, sprite: i16, mask: Option<i16>, how: Turn) -> Result<Spun, String> {
        let nova = self.layout == Layout::Nova;
        let count = how.frames.unwrap_or(36);
        let size = how.size.unwrap_or_else(|| fit(art));
        let squash = how.squash.unwrap_or(if self.seen_from_above() { 1.0 } else { NOVA_SQUASH });
        if !nova {
            if count != 36 {
                return Err(format!("{} ships take 36 frames, a 6 × 6 grid", self.layout.name()));
            }
            if size % 8 != 0 {
                return Err(format!("{} frames are a multiple of 8 pixels wide (the Bible); {size} isn't", self.layout.name()));
            }
        }
        let f = spin(art, count, size, squash)?;
        let columns = sprite::columns_for(count);
        let rows = count.div_ceil(columns);
        let sheet = sprite::sheet(&f, columns);
        let label = match target {
            Target::Ship(id) | Target::Spin(id) => id,
        };
        let mut changes = Vec::new();
        let mut made = Vec::new();
        let mut notes = Vec::new();
        // new resources go beside the ship (or the spïn) they're for
        let home = match target {
            Target::Ship(id) => self.home_part(&[(if nova { "shän" } else { "spïn" }, id), ("shïp", id)]),
            Target::Spin(id) => self.home_part(&[("spïn", id)]),
        };
        let spin_rec = |s: i16, m: i16| {
            let mut d = Vec::with_capacity(12);
            for v in [s, m, size as i16, size as i16, columns as i16, rows as i16] {
                d.extend(be(v));
            }
            d
        };
        if nova {
            let data = sprite::encode("rlëD", &f)?;
            self.put(home, "rlëD", sprite, "Spun", data, &mut changes, &mut made)?;
            match target {
                Target::Ship(id) => {
                    let mut d = match self.ty_id("shän", id) {
                        Some(at) => self.res(at)?.data.clone(),
                        None => {
                            let mut d = vec![0u8; 192];
                            for o in [12, 14, 22, 24, 30, 32, 38, 40, 64, 66] {
                                d[o..o + 2].copy_from_slice(&be(-1));
                            }
                            d
                        }
                    };
                    d.resize(d.len().max(192), 0);
                    for (o, v) in [(0, sprite), (2, -1), (4, 1), (6, size as i16), (8, size as i16), (52, count as i16)] {
                        d[o..o + 2].copy_from_slice(&be(v));
                    }
                    // One set of frames now: the flags that give extra sets a meaning go.
                    let flags = u16::from_be_bytes([d[46], d[47]]);
                    if flags & EXTRA_SETS != 0 {
                        d[46..48].copy_from_slice(&(flags & !EXTRA_SETS).to_be_bytes());
                        notes.push(format!("shän {id}: the base sprite has one set now, so the flags for extra frames (banking, folding, animation, a second set, unfolding to fire) are off"));
                    }
                    for (o, layer) in [(12, "alternating sprite"), (22, "engine glow"), (30, "running lights"), (38, "weapon glow"), (64, "shield")] {
                        let v = i16::from_be_bytes([d[o], d[o + 1]]);
                        if v > 0 {
                            notes.push(format!("shän {id} still uses rlëD {v} for its {layer}, drawn for the old art: spin new art for it, or set it to -1"));
                        }
                    }
                    self.put(home, "shän", id, "", d, &mut changes, &mut made)?;
                }
                Target::Spin(id) => {
                    self.put(home, "spïn", id, "", spin_rec(sprite, -1), &mut changes, &mut made)?;
                }
            }
        } else {
            let m = mask.unwrap_or(sprite.checked_add(1).ok_or("the sprite's ID leaves no room for its mask")?);
            self.put(home, "PICT", sprite, "Sprites", pict8(&sheet), &mut changes, &mut made)?;
            self.put(home, "PICT", m, "Masks", pict_mask(&sheet), &mut changes, &mut made)?;
            let id = match target {
                Target::Ship(id) if !(128..=191).contains(&id) => {
                    return Err(format!("{} ships are 128 to 191, and so are their spïns", self.layout.name()));
                }
                Target::Ship(id) | Target::Spin(id) => id,
            };
            self.put(home, "spïn", id, "", spin_rec(sprite, m), &mut changes, &mut made)?;
        }
        for c in &changes {
            self.apply(c, true);
        }
        let what = match target {
            Target::Ship(_) => "ship",
            Target::Spin(_) => "spïn",
        };
        self.push(Step { label: format!("spinning art into {what} {label}"), changes });
        Ok(Spun { frames: count, size, squash, resources: made, png: sprite::base64(&sheet.png()), notes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ship facing up, of a sort: a heavy nose and a thin tail, red on a clear background, so
    /// its weight is toward where it faces.
    pub(crate) fn arrow() -> Image {
        let mut a = Image::new(40, 60);
        for y in 0..60 {
            let xs = if y < 20 { 0..40 } else { 17..23 };
            for x in xs {
                let o = (y * 40 + x) * 4;
                a.rgba[o..o + 4].copy_from_slice(&[230, 40, 20, 255]);
            }
        }
        a
    }

    fn centroid(f: &Image) -> (f64, f64) {
        let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
        for y in 0..f.height {
            for x in 0..f.width {
                if f.rgba[(y * f.width + x) * 4 + 3] == 255 {
                    sx += x as f64 + 0.5;
                    sy += y as f64 + 0.5;
                    n += 1.0;
                }
            }
        }
        (sx / n - f.width as f64 / 2.0, sy / n - f.height as f64 / 2.0)
    }

    #[test]
    fn turns_clockwise_from_up() {
        let f = spin(&arrow(), 36, 32, 1.0).unwrap();
        assert_eq!(f.len(), 36);
        // frame 0 faces up, and each next one turns clockwise: a quarter turn faces right
        let (x0, y0) = centroid(&f[0]);
        assert!(y0 < -2.0 && x0.abs() < 0.6, "{x0} {y0}");
        let (x9, y9) = centroid(&f[9]);
        assert!(x9 > 2.0 && y9.abs() < 0.6, "{x9} {y9}");
        let (x18, y18) = centroid(&f[18]);
        assert!(y18 > 2.0 && x18.abs() < 0.6, "{x18} {y18}");
        let (x27, y27) = centroid(&f[27]);
        assert!(x27 < -2.0 && y27.abs() < 0.6, "{x27} {y27}");
        // a frame a little way round leans right of up
        let (x3, y3) = centroid(&f[3]);
        assert!(x3 > 0.5 && y3 < -1.0, "{x3} {y3}");
        // every frame keeps the whole arrow: nothing touches the frame's edge
        for fr in &f {
            for y in 0..32 {
                for x in [0, 31] {
                    assert_eq!(fr.rgba[(y * 32 + x) * 4 + 3], 0);
                }
            }
        }
        // only shown or not, as the games draw
        assert!(f.iter().all(|fr| fr.rgba.chunks_exact(4).all(|p| p[3] == 0 || p[3] == 255)));
    }

    #[test]
    fn art_keeps_its_size_or_shrinks_to_fit() {
        // Small art lands in frame 0 pixel for pixel, in the middle.
        let mut a = Image::new(7, 11);
        for (k, p) in a.rgba.chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(&[(k * 9) as u8, 100, (k * 3) as u8, 255]);
        }
        a.rgba[3] = 0; // a see-through corner, so nothing else is keyed out
        let f = spin(&a, 36, 32, 1.0).unwrap();
        let (ox, oy) = (16 - 3, 16 - 5); // the art's middle (3.5, 5.5), snapped to (3, 5), at the frame's (16, 16)
        for y in 0..11 {
            for x in 0..7 {
                let o = ((oy + y) * 32 + ox + x) * 4;
                let i = (y * 7 + x) * 4;
                assert_eq!(&f[0].rgba[o..o + 4], if i == 0 { &[0u8, 0, 0, 0][..] } else { &a.rgba[i..i + 4] }, "{x} {y}");
            }
        }
        let shown = |fr: &Image| fr.rgba.chunks_exact(4).filter(|p| p[3] == 255).count();
        assert_eq!(shown(&f[0]), 7 * 11 - 1);
        // turned frames keep about the same area
        assert!(f.iter().all(|fr| (shown(fr) as i64 - 76).abs() <= 12), "{:?}", f.iter().map(shown).collect::<Vec<_>>());

        // Art ten times too big shrinks to the frame and still reaches its edge.
        let mut big = Image::new(400, 600);
        for y in 0..600 {
            let xs = if y < 200 { 0..400 } else { 170..230 };
            for x in xs {
                big.rgba[(y * 400 + x) * 4..(y * 400 + x) * 4 + 4].copy_from_slice(&[230, 40, 20, 255]);
            }
        }
        let f = spin(&big, 36, 32, 1.0).unwrap();
        let rows: Vec<usize> = (0..32).filter(|&y| (0..32).any(|x| f[0].rgba[(y * 32 + x) * 4 + 3] == 255)).collect();
        assert!(rows.len() >= 24, "{rows:?}");
        assert!(f.iter().all(|fr| (0..32).all(|k| fr.rgba[k * 4 + 3] == 0 && fr.rgba[(k * 32) * 4 + 3] == 0)));
    }

    #[test]
    fn squash_shortens_up_not_across() {
        let flat = spin(&arrow(), 36, 64, 1.0).unwrap();
        let nova = spin(&arrow(), 36, 64, NOVA_SQUASH).unwrap();
        let extent = |f: &Image| {
            let (mut w, mut h) = (0, 0);
            let rows: Vec<usize> = (0..64).filter(|&y| (0..64).any(|x| f.rgba[(y * 64 + x) * 4 + 3] == 255)).collect();
            let cols: Vec<usize> = (0..64).filter(|&x| (0..64).any(|y| f.rgba[(y * 64 + x) * 4 + 3] == 255)).collect();
            if let (Some(a), Some(b)) = (rows.first(), rows.last()) {
                h = b - a + 1;
            }
            if let (Some(a), Some(b)) = (cols.first(), cols.last()) {
                w = b - a + 1;
            }
            (w, h)
        };
        // facing up: as wide, three quarters as long; facing right: as long, less tall
        let (fw, fh) = extent(&flat[0]);
        let (nw, nh) = extent(&nova[0]);
        assert_eq!(fw, nw);
        assert!((nh as f64 - fh as f64 * NOVA_SQUASH).abs() <= 1.5, "{fh} {nh}");
        let (fw9, _) = extent(&flat[9]);
        let (nw9, _) = extent(&nova[9]);
        assert_eq!(fw9, nw9);
        assert!(spin(&arrow(), 36, 64, 0.1).is_err());
    }

    #[test]
    fn fit_picks_room_to_turn() {
        assert_eq!(fit(&arrow()), 80); // reach √(20² + 30²) ≈ 36: 73 pixels, up to a multiple of 8
        let mut dot = Image::new(3, 3);
        dot.rgba[4 * 4 + 3] = 255;
        assert_eq!(fit(&dot), 8);
        let mut big = Image::new(500, 500);
        big.rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        big.rgba[3] = 0;
        assert_eq!(fit(&big), FIT_MAX);
    }

    #[test]
    fn opaque_art_loses_its_background() {
        let mut a = Image::new(20, 20);
        a.rgba.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[0, 0, 0, 255]));
        for y in 5..15 {
            for x in 8..12 {
                let o = (y * 20 + x) * 4;
                a.rgba[o..o + 3].copy_from_slice(&[200, 200, 200]);
            }
        }
        let f = spin(&a, 4, 16, 1.0).unwrap();
        assert!(f[0].rgba.chunks_exact(4).any(|p| p[3] == 0));
        assert!(spin(&Image::new(5, 5), 36, 32, 1.0).is_err());
    }

    #[test]
    fn pictures_read_back() {
        let f = spin(&arrow(), 36, 24, 1.0).unwrap();
        let sheet = sprite::sheet(&f, 6);
        let img = graphics::pict(&pict8(&sheet)).unwrap();
        let mask = graphics::pict(&pict_mask(&sheet)).unwrap();
        assert_eq!((img.width, img.height, mask.width, mask.height), (144, 144, 144, 144));
        // the mask is black where the sprite shows, and the sheet's colours are the Mac's
        let shown = img.masked(&mask);
        for (a, b) in shown.rgba.chunks_exact(4).zip(sheet.rgba.chunks_exact(4)) {
            assert_eq!(a[3] != 0, b[3] != 0);
        }
        // the narrow PICT path: rows under 8 bytes aren't packed
        let small = sprite::sheet(&spin(&arrow(), 4, 8, 1.0).unwrap(), 2);
        assert_eq!(graphics::pict(&pict_mask(&small)).unwrap().width, 16);
        assert_eq!(graphics::pict(&pict8(&small)).unwrap().height, 16);
        // runs and literals
        let row: Vec<u8> = (0..300).map(|i| if i % 50 < 25 { 7 } else { (i % 13) as u8 }).collect();
        let packed = pack_bits(&row);
        let mut back = Vec::new();
        let mut i = 0;
        while i < packed.len() {
            let c = packed[i] as usize;
            i += 1;
            if c < 128 {
                back.extend_from_slice(&packed[i..i + c + 1]);
                i += c + 1;
            } else {
                back.extend(std::iter::repeat_n(packed[i], 257 - c));
                i += 1;
            }
        }
        assert_eq!(back, row);
    }
}

//! Sprites and pictures: seen as frames, swapped for new ones from a PNG, recoloured, made into
//! HD frames for big screens, and copied in from other plug-ins.
//!
//! A sprite (`rlëD` 16-bit, `rlë8` 8-bit) is a run of frames of one size, usually the 36 turns
//! of a ship. EV Edit shows them as a sheet: frames left to right, then the next row. A PNG sheet
//! laid out the same way replaces them, so an artist, an image program or an assistant can work
//! on all the frames at once.
//!
//! **HD frames** are kept beside the plug-in's `.rez` files in its `.evn`, one PNG sheet a sprite
//! and scale: `hd/rleD-128@2x.png`, its cells twice the sprite's frame size. The original game
//! never sees them, so the plug-in still plays everywhere. EVN-Native can draw them when the
//! game is shown at a zoom of 2 or more (see docs/PLAN.md: this needs the engine's side too).
//! EV Edit makes them with Scale2x and Scale3x, which smooth a sprite's stair-steps without
//! blurring it, or takes a sheet made elsewhere (by hand, an upscaler, or an image model).

use crate::doc::{Change, Document, Format, ResRef, Step};
use base64::Engine;
use evfiles::graphics::{self, Image};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// Types whose resources are frames.
pub fn is_sprite(kind: &str) -> bool {
    matches!(kind, "rlëD" | "rlë8")
}

/// Types EV Edit shows as pictures.
pub fn is_graphic(kind: &str) -> bool {
    is_sprite(kind) || kind == "PICT"
}

/// A resource's frames: a sprite's, or a picture as one frame.
pub fn frames(kind: &str, data: &[u8]) -> Result<Vec<Image>, String> {
    match kind {
        "rlëD" | "rlë8" => graphics::sprite_frames(data).map_err(|e| e.to_string()),
        "PICT" => Ok(vec![graphics::pict(data).map_err(|e| e.to_string())?]),
        _ => Err(format!("{kind} isn't a sprite or a picture")),
    }
}

/// How many frames to a row on a sheet: Nova's 36-frame ships come out 6 by 6.
pub fn columns_for(count: usize) -> usize {
    ((count as f64).sqrt().ceil() as usize).max(1)
}

/// Frames laid out on one image, `columns` to a row. All take the first frame's size.
pub fn sheet(frames: &[Image], columns: usize) -> Image {
    let (w, h) = frames.first().map(|f| (f.width, f.height)).unwrap_or((0, 0));
    let columns = columns.max(1).min(frames.len().max(1));
    let rows = frames.len().div_ceil(columns);
    let mut out = Image::new(w * columns, h * rows);
    for (i, f) in frames.iter().enumerate() {
        let (cx, cy) = ((i % columns) * w, (i / columns) * h);
        for y in 0..h.min(f.height) {
            let src = y * f.width * 4;
            let dst = ((cy + y) * out.width + cx) * 4;
            let n = w.min(f.width) * 4;
            out.rgba[dst..dst + n].copy_from_slice(&f.rgba[src..src + n]);
        }
    }
    out
}

/// A sheet cut into frames of `w`×`h`, row by row. `count` frames, or every cell when `None`.
pub fn split(sheet: &Image, w: usize, h: usize, count: Option<usize>) -> Result<Vec<Image>, String> {
    if w == 0 || h == 0 {
        return Err("frames need a width and a height".into());
    }
    if sheet.width % w != 0 || sheet.height % h != 0 {
        return Err(format!(
            "the sheet is {}×{}, which isn't a whole number of {w}×{h} frames",
            sheet.width, sheet.height
        ));
    }
    let (cols, rows) = (sheet.width / w, sheet.height / h);
    let n = count.unwrap_or(cols * rows);
    if n == 0 || n > cols * rows {
        return Err(format!("the sheet holds {} frames of {w}×{h}, not {n}", cols * rows));
    }
    Ok((0..n).map(|i| sheet.crop((i % cols) * w, (i / cols) * h, w, h)).collect())
}

/// A PNG as an image, whatever its colour type.
pub fn read_png(bytes: &[u8]) -> Result<Image, String> {
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().map_err(|e| format!("not a PNG EV Edit can read: {e}"))?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("the PNG is too big")?];
    let info = r.next_frame(&mut buf).map_err(|e| format!("the PNG didn't read: {e}"))?;
    let (w, h) = (info.width as usize, info.height as usize);
    if w > 8192 || h > 8192 {
        return Err(format!("a {w}×{h} picture is bigger than EV Edit takes (8192 on a side)"));
    }
    let mut img = Image::new(w, h);
    for y in 0..h {
        let line = &buf[y * info.line_size..(y + 1) * info.line_size];
        for x in 0..w {
            let px: [u8; 4] = match info.color_type {
                png::ColorType::Rgba => line[x * 4..x * 4 + 4].try_into().unwrap(),
                png::ColorType::Rgb => [line[x * 3], line[x * 3 + 1], line[x * 3 + 2], 255],
                png::ColorType::GrayscaleAlpha => [line[x * 2], line[x * 2], line[x * 2], line[x * 2 + 1]],
                png::ColorType::Grayscale => [line[x], line[x], line[x], 255],
                png::ColorType::Indexed => return Err("the PNG's palette wasn't expanded".into()),
            };
            let o = (y * w + x) * 4;
            img.rgba[o..o + 4].copy_from_slice(&px);
        }
    }
    Ok(img)
}

/// A picture from a PNG or a JPEG file's bytes.
pub fn read_picture(bytes: &[u8]) -> Result<Image, String> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        read_jpeg(bytes)
    } else {
        read_png(bytes)
    }
}

fn read_jpeg(bytes: &[u8]) -> Result<Image, String> {
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB).set_max_width(8192).set_max_height(8192);
    let mut dec = JpegDecoder::new_with_options(std::io::Cursor::new(bytes), options);
    let rgb = dec.decode().map_err(|e| format!("the JPEG didn't read: {e:?}"))?;
    let (w, h) = dec.dimensions().ok_or("the JPEG has no size")?;
    if rgb.len() < w * h * 3 {
        return Err("the JPEG is cut short".into());
    }
    let mut img = Image::new(w, h);
    for (o, i) in img.rgba.chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
        o.copy_from_slice(&[i[0], i[1], i[2], 255]);
    }
    Ok(img)
}

pub fn base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub fn unbase64(text: &str) -> Result<Vec<u8>, String> {
    let t = text.trim();
    let t = t.strip_prefix("data:image/png;base64,").unwrap_or(t);
    base64::engine::general_purpose::STANDARD.decode(t).map_err(|e| format!("not base64: {e}"))
}

/// Frames as a resource of `kind`'s format.
pub fn encode(kind: &str, frames: &[Image]) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err("a sprite needs at least one frame".into());
    }
    let (w, h) = (frames[0].width, frames[0].height);
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return Err(format!("frames of {w}×{h} won't fit a sprite"));
    }
    if frames.iter().any(|f| (f.width, f.height) != (w, h)) {
        return Err("every frame of a sprite is the same size".into());
    }
    if frames.len() > 32767 {
        return Err("too many frames".into());
    }
    match kind {
        "rlëD" => Ok(graphics::encode_rled(frames)),
        "rlë8" => Ok(encode_rle8(frames)),
        _ => Err(format!("EV Edit writes sprites (rlëD, rlë8), not {kind}")),
    }
}

/// Frames as an `rlë8` sprite: each pixel the nearest of the Mac's 256 colours, a pixel showing
/// where its alpha is at least half. The same tokens as `rlëD`, a byte a pixel.
fn encode_rle8(frames: &[Image]) -> Vec<u8> {
    let (w, h) = (frames[0].width, frames[0].height);
    let mut out = Vec::new();
    for v in [w as u16, h as u16, 8, 0, frames.len() as u16, 0, 0, 0] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let token = |out: &mut Vec<u8>, op: u32, n: usize| out.extend_from_slice(&((op << 24) | (n as u32 & 0xff_ffff)).to_be_bytes());
    let mut near: HashMap<[u8; 3], u8> = HashMap::new();
    for f in frames {
        let px = |x: usize, y: usize| -> [u8; 4] { f.rgba[(y * w + x) * 4..(y * w + x) * 4 + 4].try_into().unwrap() };
        for y in 0..h {
            let line = out.len();
            token(&mut out, 1, 0);
            let mut x = 0;
            while x < w {
                let start = x;
                if px(x, y)[3] < 128 {
                    while x < w && px(x, y)[3] < 128 {
                        x += 1;
                    }
                    if x < w {
                        token(&mut out, 3, x - start);
                    }
                } else {
                    while x < w && px(x, y)[3] >= 128 {
                        x += 1;
                    }
                    token(&mut out, 2, x - start);
                    for p in start..x {
                        let [r, g, b, _] = px(p, y);
                        let i = *near.entry([r, g, b]).or_insert_with(|| nearest_mac_colour([r, g, b]));
                        out.push(i);
                    }
                    out.resize(out.len() + ((x - start).wrapping_neg() & 3), 0);
                }
            }
            let n = (out.len() - line - 4) as u32;
            out[line..line + 4].copy_from_slice(&((1 << 24) | n).to_be_bytes());
        }
        token(&mut out, 0, 0);
    }
    out
}

/// Each pixel's nearest of the Mac's 256 colours.
pub(crate) fn nearest_colours(img: &Image) -> Vec<u8> {
    let mut near: HashMap<[u8; 3], u8> = HashMap::new();
    img.rgba
        .chunks_exact(4)
        .map(|p| *near.entry([p[0], p[1], p[2]]).or_insert_with(|| nearest_mac_colour([p[0], p[1], p[2]])))
        .collect()
}

fn nearest_mac_colour(c: [u8; 3]) -> u8 {
    (0..=255u8)
        .min_by_key(|&i| {
            let m = graphics::mac_colour(i);
            (0..3).map(|k| (m[k] as i32 - c[k] as i32).pow(2)).sum::<i32>()
        })
        .unwrap()
}

/// How frames are enlarged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Each pixel becomes a block: exactly the original, only bigger.
    Pixel,
    /// Scale2x and Scale3x (Andrea Mazzoleni's EPX family): diagonal edges smoothed, colours kept.
    Smooth,
}

impl Method {
    pub fn parse(s: &str) -> Result<Method, String> {
        match s {
            "pixel" | "nearest" => Ok(Method::Pixel),
            "smooth" | "scale2x" | "scale3x" | "epx" => Ok(Method::Smooth),
            _ => Err(format!("no method {s:?}: use smooth or pixel")),
        }
    }
}

/// An image `scale` times the size (2, 3 or 4).
pub fn upscale(img: &Image, scale: usize, method: Method) -> Result<Image, String> {
    match (scale, method) {
        (2..=4, Method::Pixel) => Ok(nearest(img, scale)),
        (2, Method::Smooth) => Ok(scale2x(img)),
        (3, Method::Smooth) => Ok(scale3x(img)),
        (4, Method::Smooth) => Ok(scale2x(&scale2x(img))),
        _ => Err(format!("HD frames are 2, 3 or 4 times the size, not {scale}")),
    }
}

fn nearest(img: &Image, n: usize) -> Image {
    let mut out = Image::new(img.width * n, img.height * n);
    for y in 0..out.height {
        for x in 0..out.width {
            let s = ((y / n) * img.width + x / n) * 4;
            let d = (y * out.width + x) * 4;
            out.rgba[d..d + 4].copy_from_slice(&img.rgba[s..s + 4]);
        }
    }
    out
}

/// A pixel for comparing: all fully transparent pixels are the same.
fn px(img: &Image, x: isize, y: isize) -> [u8; 4] {
    let x = x.clamp(0, img.width as isize - 1) as usize;
    let y = y.clamp(0, img.height as isize - 1) as usize;
    let o = (y * img.width + x) * 4;
    let p: [u8; 4] = img.rgba[o..o + 4].try_into().unwrap();
    if p[3] == 0 { [0; 4] } else { p }
}

fn scale2x(img: &Image) -> Image {
    let mut out = Image::new(img.width * 2, img.height * 2);
    for y in 0..img.height as isize {
        for x in 0..img.width as isize {
            let (b, d, e, f, h) = (px(img, x, y - 1), px(img, x - 1, y), px(img, x, y), px(img, x + 1, y), px(img, x, y + 1));
            let quad = if b != h && d != f {
                [if d == b { d } else { e }, if b == f { f } else { e }, if d == h { d } else { e }, if h == f { f } else { e }]
            } else {
                [e; 4]
            };
            for (i, c) in quad.iter().enumerate() {
                let (ox, oy) = (x as usize * 2 + i % 2, y as usize * 2 + i / 2);
                let o = (oy * out.width + ox) * 4;
                out.rgba[o..o + 4].copy_from_slice(c);
            }
        }
    }
    out
}

fn scale3x(img: &Image) -> Image {
    let mut out = Image::new(img.width * 3, img.height * 3);
    for y in 0..img.height as isize {
        for x in 0..img.width as isize {
            let a = px(img, x - 1, y - 1);
            let b = px(img, x, y - 1);
            let c = px(img, x + 1, y - 1);
            let d = px(img, x - 1, y);
            let e = px(img, x, y);
            let f = px(img, x + 1, y);
            let g = px(img, x - 1, y + 1);
            let h = px(img, x, y + 1);
            let i = px(img, x + 1, y + 1);
            let cell = if b != h && d != f {
                [
                    if d == b { d } else { e },
                    if (d == b && e != c) || (b == f && e != a) { b } else { e },
                    if b == f { f } else { e },
                    if (d == b && e != g) || (d == h && e != a) { d } else { e },
                    e,
                    if (b == f && e != i) || (h == f && e != c) { f } else { e },
                    if d == h { d } else { e },
                    if (d == h && e != i) || (h == f && e != g) { h } else { e },
                    if h == f { f } else { e },
                ]
            } else {
                [e; 9]
            };
            for (k, col) in cell.iter().enumerate() {
                let (ox, oy) = (x as usize * 3 + k % 3, y as usize * 3 + k / 3);
                let o = (oy * out.width + ox) * 4;
                out.rgba[o..o + 4].copy_from_slice(col);
            }
        }
    }
    out
}

/// Colours changed: hue turned by `hue` degrees, saturation and lightness multiplied. Clear
/// pixels stay clear.
pub fn adjust(img: &Image, hue: f64, saturation: f64, lightness: f64) -> Image {
    let mut out = img.clone();
    for p in out.rgba.chunks_exact_mut(4) {
        if p[3] == 0 {
            continue;
        }
        let (h, s, l) = to_hsl(p[0], p[1], p[2]);
        let (r, g, b) = from_hsl((h + hue).rem_euclid(360.0), (s * saturation).clamp(0.0, 1.0), (l * lightness).clamp(0.0, 1.0));
        p[0] = r;
        p[1] = g;
        p[2] = b;
    }
    out
}

fn to_hsl(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s, l)
}

fn from_hsl(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    if s == 0.0 {
        let v = (l * 255.0).round() as u8;
        return (v, v, v);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |t: f64| {
        let t = t.rem_euclid(1.0);
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v * 255.0).round() as u8
    };
    let h = h / 360.0;
    (f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0))
}

/// Where an `.evn` keeps a sprite's HD frames.
pub fn hd_path(kind: &str, id: i16, scale: usize) -> String {
    let t: String = kind.chars().map(|c| if c == 'ë' { 'e' } else { c }).collect();
    format!("hd/{}-{id}@{scale}x.png", t.trim())
}

/// A sprite as the window and assistants see it.
#[derive(Serialize)]
pub struct SpriteView {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: i16,
    pub width: usize,
    pub height: usize,
    pub frames: usize,
    pub columns: usize,
    /// The sheet as a PNG, in base64.
    pub png: String,
    /// The scales it has HD frames at.
    pub hd: Vec<usize>,
    /// Sprite resources (`spïn`) that use it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub used_by: Vec<String>,
}

/// What [`Document::copy_from`] brought in.
#[derive(Serialize)]
pub struct Copied {
    pub from: String,
    pub resources: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hd: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit: Option<serde_json::Value>,
}

/// The resource types copying follows from a resource to the art it uses.
const ART: &[&str] = &["shän", "spïn", "rlëD", "rlë8", "PICT", "bööm", "snd "];

impl Document {
    fn kind_id(&self, at: ResRef) -> Result<(String, i16), String> {
        let r = self.res(at)?;
        Ok((r.kind.text(), r.id))
    }

    /// The `spïn` resources whose sprite or mask is this ID.
    fn used_by(&self, id: i16) -> Vec<String> {
        let mut out = Vec::new();
        let Some(tree) = crate::types::tree(self.layout, "spïn") else { return out };
        for p in &self.parts {
            for r in p.resources.resources.iter().filter(|r| r.kind.text() == "spïn") {
                let f = crate::form::read(tree, &r.data, r.id);
                if f.fields.iter().any(|f| f.reference.as_deref().is_some_and(is_graphic) && f.value == serde_json::json!(id)) {
                    out.push(format!("spïn {}", r.id));
                }
            }
        }
        out
    }

    /// A sprite or picture as a sheet.
    pub fn sprite(&self, at: ResRef, columns: Option<usize>) -> Result<SpriteView, String> {
        let r = self.res(at)?;
        let kind = r.kind.text();
        let f = frames(&kind, &r.data)?;
        let columns = columns.unwrap_or_else(|| columns_for(f.len()));
        let s = sheet(&f, columns);
        let hd = (2..=4).filter(|n| self.entry(&hd_path(&kind, r.id, *n)).is_some()).collect();
        Ok(SpriteView {
            width: f[0].width,
            height: f[0].height,
            frames: f.len(),
            columns: columns.min(f.len()),
            png: base64(&s.png()),
            hd,
            used_by: self.used_by(r.id),
            kind,
            id: r.id,
        })
    }

    /// Replaces a sprite's frames with a sheet's. Frames are the sprite's size unless `frame`
    /// gives another; `count` frames, or as many as it has now. One undoable step.
    pub fn set_sprite(&mut self, at: ResRef, sheet_img: &Image, frame: Option<(usize, usize)>, count: Option<usize>) -> Result<(), String> {
        let r = self.res(at)?;
        let kind = r.kind.text();
        if !is_sprite(&kind) {
            return Err(format!("{kind} isn't a sprite: EV Edit replaces rlëD and rlë8 frames"));
        }
        let now = frames(&kind, &r.data)?;
        let (w, h) = frame.unwrap_or((now[0].width, now[0].height));
        let count = count.or(if frame.is_none() { Some(now.len()) } else { None });
        let new = split(sheet_img, w, h, count)?;
        let data = encode(&kind, &new)?;
        if frames(&kind, &data)?.len() != new.len() {
            return Err("the new sprite didn't read back".into());
        }
        self.replace_data(at, data, format!("frames of {kind} {}", r.id))
    }

    /// Colours of a sprite's frames changed (see [`adjust`]). One undoable step.
    pub fn adjust_sprite(&mut self, at: ResRef, hue: f64, saturation: f64, lightness: f64) -> Result<(), String> {
        let (kind, id) = self.kind_id(at)?;
        if !is_sprite(&kind) {
            return Err(format!("{kind} isn't a sprite"));
        }
        let f: Vec<Image> = frames(&kind, &self.res(at)?.data)?.iter().map(|f| adjust(f, hue, saturation, lightness)).collect();
        let data = encode(&kind, &f)?;
        self.replace_data(at, data, format!("colours of {kind} {id}"))
    }

    fn replace_data(&mut self, at: ResRef, after: Vec<u8>, label: String) -> Result<(), String> {
        let before = self.res(at)?.data.clone();
        if before == after {
            return Ok(());
        }
        self.res_mut(at).data = after.clone();
        self.push(Step { label, changes: vec![Change::Data { at, before, after }] });
        Ok(())
    }

    fn need_evn(&self) -> Result<(), String> {
        if self.format != Format::Native {
            return Err(format!(
                "HD frames are kept in an EVN-Native plug-in (.evn), beside its .rez files; this is a {} file",
                self.format.label()
            ));
        }
        Ok(())
    }

    fn set_entry(&mut self, path: String, after: Option<Vec<u8>>, label: String) {
        let before = self.entry(&path).map(|d| d.to_vec());
        if before == after {
            return;
        }
        let c = Change::Entry { path, before, after };
        self.apply(&c, true);
        self.push(Step { label, changes: vec![c] });
    }

    /// Makes HD frames for a sprite from its own, `scale` times the size. One undoable step.
    pub fn make_hd(&mut self, at: ResRef, scale: usize, method: Method) -> Result<(), String> {
        self.need_evn()?;
        let (kind, id) = self.kind_id(at)?;
        if !is_sprite(&kind) {
            return Err(format!("{kind} isn't a sprite"));
        }
        let f = frames(&kind, &self.res(at)?.data)?;
        let big: Vec<Image> = f.iter().map(|f| upscale(f, scale, method)).collect::<Result<_, _>>()?;
        let png = sheet(&big, columns_for(big.len())).png();
        self.set_entry(hd_path(&kind, id, scale), Some(png), format!("HD frames ×{scale} of {kind} {id}"));
        Ok(())
    }

    /// Takes HD frames made elsewhere: a sheet of the sprite's frames at `scale` times their
    /// size, laid out as the sprite's sheet is. One undoable step.
    pub fn set_hd(&mut self, at: ResRef, scale: usize, sheet_img: &Image) -> Result<(), String> {
        self.need_evn()?;
        if !(2..=4).contains(&scale) {
            return Err(format!("HD frames are 2, 3 or 4 times the size, not {scale}"));
        }
        let (kind, id) = self.kind_id(at)?;
        let f = frames(&kind, &self.res(at)?.data)?;
        let (w, h) = (f[0].width * scale, f[0].height * scale);
        let cut = split(sheet_img, w, h, None)?;
        if cut.len() < f.len() {
            return Err(format!("the sheet has room for {} frames of {w}×{h}; the sprite has {}", cut.len(), f.len()));
        }
        let png = sheet(&cut[..f.len()], columns_for(f.len())).png();
        self.set_entry(hd_path(&kind, id, scale), Some(png), format!("HD frames ×{scale} of {kind} {id}"));
        Ok(())
    }

    /// A sprite's HD sheet at `scale`, if it has one.
    pub fn hd_sheet(&self, at: ResRef, scale: usize) -> Result<Option<Vec<u8>>, String> {
        let (kind, id) = self.kind_id(at)?;
        Ok(self.entry(&hd_path(&kind, id, scale)).map(|d| d.to_vec()))
    }

    /// Removes a sprite's HD frames at `scale`. One undoable step.
    pub fn remove_hd(&mut self, at: ResRef, scale: usize) -> Result<(), String> {
        let (kind, id) = self.kind_id(at)?;
        self.set_entry(hd_path(&kind, id, scale), None, format!("removing HD frames ×{scale} of {kind} {id}"));
        Ok(())
    }

    /// Copies a resource in from another plug-in, with the art it uses: a ship's `shän` brings
    /// its `spïn`s, a `spïn` its sprite and mask, and so on, with their HD frames. IDs stay as
    /// they are; one this file already has is an error unless `replace`. An `.evn` records who
    /// made what came in, in `credits.json`, so the plug-in can thank them. One undoable step.
    pub fn copy_from(&mut self, from: &Path, kind: &str, id: i16, replace: bool) -> Result<Copied, String> {
        let src = Document::open(from)?;
        if src.layout != self.layout {
            return Err(format!(
                "{} is in {}'s layouts and this file in {}'s: its records would read wrongly here. Save it as an EVN-Native plug-in first (which ports it onto Nova), then copy from that",
                from.display(),
                src.layout.name(),
                self.layout.name()
            ));
        }
        let first = src.find_last(kind, id).ok_or_else(|| format!("{} has no {kind} {id}", from.display()))?;
        // what to copy: the resource, then the art its fields name, in the source's own layout
        let mut want: Vec<ResRef> = vec![first];
        let mut i = 0;
        while i < want.len() {
            let at = want[i];
            i += 1;
            let r = src.res(at)?;
            let k = r.kind.text();
            let Some(tree) = crate::types::tree(src.layout, &k) else { continue };
            let mut deps: Vec<(String, i64)> = Vec::new();
            for f in crate::form::read(tree, &r.data, r.id).fields {
                let Some(t) = f.reference.as_deref().filter(|t| ART.contains(t)) else { continue };
                let Some(v) = f.value.as_i64() else { continue };
                // -1 and 0 are "none" in most fields; IDs counted from a base start at the base
                if f.reference_base.is_none() && v < 128 || f.reference_base.is_some() && v < 0 {
                    continue;
                }
                deps.push((t.to_string(), v + f.reference_base.unwrap_or(0)));
            }
            // Nova pairs a ship with the shän of the same ID
            if k == "shïp" {
                deps.push(("shän".into(), r.id as i64));
            }
            for (t, v) in deps {
                let Ok(v) = i16::try_from(v) else { continue };
                // a sprite may be any of the three kinds, whatever the field says
                let kinds: &[&str] = if is_graphic(&t) { &["rlëD", "rlë8", "PICT"] } else { &[t.as_str()] };
                for kk in kinds {
                    if let Some(dep) = src.find_last(kk, v)
                        && !want.contains(&dep)
                    {
                        want.push(dep);
                    }
                }
            }
        }

        let mut changes = Vec::new();
        let mut names = Vec::new();
        let mut hd = Vec::new();
        // beside the same resource here, if this file has it; else a part that always loads
        let part = self.home_part(&[(kind, id)]);
        for at in &want {
            let r = src.res(*at)?.clone();
            let label = format!("{} {}", r.kind.text(), r.id);
            match self.find_last(&r.kind.text(), r.id).ok_or(()) {
                Ok(here) if replace => {
                    changes.push(Change::Data { at: here, before: self.res(here)?.data.clone(), after: r.data.clone() });
                    changes.push(Change::Name { at: here, before: self.res(here)?.name.clone(), after: r.name.clone() });
                }
                Ok(_) => return Err(format!("this file already has {label}: copy with replace, or change its ID first")),
                Err(_) => changes.push(Change::Add { part, res: r.clone() }),
            }
            names.push(label);
            if is_sprite(&r.kind.text()) && self.format == Format::Native {
                for n in 2..=4 {
                    let p = hd_path(&r.kind.text(), r.id, n);
                    if let Some(d) = src.entry(&p) {
                        changes.push(Change::Entry { path: p.clone(), before: self.entry(&p).map(|d| d.to_vec()), after: Some(d.to_vec()) });
                        hd.push(p);
                    }
                }
            }
        }

        let from_name = src.plugin.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| {
            from.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
        });
        let credit = serde_json::json!({
            "plugin": from_name,
            "author": src.plugin.as_ref().and_then(|p| p.author.clone()),
            "file": from.file_name().map(|s| s.to_string_lossy().into_owned()),
            "resources": names,
        });
        let mut credited = None;
        if self.format == Format::Native {
            let mut list: Vec<serde_json::Value> = self
                .entry(CREDITS)
                .and_then(|d| serde_json::from_slice(d).ok())
                .unwrap_or_default();
            list.push(credit.clone());
            let bytes = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?;
            changes.push(Change::Entry { path: CREDITS.into(), before: self.entry(CREDITS).map(|d| d.to_vec()), after: Some(bytes) });
            credited = Some(credit);
        }
        for c in &changes {
            self.apply(c, true);
        }
        self.push(Step { label: format!("copying {kind} {id} from {from_name}"), changes });
        Ok(Copied { from: from_name, resources: names, hd, credit: credited })
    }
}

/// Where an `.evn` records the art it took from other plug-ins and who made it.
pub const CREDITS: &str = "credits.json";

#[cfg(test)]
mod tests {
    use super::*;

    /// A colour a 16-bit sprite holds exactly: five bits widened as the decoder widens them.
    fn c5(n: usize) -> u8 {
        let n = (n % 32) as u8;
        (n << 3) | (n >> 2)
    }

    fn frame(w: usize, h: usize, seed: usize) -> Image {
        let mut f = Image::new(w, h);
        for y in 0..h {
            for x in 0..w {
                if (x + y) % 3 != 0 {
                    let o = (y * w + x) * 4;
                    f.rgba[o..o + 4].copy_from_slice(&[c5(x * 3), c5(seed + y), c5(seed), 255]);
                }
            }
        }
        f
    }

    #[test]
    fn sheets_and_sprites_round_trip() {
        let frames_in: Vec<Image> = (0..5).map(|i| frame(7, 4, i * 40)).collect();
        let s = sheet(&frames_in, 3);
        assert_eq!((s.width, s.height), (21, 8));
        let back = split(&read_png(&s.png()).unwrap(), 7, 4, Some(5)).unwrap();
        assert_eq!(back, frames_in);
        let data = encode("rlëD", &back).unwrap();
        assert_eq!(frames("rlëD", &data).unwrap(), frames_in);
    }

    #[test]
    fn eight_bit_sprites_keep_mac_colours() {
        let mut f = Image::new(5, 3);
        for (i, p) in f.rgba.chunks_exact_mut(4).enumerate() {
            if i % 4 != 1 {
                p.copy_from_slice(&graphics::mac_colour((i * 37) as u8));
            }
        }
        let data = encode("rlë8", std::slice::from_ref(&f)).unwrap();
        assert_eq!(frames("rlë8", &data).unwrap()[0], f);
    }

    #[test]
    fn scaling() {
        let f = frame(6, 5, 99);
        for (n, m) in [(2, Method::Smooth), (3, Method::Smooth), (4, Method::Smooth), (3, Method::Pixel)] {
            let big = upscale(&f, n, m).unwrap();
            assert_eq!((big.width, big.height), (6 * n, 5 * n));
            // no colour is made up: every pixel is one of the original's
            let have: std::collections::HashSet<[u8; 4]> = (0..30).map(|i| px(&f, i % 6, i / 6)).collect();
            assert!((0..big.width * big.height).all(|i| have.contains(&px(&big, (i % big.width) as isize, (i / big.width) as isize))), "{n} {m:?}");
            // Scale3x and blocks keep each pixel's centre
            if n == 3 {
                assert_eq!(px(&big, 7, 10), px(&f, 2, 3), "{m:?}");
            }
        }
        // a flat colour stays flat
        let mut flat = Image::new(4, 4);
        flat.rgba.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[10, 20, 30, 255]));
        assert!(scale2x(&flat).rgba.chunks_exact(4).all(|p| p == [10, 20, 30, 255]));
    }

    #[test]
    fn colours_turn() {
        let mut f = Image::new(1, 1);
        f.rgba.copy_from_slice(&[255, 0, 0, 255]);
        assert_eq!(adjust(&f, 120.0, 1.0, 1.0).rgba, vec![0, 255, 0, 255]);
        assert_eq!(adjust(&f, 0.0, 0.0, 1.0).rgba, vec![128, 128, 128, 255]);
    }

    #[test]
    fn hd_names() {
        assert_eq!(hd_path("rlëD", 128, 2), "hd/rleD-128@2x.png");
        assert_eq!(hd_path("rlë8", -5, 4), "hd/rle8--5@4x.png");
    }
}

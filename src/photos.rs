//! Product photos, built into the binary from assets/air7 (an assets/air7 folder next to the
//! executable overrides them). Decoded on demand at display size, dimmed, and cached only while
//! the window is open. The embedded bytes stay in the read-only image and are only paged in when a
//! photo is decoded. Falls back to drawn shapes when photos are turned off.

use std::collections::HashMap;
use std::path::PathBuf;

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

use crate::raster;

pub const KINDS: [&str; 5] = ["device", "box", "left", "right", "disconnect"];
pub const COLOURS: [(u8, &str); 4] = [(3, "Green"), (6, "Grey"), (8, "Gold"), (10, "Purple")];
pub const AIR6_SILVER: u8 = 106;
pub const DEFAULT_COLOUR: u8 = 8;
/// product photos are drawn at this opacity over the page colour
pub const PHOTO_OPACITY: f32 = 0.78;

macro_rules! embed {
    ($($c:literal $k:literal),* $(,)?) => {
        &[$(($c, $k, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/air7/img_", $c, "_", $k, ".png")) as &[u8])),*]
    };
}

/// (colour id, kind, png bytes) for every photo the window can show.
static EMBEDDED: &[(&str, &str, &[u8])] = embed!(
    "3" "device", "3" "box", "3" "left", "3" "right", "3" "disconnect",
    "6" "device", "6" "box", "6" "left", "6" "right", "6" "disconnect",
    "8" "device", "8" "box", "8" "left", "8" "right", "8" "disconnect",
    "10" "device", "10" "box", "10" "left", "10" "right", "10" "disconnect",
);

fn embedded(colour: u8, kind: &str) -> Option<&'static [u8]> {
    let c = colour.to_string();
    EMBEDDED.iter().find(|(ec, ek, _)| *ec == c && *ek == kind).map(|e| e.2)
}

/// An assets/air7 folder next to the executable, which overrides the built-in photos.
pub fn find_assets() -> Option<PathBuf> {
    let d = std::env::current_exe().ok()?.parent()?.join("assets").join("air7");
    d.is_dir().then_some(d)
}

pub struct Shot {
    pub img: Image,
    /// logical size
    pub w: f32,
    pub h: f32,
}

pub struct Photos {
    dir: Option<PathBuf>,
    enabled: bool,
    cache: HashMap<(u8, &'static str, u32, u32), Image>,
}

impl Photos {
    /// Built-in photos, overridden by `dir` when it holds a full set for a colour.
    pub fn new(dir: Option<PathBuf>) -> Self {
        Photos { dir, enabled: true, cache: HashMap::new() }
    }

    /// No photos at all: every picture uses the drawn fallback.
    pub fn none() -> Self {
        Photos { dir: None, enabled: false, cache: HashMap::new() }
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }

    fn path(&self, colour: u8, kind: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(format!("img_{colour}_{kind}.png")))
    }

    fn on_disk(&self, colour: u8) -> bool {
        KINDS.iter().all(|k| self.path(colour, k).is_some_and(|p| p.is_file()))
    }

    fn bytes(&self, colour: u8, kind: &str) -> Option<Vec<u8>> {
        if !self.enabled {
            return None;
        }
        if colour == AIR6_SILVER {
            return Some(include_bytes!("../assets/air6/silver.png").to_vec());
        }
        if self.on_disk(colour) {
            if let Some(b) = self.path(colour, kind).and_then(|p| std::fs::read(p).ok()) {
                return Some(b);
            }
        }
        embedded(colour, kind).map(|b| b.to_vec())
    }

    /// One photo (or its fallback), `h` logical pixels high at `scale`, with `opacity` baked in.
    pub fn get(&mut self, colour: u8, kind: &'static str, h: f32, opacity: f32, scale: f32) -> Shot {
        let ph = (h * scale).round().max(1.0) as u32;
        let key = (colour, kind, ph, (opacity * 1000.0) as u32);
        let alpha = opacity * PHOTO_OPACITY;
        if let Some(img) = self.cache.get(&key) {
            let s = img.size();
            return Shot { img: img.clone(), w: s.width as f32 / scale, h: s.height as f32 / scale };
        }
        let decoded = self.bytes(colour, kind).and_then(|b| load(&b, ph, alpha, (colour == AIR6_SILVER).then_some(kind)));
        let img = decoded.unwrap_or_else(|| {
            let w = h * raster::fallback_aspect(kind);
            let c = raster::fallback(kind, w, h, scale);
            let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&c.to_rgba8_premul(alpha), c.w as u32, c.h as u32);
            Image::from_rgba8_premultiplied(buf)
        });
        self.cache.insert(key, img.clone());
        let s = img.size();
        Shot { img, w: s.width as f32 / scale, h: s.height as f32 / scale }
    }
}

/// Decode, trim the transparent margin (alpha <= 16), resize to `ph` pixels high, premultiply.
fn load(data: &[u8], ph: u32, alpha: f32, sprite: Option<&str>) -> Option<Image> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = info.color_type.samples();
    if ch != 4 && ch != 2 {
        return None;
    }
    let px = |x: usize, y: usize| -> [f32; 4] {
        let i = (y * w + x) * ch;
        let (r, g, b, a) = if ch == 4 { (buf[i], buf[i + 1], buf[i + 2], buf[i + 3]) } else { (buf[i], buf[i], buf[i], buf[i + 1]) };
        let a = a as f32 / 255.0;
        let a = if sprite.is_some() { ((a - 0.18) / 0.82).max(0.0) } else { a };
        [r as f32 / 255.0 * a, g as f32 / 255.0 * a, b as f32 / 255.0 * a, a]
    };
    let alpha_at = |x: usize, y: usize| buf[(y * w + x) * ch + ch - 1];
    // Air6 atlas has one product per quadrant, with a soft halo outside the silhouette.
    let (xs, ys) = match sprite {
        Some("left") => (0..w/2, 0..h/2),
        Some("right") => (w/2..w, 0..h/2),
        Some("device") => (w/2..w, h/2..h),
        Some(_) => (0..w/2, h/2..h),
        None => (0..w, 0..h),
    };
    let threshold = if sprite.is_some() { 120 } else { 16 };
    let rows: Vec<usize> = ys.clone().filter(|&y| xs.clone().any(|x| alpha_at(x, y) > threshold)).collect();
    let cols: Vec<usize> = xs.filter(|&x| ys.clone().any(|y| alpha_at(x, y) > threshold)).collect();
    let (x0, y0, cw, chh) = match (rows.first(), cols.first()) {
        (Some(&r0), Some(&c0)) => (c0, r0, cols.last()? - c0 + 1, rows.last()? - r0 + 1),
        _ => (0, 0, w, h),
    };
    let src: Vec<[f32; 4]> = (0..chh).flat_map(|y| (0..cw).map(move |x| (x, y))).map(|(x, y)| px(x0 + x, y0 + y)).collect();
    let pw = ((cw as f32 * ph as f32 / chh as f32).round() as usize).max(1);
    let out = resize(&src, cw, chh, pw, ph as usize);
    let mut rgba = Vec::with_capacity(pw * ph as usize * 4);
    for p in out {
        for v in p {
            rgba.push((v * alpha * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, pw as u32, ph);
    Some(Image::from_rgba8_premultiplied(buf))
}

/// Separable triangle-filter resize on premultiplied pixels (area-like when shrinking).
fn resize(src: &[[f32; 4]], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<[f32; 4]> {
    fn weights(src: usize, dst: usize) -> Vec<(usize, Vec<f32>)> {
        let scale = src as f32 / dst as f32;
        let support = scale.max(1.0);
        (0..dst)
            .map(|i| {
                let c = (i as f32 + 0.5) * scale;
                let lo = ((c - support).floor().max(0.0)) as usize;
                let hi = ((c + support).ceil() as usize).min(src);
                let mut w: Vec<f32> = (lo..hi).map(|j| (1.0 - ((j as f32 + 0.5 - c) / support).abs()).max(0.0)).collect();
                let sum: f32 = w.iter().sum();
                if sum > 0.0 {
                    w.iter_mut().for_each(|v| *v /= sum);
                }
                (lo, w)
            })
            .collect()
    }
    let wx = weights(sw, dw);
    let wy = weights(sh, dh);
    let mut tmp = vec![[0f32; 4]; dw * sh];
    for y in 0..sh {
        for (x, (lo, ws)) in wx.iter().enumerate() {
            let mut acc = [0f32; 4];
            for (k, wt) in ws.iter().enumerate() {
                let p = src[y * sw + lo + k];
                for c in 0..4 {
                    acc[c] += p[c] * wt;
                }
            }
            tmp[y * dw + x] = acc;
        }
    }
    let mut out = vec![[0f32; 4]; dw * dh];
    for (y, (lo, ws)) in wy.iter().enumerate() {
        for x in 0..dw {
            let mut acc = [0f32; 4];
            for (k, wt) in ws.iter().enumerate() {
                let p = tmp[(lo + k) * dw + x];
                for c in 0..4 {
                    acc[c] += p[c] * wt;
                }
            }
            out[y * dw + x] = acc;
        }
    }
    out
}

//! Product photos from assets/air7, decoded on demand at display size, dimmed, and cached only
//! while the window is open. Falls back to drawn shapes when the files are missing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

use crate::raster;

pub const KINDS: [&str; 5] = ["device", "box", "left", "right", "disconnect"];
pub const COLOURS: [(u8, &str); 4] = [(3, "Green"), (6, "Grey"), (8, "Gold"), (10, "Purple")];
pub const DEFAULT_COLOUR: u8 = 8;
/// product photos are drawn at this opacity over the page colour
pub const PHOTO_OPACITY: f32 = 0.78;

/// assets/air7 next to the executable (release zips), or in the repo when run with cargo.
pub fn find_assets() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.join("assets").join("air7"));
            dirs.push(d.join("..").join("Resources").join("assets").join("air7"));
        }
    }
    dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("air7"));
    dirs.into_iter().find(|d| d.is_dir())
}

pub struct Shot {
    pub img: Image,
    /// logical size
    pub w: f32,
    pub h: f32,
}

pub struct Photos {
    dir: Option<PathBuf>,
    cache: HashMap<(u8, &'static str, u32, u32), Image>,
}

impl Photos {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Photos { dir, cache: HashMap::new() }
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }

    fn path(&self, colour: u8, kind: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(format!("img_{colour}_{kind}.png")))
    }

    fn has(&self, colour: u8) -> bool {
        KINDS.iter().all(|k| self.path(colour, k).is_some_and(|p| p.is_file()))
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
        let decoded = if self.has(colour) { self.path(colour, kind).and_then(|p| load(&p, ph, alpha)) } else { None };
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
fn load(path: &Path, ph: u32, alpha: f32) -> Option<Image> {
    let mut dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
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
        [r as f32 / 255.0 * a, g as f32 / 255.0 * a, b as f32 / 255.0 * a, a]
    };
    let alpha_at = |x: usize, y: usize| buf[(y * w + x) * ch + ch - 1];
    let rows: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| alpha_at(x, y) > 16)).collect();
    let cols: Vec<usize> = (0..w).filter(|&x| (0..h).any(|y| alpha_at(x, y) > 16)).collect();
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

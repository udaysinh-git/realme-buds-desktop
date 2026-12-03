//! A tiny anti-aliased canvas (signed distance shapes) for the drawn fallback photos and the
//! tray icon. Pixels are premultiplied RGBA in f32.

pub type Rgb = (u8, u8, u8);

pub fn hex(c: u32) -> Rgb {
    ((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    px: Vec<[f32; 4]>,
    /// logical to pixel scale, and the pixel offset of logical (0, 0)
    scale: f32,
    off: f32,
}

impl Canvas {
    pub fn new(w: usize, h: usize, scale: f32, off: f32) -> Self {
        Canvas { w, h, px: vec![[0.0; 4]; w * h], scale, off }
    }

    fn blend(&mut self, i: usize, c: Rgb, a: f32) {
        if a <= 0.0 {
            return;
        }
        let p = &mut self.px[i];
        let k = 1.0 - a;
        p[0] = c.0 as f32 / 255.0 * a + p[0] * k;
        p[1] = c.1 as f32 / 255.0 * a + p[1] * k;
        p[2] = c.2 as f32 / 255.0 * a + p[2] * k;
        p[3] = a + p[3] * k;
    }

    /// Paint where `coverage(x, y)` (in pixel units, from a distance) is positive.
    fn paint(&mut self, bbox: (f32, f32, f32, f32), c: Rgb, alpha: f32, cov: impl Fn(f32, f32) -> f32) {
        let s = self.scale;
        let x0 = ((bbox.0 * s + self.off).floor() - 2.0).max(0.0) as usize;
        let y0 = ((bbox.1 * s + self.off).floor() - 2.0).max(0.0) as usize;
        let x1 = (((bbox.2 * s + self.off).ceil() + 2.0) as usize).min(self.w);
        let y1 = (((bbox.3 * s + self.off).ceil() + 2.0) as usize).min(self.h);
        for y in y0..y1 {
            for x in x0..x1 {
                // pixel centre back in logical units
                let lx = (x as f32 + 0.5 - self.off) / s;
                let ly = (y as f32 + 0.5 - self.off) / s;
                let a = cov(lx, ly).clamp(0.0, 1.0) * alpha;
                self.blend(y * self.w + x, c, a);
            }
        }
    }

    fn fill_d(&mut self, bbox: (f32, f32, f32, f32), c: Rgb, d: impl Fn(f32, f32) -> f32) {
        let s = self.scale;
        self.paint(bbox, c, 1.0, |x, y| 0.5 - d(x, y) * s);
    }

    fn stroke_d(&mut self, bbox: (f32, f32, f32, f32), c: Rgb, width: f32, d: impl Fn(f32, f32) -> f32) {
        let s = self.scale;
        let half = (width * s / 2.0).max(0.5);
        let alpha = (width * s).min(1.0);
        self.paint(bbox, c, alpha, |x, y| half + 0.5 - (d(x, y) * s).abs());
    }

    pub fn round_rect(&mut self, r: (f32, f32, f32, f32), radius: f32, fill: Option<Rgb>, stroke: Option<(Rgb, f32)>) {
        let (x, y, w, h) = r;
        let rad = radius.min(w / 2.0).min(h / 2.0);
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let d = move |px: f32, py: f32| {
            let qx = (px - cx).abs() - hx + rad;
            let qy = (py - cy).abs() - hy + rad;
            let ox = qx.max(0.0);
            let oy = qy.max(0.0);
            (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - rad
        };
        let bb = (x, y, x + w, y + h);
        if let Some(c) = fill {
            self.fill_d(bb, c, d);
        }
        if let Some((c, wd)) = stroke {
            self.stroke_d(bb, c, wd, d);
        }
    }

    pub fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, fill: Option<Rgb>, stroke: Option<(Rgb, f32)>) {
        // distance approximation: scaled unit-circle distance times the gradient length
        let d = move |px: f32, py: f32| {
            let (dx, dy) = ((px - cx) / rx, (py - cy) / ry);
            let k = (dx * dx + dy * dy).sqrt();
            let gx = dx / rx;
            let gy = dy / ry;
            let g = (gx * gx + gy * gy).sqrt().max(1e-6);
            (k - 1.0) * k / g
        };
        let bb = (cx - rx, cy - ry, cx + rx, cy + ry);
        if let Some(c) = fill {
            self.fill_d(bb, c, d);
        }
        if let Some((c, w)) = stroke {
            self.stroke_d(bb, c, w, d);
        }
    }

    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), c: Rgb, width: f32) {
        let d = move |px: f32, py: f32| {
            let (vx, vy) = (b.0 - a.0, b.1 - a.1);
            let t = (((px - a.0) * vx + (py - a.1) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
            let (dx, dy) = (px - a.0 - vx * t, py - a.1 - vy * t);
            (dx * dx + dy * dy).sqrt()
        };
        let bb = (a.0.min(b.0) - width, a.1.min(b.1) - width, a.0.max(b.0) + width, a.1.max(b.1) + width);
        let s = self.scale;
        let half = (width * s / 2.0).max(0.5);
        let alpha = (width * s).min(1.0);
        self.paint(bb, c, alpha, |x, y| half + 0.5 - d(x, y) * s);
    }

    /// An arc band (ring between radii), kept to the part above `cy + cut`.
    pub fn ring_top(&mut self, cx: f32, cy: f32, r: f32, width: f32, cut: f32, c: Rgb) {
        let s = self.scale;
        self.paint((cx - r - width, cy - r - width, cx + r + width, cy + cut), c, 1.0, |x, y| {
            let d = (((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r).abs() - width / 2.0;
            let below = y - (cy + cut);
            0.5 - d.max(below) * s
        });
    }

    pub fn erase_circle(&mut self, cx: f32, cy: f32, r: f32) {
        let s = self.scale;
        for y in 0..self.h {
            for x in 0..self.w {
                let (lx, ly) = ((x as f32 + 0.5 - self.off) / s, (y as f32 + 0.5 - self.off) / s);
                let d = ((lx - cx).powi(2) + (ly - cy).powi(2)).sqrt() - r;
                let a = (0.5 - d * s).clamp(0.0, 1.0);
                for v in &mut self.px[y * self.w + x] {
                    *v *= 1.0 - a;
                }
            }
        }
    }

    /// Premultiplied RGBA8 with every pixel multiplied by `opacity`.
    pub fn to_rgba8_premul(&self, opacity: f32) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            for v in p {
                out.push((v * opacity * 255.0).round().clamp(0.0, 255.0) as u8);
            }
        }
        out
    }

    /// Straight (not premultiplied) RGBA8, for tray icons.
    pub fn to_rgba8_straight(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            let a = p[3];
            for v in &p[..3] {
                let c = if a > 0.0 { v / a } else { 0.0 };
                out.push((c * 255.0).round().clamp(0.0, 255.0) as u8);
            }
            out.push((a * 255.0).round().clamp(0.0, 255.0) as u8);
        }
        out
    }
}

// fallback drawings, flat and dim, used when the photos are missing
const F_SHELL: u32 = 0x3a3733;
const F_EDGE: u32 = 0x47433e;
const F_INNER: u32 = 0x1f1d1b;
const F_BUD: u32 = 0x615c55;
const F_BUD_EDGE: u32 = 0x4d4943;
const LED_DIM: u32 = 0x27402b;

pub fn fallback_aspect(kind: &str) -> f32 {
    match kind {
        "box" => 1.27,
        "left" | "right" => 0.71,
        _ => 0.79,
    }
}

fn bud(c: &mut Canvas, r: (f32, f32, f32, f32), side: &str) {
    let (x, y, w, h) = r;
    let stroke = Some((hex(F_BUD_EDGE), 1.0));
    let sw = w * 0.34;
    let sx = if side == "left" { x + w - sw - w * 0.08 } else { x + w * 0.08 };
    c.round_rect((sx, y + h * 0.22, sw, h * 0.78), sw / 2.0, Some(hex(F_BUD)), stroke);
    let hx = if side == "left" { x + w * 0.42 } else { x + w - w * 0.42 };
    c.ellipse(hx, y + h * 0.2, w * 0.36, h * 0.17, Some(hex(F_BUD)), stroke);
}

/// Draw the fallback for `kind` at logical size w x h; returns a canvas with a 1px margin.
pub fn fallback(kind: &str, w: f32, h: f32, scale: f32) -> Canvas {
    let pw = (w * scale).round().max(1.0) as usize + 2;
    let ph = (h * scale).round().max(1.0) as usize + 2;
    let mut c = Canvas::new(pw, ph, scale, 1.0);
    let edge = Some((hex(F_EDGE), 1.0));
    match kind {
        "left" | "right" => bud(&mut c, (0.0, 0.0, w, h), kind),
        "box" => {
            c.round_rect((0.0, 0.0, w, h), h * 0.3, Some(hex(F_SHELL)), edge);
            c.line((6.0, h * 0.42), (w - 6.0, h * 0.42), hex(F_INNER), 1.2);
        }
        _ => {
            let lid = (0.0, 0.0, w, h * 0.46);
            let base = (0.0, h * 0.5, w, h * 0.5);
            c.round_rect(lid, 18.0, Some(hex(F_SHELL)), edge);
            c.round_rect((10.0, 10.0, w - 20.0, h * 0.46 - 20.0), 12.0, Some(hex(F_INNER)), None);
            let (bw, bh) = (w * 0.26, h * 0.5);
            bud(&mut c, (w / 2.0 - bw * 0.95, h * 0.2, bw, bh), "left");
            bud(&mut c, (w / 2.0 - bw * 0.05, h * 0.2, bw, bh), "right");
            c.round_rect(base, 20.0, Some(hex(F_SHELL)), edge);
            c.round_rect((w / 2.0 - 8.0, h - 12.0 - 1.5, 16.0, 3.0), 1.5, Some(hex(LED_DIM)), None);
        }
    }
    c
}

/// The tray icon: a headphone outline in `ink`, with an optional warning dot.
pub fn tray_icon(size: usize, ink: Rgb, dot: Option<Rgb>) -> Vec<u8> {
    let s = size as f32 / 32.0;
    let mut c = Canvas::new(size, size, s, 0.0);
    c.ring_top(16.0, 16.0, 11.0, 2.4, 2.0, ink);
    c.round_rect((3.4, 16.0, 7.0, 11.0), 2.6, Some(ink), None);
    c.round_rect((21.6, 16.0, 7.0, 11.0), 2.6, Some(ink), None);
    if let Some(d) = dot {
        // clear a ring around the dot so it reads against the cup
        c.erase_circle(25.6, 25.6, 6.8);
        c.ellipse(25.6, 25.6, 5.6, 5.6, Some(d), None);
    }
    c.to_rgba8_straight()
}

use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use std::sync::OnceLock;
use tiny_skia::{
    Color as SkiaColor, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point,
    SpreadMode, Stroke, Transform,
};

static REGULAR_FONT: OnceLock<Font> = OnceLock::new();
static BOLD_FONT: OnceLock<Font> = OnceLock::new();

fn regular_font() -> &'static Font {
    REGULAR_FONT.get_or_init(|| {
        let bytes = include_bytes!("../../../assets/fonts/DejaVuSans.ttf");
        Font::from_bytes(bytes as &[u8], FontSettings::default()).expect("load DejaVuSans")
    })
}

fn bold_font() -> &'static Font {
    BOLD_FONT.get_or_init(|| {
        let bytes = include_bytes!("../../../assets/fonts/DejaVuSans-Bold.ttf");
        Font::from_bytes(bytes as &[u8], FontSettings::default()).expect("load DejaVuSans-Bold")
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    fn to_skia(self) -> SkiaColor {
        SkiaColor::from_rgba8(self.r, self.g, self.b, self.a)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Hash, PartialEq, Eq)]
struct GlyphKey {
    ch: char,
    px_tenths: u32,
    bold: bool,
}

struct CachedGlyph {
    metrics: fontdue::Metrics,
    bitmap: Vec<u8>,
}

pub struct Canvas {
    pixmap: Pixmap,
    glyph_cache: HashMap<GlyphKey, CachedGlyph>,
    bgra_scratch: Vec<u8>,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            pixmap: Pixmap::new(w, h).expect("create pixmap"),
            glyph_cache: HashMap::new(),
            bgra_scratch: vec![0u8; (w * h * 4) as usize],
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.pixmap.width() != w || self.pixmap.height() != h {
            self.pixmap = Pixmap::new(w, h).expect("resize pixmap");
            self.bgra_scratch.resize((w * h * 4) as usize, 0);
        }
    }

    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    pub fn clear(&mut self, color: Color) {
        self.pixmap.fill(color.to_skia());
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(sk_rect) = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.w, rect.h) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        self.pixmap
            .fill_rect(sk_rect, &paint, Transform::identity(), None);
    }

    pub fn fill_gradient_v(&mut self, rect: Rect, top: Color, bottom: Color) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(sk_rect) = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.w, rect.h) else {
            return;
        };
        let Some(shader) = LinearGradient::new(
            Point::from_xy(rect.x, rect.y),
            Point::from_xy(rect.x, rect.y + rect.h),
            vec![
                GradientStop::new(0.0, top.to_skia()),
                GradientStop::new(1.0, bottom.to_skia()),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) else {
            return;
        };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        self.pixmap
            .fill_rect(sk_rect, &paint, Transform::identity(), None);
    }

    pub fn fill_rounded_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        let Some(path) = rounded_rect_path(rect, radius) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    pub fn stroke_rounded_rect(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        let Some(path) = rounded_rect_path(rect, radius) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Default::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        let Some(path) = PathBuilder::from_circle(cx, cy, r) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    pub fn draw_line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        let mut pb = PathBuilder::new();
        pb.move_to(x1, y1);
        pb.line_to(x2, y2);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(color.to_skia());
            paint.anti_alias = true;
            let stroke = Stroke {
                width,
                ..Default::default()
            };
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    /// Draws the signature Nox OS 4-tile perspective emblem with circular cutouts.
    pub fn draw_nox_logo(&mut self, cx: f32, cy: f32, radius: f32, accent: Color, bg: Color) {
        let s = radius * 2.0;
        let x0 = cx - radius;
        let y0 = cy - radius;
        let p = |nx: f32, ny: f32| (x0 + nx * s, y0 + ny * s);

        let quads: [[(f32, f32); 4]; 4] = [
            // Top-left perspective tile
            [p(0.10, 0.20), p(0.47, 0.14), p(0.47, 0.475), p(0.10, 0.475)],
            // Top-right perspective tile
            [p(0.53, 0.13), p(0.90, 0.07), p(0.90, 0.475), p(0.53, 0.475)],
            // Bottom-left perspective tile
            [p(0.10, 0.525), p(0.47, 0.525), p(0.47, 0.86), p(0.10, 0.80)],
            // Bottom-right perspective tile
            [p(0.53, 0.525), p(0.90, 0.525), p(0.90, 0.93), p(0.53, 0.87)],
        ];

        let mut paint = Paint::default();
        paint.set_color(accent.to_skia());
        paint.anti_alias = true;
        for q in quads {
            let mut pb = PathBuilder::new();
            pb.move_to(q[0].0, q[0].1);
            pb.line_to(q[1].0, q[1].1);
            pb.line_to(q[2].0, q[2].1);
            pb.line_to(q[3].0, q[3].1);
            pb.close();
            if let Some(path) = pb.finish() {
                self.pixmap
                    .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }

        // Signature circular cutouts centered inside each tile
        let holes = [
            (0.285, 0.325, 0.062),
            (0.715, 0.295, 0.072),
            (0.285, 0.675, 0.062),
            (0.715, 0.705, 0.072),
        ];
        for (hx, hy, hr) in holes {
            let (px, py) = p(hx, hy);
            self.fill_circle(px, py, hr * s, bg);
        }
    }

    pub fn draw_progress_bar(
        &mut self,
        rect: Rect,
        fraction: f32,
        bg: Color,
        fill: Color,
        radius: f32,
    ) {
        self.fill_rounded_rect(rect, radius, bg);
        let frac = fraction.clamp(0.0, 1.0);
        if frac > 0.005 {
            let fill_w = (rect.w * frac).max(radius * 2.0).min(rect.w);
            self.fill_rounded_rect(Rect::new(rect.x, rect.y, fill_w, rect.h), radius, fill);
        }
    }

    pub fn draw_sparkline(&mut self, rect: Rect, values: &[f32], max_val: f32, color: Color) {
        if values.len() < 2 {
            return;
        }
        let max_v = max_val.max(1.0);
        let step = rect.w / (values.len() - 1) as f32;
        let mut pb = PathBuilder::new();
        for (i, v) in values.iter().enumerate() {
            let x = rect.x + i as f32 * step;
            let norm = (*v / max_v).clamp(0.0, 1.0);
            let y = rect.y + rect.h - norm * rect.h;
            if i == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(color.to_skia());
            paint.anti_alias = true;
            let stroke = Stroke {
                width: 2.0,
                ..Default::default()
            };
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn measure_text(&self, text: &str, size: f32, bold: bool) -> f32 {
        let font = if bold { bold_font() } else { regular_font() };
        let mut w = 0.0f32;
        for ch in text.chars() {
            w += font.metrics(ch, size).advance_width;
        }
        w
    }

    pub fn draw_text(&mut self, x: f32, y: f32, text: &str, size: f32, color: Color) {
        self.draw_text_styled(x, y, text, size, color, false);
    }

    pub fn draw_text_bold(&mut self, x: f32, y: f32, text: &str, size: f32, color: Color) {
        self.draw_text_styled(x, y, text, size, color, true);
    }

    pub fn draw_text_clipped(
        &mut self,
        x: f32,
        y: f32,
        max_w: f32,
        text: &str,
        size: f32,
        color: Color,
        bold: bool,
    ) {
        let font = if bold { bold_font() } else { regular_font() };
        let mut out = String::new();
        let mut w = 0.0f32;
        for ch in text.chars() {
            let adv = font.metrics(ch, size).advance_width;
            if w + adv > max_w {
                if out.len() >= 2 {
                    out.pop();
                    out.push('…');
                }
                break;
            }
            out.push(ch);
            w += adv;
        }
        self.draw_text_styled(x, y, &out, size, color, bold);
    }

    pub fn draw_text_styled(
        &mut self,
        x: f32,
        y: f32,
        text: &str,
        size: f32,
        color: Color,
        bold: bool,
    ) {
        let font = if bold { bold_font() } else { regular_font() };
        let line_metrics = font.horizontal_line_metrics(size);
        let ascent = line_metrics.map(|m| m.ascent).unwrap_or(size * 0.8);
        let baseline = y + ascent;
        let px_tenths = (size * 10.0).round() as u32;
        let img_w = self.pixmap.width() as i32;
        let img_h = self.pixmap.height() as i32;

        let mut cursor_x = x;
        for ch in text.chars() {
            let key = GlyphKey {
                ch,
                px_tenths,
                bold,
            };
            if !self.glyph_cache.contains_key(&key) {
                let (metrics, bitmap) = font.rasterize(ch, size);
                self.glyph_cache.insert(key, CachedGlyph { metrics, bitmap });
            }
            let key = GlyphKey {
                ch,
                px_tenths,
                bold,
            };
            let glyph = &self.glyph_cache[&key];
            let gx = (cursor_x + glyph.metrics.xmin as f32).round() as i32;
            let gy = (baseline - glyph.metrics.height as f32 - glyph.metrics.ymin as f32).round()
                as i32;
            let gw = glyph.metrics.width as i32;
            let gh = glyph.metrics.height as i32;

            let data = self.pixmap.data_mut();
            for row in 0..gh {
                let dy = gy + row;
                if dy < 0 || dy >= img_h {
                    continue;
                }
                for col in 0..gw {
                    let dx = gx + col;
                    if dx < 0 || dx >= img_w {
                        continue;
                    }
                    let cov = glyph.bitmap[(row * gw + col) as usize];
                    if cov == 0 {
                        continue;
                    }
                    let alpha = (cov as u32 * color.a as u32) / 255;
                    if alpha == 0 {
                        continue;
                    }
                    let idx = ((dy * img_w + dx) * 4) as usize;
                    let inv = 255 - alpha;
                    // tiny-skia stores premultiplied RGBA
                    data[idx] = ((color.r as u32 * alpha + data[idx] as u32 * inv) / 255) as u8;
                    data[idx + 1] =
                        ((color.g as u32 * alpha + data[idx + 1] as u32 * inv) / 255) as u8;
                    data[idx + 2] =
                        ((color.b as u32 * alpha + data[idx + 2] as u32 * inv) / 255) as u8;
                    data[idx + 3] = (alpha + (data[idx + 3] as u32 * inv) / 255).min(255) as u8;
                }
            }
            cursor_x += glyph.metrics.advance_width;
        }
    }

    /// Returns BGRA bytes suitable for both X11 ZPixmap (24/32-bit LE) and Win32 top-down DIBSection.
    pub fn as_bgra_bytes(&mut self) -> &[u8] {
        let src = self.pixmap.data();
        if self.bgra_scratch.len() != src.len() {
            self.bgra_scratch.resize(src.len(), 0);
        }
        for (s, d) in src.chunks_exact(4).zip(self.bgra_scratch.chunks_exact_mut(4)) {
            d[0] = s[2]; // B
            d[1] = s[1]; // G
            d[2] = s[0]; // R
            d[3] = 255; // X/A
        }
        &self.bgra_scratch
    }

    pub fn save_png(&self, path: &std::path::Path) -> Result<(), String> {
        self.pixmap
            .save_png(path)
            .map_err(|e| format!("save_png {}: {e}", path.display()))
    }
}

fn rounded_rect_path(r: Rect, radius: f32) -> Option<tiny_skia::Path> {
    if r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    let rad = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
    let x0 = r.x;
    let y0 = r.y;
    let x1 = r.x + r.w;
    let y1 = r.y + r.h;
    let mut pb = PathBuilder::new();
    pb.move_to(x0 + rad, y0);
    pb.line_to(x1 - rad, y0);
    if rad > 0.0 {
        pb.quad_to(x1, y0, x1, y0 + rad);
    }
    pb.line_to(x1, y1 - rad);
    if rad > 0.0 {
        pb.quad_to(x1, y1, x1 - rad, y1);
    }
    pb.line_to(x0 + rad, y1);
    if rad > 0.0 {
        pb.quad_to(x0, y1, x0, y1 - rad);
    }
    pb.line_to(x0, y0 + rad);
    if rad > 0.0 {
        pb.quad_to(x0, y0, x0 + rad, y0);
    }
    pb.close();
    pb.finish()
}

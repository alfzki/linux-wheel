use crate::ipc::UiState;
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use std::collections::HashMap;
use std::env;
use std::f32::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap,
    PixmapPaint, Point, RadialGradient, SpreadMode, Stroke, Transform,
};

pub const WHEEL_SIZE: u32 = 280;
const OUTER_RADIUS: f32 = 122.0;
const INNER_RADIUS: f32 = 56.0;
const ICON_RADIUS: f32 = 88.0;
const ACCENT_LINE_WIDTH: f32 = 5.5;
const START_ANGLE: f32 = PI; // 9 o'clock (matches Windows 11 Wheel)

const SYMBOLIC_THEMES: &[&str] = &[
    "Adwaita",
    "AdwaitaLegacy",
    "breeze-dark",
    "breeze",
    "Papirus-Dark",
    "Papirus",
    "hicolor",
];

const SYMBOLIC_CATEGORIES: &[&str] = &[
    "actions",
    "apps",
    "categories",
    "devices",
    "emblems",
    "emotes",
    "legacy",
    "mimetypes",
    "places",
    "status",
    "ui",
];

pub struct WheelRenderer {
    font_regular: Option<FontVec>,
    font_bold: Option<FontVec>,
    symbolic_dirs: Vec<PathBuf>,
    symbolic_cache: HashMap<String, Option<PathBuf>>,
    icon_pixmap_cache: HashMap<String, Option<Pixmap>>,
}

impl WheelRenderer {
    pub fn new() -> Self {
        let (font_regular, font_bold) = load_system_sans_fonts();
        let symbolic_dirs = discover_symbolic_dirs();
        Self {
            font_regular,
            font_bold,
            symbolic_dirs,
            symbolic_cache: HashMap::new(),
            icon_pixmap_cache: HashMap::new(),
        }
    }

    /// Renders the complete Windows 11-style radial wheel into a premultiplied RGBA `Pixmap`
    /// at `(WHEEL_SIZE * scale, WHEEL_SIZE * scale)`.
    pub fn render(&mut self, state: &UiState, scale: u32) -> Pixmap {
        let scale = scale.clamp(1, 4);
        let px_size = WHEEL_SIZE * scale;
        let mut pixmap = Pixmap::new(px_size, px_size).expect("valid pixmap dimensions");

        let count = state.tools.len();
        if count == 0 {
            return pixmap;
        }

        let s = scale as f32;
        let cx = (px_size as f32) / 2.0;
        let cy = (px_size as f32) / 2.0;
        let center_xf = Transform::from_translate(cx, cy).pre_scale(s, s);

        let slice = (2.0 * PI) / (count as f32);
        let highlighted = state.highlighted_index.min(count - 1);

        // 1. Smooth radial drop-shadow halo (zero stepped banding)
        let shadow_r = OUTER_RADIUS + 11.0;
        if let Some(path) = circle_path(0.0, 3.0, shadow_r) {
            let stop_edge = (OUTER_RADIUS - 2.0) / shadow_r;
            let stop_mid = (OUTER_RADIUS + 4.5) / shadow_r;
            if let Some(shader) = RadialGradient::new(
                Point::from_xy(0.0, 3.0),
                Point::from_xy(0.0, 3.0),
                shadow_r,
                vec![
                    GradientStop::new(stop_edge, Color::from_rgba(0.0, 0.0, 0.0, 0.36).unwrap()),
                    GradientStop::new(stop_mid, Color::from_rgba(0.0, 0.0, 0.0, 0.14).unwrap()),
                    GradientStop::new(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.0).unwrap()),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                let paint = Paint {
                    shader,
                    anti_alias: true,
                    ..Paint::default()
                };
                pixmap.fill_path(&path, &paint, FillRule::Winding, center_xf, None);
            }
        }

        // 2. Main outer wheel disc (Windows 11 dark style)
        if let Some(disc) = circle_path(0.0, 0.0, OUTER_RADIUS) {
            let mut paint = Paint::default();
            paint.set_color(Color::from_rgba(0.06, 0.06, 0.07, 0.94).unwrap());
            paint.anti_alias = true;
            pixmap.fill_path(&disc, &paint, FillRule::Winding, center_xf, None);
        }

        // Subtle outer border
        if let Some(border) = circle_path(0.0, 0.0, OUTER_RADIUS - 0.5) {
            let mut paint = Paint::default();
            paint.set_color(Color::from_rgba(1.0, 1.0, 1.0, 0.09).unwrap());
            paint.anti_alias = true;
            let stroke = Stroke {
                width: 1.0,
                ..Stroke::default()
            };
            pixmap.stroke_path(&border, &paint, &stroke, center_xf, None);
        }

        // 3. Highlighted wedge fill
        let hl_center = START_ANGLE + (highlighted as f32) * slice;
        let a0 = hl_center - slice / 2.0;
        let a1 = hl_center + slice / 2.0;

        if let Some(wedge) = annular_wedge_path(INNER_RADIUS + 2.0, OUTER_RADIUS - 2.0, a0, a1) {
            let mut paint = Paint::default();
            paint.set_color(Color::from_rgba(0.30, 0.76, 1.0, 0.14).unwrap());
            paint.anti_alias = true;
            pixmap.fill_path(&wedge, &paint, FillRule::Winding, center_xf, None);
        }

        // 4. Signature Windows 11 blue selection arc on outer rim
        let rim_r = OUTER_RADIUS - ACCENT_LINE_WIDTH / 2.0 - 1.0;
        if let Some(arc) = arc_path(0.0, 0.0, rim_r, a0 + 0.05, a1 - 0.05) {
            let mut paint = Paint::default();
            paint.set_color(Color::from_rgba(0.30, 0.76, 1.0, 0.98).unwrap());
            paint.anti_alias = true;
            let stroke = Stroke {
                width: ACCENT_LINE_WIDTH,
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&arc, &paint, &stroke, center_xf, None);
        }

        // 5. Tool icons around the ring
        for (i, tool) in state.tools.iter().enumerate() {
            let angle = START_ANGLE + (i as f32) * slice;
            let ix = angle.cos() * ICON_RADIUS;
            let iy = angle.sin() * ICON_RADIUS;
            let is_hl = i == highlighted;
            let alpha = if is_hl { 1.0 } else { 0.78 };
            self.draw_tool_icon(&mut pixmap, &tool.icon, ix, iy, alpha, s, cx, cy);
        }

        // 6. Inner hub circle
        if let Some(hub) = circle_path(0.0, 0.0, INNER_RADIUS) {
            let mut paint = Paint::default();
            paint.set_color(Color::from_rgba(0.16, 0.16, 0.18, 0.98).unwrap());
            paint.anti_alias = true;
            pixmap.fill_path(&hub, &paint, FillRule::Winding, center_xf, None);

            let mut border_paint = Paint::default();
            border_paint.set_color(Color::from_rgba(1.0, 1.0, 1.0, 0.08).unwrap());
            border_paint.anti_alias = true;
            let stroke = Stroke {
                width: 1.0,
                ..Stroke::default()
            };
            pixmap.stroke_path(&hub, &border_paint, &stroke, center_xf, None);
        }

        // 7. Center label text (auto-fitted, wrapped up to 2 lines, circular-clipped)
        let label = state.tools[highlighted].label.as_str();
        self.draw_center_label(&mut pixmap, label, cx, cy, INNER_RADIUS * s, s);

        pixmap
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tool_icon(
        &mut self,
        pixmap: &mut Pixmap,
        icon_spec: &str,
        ix: f32,
        iy: f32,
        alpha: f32,
        scale: f32,
        cx: f32,
        cy: f32,
    ) {
        let raw = icon_spec.trim();
        let icon_xf = Transform::from_translate(cx + ix * scale, cy + iy * scale)
            .pre_scale(scale, scale);

        if is_builtin_icon(raw) {
            draw_builtin_icon(pixmap, raw, alpha, icon_xf);
            return;
        }

        if let Some(glyph) = raw
            .strip_prefix("text:")
            .or_else(|| raw.strip_prefix("emoji:"))
        {
            if self.draw_text_icon(pixmap, glyph, cx + ix * scale, cy + iy * scale, 22.0 * scale, alpha) {
                return;
            }
        } else if let Some(sym_name) = raw
            .strip_prefix("symbolic:")
            .or_else(|| raw.strip_prefix("system:"))
        {
            if let Some(path) = self.resolve_symbolic_icon_path(sym_name) {
                if self.draw_file_icon(pixmap, &path, cx + ix * scale, cy + iy * scale, 22.0 * scale, alpha, true) {
                    return;
                }
            }
        } else if let Some(mono_path) = raw.strip_prefix("mono:") {
            if let Some(path) = resolve_user_icon_path(mono_path) {
                if self.draw_file_icon(pixmap, &path, cx + ix * scale, cy + iy * scale, 22.0 * scale, alpha, true) {
                    return;
                }
            }
        } else if let Some(file_path) = raw.strip_prefix("file:") {
            if let Some(path) = resolve_user_icon_path(file_path) {
                if self.draw_file_icon(pixmap, &path, cx + ix * scale, cy + iy * scale, 22.0 * scale, alpha, false) {
                    return;
                }
            }
        } else if !raw.is_empty() {
            if raw.contains('-') {
                if let Some(path) = self.resolve_symbolic_icon_path(raw) {
                    if self.draw_file_icon(pixmap, &path, cx + ix * scale, cy + iy * scale, 22.0 * scale, alpha, true) {
                        return;
                    }
                }
            }
            if self.draw_text_icon(pixmap, raw, cx + ix * scale, cy + iy * scale, 22.0 * scale, alpha) {
                return;
            }
        }

        draw_builtin_icon(pixmap, "custom", alpha, icon_xf);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_file_icon(
        &mut self,
        pixmap: &mut Pixmap,
        path: &Path,
        px_cx: f32,
        px_cy: f32,
        px_size: f32,
        alpha: f32,
        monochrome: bool,
    ) -> bool {
        let target_px = px_size.round().max(8.0) as u32;
        let cache_key = format!("{}|{}|{}", path.display(), target_px, monochrome);

        if !self.icon_pixmap_cache.contains_key(&cache_key) {
            let loaded = load_icon_pixmap(path, target_px, monochrome);
            self.icon_pixmap_cache.insert(cache_key.clone(), loaded);
        }

        let Some(Some(icon_pm)) = self.icon_pixmap_cache.get(&cache_key) else {
            return false;
        };

        let x = (px_cx - icon_pm.width() as f32 / 2.0).round() as i32;
        let y = (px_cy - icon_pm.height() as f32 / 2.0).round() as i32;
        let paint = PixmapPaint {
            opacity: alpha,
            quality: tiny_skia::FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        pixmap.draw_pixmap(x, y, icon_pm.as_ref(), &paint, Transform::identity(), None);
        true
    }

    fn draw_text_icon(
        &self,
        pixmap: &mut Pixmap,
        raw_text: &str,
        px_cx: f32,
        px_cy: f32,
        px_size: f32,
        alpha: f32,
    ) -> bool {
        let glyph: String = raw_text.trim().chars().take(4).collect();
        if glyph.is_empty() {
            return false;
        }
        let Some(font) = self.font_bold.as_ref().or(self.font_regular.as_ref()) else {
            return false;
        };

        let max_dim = px_size * 1.05;
        let mut chosen_px = px_size * 0.5;
        for ratio in [0.92, 0.78, 0.66, 0.56, 0.48] {
            let candidate = px_size * ratio;
            let (w, h) = measure_text_line(font, &glyph, candidate);
            chosen_px = candidate;
            if w <= max_dim && h <= max_dim {
                break;
            }
        }

        let mask = build_circle_mask(pixmap.width(), pixmap.height(), px_cx, px_cy, px_size * 0.68);
        draw_text_line(
            pixmap,
            font,
            &glyph,
            chosen_px,
            px_cx,
            px_cy,
            alpha,
            mask.as_ref(),
        );
        true
    }

    fn draw_center_label(
        &self,
        pixmap: &mut Pixmap,
        label: &str,
        px_cx: f32,
        px_cy: f32,
        inner_r_px: f32,
        scale: f32,
    ) {
        let text = label.trim();
        if text.is_empty() {
            return;
        }
        let Some(font) = self.font_regular.as_ref().or(self.font_bold.as_ref()) else {
            return;
        };

        let single_max_w = inner_r_px * 1.54;
        let multi_max_w = inner_r_px * 1.42;
        let multi_max_h = inner_r_px * 0.78;
        let mask = build_circle_mask(
            pixmap.width(),
            pixmap.height(),
            px_cx,
            px_cy,
            inner_r_px - 4.0 * scale,
        );

        // Stage 1: Single line fit
        for pt in [16.5, 15.2, 14.0, 13.0, 12.0] {
            let px = pt * scale;
            let (w, h) = measure_text_line(font, text, px);
            if w <= single_max_w && h <= multi_max_h {
                draw_text_line(
                    pixmap,
                    font,
                    text,
                    px,
                    px_cx,
                    px_cy,
                    0.96,
                    mask.as_ref(),
                );
                return;
            }
        }

        // Stage 2: Clean 2-line wrap
        for pt in [13.5, 12.5, 11.6, 10.8] {
            let px = pt * scale;
            if let Some((line1, line2)) = wrap_two_lines(font, text, px, multi_max_w) {
                let sf = font.as_scaled(PxScale::from(px));
                let line_h = sf.height() + sf.line_gap() + 1.5 * scale;
                if line_h * 2.0 <= multi_max_h + 4.0 * scale {
                    draw_text_line(
                        pixmap,
                        font,
                        &line1,
                        px,
                        px_cx,
                        px_cy - line_h * 0.48,
                        0.96,
                        mask.as_ref(),
                    );
                    draw_text_line(
                        pixmap,
                        font,
                        &line2,
                        px,
                        px_cx,
                        px_cy + line_h * 0.48,
                        0.96,
                        mask.as_ref(),
                    );
                    return;
                }
            }
        }

        // Stage 3: Bounded 2-line ellipsized fallback
        let px = 10.8 * scale;
        let (line1, line2) = wrap_two_lines_ellipsized(font, text, px, multi_max_w);
        let sf = font.as_scaled(PxScale::from(px));
        let line_h = sf.height() + sf.line_gap() + 1.5 * scale;
        if line2.is_empty() {
            draw_text_line(pixmap, font, &line1, px, px_cx, px_cy, 0.96, mask.as_ref());
        } else {
            draw_text_line(
                pixmap,
                font,
                &line1,
                px,
                px_cx,
                px_cy - line_h * 0.48,
                0.96,
                mask.as_ref(),
            );
            draw_text_line(
                pixmap,
                font,
                &line2,
                px,
                px_cx,
                px_cy + line_h * 0.48,
                0.96,
                mask.as_ref(),
            );
        }
    }

    fn resolve_symbolic_icon_path(&mut self, icon_name: &str) -> Option<PathBuf> {
        let clean = icon_name.trim();
        if clean.is_empty() {
            return None;
        }
        if let Some(cached) = self.symbolic_cache.get(clean) {
            return cached.clone();
        }

        let base = clean.strip_suffix("-symbolic").unwrap_or(clean);
        let candidates: Vec<String> = if clean.ends_with("-symbolic") {
            vec![clean.to_string(), base.to_string()]
        } else {
            vec![format!("{clean}-symbolic"), clean.to_string()]
        };

        for dir in &self.symbolic_dirs {
            for name in &candidates {
                let full = dir.join(format!("{name}.svg"));
                if full.is_file() {
                    self.symbolic_cache
                        .insert(clean.to_string(), Some(full.clone()));
                    return Some(full);
                }
            }
        }

        self.symbolic_cache.insert(clean.to_string(), None);
        None
    }
}

/// Converts a premultiplied RGBA `tiny_skia::Pixmap` into little-endian ARGB8888 (`[B, G, R, A]`)
/// for Wayland `wl_shm::Format::Argb8888`.
pub fn pixmap_to_wayland_argb8888(pixmap: &Pixmap, dst: &mut [u8]) {
    let src = pixmap.data();
    let len = src.len().min(dst.len());
    for (s_px, d_px) in src[..len].chunks_exact(4).zip(dst[..len].chunks_exact_mut(4)) {
        d_px[0] = s_px[2]; // B
        d_px[1] = s_px[1]; // G
        d_px[2] = s_px[0]; // R
        d_px[3] = s_px[3]; // A
    }
}

fn load_system_sans_fonts() -> (Option<FontVec>, Option<FontVec>) {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();

    let preferred_families = [
        "Sans",
        "Adwaita Sans",
        "Cantarell",
        "Noto Sans",
        "DejaVu Sans",
        "Liberation Sans",
        "Ubuntu",
        "Inter",
    ];

    let mut regular = None;
    let mut bold = None;

    for fam in preferred_families {
        if regular.is_none() {
            let query = fontdb::Query {
                families: &[fontdb::Family::Name(fam), fontdb::Family::SansSerif],
                weight: fontdb::Weight::NORMAL,
                style: fontdb::Style::Normal,
                ..fontdb::Query::default()
            };
            if let Some(id) = db.query(&query) {
                regular = load_font_from_db(&db, id);
            }
        }
        if bold.is_none() {
            let query = fontdb::Query {
                families: &[fontdb::Family::Name(fam), fontdb::Family::SansSerif],
                weight: fontdb::Weight::BOLD,
                style: fontdb::Style::Normal,
                ..fontdb::Query::default()
            };
            if let Some(id) = db.query(&query) {
                bold = load_font_from_db(&db, id);
            }
        }
        if regular.is_some() && bold.is_some() {
            break;
        }
    }

    if regular.is_none() {
        let query = fontdb::Query {
            families: &[fontdb::Family::SansSerif],
            ..fontdb::Query::default()
        };
        if let Some(id) = db.query(&query) {
            regular = load_font_from_db(&db, id);
        }
    }

    (regular, bold)
}

fn load_font_from_db(db: &fontdb::Database, id: fontdb::ID) -> Option<FontVec> {
    db.with_face_data(id, |data, index| {
        FontVec::try_from_vec_and_index(data.to_vec(), index).ok()
    })
    .flatten()
}

fn discover_symbolic_dirs() -> Vec<PathBuf> {
    let mut base_roots = Vec::new();
    if let Ok(xdg_data) = env::var("XDG_DATA_HOME") {
        if !xdg_data.is_empty() {
            base_roots.push(PathBuf::from(xdg_data).join("icons"));
        }
    } else if let Ok(home) = env::var("HOME") {
        base_roots.push(PathBuf::from(home).join(".local/share/icons"));
    }
    base_roots.push(PathBuf::from("/usr/share/icons"));
    base_roots.push(PathBuf::from("/usr/local/share/icons"));

    let mut dirs = Vec::new();
    for base in base_roots {
        if !base.is_dir() {
            continue;
        }
        for theme in SYMBOLIC_THEMES {
            let theme_dir = base.join(theme);
            if !theme_dir.is_dir() {
                continue;
            }
            let sym_root = theme_dir.join("symbolic");
            if sym_root.is_dir() {
                for cat in SYMBOLIC_CATEGORIES {
                    let d = sym_root.join(cat);
                    if d.is_dir() {
                        dirs.push(d);
                    }
                }
            }
            for cat in SYMBOLIC_CATEGORIES {
                let d1 = theme_dir.join(cat).join("symbolic");
                if d1.is_dir() {
                    dirs.push(d1);
                }
                let d2 = theme_dir.join(cat).join("22");
                if d2.is_dir() {
                    dirs.push(d2);
                }
            }
        }
    }
    dirs
}

fn resolve_user_icon_path(raw: &str) -> Option<PathBuf> {
    let p = raw.trim();
    if p.is_empty() {
        return None;
    }
    if let Some(rest) = p.strip_prefix("~/") {
        let home = env::var("HOME").ok()?;
        return Some(PathBuf::from(home).join(rest));
    }
    if p.starts_with('/') {
        return Some(PathBuf::from(p));
    }
    let cfg_dir = env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config")))?;
    Some(cfg_dir.join("linux-wheel").join("icons").join(p))
}

fn load_icon_pixmap(path: &Path, target_px: u32, monochrome: bool) -> Option<Pixmap> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut pm = if ext == "svg" {
        let data = fs::read(path).ok()?;
        let opt = resvg::usvg::Options::default();
        let tree = resvg::usvg::Tree::from_data(&data, &opt).ok()?;
        let size = tree.size();
        let sx = (target_px as f32) / size.width().max(1.0);
        let sy = (target_px as f32) / size.height().max(1.0);
        let s = sx.min(sy);
        let w = (size.width() * s).ceil().max(1.0) as u32;
        let h = (size.height() * s).ceil().max(1.0) as u32;
        let mut out = Pixmap::new(w, h)?;
        let xf = Transform::from_scale(s, s);
        resvg::render(&tree, xf, &mut out.as_mut());
        out
    } else if ext == "png" {
        let data = fs::read(path).ok()?;
        let src = Pixmap::decode_png(&data).ok()?;
        let sx = (target_px as f32) / (src.width().max(1) as f32);
        let sy = (target_px as f32) / (src.height().max(1) as f32);
        let s = sx.min(sy);
        let w = ((src.width() as f32) * s).ceil().max(1.0) as u32;
        let h = ((src.height() as f32) * s).ceil().max(1.0) as u32;
        let mut out = Pixmap::new(w, h)?;
        let paint = PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        out.draw_pixmap(0, 0, src.as_ref(), &paint, Transform::from_scale(s, s), None);
        out
    } else {
        return None;
    };

    if monochrome {
        // Recolor all pixels to crisp white preserving alpha (premultiplied RGBA)
        for px in pm.data_mut().chunks_exact_mut(4) {
            let a = px[3];
            px[0] = a;
            px[1] = a;
            px[2] = a;
        }
    }

    Some(pm)
}

fn measure_text_line(font: &FontVec, text: &str, px_size: f32) -> (f32, f32) {
    let sf = font.as_scaled(PxScale::from(px_size));
    let mut width = 0.0f32;
    let mut prev = None;
    for ch in text.chars() {
        let gid = sf.glyph_id(ch);
        if let Some(p) = prev {
            width += sf.kern(p, gid);
        }
        width += sf.h_advance(gid);
        prev = Some(gid);
    }
    (width, sf.height())
}

fn wrap_two_lines(font: &FontVec, text: &str, px_size: f32, max_w: f32) -> Option<(String, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < 2 {
        return None;
    }
    let mut best: Option<(String, String, f32)> = None;
    for split in 1..words.len() {
        let l1 = words[..split].join(" ");
        let l2 = words[split..].join(" ");
        let (w1, _) = measure_text_line(font, &l1, px_size);
        let (w2, _) = measure_text_line(font, &l2, px_size);
        if w1 <= max_w && w2 <= max_w {
            let diff = (w1 - w2).abs();
            if best.as_ref().map(|b| diff < b.2).unwrap_or(true) {
                best = Some((l1, l2, diff));
            }
        }
    }
    best.map(|(l1, l2, _)| (l1, l2))
}

fn truncate_with_ellipsis(font: &FontVec, text: &str, px_size: f32, max_w: f32) -> String {
    let (w, _) = measure_text_line(font, text, px_size);
    if w <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for len in (1..chars.len()).rev() {
        let cand: String = chars[..len].iter().collect::<String>() + "…";
        let (cw, _) = measure_text_line(font, &cand, px_size);
        if cw <= max_w {
            return cand;
        }
    }
    "…".to_string()
}

fn wrap_two_lines_ellipsized(
    font: &FontVec,
    text: &str,
    px_size: f32,
    max_w: f32,
) -> (String, String) {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < 2 {
        return (truncate_with_ellipsis(font, text, px_size, max_w), String::new());
    }
    let mut line1 = String::new();
    let mut idx = 0;
    while idx < words.len() {
        let cand = if line1.is_empty() {
            words[idx].to_string()
        } else {
            format!("{line1} {}", words[idx])
        };
        let (w, _) = measure_text_line(font, &cand, px_size);
        if w <= max_w || line1.is_empty() {
            line1 = cand;
            idx += 1;
        } else {
            break;
        }
    }
    let line1 = truncate_with_ellipsis(font, &line1, px_size, max_w);
    let rest = words[idx..].join(" ");
    let line2 = if rest.is_empty() {
        String::new()
    } else {
        truncate_with_ellipsis(font, &rest, px_size, max_w)
    };
    (line1, line2)
}

#[allow(clippy::too_many_arguments)]
fn draw_text_line(
    pixmap: &mut Pixmap,
    font: &FontVec,
    text: &str,
    px_size: f32,
    cx: f32,
    cy: f32,
    alpha: f32,
    clip_mask: Option<&Mask>,
) {
    let sf = font.as_scaled(PxScale::from(px_size));
    let (total_w, _) = measure_text_line(font, text, px_size);

    let start_x = cx - total_w / 2.0;
    let baseline_y = cy + (sf.ascent() + sf.descent()) / 2.0;

    let pm_w = pixmap.width() as i32;
    let pm_h = pixmap.height() as i32;
    let pm_data = pixmap.data_mut();
    let mask_data = clip_mask.map(|m| m.data());

    let mut pen_x = start_x;
    let mut prev = None;
    for ch in text.chars() {
        let gid = sf.glyph_id(ch);
        if let Some(p) = prev {
            pen_x += sf.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(PxScale::from(px_size), ab_glyph::point(pen_x, baseline_y));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let x = bounds.min.x as i32 + gx as i32;
                let y = bounds.min.y as i32 + gy as i32;
                if x < 0 || y < 0 || x >= pm_w || y >= pm_h {
                    return;
                }
                let idx = (y * pm_w + x) as usize;
                let mask_cov = mask_data
                    .map(|md| md[idx] as f32 / 255.0)
                    .unwrap_or(1.0);
                let sa = (cov * alpha * mask_cov).clamp(0.0, 1.0);
                if sa <= 0.001 {
                    return;
                }
                // Premultiplied source-over blend of white (1, 1, 1, sa) onto premultiplied dst
                let off = idx * 4;
                let inv = 1.0 - sa;
                let r = (sa * 255.0 + pm_data[off] as f32 * inv).min(255.0);
                let g = (sa * 255.0 + pm_data[off + 1] as f32 * inv).min(255.0);
                let b = (sa * 255.0 + pm_data[off + 2] as f32 * inv).min(255.0);
                let a = (sa * 255.0 + pm_data[off + 3] as f32 * inv).min(255.0);
                pm_data[off] = r.round() as u8;
                pm_data[off + 1] = g.round() as u8;
                pm_data[off + 2] = b.round() as u8;
                pm_data[off + 3] = a.round() as u8;
            });
        }
        pen_x += sf.h_advance(gid);
        prev = Some(gid);
    }
}

fn build_circle_mask(w: u32, h: u32, cx: f32, cy: f32, radius: f32) -> Option<Mask> {
    let mut mask = Mask::new(w, h)?;
    let path = circle_path(cx, cy, radius)?;
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    Some(mask)
}

fn circle_path(cx: f32, cy: f32, r: f32) -> Option<tiny_skia::Path> {
    PathBuilder::from_circle(cx, cy, r)
}

fn push_arc(pb: &mut PathBuilder, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, move_first: bool) {
    let steps = (((a1 - a0).abs() * r / 2.0).ceil() as usize).clamp(12, 96);
    for i in 0..=steps {
        let t = (i as f32) / (steps as f32);
        let a = a0 + (a1 - a0) * t;
        let x = cx + a.cos() * r;
        let y = cy + a.sin() * r;
        if i == 0 && move_first {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
}

fn arc_path(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    push_arc(&mut pb, cx, cy, r, a0, a1, true);
    pb.finish()
}

fn annular_wedge_path(r_in: f32, r_out: f32, a0: f32, a1: f32) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    push_arc(&mut pb, 0.0, 0.0, r_out, a0, a1, true);
    push_arc(&mut pb, 0.0, 0.0, r_in, a1, a0, false);
    pb.close();
    pb.finish()
}

fn is_builtin_icon(name: &str) -> bool {
    matches!(
        name,
        "volume"
            | "scroll"
            | "zoom"
            | "undo"
            | "brightness"
            | "custom"
            | "keyboard"
            | "tabs"
            | "layers"
            | "brush"
            | "media"
            | "play"
            | "skip"
            | "music"
            | "timeline"
            | "rotate"
            | "palette"
            | "sliders"
            | "crop"
            | "history"
            | "workspace"
            | "window"
            | "code"
            | "terminal"
            | "search"
            | "star"
    )
}

fn draw_builtin_icon(pixmap: &mut Pixmap, name: &str, alpha: f32, xf: Transform) {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba(1.0, 1.0, 1.0, alpha).unwrap());
    paint.anti_alias = true;

    let default_stroke = Stroke {
        width: 1.9,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    let stroke_pb = |pm: &mut Pixmap, pb: PathBuilder, width: f32| {
        if let Some(path) = pb.finish() {
            let st = Stroke {
                width,
                ..default_stroke.clone()
            };
            pm.stroke_path(&path, &paint, &st, xf, None);
        }
    };

    let rect_pb = |pb: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32| {
        pb.move_to(x, y);
        pb.line_to(x + w, y);
        pb.line_to(x + w, y + h);
        pb.line_to(x, y + h);
        pb.close();
    };

    match name {
        "volume" => {
            let mut pb = PathBuilder::new();
            pb.move_to(-10.0, -4.0);
            pb.line_to(-5.0, -4.0);
            pb.line_to(1.0, -9.0);
            pb.line_to(1.0, 9.0);
            pb.line_to(-5.0, 4.0);
            pb.line_to(-10.0, 4.0);
            pb.close();
            push_arc(&mut pb, 2.5, 0.0, 4.5, -0.7, 0.7, true);
            push_arc(&mut pb, 2.5, 0.0, 8.5, -0.75, 0.75, true);
            stroke_pb(pixmap, pb, 1.9);
        }
        "scroll" => {
            let mut pb = PathBuilder::new();
            pb.move_to(-6.0, -3.0);
            pb.line_to(0.0, -9.0);
            pb.line_to(6.0, -3.0);
            pb.move_to(-6.0, 3.0);
            pb.line_to(0.0, 9.0);
            pb.line_to(6.0, 3.0);
            stroke_pb(pixmap, pb, 1.9);
        }
        "zoom" => {
            let mut pb = PathBuilder::new();
            push_arc(&mut pb, -2.0, -2.0, 7.5, 0.0, 2.0 * PI, true);
            pb.move_to(3.5, 3.5);
            pb.line_to(9.5, 9.5);
            pb.move_to(-5.0, -2.0);
            pb.line_to(1.0, -2.0);
            pb.move_to(-2.0, -5.0);
            pb.line_to(-2.0, 1.0);
            stroke_pb(pixmap, pb, 1.9);
        }
        "undo" => {
            let mut pb = PathBuilder::new();
            push_arc(&mut pb, 1.0, 2.0, 7.5, -PI * 0.85, PI * 0.45, true);
            pb.move_to(-8.5, -5.5);
            pb.line_to(-6.5, -1.0);
            pb.line_to(-2.0, -3.0);
            stroke_pb(pixmap, pb, 1.9);
        }
        "brightness" => {
            let mut pb = PathBuilder::new();
            push_arc(&mut pb, 0.0, 0.0, 4.8, 0.0, 2.0 * PI, true);
            for i in 0..8 {
                let a = (i as f32) * PI / 4.0;
                pb.move_to(a.cos() * 7.8, a.sin() * 7.8);
                pb.line_to(a.cos() * 10.5, a.sin() * 10.5);
            }
            stroke_pb(pixmap, pb, 1.9);
        }
        "custom" | "keyboard" => {
            let mut pb = PathBuilder::new();
            rect_pb(&mut pb, -9.0, -6.5, 18.0, 13.0);
            stroke_pb(pixmap, pb, 1.9);
            let mut keys = PathBuilder::new();
            for x in [-5.0, -1.0, 3.0, 6.0] {
                keys.move_to(x - 0.5, -2.5);
                keys.line_to(x + 0.5, -2.5);
            }
            keys.move_to(-4.0, 2.5);
            keys.line_to(4.0, 2.5);
            stroke_pb(pixmap, keys, 1.6);
        }
        "tabs" => {
            let mut pb = PathBuilder::new();
            rect_pb(&mut pb, -9.5, -6.5, 19.0, 13.5);
            pb.move_to(-9.5, -2.0);
            pb.line_to(9.5, -2.0);
            pb.move_to(-2.5, -6.5);
            pb.line_to(-2.5, -2.0);
            pb.move_to(3.5, -6.5);
            pb.line_to(3.5, -2.0);
            stroke_pb(pixmap, pb, 1.9);
        }
        "layers" => {
            let mut pb = PathBuilder::new();
            pb.move_to(0.0, -9.0);
            pb.line_to(9.5, -4.0);
            pb.line_to(0.0, 1.0);
            pb.line_to(-9.5, -4.0);
            pb.close();
            pb.move_to(-9.5, 1.0);
            pb.line_to(0.0, 6.0);
            pb.line_to(9.5, 1.0);
            pb.move_to(-9.5, 5.5);
            pb.line_to(0.0, 10.5);
            pb.line_to(9.5, 5.5);
            stroke_pb(pixmap, pb, 1.9);
        }
        "brush" => {
            let mut pb = PathBuilder::new();
            pb.move_to(-1.0, 1.0);
            pb.line_to(8.5, -8.5);
            pb.move_to(-1.0, 1.0);
            pb.cubic_to(-4.0, 1.0, -6.5, 3.0, -8.5, 8.5);
            pb.cubic_to(-3.0, 7.0, -1.0, 4.5, -1.0, 1.0);
            pb.close();
            stroke_pb(pixmap, pb, 1.9);
        }
        "media" | "play" => {
            let mut pb = PathBuilder::new();
            pb.move_to(-9.0, -6.5);
            pb.line_to(-1.0, 0.0);
            pb.line_to(-9.0, 6.5);
            pb.close();
            pb.move_to(3.5, -6.0);
            pb.line_to(3.5, 6.0);
            pb.move_to(8.0, -6.0);
            pb.line_to(8.0, 6.0);
            stroke_pb(pixmap, pb, 1.9);
        }
        "skip" => {
            let mut pb = PathBuilder::new();
            pb.move_to(-2.0, -6.0);
            pb.line_to(-9.0, 0.0);
            pb.line_to(-2.0, 6.0);
            pb.close();
            pb.move_to(2.0, -6.0);
            pb.line_to(9.0, 0.0);
            pb.line_to(2.0, 6.0);
            pb.close();
            stroke_pb(pixmap, pb, 1.9);
        }
        "music" => {
            let mut pb = PathBuilder::new();
            pb.move_to(-4.0, 5.5);
            pb.line_to(-4.0, -7.5);
            pb.line_to(7.0, -9.5);
            pb.line_to(7.0, 3.5);
            push_arc(&mut pb, -6.5, 6.0, 2.7, 0.0, 2.0 * PI, true);
            push_arc(&mut pb, 4.5, 4.0, 2.7, 0.0, 2.0 * PI, true);
            stroke_pb(pixmap, pb, 1.9);
        }
        "timeline" => {
            let mut pb = PathBuilder::new();
            rect_pb(&mut pb, -9.5, -5.5, 19.0, 11.0);
            pb.move_to(0.0, -9.0);
            pb.line_to(0.0, 9.0);
            pb.move_to(-5.0, -5.5);
            pb.line_to(-5.0, 5.5);
            pb.move_to(5.0, -5.5);
            pb.line_to(5.0, 5.5);
            stroke_pb(pixmap, pb, 1.9);
        }
        "rotate" => {
            let mut pb = PathBuilder::new();
            push_arc(&mut pb, 0.0, 0.0, 7.5, -PI * 0.75, PI * 0.65, true);
            pb.move_to(3.5, -8.5);
            pb.line_to(7.5, -5.5);
            pb.line_to(3.0, -3.5);
            stroke_pb(pixmap, pb, 1.9);
        }
        "palette" => {
            let mut pb = PathBuilder::new();
            push_arc(&mut pb, 0.0, 0.0, 8.5, 0.0, 2.0 * PI, true);
            stroke_pb(pixmap, pb, 1.9);
            for (dx, dy) in [(-3.5, -2.5), (0.0, -4.5), (3.8, -2.2), (3.5, 2.8)] {
                if let Some(dot) = circle_path(dx, dy, 1.3) {
                    pixmap.fill_path(&dot, &paint, FillRule::Winding, xf, None);
                }
            }
        }
        "sliders" => {
            let mut pb = PathBuilder::new();
            pb.move_to(-9.0, -6.0);
            pb.line_to(9.0, -6.0);
            pb.move_to(-9.0, 0.0);
            pb.line_to(9.0, 0.0);
            pb.move_to(-9.0, 6.0);
            pb.line_to(9.0, 6.0);
            stroke_pb(pixmap, pb, 1.9);
            for (kx, ky) in [(-3.5, -6.0), (3.5, 0.0), (-1.5, 6.0)] {
                if let Some(knob) = circle_path(kx, ky, 2.2) {
                    pixmap.fill_path(&knob, &paint, FillRule::Winding, xf, None);
                }
            }
        }
        "crop" => {
            let mut pb = PathBuilder::new();
            pb.move_to(-5.5, -9.5);
            pb.line_to(-5.5, 5.5);
            pb.line_to(9.5, 5.5);
            pb.move_to(-9.5, -5.5);
            pb.line_to(5.5, -5.5);
            pb.line_to(5.5, 9.5);
            stroke_pb(pixmap, pb, 1.9);
        }
        "history" => {
            let mut pb = PathBuilder::new();
            pb.move_to(8.0, -4.0);
            pb.line_to(-7.5, -4.0);
            pb.move_to(-3.5, -8.0);
            pb.line_to(-8.0, -4.0);
            pb.line_to(-3.5, 0.0);
            pb.move_to(-8.0, 4.5);
            pb.line_to(7.5, 4.5);
            pb.move_to(3.5, 0.5);
            pb.line_to(8.0, 4.5);
            pb.line_to(3.5, 8.5);
            stroke_pb(pixmap, pb, 1.9);
        }
        "workspace" => {
            let mut pb = PathBuilder::new();
            rect_pb(&mut pb, -9.0, -8.0, 7.2, 6.5);
            rect_pb(&mut pb, 1.8, -8.0, 7.2, 6.5);
            rect_pb(&mut pb, -9.0, 1.5, 7.2, 6.5);
            rect_pb(&mut pb, 1.8, 1.5, 7.2, 6.5);
            stroke_pb(pixmap, pb, 1.9);
        }
        "window" => {
            let mut pb = PathBuilder::new();
            rect_pb(&mut pb, -9.5, -7.5, 19.0, 15.0);
            pb.move_to(-9.5, -2.5);
            pb.line_to(9.5, -2.5);
            stroke_pb(pixmap, pb, 1.9);
        }
        "code" => {
            let mut pb = PathBuilder::new();
            pb.move_to(-4.0, -6.0);
            pb.line_to(-9.5, 0.0);
            pb.line_to(-4.0, 6.0);
            pb.move_to(4.0, -6.0);
            pb.line_to(9.5, 0.0);
            pb.line_to(4.0, 6.0);
            pb.move_to(1.5, -7.0);
            pb.line_to(-1.5, 7.0);
            stroke_pb(pixmap, pb, 1.9);
        }
        "terminal" => {
            let mut pb = PathBuilder::new();
            rect_pb(&mut pb, -9.5, -7.5, 19.0, 15.0);
            pb.move_to(-5.5, -3.0);
            pb.line_to(-1.5, 0.0);
            pb.line_to(-5.5, 3.0);
            pb.move_to(0.5, 3.0);
            pb.line_to(5.5, 3.0);
            stroke_pb(pixmap, pb, 1.9);
        }
        "search" => {
            let mut pb = PathBuilder::new();
            push_arc(&mut pb, -2.0, -2.0, 7.2, 0.0, 2.0 * PI, true);
            pb.move_to(3.2, 3.2);
            pb.line_to(9.2, 9.2);
            stroke_pb(pixmap, pb, 1.9);
        }
        "star" => {
            let mut pb = PathBuilder::new();
            for i in 0..10 {
                let r = if i % 2 == 0 { 9.5 } else { 4.2 };
                let a = -PI / 2.0 + (i as f32) * PI / 5.0;
                let px = a.cos() * r;
                let py = a.sin() * r;
                if i == 0 {
                    pb.move_to(px, py);
                } else {
                    pb.line_to(px, py);
                }
            }
            pb.close();
            stroke_pb(pixmap, pb, 1.9);
        }
        _ => {
            let mut pb = PathBuilder::new();
            push_arc(&mut pb, 0.0, 0.0, 6.0, 0.0, 2.0 * PI, true);
            stroke_pb(pixmap, pb, 1.9);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::demo_state;

    #[test]
    fn renders_non_empty_wheel_pixmap_at_1x_and_2x() {
        let mut renderer = WheelRenderer::new();
        let state = demo_state(2);

        let pm1 = renderer.render(&state, 1);
        assert_eq!(pm1.width(), WHEEL_SIZE);
        assert_eq!(pm1.height(), WHEEL_SIZE);
        // Center pixel should be opaque inner hub (alpha > 200)
        let center = pm1.pixel(WHEEL_SIZE / 2, WHEEL_SIZE / 2).unwrap();
        assert!(center.alpha() > 200);
        // Top-left corner should be fully transparent
        let corner = pm1.pixel(0, 0).unwrap();
        assert_eq!(corner.alpha(), 0);

        let pm2 = renderer.render(&state, 2);
        assert_eq!(pm2.width(), WHEEL_SIZE * 2);
        assert_eq!(pm2.height(), WHEEL_SIZE * 2);
    }

    #[test]
    fn argb8888_conversion_swaps_r_and_b() {
        let mut pm = Pixmap::new(1, 1).unwrap();
        pm.data_mut().copy_from_slice(&[10, 20, 30, 255]);
        let mut out = [0u8; 4];
        pixmap_to_wayland_argb8888(&pm, &mut out);
        assert_eq!(out, [30, 20, 10, 255]);
    }
}

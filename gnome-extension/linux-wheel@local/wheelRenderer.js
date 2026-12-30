// Shared Cairo wheel renderer (canonical source: shared/wheelRenderer.js) used by:
// - GNOME Shell Extension (gnome-extension/linux-wheel@local/wheelOverlay.js)
// - Standalone GTK4 Preview / Overlay (ui-preview/wheel-preview.js)
// - GTK4/Libadwaita Settings GUI (ui-settings/wheel-settings.js)
//
// IMPORTANT: Must NOT import Gtk, Gdk, St, or Clutter so it runs safely inside GNOME Shell!

import Cairo from 'gi://cairo';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import Pango from 'gi://Pango';
import PangoCairo from 'gi://PangoCairo';
import Rsvg from 'gi://Rsvg?version=2.0';

export const WHEEL_SIZE = 280;
export const OUTER_RADIUS = 122;
export const INNER_RADIUS = 56;
export const ICON_RADIUS = 88;
export const ACCENT_LINE_WIDTH = 5.5;
export const START_ANGLE = Math.PI; // 9 o'clock (matches Windows 11 Wheel)

export const BUILTIN_ICONS = [
    { id: 'volume', label: 'Volume' },
    { id: 'scroll', label: 'Scroll' },
    { id: 'zoom', label: 'Zoom' },
    { id: 'undo', label: 'Undo' },
    { id: 'brightness', label: 'Brightness' },
    { id: 'custom', label: 'Keyboard' },
    { id: 'tabs', label: 'Tabs' },
    { id: 'layers', label: 'Layers' },
    { id: 'brush', label: 'Brush' },
    { id: 'media', label: 'Play / Pause' },
    { id: 'skip', label: 'Next / Prev' },
    { id: 'music', label: 'Music' },
    { id: 'timeline', label: 'Timeline' },
    { id: 'rotate', label: 'Rotate' },
    { id: 'palette', label: 'Color' },
    { id: 'sliders', label: 'Sliders' },
    { id: 'crop', label: 'Crop' },
    { id: 'history', label: 'Back / Fwd' },
    { id: 'workspace', label: 'Workspaces' },
    { id: 'window', label: 'Window' },
    { id: 'code', label: 'Code' },
    { id: 'terminal', label: 'Terminal' },
    { id: 'search', label: 'Search' },
    { id: 'star', label: 'Star' },
];

const BUILTIN_ICON_SET = new Set(BUILTIN_ICONS.map((i) => i.id));

// Caches to keep 60fps wheel redraws completely free of disk I/O.
const _symbolicPathCache = new Map();
const _rsvgCache = new Map(); // path -> { mtime, handle, width, height }
const _pngCache = new Map(); // path -> { mtime, surface, width, height }

function _userIconsDir() {
    const cfg = GLib.get_user_config_dir();
    return GLib.build_filenamev([cfg, 'linux-wheel', 'icons']);
}

export function resolveIconFilePath(rawPath) {
    if (!rawPath) return null;
    let p = rawPath.trim();
    if (!p) return null;
    if (p.startsWith('~/')) {
        p = GLib.build_filenamev([GLib.get_home_dir(), p.slice(2)]);
    } else if (!p.startsWith('/')) {
        p = GLib.build_filenamev([_userIconsDir(), p]);
    }
    return p;
}

function _getFileMtime(path) {
    try {
        const file = Gio.File.new_for_path(path);
        const info = file.query_info('time::modified', Gio.FileQueryInfoFlags.NONE, null);
        return info.get_attribute_uint64('time::modified');
    } catch (_e) {
        return -1;
    }
}

const SYMBOLIC_THEMES = [
    'Adwaita',
    'AdwaitaLegacy',
    'breeze-dark',
    'breeze',
    'Papirus-Dark',
    'Papirus',
    'hicolor',
];

const SYMBOLIC_CATEGORIES = [
    'actions',
    'apps',
    'categories',
    'devices',
    'emblems',
    'emotes',
    'legacy',
    'mimetypes',
    'places',
    'status',
    'ui',
];

let _cachedSymbolicDirs = null;

function _getSymbolicSearchDirs() {
    if (_cachedSymbolicDirs) {
        return _cachedSymbolicDirs;
    }

    const userIconsRoot = GLib.build_filenamev([GLib.get_user_data_dir(), 'icons']);
    const baseRoots = [userIconsRoot, '/usr/share/icons', '/usr/local/share/icons'];
    const dirs = [];
    const seen = new Set();

    const addDir = (p) => {
        if (!seen.has(p) && GLib.file_test(p, GLib.FileTest.IS_DIR)) {
            seen.add(p);
            dirs.push(p);
        }
    };

    for (const base of baseRoots) {
        if (!GLib.file_test(base, GLib.FileTest.IS_DIR)) continue;
        for (const theme of SYMBOLIC_THEMES) {
            const themeDir = GLib.build_filenamev([base, theme]);
            if (!GLib.file_test(themeDir, GLib.FileTest.IS_DIR)) continue;

            // Layout A (Adwaita / hicolor / GNOME / Freedesktop): <theme>/symbolic/<category>
            const symRoot = GLib.build_filenamev([themeDir, 'symbolic']);
            if (GLib.file_test(symRoot, GLib.FileTest.IS_DIR)) {
                for (const cat of SYMBOLIC_CATEGORIES) {
                    addDir(GLib.build_filenamev([symRoot, cat]));
                }
            }

            // Layout B (KDE Breeze / Papirus): <theme>/<category>/symbolic or <theme>/<category>/22
            for (const cat of SYMBOLIC_CATEGORIES) {
                addDir(GLib.build_filenamev([themeDir, cat, 'symbolic']));
                addDir(GLib.build_filenamev([themeDir, cat, '22']));
            }
        }
    }

    _cachedSymbolicDirs = dirs;
    return dirs;
}

export function listSystemSymbolicIcons() {
    const names = new Set();
    for (const dirPath of _getSymbolicSearchDirs()) {
        try {
            const dir = Gio.File.new_for_path(dirPath);
            const en = dir.enumerate_children('standard::name', Gio.FileQueryInfoFlags.NONE, null);
            let info;
            while ((info = en.next_file(null)) !== null) {
                const fname = info.get_name();
                if (fname.endsWith('-symbolic.svg') && !fname.includes('-rtl')) {
                    names.add(fname.slice(0, -4));
                }
            }
        } catch (_e) {
            // ignore unreadable dir
        }
    }
    return Array.from(names).sort();
}

export function resolveSymbolicIconPath(iconName) {
    const clean = (iconName || '').trim();
    if (!clean) return null;
    if (_symbolicPathCache.has(clean)) {
        return _symbolicPathCache.get(clean);
    }

    const base = clean.endsWith('-symbolic') ? clean.slice(0, -9) : clean;
    const candidates = clean.endsWith('-symbolic')
        ? [clean, base]
        : [`${clean}-symbolic`, clean];

    for (const dir of _getSymbolicSearchDirs()) {
        for (const name of candidates) {
            const full = GLib.build_filenamev([dir, `${name}.svg`]);
            if (GLib.file_test(full, GLib.FileTest.IS_REGULAR)) {
                _symbolicPathCache.set(clean, full);
                return full;
            }
        }
    }

    _symbolicPathCache.set(clean, null);
    return null;
}

function _loadRsvgCached(path) {
    const mtime = _getFileMtime(path);
    if (mtime < 0) return null;
    const cached = _rsvgCache.get(path);
    if (cached && cached.mtime === mtime) {
        return cached;
    }
    try {
        const handle = Rsvg.Handle.new_from_file(path);
        let width = 24;
        let height = 24;
        try {
            const [ok, w, h] = handle.get_intrinsic_size_in_pixels();
            if (ok && w > 0 && h > 0) {
                width = w;
                height = h;
            }
        } catch (_e) {
            // default 24x24
        }
        const entry = { mtime, handle, width, height };
        _rsvgCache.set(path, entry);
        return entry;
    } catch (_e) {
        return null;
    }
}

function _loadPngCached(path) {
    const mtime = _getFileMtime(path);
    if (mtime < 0) return null;
    const cached = _pngCache.get(path);
    if (cached && cached.mtime === mtime) {
        return cached;
    }
    try {
        const surface = Cairo.ImageSurface.createFromPNG(path);
        const width = surface.getWidth();
        const height = surface.getHeight();
        if (width <= 0 || height <= 0) return null;
        const entry = { mtime, surface, width, height };
        _pngCache.set(path, entry);
        return entry;
    } catch (_e) {
        return null;
    }
}

function _drawSvgFile(cr, path, alpha, size, monochrome) {
    const loaded = _loadRsvgCached(path);
    if (!loaded) return false;

    const aspect = loaded.width / Math.max(1, loaded.height);
    let drawW = size;
    let drawH = size;
    if (aspect > 1) {
        drawH = size / aspect;
    } else if (aspect < 1) {
        drawW = size * aspect;
    }
    const rect = new Rsvg.Rectangle({
        x: -drawW / 2,
        y: -drawH / 2,
        width: drawW,
        height: drawH,
    });

    cr.save();
    cr.pushGroup();
    try {
        loaded.handle.render_document(cr, rect);
    } catch (_e) {
        cr.popGroup();
        cr.restore();
        return false;
    }
    const pattern = cr.popGroup();
    if (monochrome) {
        cr.setSourceRGBA(1.0, 1.0, 1.0, alpha);
        cr.mask(pattern);
    } else {
        cr.setSource(pattern);
        cr.paintWithAlpha(alpha);
    }
    cr.restore();
    return true;
}

function _drawPngFile(cr, path, alpha, size, monochrome) {
    const loaded = _loadPngCached(path);
    if (!loaded) return false;

    const scale = Math.min(size / loaded.width, size / loaded.height);
    const drawW = loaded.width * scale;
    const drawH = loaded.height * scale;

    cr.save();
    cr.translate(-drawW / 2, -drawH / 2);
    cr.scale(scale, scale);
    if (monochrome) {
        cr.setSourceRGBA(1.0, 1.0, 1.0, alpha);
        cr.maskSurface(loaded.surface, 0, 0);
    } else {
        cr.setSourceSurface(loaded.surface, 0, 0);
        cr.paintWithAlpha(alpha);
    }
    cr.restore();
    return true;
}

function _drawTextGlyph(cr, text, alpha, size) {
    const glyph = (text || '').trim().slice(0, 4);
    if (!glyph) return false;

    cr.save();
    // Clip to a safe circular slot so wide glyphs/emojis never bleed out
    cr.arc(0, 0, size * 0.68, 0, Math.PI * 2);
    cr.clip();

    const layout = PangoCairo.create_layout(cr);
    const maxDim = size * 1.05;
    let chosenFont = null;

    for (const pt of [15, 13, 11, 9.5, 8]) {
        const fd = Pango.FontDescription.from_string(`Sans Bold ${pt}`);
        layout.set_font_description(fd);
        layout.set_text(glyph, -1);
        const [, logical] = layout.get_pixel_extents();
        if (logical.width <= maxDim && logical.height <= maxDim) {
            chosenFont = fd;
            break;
        }
        chosenFont = fd;
    }

    if (chosenFont) {
        layout.set_font_description(chosenFont);
    }
    layout.set_text(glyph, -1);
    const [, logical] = layout.get_pixel_extents();

    cr.setSourceRGBA(1.0, 1.0, 1.0, alpha);
    cr.moveTo(-logical.width / 2 - logical.x, -logical.height / 2 - logical.y);
    PangoCairo.show_layout(cr, layout);
    cr.restore();
    return true;
}

function _drawBuiltinIcon(cr, name, alpha) {
    cr.setLineCap(Cairo.LineCap.ROUND);
    cr.setLineJoin(Cairo.LineJoin.ROUND);
    cr.setSourceRGBA(1.0, 1.0, 1.0, alpha);
    cr.setLineWidth(1.9);

    switch (name) {
        case 'volume': {
            cr.moveTo(-10, -4);
            cr.lineTo(-5, -4);
            cr.lineTo(1, -9);
            cr.lineTo(1, 9);
            cr.lineTo(-5, 4);
            cr.lineTo(-10, 4);
            cr.closePath();
            cr.stroke();
            cr.newSubPath();
            cr.arc(2.5, 0, 4.5, -0.7, 0.7);
            cr.stroke();
            cr.newSubPath();
            cr.arc(2.5, 0, 8.5, -0.75, 0.75);
            cr.stroke();
            break;
        }
        case 'scroll': {
            cr.moveTo(-6, -3);
            cr.lineTo(0, -9);
            cr.lineTo(6, -3);
            cr.stroke();
            cr.moveTo(-6, 3);
            cr.lineTo(0, 9);
            cr.lineTo(6, 3);
            cr.stroke();
            break;
        }
        case 'zoom': {
            cr.arc(-2, -2, 7.5, 0, Math.PI * 2);
            cr.stroke();
            cr.moveTo(3.5, 3.5);
            cr.lineTo(9.5, 9.5);
            cr.stroke();
            cr.moveTo(-5, -2);
            cr.lineTo(1, -2);
            cr.moveTo(-2, -5);
            cr.lineTo(-2, 1);
            cr.stroke();
            break;
        }
        case 'undo': {
            cr.arc(1, 2, 7.5, -Math.PI * 0.85, Math.PI * 0.45);
            cr.stroke();
            cr.moveTo(-8.5, -5.5);
            cr.lineTo(-6.5, -1.0);
            cr.lineTo(-2.0, -3.0);
            cr.stroke();
            break;
        }
        case 'brightness': {
            cr.arc(0, 0, 4.8, 0, Math.PI * 2);
            cr.stroke();
            for (let i = 0; i < 8; i++) {
                const a = (i * Math.PI) / 4;
                cr.moveTo(Math.cos(a) * 7.8, Math.sin(a) * 7.8);
                cr.lineTo(Math.cos(a) * 10.5, Math.sin(a) * 10.5);
            }
            cr.stroke();
            break;
        }
        case 'custom':
        case 'keyboard': {
            cr.rectangle(-9, -6.5, 18, 13);
            cr.stroke();
            cr.setLineWidth(1.6);
            for (const x of [-5, -1, 3, 6]) {
                cr.moveTo(x - 0.5, -2.5);
                cr.lineTo(x + 0.5, -2.5);
            }
            cr.moveTo(-4, 2.5);
            cr.lineTo(4, 2.5);
            cr.stroke();
            break;
        }
        case 'tabs': {
            cr.rectangle(-9.5, -6.5, 19, 13.5);
            cr.stroke();
            cr.moveTo(-9.5, -2.0);
            cr.lineTo(9.5, -2.0);
            cr.moveTo(-2.5, -6.5);
            cr.lineTo(-2.5, -2.0);
            cr.moveTo(3.5, -6.5);
            cr.lineTo(3.5, -2.0);
            cr.stroke();
            break;
        }
        case 'layers': {
            // Top diamond
            cr.moveTo(0, -9);
            cr.lineTo(9.5, -4);
            cr.lineTo(0, 1);
            cr.lineTo(-9.5, -4);
            cr.closePath();
            cr.stroke();
            // Middle layer
            cr.moveTo(-9.5, 1);
            cr.lineTo(0, 6);
            cr.lineTo(9.5, 1);
            cr.stroke();
            // Bottom layer
            cr.moveTo(-9.5, 5.5);
            cr.lineTo(0, 10.5);
            cr.lineTo(9.5, 5.5);
            cr.stroke();
            break;
        }
        case 'brush': {
            // Brush handle
            cr.moveTo(-1, 1);
            cr.lineTo(8.5, -8.5);
            cr.stroke();
            // Brush tip
            cr.moveTo(-1, 1);
            cr.curveTo(-4, 1, -6.5, 3, -8.5, 8.5);
            cr.curveTo(-3, 7, -1, 4.5, -1, 1);
            cr.closePath();
            cr.stroke();
            break;
        }
        case 'media':
        case 'play': {
            // Play triangle (left)
            cr.moveTo(-9, -6.5);
            cr.lineTo(-1, 0);
            cr.lineTo(-9, 6.5);
            cr.closePath();
            cr.stroke();
            // Pause bars (right)
            cr.moveTo(3.5, -6);
            cr.lineTo(3.5, 6);
            cr.moveTo(8, -6);
            cr.lineTo(8, 6);
            cr.stroke();
            break;
        }
        case 'skip': {
            // Left skip arrow
            cr.moveTo(-2, -6);
            cr.lineTo(-9, 0);
            cr.lineTo(-2, 6);
            cr.closePath();
            cr.stroke();
            // Right skip arrow
            cr.moveTo(2, -6);
            cr.lineTo(9, 0);
            cr.lineTo(2, 6);
            cr.closePath();
            cr.stroke();
            break;
        }
        case 'music': {
            cr.moveTo(-4, 5.5);
            cr.lineTo(-4, -7.5);
            cr.lineTo(7, -9.5);
            cr.lineTo(7, 3.5);
            cr.stroke();
            cr.newSubPath();
            cr.arc(-6.5, 6, 2.7, 0, Math.PI * 2);
            cr.stroke();
            cr.newSubPath();
            cr.arc(4.5, 4, 2.7, 0, Math.PI * 2);
            cr.stroke();
            break;
        }
        case 'timeline': {
            // Horizontal track bar + playhead
            cr.rectangle(-9.5, -5.5, 19, 11);
            cr.stroke();
            cr.moveTo(0, -9);
            cr.lineTo(0, 9);
            cr.stroke();
            cr.moveTo(-5, -5.5);
            cr.lineTo(-5, 5.5);
            cr.moveTo(5, -5.5);
            cr.lineTo(5, 5.5);
            cr.stroke();
            break;
        }
        case 'rotate': {
            cr.arc(0, 0, 7.5, -Math.PI * 0.75, Math.PI * 0.65);
            cr.stroke();
            cr.moveTo(3.5, -8.5);
            cr.lineTo(7.5, -5.5);
            cr.lineTo(3.0, -3.5);
            cr.stroke();
            break;
        }
        case 'palette': {
            cr.arc(0, 0, 8.5, 0, Math.PI * 2);
            cr.stroke();
            for (const [dx, dy] of [
                [-3.5, -2.5],
                [0, -4.5],
                [3.8, -2.2],
                [3.5, 2.8],
            ]) {
                cr.newSubPath();
                cr.arc(dx, dy, 1.3, 0, Math.PI * 2);
                cr.fill();
            }
            break;
        }
        case 'sliders': {
            // 3 horizontal slider rows with knobs
            cr.moveTo(-9, -6);
            cr.lineTo(9, -6);
            cr.moveTo(-9, 0);
            cr.lineTo(9, 0);
            cr.moveTo(-9, 6);
            cr.lineTo(9, 6);
            cr.stroke();
            for (const [kx, ky] of [
                [-3.5, -6],
                [3.5, 0],
                [-1.5, 6],
            ]) {
                cr.newSubPath();
                cr.arc(kx, ky, 2.2, 0, Math.PI * 2);
                cr.fill();
            }
            break;
        }
        case 'crop': {
            cr.moveTo(-5.5, -9.5);
            cr.lineTo(-5.5, 5.5);
            cr.lineTo(9.5, 5.5);
            cr.stroke();
            cr.moveTo(-9.5, -5.5);
            cr.lineTo(5.5, -5.5);
            cr.lineTo(5.5, 9.5);
            cr.stroke();
            break;
        }
        case 'history': {
            // Left arrow (top)
            cr.moveTo(8, -4);
            cr.lineTo(-7.5, -4);
            cr.moveTo(-3.5, -8);
            cr.lineTo(-8, -4);
            cr.lineTo(-3.5, 0);
            cr.stroke();
            // Right arrow (bottom)
            cr.moveTo(-8, 4.5);
            cr.lineTo(7.5, 4.5);
            cr.moveTo(3.5, 0.5);
            cr.lineTo(8, 4.5);
            cr.lineTo(3.5, 8.5);
            cr.stroke();
            break;
        }
        case 'workspace': {
            cr.rectangle(-9, -8, 7.2, 6.5);
            cr.rectangle(1.8, -8, 7.2, 6.5);
            cr.rectangle(-9, 1.5, 7.2, 6.5);
            cr.rectangle(1.8, 1.5, 7.2, 6.5);
            cr.stroke();
            break;
        }
        case 'window': {
            cr.rectangle(-9.5, -7.5, 19, 15);
            cr.stroke();
            cr.moveTo(-9.5, -2.5);
            cr.lineTo(9.5, -2.5);
            cr.stroke();
            break;
        }
        case 'code': {
            // <
            cr.moveTo(-4, -6);
            cr.lineTo(-9.5, 0);
            cr.lineTo(-4, 6);
            // >
            cr.moveTo(4, -6);
            cr.lineTo(9.5, 0);
            cr.lineTo(4, 6);
            // /
            cr.moveTo(1.5, -7);
            cr.lineTo(-1.5, 7);
            cr.stroke();
            break;
        }
        case 'terminal': {
            cr.rectangle(-9.5, -7.5, 19, 15);
            cr.stroke();
            cr.moveTo(-5.5, -3);
            cr.lineTo(-1.5, 0);
            cr.lineTo(-5.5, 3);
            cr.moveTo(0.5, 3);
            cr.lineTo(5.5, 3);
            cr.stroke();
            break;
        }
        case 'search': {
            cr.arc(-2, -2, 7.2, 0, Math.PI * 2);
            cr.stroke();
            cr.moveTo(3.2, 3.2);
            cr.lineTo(9.2, 9.2);
            cr.stroke();
            break;
        }
        case 'star': {
            for (let i = 0; i < 10; i++) {
                const r = i % 2 === 0 ? 9.5 : 4.2;
                const a = -Math.PI / 2 + (i * Math.PI) / 5;
                const px = Math.cos(a) * r;
                const py = Math.sin(a) * r;
                if (i === 0) cr.moveTo(px, py);
                else cr.lineTo(px, py);
            }
            cr.closePath();
            cr.stroke();
            break;
        }
        default: {
            cr.arc(0, 0, 6, 0, Math.PI * 2);
            cr.stroke();
            break;
        }
    }
}

/**
 * Draws any supported icon specification centered at (cx, cy):
 * 1. Built-in vector name: "volume", "layers", "brush", "tabs", ...
 * 2. Text / Emoji / Symbol: "text:🎨", "text:Aa"
 * 3. System symbolic SVG:   "symbolic:media-playback-start-symbolic"
 * 4. Custom SVG/PNG file:
 *    - "file:/path/to/icon.svg" (or "file:figma.svg" in ~/.config/linux-wheel/icons/) -> original colors
 *    - "mono:/path/to/icon.svg" (or "mono:brush.svg") -> tinted crisp white for dark wheel
 */
export function drawToolIcon(cr, iconSpec, cx, cy, isHighlighted, size = 22) {
    const raw = (iconSpec || 'custom').trim();
    const alpha = isHighlighted ? 1.0 : 0.78;
    const scale = size / 22;

    cr.save();
    cr.translate(cx, cy);

    if (raw.startsWith('text:')) {
        if (_drawTextGlyph(cr, raw.slice(5), alpha, size)) {
            cr.restore();
            return;
        }
    } else if (raw.startsWith('symbolic:') || raw.startsWith('system:')) {
        const name = raw.slice(raw.indexOf(':') + 1).trim();
        const path = resolveSymbolicIconPath(name);
        if (path && _drawSvgFile(cr, path, alpha, size, true)) {
            cr.restore();
            return;
        }
    } else if (
        raw.startsWith('file:') ||
        raw.startsWith('mono:') ||
        raw.startsWith('/') ||
        raw.startsWith('~/') ||
        raw.toLowerCase().endsWith('.svg') ||
        raw.toLowerCase().endsWith('.png')
    ) {
        const monochrome = raw.startsWith('mono:');
        const pathPart = raw.startsWith('file:') || raw.startsWith('mono:') ? raw.slice(5) : raw;
        const resolved = resolveIconFilePath(pathPart);
        if (resolved) {
            const lower = resolved.toLowerCase();
            const ok = lower.endsWith('.png')
                ? _drawPngFile(cr, resolved, alpha, size, monochrome)
                : _drawSvgFile(cr, resolved, alpha, size, monochrome);
            if (ok) {
                cr.restore();
                return;
            }
        }
    } else if (BUILTIN_ICON_SET.has(raw) || raw === 'keyboard' || raw === 'play') {
        cr.scale(scale, scale);
        _drawBuiltinIcon(cr, raw, alpha);
        cr.restore();
        return;
    } else if (raw.length > 0) {
        // Fallback: check if it's a bare symbolic icon name first, otherwise render as text/emoji!
        const symPath = raw.includes('-') ? resolveSymbolicIconPath(raw) : null;
        if (symPath && _drawSvgFile(cr, symPath, alpha, size, true)) {
            cr.restore();
            return;
        }
        if (_drawTextGlyph(cr, raw, alpha, size)) {
            cr.restore();
            return;
        }
    }

    // Safe fallback if file missing or empty
    cr.scale(scale, scale);
    _drawBuiltinIcon(cr, 'custom', alpha);
    cr.restore();
}

/**
 * Draws the center hub tool label with automatic font scaling, 2-line wrapping,
 * ellipsis truncation, and circular clipping so long custom names NEVER overflow.
 */
export function drawCenterLabel(cr, label, cx, cy, innerRadius = INNER_RADIUS) {
    const text = (label || '').trim();
    if (!text) return;

    const singleMaxW = Math.round(innerRadius * 1.54); // ~86px for r=56
    const multiMaxW = Math.round(innerRadius * 1.42); // ~80px for r=56
    const multiMaxH = Math.round(innerRadius * 0.78); // ~44px for r=56

    cr.save();
    // Hard circular clip inside hub as final safety guard
    cr.arc(cx, cy, innerRadius - 4, 0, Math.PI * 2);
    cr.clip();

    const layout = PangoCairo.create_layout(cr);
    layout.set_alignment(Pango.Alignment.CENTER);
    layout.set_text(text, -1);

    let fitted = false;

    // Stage 1: Try clean single line first (matches Windows 11 look for standard names)
    layout.set_width(-1);
    layout.set_height(0);
    layout.set_ellipsize(Pango.EllipsizeMode.NONE);
    for (const pt of [12.5, 11.5, 10.5, 9.8, 9.2]) {
        const fd = Pango.FontDescription.from_string(`Sans ${pt}`);
        layout.set_font_description(fd);
        const [, logical] = layout.get_pixel_extents();
        if (logical.width <= singleMaxW && logical.height <= multiMaxH) {
            fitted = true;
            break;
        }
    }

    // Stage 2: Wrap cleanly onto up to 2 lines (e.g. "Switch Workspace", "Layer Order")
    if (!fitted) {
        layout.set_width(multiMaxW * Pango.SCALE);
        layout.set_wrap(Pango.WrapMode.WORD_CHAR);
        layout.set_height(-2); // max 2 lines
        layout.set_ellipsize(Pango.EllipsizeMode.END);

        for (const pt of [10.2, 9.5, 8.8, 8.2]) {
            const fd = Pango.FontDescription.from_string(`Sans ${pt}`);
            layout.set_font_description(fd);
            const [, logical] = layout.get_pixel_extents();
            if (!layout.is_ellipsized() && logical.width <= multiMaxW && logical.height <= multiMaxH) {
                fitted = true;
                break;
            }
        }
    }

    // Stage 3: Guaranteed bounded 2-line ellipsized fallback for extreme names
    if (!fitted) {
        const fd = Pango.FontDescription.from_string('Sans 8.2');
        layout.set_font_description(fd);
        layout.set_width(multiMaxW * Pango.SCALE);
        layout.set_wrap(Pango.WrapMode.WORD_CHAR);
        layout.set_height(-2);
        layout.set_ellipsize(Pango.EllipsizeMode.END);
    }

    const [, logical] = layout.get_pixel_extents();
    const layoutW = layout.get_width() > 0 ? layout.get_width() / Pango.SCALE : logical.width;
    const drawX = cx - layoutW / 2;
    const drawY = cy - logical.height / 2 - logical.y;

    cr.setSourceRGBA(1.0, 1.0, 1.0, 0.96);
    cr.moveTo(drawX, drawY);
    PangoCairo.show_layout(cr, layout);
    cr.restore();
}

/**
 * Draws the complete Windows 11-style radial wheel into a Cairo context.
 */
export function drawWheel(cr, width, height, state) {
    const tools = state?.tools || [];
    const count = tools.length;
    if (count === 0) return;

    const scale = Math.min(width, height) / WHEEL_SIZE;
    const cx = width / 2;
    const cy = height / 2;

    cr.save();
    cr.translate(cx, cy);
    cr.scale(scale, scale);

    const slice = (Math.PI * 2) / count;
    const highlighted = Math.max(0, Math.min(count - 1, state.highlighted_index || 0));

    // Soft drop shadow halo
    cr.save();
    cr.arc(0, 3, OUTER_RADIUS + 6, 0, Math.PI * 2);
    cr.setSourceRGBA(0, 0, 0, 0.32);
    cr.fill();
    cr.restore();

    // Main outer wheel disc (Windows 11 dark style)
    cr.save();
    cr.arc(0, 0, OUTER_RADIUS, 0, Math.PI * 2);
    cr.setSourceRGBA(0.06, 0.06, 0.07, 0.94);
    cr.fill();

    // Subtle outer border
    cr.arc(0, 0, OUTER_RADIUS - 0.5, 0, Math.PI * 2);
    cr.setSourceRGBA(1.0, 1.0, 1.0, 0.09);
    cr.setLineWidth(1.0);
    cr.stroke();
    cr.restore();

    // Highlighted wedge fill
    const hlCenter = START_ANGLE + highlighted * slice;
    const a0 = hlCenter - slice / 2;
    const a1 = hlCenter + slice / 2;

    cr.save();
    cr.arc(0, 0, OUTER_RADIUS - 2, a0, a1);
    cr.arcNegative(0, 0, INNER_RADIUS + 2, a1, a0);
    cr.closePath();
    cr.setSourceRGBA(0.30, 0.76, 1.0, 0.14);
    cr.fill();
    cr.restore();

    // Signature Windows 11 blue selection arc on outer rim
    cr.save();
    cr.arc(0, 0, OUTER_RADIUS - ACCENT_LINE_WIDTH / 2 - 1, a0 + 0.05, a1 - 0.05);
    cr.setSourceRGBA(0.30, 0.76, 1.0, 0.98);
    cr.setLineWidth(ACCENT_LINE_WIDTH);
    cr.setLineCap(Cairo.LineCap.ROUND);
    cr.stroke();
    cr.restore();

    // Draw tool icons around the ring
    for (let i = 0; i < count; i++) {
        const angle = START_ANGLE + i * slice;
        const ix = Math.cos(angle) * ICON_RADIUS;
        const iy = Math.sin(angle) * ICON_RADIUS;
        drawToolIcon(cr, tools[i].icon, ix, iy, i === highlighted, 22);
    }

    // Inner hub circle
    cr.save();
    cr.arc(0, 0, INNER_RADIUS, 0, Math.PI * 2);
    cr.setSourceRGBA(0.16, 0.16, 0.18, 0.98);
    cr.fill();

    cr.arc(0, 0, INNER_RADIUS, 0, Math.PI * 2);
    cr.setSourceRGBA(1.0, 1.0, 1.0, 0.08);
    cr.setLineWidth(1.0);
    cr.stroke();
    cr.restore();

    // Center label text (auto-fitted, wrapped, clipped)
    drawCenterLabel(cr, tools[highlighted].label || '', 0, 0, INNER_RADIUS);

    cr.restore();
}

/**
 * Returns the slot index (0..count-1) under pointer coordinates (x, y), or -1 if outside the ring.
 */
export function hitTestWheelSlot(x, y, width, height, count) {
    if (count <= 0) return -1;
    const scale = Math.min(width, height) / WHEEL_SIZE;
    const dx = (x - width / 2) / scale;
    const dy = (y - height / 2) / scale;
    const dist = Math.hypot(dx, dy);
    if (dist < INNER_RADIUS || dist > OUTER_RADIUS) {
        return -1;
    }
    const slice = (Math.PI * 2) / count;
    let angle = Math.atan2(dy, dx) - (START_ANGLE - slice / 2);
    while (angle < 0) angle += Math.PI * 2;
    while (angle >= Math.PI * 2) angle -= Math.PI * 2;
    return Math.floor(angle / slice) % count;
}

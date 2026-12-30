#!/usr/bin/env -S gjs -m
// Linux Wheel Settings — Native GTK4 / Libadwaita configurator
// Configure all 6 wheel tools, custom names, custom icons (built-in, emoji/text,
// system symbolic, custom SVG/PNG), per-app 6-tool profiles, and knob behavior.

import Adw from 'gi://Adw?version=1';
import Gtk from 'gi://Gtk?version=4.0';
import Gdk from 'gi://Gdk?version=4.0';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

// Dynamically load shared Cairo renderer from either repo tree or installed extension directory.
async function loadRenderer() {
    const scriptDir = GLib.path_get_dirname(
        Gio.File.new_for_uri(import.meta.url).get_path()
    );
    const candidates = [
        GLib.build_filenamev([
            scriptDir,
            '..',
            'gnome-extension',
            'linux-wheel@local',
            'wheelRenderer.js',
        ]),
        GLib.build_filenamev([
            GLib.get_user_data_dir(),
            'gnome-shell',
            'extensions',
            'linux-wheel@local',
            'wheelRenderer.js',
        ]),
    ];
    for (const p of candidates) {
        if (GLib.file_test(p, GLib.FileTest.IS_REGULAR)) {
            return await import(Gio.File.new_for_path(p).get_uri());
        }
    }
    throw new Error('Could not locate wheelRenderer.js');
}

const Renderer = await loadRenderer();
const {
    BUILTIN_ICONS,
    drawWheel,
    drawToolIcon,
    drawCenterLabel,
    hitTestWheelSlot,
} = Renderer;

// ============================================================================
// Constants & Presets
// ============================================================================

const TOOL_KINDS = [
    { kind: 'volume', label: 'Volume', icon: 'volume', step_threshold: 200, method: 'uinput' },
    { kind: 'scroll', label: 'Scroll', icon: 'scroll', step_threshold: 100, method: null },
    { kind: 'zoom', label: 'Zoom', icon: 'zoom', step_threshold: 100, method: 'pinch' },
    { kind: 'undo', label: 'Undo', icon: 'undo', step_threshold: 300, method: null },
    { kind: 'brightness', label: 'Brightness', icon: 'brightness', step_threshold: 200, method: 'uinput' },
    { kind: 'custom', label: 'Custom tool', icon: 'custom', step_threshold: 300, method: null },
];

const MENU_MODES = [
    {
        id: 'hybrid',
        label: 'Hybrid (Surface Dial)',
        desc: 'Hold to open wheel (rotate & release, or release & click). Short click runs active tool action.',
    },
    {
        id: 'click',
        label: 'Click-Toggle',
        desc: 'Single click opens wheel, rotate to highlight, click again to confirm. Tool short-click is disabled.',
    },
    {
        id: 'hold',
        label: 'Hold Only',
        desc: 'Hold to open, rotate while holding, release to confirm. Short click runs active tool action.',
    },
    {
        id: 'toggle',
        label: 'Hold-Toggle',
        desc: 'Hold to open, release, rotate freely, then click to confirm. Short click runs active tool action.',
    },
];

const ZOOM_METHODS = [
    { id: 'pinch', label: 'Touchpad Pinch', desc: 'Smooth 125 Hz two-finger touchpad pinch-to-zoom (optical/viewport zoom)' },
    { id: 'scroll', label: 'Ctrl + Scroll', desc: 'Cursor-centered zoom (percentage zoom in browsers, canvas zoom in Figma/GIMP)' },
    { id: 'keys', label: 'Ctrl + "=" / "-"', desc: 'Keyboard shortcut zoom (best for terminals and code editors)' },
];

const VOLUME_METHODS = [
    { id: 'uinput', label: 'Media Keys (OSD)' },
    { id: 'wpctl', label: 'PipeWire (wpctl)' },
];

const BRIGHTNESS_METHODS = [
    { id: 'uinput', label: 'Brightness Keys (OSD)' },
    { id: 'dbus', label: 'GNOME Power D-Bus' },
];

function deepClone(obj) {
    return JSON.parse(JSON.stringify(obj));
}

function makeDefaultTool(kind, slotNum = 1) {
    const base = TOOL_KINDS.find((k) => k.kind === kind) || TOOL_KINDS[5];
    const tool = {
        id: `${base.kind}-${slotNum}`,
        label: base.kind === 'custom' ? 'Custom' : base.label,
        icon: base.icon,
        kind: base.kind,
        step_threshold: base.step_threshold,
        invert: false,
        method: base.method,
        scroll_amount: 1,
        cw_keys: base.kind === 'custom' ? ['LEFTCTRL', 'TAB'] : [],
        ccw_keys: base.kind === 'custom' ? ['LEFTCTRL', 'LEFTSHIFT', 'TAB'] : [],
        click_keys: base.kind === 'custom' ? ['PLAYPAUSE'] : [],
    };
    return tool;
}

function makeStarterProfile(presetKey, baseTools) {
    const copyTools = () => deepClone(baseTools.slice(0, 6));
    if (presetKey === 'figma') {
        const tools = copyTools();
        tools[0] = { ...makeDefaultTool('zoom', 1), id: 'figma-zoom', label: 'Canvas Zoom', method: 'pinch', step_threshold: 100 };
        tools[1] = { ...makeDefaultTool('scroll', 2), id: 'figma-scroll', label: 'Scroll', step_threshold: 100 };
        tools[2] = { ...makeDefaultTool('undo', 3), id: 'figma-undo', label: 'Undo', step_threshold: 300 };
        tools[3] = {
            ...makeDefaultTool('custom', 4),
            id: 'figma-layers',
            label: 'Layer Order',
            icon: 'layers',
            step_threshold: 200,
            cw_keys: ['RIGHTBRACE'],
            ccw_keys: ['LEFTBRACE'],
            click_keys: ['LEFTSHIFT', '1'],
        };
        tools[4] = {
            ...makeDefaultTool('custom', 5),
            id: 'figma-font',
            label: 'Font Size',
            icon: 'text:Aa',
            step_threshold: 200,
            cw_keys: ['LEFTCTRL', 'LEFTSHIFT', 'DOT'],
            ccw_keys: ['LEFTCTRL', 'LEFTSHIFT', 'COMMA'],
            click_keys: [],
        };
        tools[5] = { ...makeDefaultTool('volume', 6), id: 'figma-vol', label: 'Volume' };
        return {
            name: 'Figma',
            app_match: 'figma',
            tools,
            slot_overrides: [],
            label: null,
            icon: null,
            step_threshold: null,
            cw_keys: [],
            ccw_keys: [],
            click_keys: [],
        };
    }
    if (presetKey === 'firefox') {
        const tools = copyTools();
        tools[5] = {
            ...makeDefaultTool('custom', 6),
            id: 'ff-tabs',
            label: 'Tabs',
            icon: 'tabs',
            step_threshold: 300,
            cw_keys: ['LEFTCTRL', 'TAB'],
            ccw_keys: ['LEFTCTRL', 'LEFTSHIFT', 'TAB'],
            click_keys: ['LEFTCTRL', 'W'],
        };
        return {
            name: 'Firefox',
            app_match: 'firefox',
            tools,
            slot_overrides: [],
            label: null,
            icon: null,
            step_threshold: null,
            cw_keys: [],
            ccw_keys: [],
            click_keys: [],
        };
    }
    if (presetKey === 'code') {
        const tools = copyTools();
        tools[4] = {
            ...makeDefaultTool('custom', 5),
            id: 'code-tabs',
            label: 'Editor Tabs',
            icon: 'code',
            step_threshold: 300,
            cw_keys: ['LEFTCTRL', 'PAGEDOWN'],
            ccw_keys: ['LEFTCTRL', 'PAGEUP'],
            click_keys: ['LEFTCTRL', 'P'],
        };
        tools[5] = {
            ...makeDefaultTool('custom', 6),
            id: 'code-term',
            label: 'Terminal',
            icon: 'terminal',
            step_threshold: 300,
            cw_keys: ['LEFTCTRL', 'PAGEDOWN'],
            ccw_keys: ['LEFTCTRL', 'PAGEUP'],
            click_keys: ['LEFTCTRL', 'GRAVE'],
        };
        return {
            name: 'VS Code',
            app_match: 'code',
            tools,
            slot_overrides: [],
            label: null,
            icon: null,
            step_threshold: null,
            cw_keys: [],
            ccw_keys: [],
            click_keys: [],
        };
    }
    return {
        name: 'New App',
        app_match: 'app-name',
        tools: copyTools(),
        slot_overrides: [],
        label: null,
        icon: null,
        step_threshold: null,
        cw_keys: [],
        ccw_keys: [],
        click_keys: [],
    };
}

// Normalize legacy/partial AppProfile into full editable 6-tool list inside GUI
function resolveProfileToolsForEdit(profile, baseTools) {
    if (Array.isArray(profile.tools) && profile.tools.length > 0) {
        return deepClone(profile.tools);
    }
    const resolved = deepClone(baseTools);
    if (Array.isArray(profile.slot_overrides)) {
        for (const ov of profile.slot_overrides) {
            const idx = (ov.slot || 0) - 1;
            if (idx >= 0 && idx < resolved.length) {
                const { slot: _s, ...toolData } = ov;
                resolved[idx] = { ...resolved[idx], ...toolData };
            }
        }
    }
    const hasLegacy =
        profile.label ||
        profile.icon ||
        profile.step_threshold ||
        (profile.cw_keys && profile.cw_keys.length) ||
        (profile.ccw_keys && profile.ccw_keys.length) ||
        (profile.click_keys && profile.click_keys.length);
    if (hasLegacy) {
        const idx = resolved.findIndex((t) => t.kind === 'custom');
        if (idx >= 0) {
            if (profile.label) resolved[idx].label = profile.label;
            if (profile.icon) resolved[idx].icon = profile.icon;
            if (profile.step_threshold) resolved[idx].step_threshold = profile.step_threshold;
            if (profile.cw_keys?.length) resolved[idx].cw_keys = [...profile.cw_keys];
            if (profile.ccw_keys?.length) resolved[idx].ccw_keys = [...profile.ccw_keys];
            if (profile.click_keys?.length) resolved[idx].click_keys = [...profile.click_keys];
        }
    }
    return resolved;
}

// ============================================================================
// Daemon Bridge (JSON <-> TOML via linux-wheel-daemon CLI)
// ============================================================================

function findDaemonBinary() {
    const scriptDir = GLib.path_get_dirname(
        Gio.File.new_for_uri(import.meta.url).get_path()
    );
    const candidates = [
        GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'linux-wheel-daemon']),
        GLib.build_filenamev([scriptDir, '..', 'daemon', 'target', 'release', 'linux-wheel-daemon']),
        GLib.build_filenamev([scriptDir, '..', 'daemon', 'target', 'debug', 'linux-wheel-daemon']),
    ];
    for (const c of candidates) {
        if (GLib.file_test(c, GLib.FileTest.IS_EXECUTABLE)) {
            return c;
        }
    }
    return GLib.find_program_in_path('linux-wheel-daemon') || 'linux-wheel-daemon';
}

const DAEMON_BIN = findDaemonBinary();

function loadConfigFromDaemon() {
    const proc = Gio.Subprocess.new(
        [DAEMON_BIN, '--dump-config-json'],
        Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE
    );
    const [ok, stdout, stderr] = proc.communicate_utf8(null, null);
    if (!ok || !proc.get_successful()) {
        throw new Error(`Failed to load config: ${stderr || 'unknown error'}`);
    }
    return JSON.parse(stdout);
}

function saveConfigViaDaemon(cfg) {
    const proc = Gio.Subprocess.new(
        [DAEMON_BIN, '--write-config-json'],
        Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDERR_PIPE
    );
    const payload = JSON.stringify(cfg, null, 2);
    const [ok, _stdout, stderr] = proc.communicate_utf8(payload, null);
    if (!ok || !proc.get_successful()) {
        throw new Error(`Failed to save config: ${stderr || 'unknown error'}`);
    }
}

// ============================================================================
// System Symbolic Icons Discovery (cached once for Icon Picker)
// ============================================================================

let _cachedSymbolicIcons = null;
function listSystemSymbolicIcons() {
    if (_cachedSymbolicIcons) return _cachedSymbolicIcons;
    const names = new Set();
    const root = '/usr/share/icons/Adwaita/symbolic';
    const cats = ['actions', 'apps', 'devices', 'places', 'status', 'ui'];
    for (const cat of cats) {
        const dirPath = GLib.build_filenamev([root, cat]);
        if (!GLib.file_test(dirPath, GLib.FileTest.IS_DIR)) continue;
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
    _cachedSymbolicIcons = Array.from(names).sort();
    return _cachedSymbolicIcons;
}

// ============================================================================
// Key Shortcut Helpers (GDK Keyval <-> evdev key name)
// ============================================================================

function formatKeysHuman(keys) {
    if (!keys || keys.length === 0) return 'None';
    const nice = (k) => {
        const u = k.toUpperCase().replace(/^KEY_/, '');
        const map = {
            LEFTCTRL: 'Ctrl',
            RIGHTCTRL: 'RCtrl',
            CTRL: 'Ctrl',
            LEFTSHIFT: 'Shift',
            RIGHTSHIFT: 'RShift',
            SHIFT: 'Shift',
            LEFTALT: 'Alt',
            RIGHTALT: 'RAlt',
            ALT: 'Alt',
            LEFTMETA: 'Super',
            SUPER: 'Super',
            LEFTBRACE: '[',
            RIGHTBRACE: ']',
            EQUAL: '+',
            MINUS: '-',
            COMMA: ',',
            DOT: '.',
            SLASH: '/',
            BACKSLASH: '\\',
            GRAVE: '`',
            PLAYPAUSE: 'Play/Pause',
            NEXTSONG: 'Next Track',
            PREVIOUSSONG: 'Prev Track',
            PAGEUP: 'PgUp',
            PAGEDOWN: 'PgDn',
        };
        return map[u] || u;
    };
    return keys.map(nice).join(' + ');
}

function parseKeysInput(str) {
    return (str || '')
        .split(/[+,\s]+/)
        .map((s) => s.trim().toUpperCase())
        .filter(Boolean);
}

function gdkKeyEventToEvdevNames(keyval, state) {
    const mods = [];
    if (state & Gdk.ModifierType.CONTROL_MASK) mods.push('LEFTCTRL');
    if (state & Gdk.ModifierType.SHIFT_MASK) mods.push('LEFTSHIFT');
    if (state & Gdk.ModifierType.ALT_MASK) mods.push('LEFTALT');
    if (state & Gdk.ModifierType.SUPER_MASK) mods.push('LEFTMETA');

    const rawName = Gdk.keyval_name(keyval) || '';
    const modOnly = new Set([
        'Control_L', 'Control_R', 'Shift_L', 'Shift_R',
        'Alt_L', 'Alt_R', 'Super_L', 'Super_R', 'Meta_L', 'Meta_R', 'ISO_Level3_Shift',
    ]);
    if (modOnly.has(rawName)) {
        return null; // wait for main key
    }

    const upper = rawName.toUpperCase();
    const map = {
        TAB: 'TAB',
        ISO_LEFT_TAB: 'TAB',
        RETURN: 'ENTER',
        KP_ENTER: 'ENTER',
        ESCAPE: 'ESC',
        SPACE: 'SPACE',
        BACKSPACE: 'BACKSPACE',
        DELETE: 'DELETE',
        INSERT: 'INSERT',
        HOME: 'HOME',
        END: 'END',
        PAGE_UP: 'PAGEUP',
        PAGE_DOWN: 'PAGEDOWN',
        UP: 'UP',
        DOWN: 'DOWN',
        LEFT: 'LEFT',
        RIGHT: 'RIGHT',
        MINUS: 'MINUS',
        UNDERSCORE: 'MINUS',
        EQUAL: 'EQUAL',
        PLUS: 'EQUAL',
        BRACKETLEFT: 'LEFTBRACE',
        BRACELEFT: 'LEFTBRACE',
        BRACKETRIGHT: 'RIGHTBRACE',
        BRACERIGHT: 'RIGHTBRACE',
        COMMA: 'COMMA',
        LESS: 'COMMA',
        PERIOD: 'DOT',
        GREATER: 'DOT',
        SLASH: 'SLASH',
        QUESTION: 'SLASH',
        BACKSLASH: 'BACKSLASH',
        BAR: 'BACKSLASH',
        SEMICOLON: 'SEMICOLON',
        COLON: 'SEMICOLON',
        APOSTROPHE: 'APOSTROPHE',
        QUOTEDBL: 'APOSTROPHE',
        GRAVE: 'GRAVE',
        ASCIITILDE: 'GRAVE',
        XF86AUDIOPLAY: 'PLAYPAUSE',
        XF86AUDIONEXT: 'NEXTSONG',
        XF86AUDIOPREV: 'PREVIOUSSONG',
        XF86AUDIOMUTE: 'MUTE',
        XF86AUDIORAISEVOLUME: 'VOLUMEUP',
        XF86AUDIOLOWERVOLUME: 'VOLUMEDOWN',
    };

    let mainKey = map[upper] || null;
    if (!mainKey && /^[A-Z0-9]$/.test(upper)) {
        mainKey = upper;
    } else if (!mainKey && /^F([1-9]|1[0-2])$/.test(upper)) {
        mainKey = upper;
    } else if (!mainKey) {
        const shiftedDigits = { '!': '1', '@': '2', '#': '3', '$': '4', '%': '5', '^': '6', '&': '7', '*': '8', '(': '9', ')': '0' };
        const uni = Gdk.keyval_to_unicode(keyval);
        const ch = uni ? String.fromCodePoint(uni) : '';
        if (shiftedDigits[ch]) {
            mainKey = shiftedDigits[ch];
        }
    }

    if (!mainKey) return null;
    return [...mods, mainKey];
}

function escMarkup(str) {
    return GLib.markup_escape_text(String(str || ''), -1);
}

function summarizeTool(tool) {
    switch (tool.kind) {
        case 'volume':
            return `${tool.label} • ${tool.method === 'wpctl' ? 'PipeWire' : 'Media Keys'}`;
        case 'scroll':
            return `${tool.label} • ${tool.invert ? 'Natural' : 'Standard'} (×${tool.scroll_amount || 1})`;
        case 'zoom': {
            const m = tool.method === 'pinch' ? 'Touchpad Pinch' : tool.method === 'keys' ? 'Ctrl + / -' : 'Ctrl + Scroll';
            return `${tool.label} • ${m}`;
        }
        case 'undo':
            return `${tool.label} • Ctrl+Z / Ctrl+Shift+Z`;
        case 'brightness':
            return `${tool.label} • ${tool.method === 'dbus' ? 'GNOME D-Bus' : 'Brightness Keys'}`;
        case 'custom': {
            const cw = formatKeysHuman(tool.cw_keys);
            const ccw = formatKeysHuman(tool.ccw_keys);
            return `${tool.label} • CW: ${cw} | CCW: ${ccw}`;
        }
        default:
            return tool.label;
    }
}

function makeIconBadge(iconSpec, size = 34) {
    const area = new Gtk.DrawingArea({
        content_width: size,
        content_height: size,
        valign: Gtk.Align.CENTER,
    });
    area._iconSpec = iconSpec;
    area.set_draw_func((_w, cr, w, h) => {
        const r = Math.min(w, h) / 2 - 1;
        cr.arc(w / 2, h / 2, r, 0, Math.PI * 2);
        cr.setSourceRGBA(0.08, 0.08, 0.10, 0.96);
        cr.fill();
        cr.arc(w / 2, h / 2, r, 0, Math.PI * 2);
        cr.setSourceRGBA(1, 1, 1, 0.12);
        cr.setLineWidth(1.0);
        cr.stroke();
        drawToolIcon(cr, area._iconSpec, w / 2, h / 2, true, Math.round(size * 0.56));
    });
    return area;
}

// ============================================================================
// Tool Editor Dialog (Custom Name, 4-Mode Icon Picker, Shortcuts & Options)
// ============================================================================

function openToolEditorDialog(parentWin, slotIndex, originalTool, onSave) {
    const draft = deepClone(originalTool);

    const dialog = new Adw.Dialog({
        title: `Edit Tool ${slotIndex + 1}`,
        content_width: 520,
        content_height: 640,
    });

    const toolbarView = new Adw.ToolbarView();
    const header = new Adw.HeaderBar({ show_end_title_buttons: false, show_start_title_buttons: false });

    const cancelBtn = new Gtk.Button({ label: 'Cancel' });
    cancelBtn.connect('clicked', () => dialog.close());
    header.pack_start(cancelBtn);

    const applyBtn = new Gtk.Button({ label: 'Apply', css_classes: ['suggested-action'] });
    applyBtn.connect('clicked', () => {
        if (!draft.label || !draft.label.trim()) {
            const def = TOOL_KINDS.find((k) => k.kind === draft.kind);
            draft.label = def ? (def.kind === 'custom' ? 'Custom' : def.label) : 'Tool';
        } else {
            draft.label = draft.label.trim();
        }
        onSave(draft);
        dialog.close();
    });
    header.pack_end(applyBtn);
    toolbarView.add_top_bar(header);

    const scrolled = new Gtk.ScrolledWindow({ vexpand: true, hscrollbar_policy: Gtk.PolicyType.NEVER });
    const clamp = new Adw.Clamp({ maximum_size: 480, margin_top: 12, margin_bottom: 18, margin_start: 14, margin_end: 14 });
    const mainBox = new Gtk.Box({ orientation: Gtk.Orientation.VERTICAL, spacing: 16 });

    // --- Live Preview Card (shows exact center hub fit + icon badge) ---
    const previewBox = new Gtk.Box({
        orientation: Gtk.Orientation.HORIZONTAL,
        spacing: 18,
        halign: Gtk.Align.CENTER,
        margin_top: 4,
        margin_bottom: 4,
    });

    const previewArea = new Gtk.DrawingArea({ content_width: 220, content_height: 124 });
    previewArea.set_draw_func((_w, cr, w, h) => {
        // Left: dark wheel slot tile with icon
        const iconCx = 46;
        const iconCy = h / 2;
        cr.save();
        cr.arc(iconCx, iconCy, 32, 0, Math.PI * 2);
        cr.setSourceRGBA(0.06, 0.06, 0.07, 0.96);
        cr.fill();
        cr.arc(iconCx, iconCy, 31, -0.7, 0.7);
        cr.setSourceRGBA(0.30, 0.76, 1.0, 0.98);
        cr.setLineWidth(4.0);
        cr.stroke();
        drawToolIcon(cr, draft.icon, iconCx, iconCy, true, 24);
        cr.restore();

        // Right: exact 112px center hub preview so user sees anti-overflow live!
        const hubCx = 152;
        const hubCy = h / 2;
        const hubR = 56;
        cr.save();
        cr.arc(hubCx, hubCy, hubR, 0, Math.PI * 2);
        cr.setSourceRGBA(0.16, 0.16, 0.18, 0.98);
        cr.fill();
        cr.arc(hubCx, hubCy, hubR, 0, Math.PI * 2);
        cr.setSourceRGBA(1, 1, 1, 0.12);
        cr.setLineWidth(1.0);
        cr.stroke();
        drawCenterLabel(cr, draft.label || 'Custom', hubCx, hubCy, hubR);
        cr.restore();
    });
    previewBox.append(previewArea);
    mainBox.append(previewBox);

    const refreshPreview = () => previewArea.queue_draw();

    // --- Group 1: Identity (Tool Type & Display Name) ---
    const idGroup = new Adw.PreferencesGroup({ title: 'General' });

    const kindModel = Gtk.StringList.new(TOOL_KINDS.map((k) => k.label));
    const kindRow = new Adw.ComboRow({
        title: 'Tool Type',
        model: kindModel,
        selected: Math.max(0, TOOL_KINDS.findIndex((k) => k.kind === draft.kind)),
    });
    idGroup.add(kindRow);

    const labelRow = new Adw.EntryRow({
        title: 'Display Name (shown inside wheel center)',
        text: draft.label || '',
    });
    labelRow.connect('changed', () => {
        draft.label = labelRow.text;
        refreshPreview();
    });
    idGroup.add(labelRow);
    mainBox.append(idGroup);

    // --- Group 2: Icon Customization (4 modes) ---
    const iconGroup = new Adw.PreferencesGroup({
        title: 'Icon',
        description: 'Pick a built-in vector icon, emoji/short text, system symbolic icon, or custom SVG/PNG file.',
    });

    const detectIconMode = (spec) => {
        const s = (spec || '').trim();
        if (s.startsWith('text:')) return 1;
        if (s.startsWith('symbolic:') || s.startsWith('system:')) return 2;
        if (s.startsWith('file:') || s.startsWith('mono:') || s.startsWith('/') || s.startsWith('~/') || /\.(svg|png)$/i.test(s)) return 3;
        if (BUILTIN_ICONS.some((b) => b.id === s)) return 0;
        return s ? 1 : 0;
    };

    const iconModeRow = new Adw.ComboRow({
        title: 'Icon Source',
        model: Gtk.StringList.new([
            'Built-in Vector',
            'Text / Emoji',
            'System Symbolic',
            'SVG / PNG File',
        ]),
        selected: detectIconMode(draft.icon),
    });
    iconGroup.add(iconModeRow);

    const iconModeStack = new Gtk.Stack({ transition_type: Gtk.StackTransitionType.CROSSFADE });

    // Mode 0: Built-in vector grid
    const builtinFlow = new Gtk.FlowBox({
        selection_mode: Gtk.SelectionMode.SINGLE,
        max_children_per_line: 6,
        min_children_per_line: 6,
        column_spacing: 6,
        row_spacing: 6,
        homogeneous: true,
        margin_top: 8,
        margin_bottom: 6,
    });
    const builtinChildren = new Map();
    for (const ic of BUILTIN_ICONS) {
        const btnBox = new Gtk.Box({ orientation: Gtk.Orientation.VERTICAL, spacing: 3, halign: Gtk.Align.CENTER });
        btnBox.append(makeIconBadge(ic.id, 34));
        const lbl = new Gtk.Label({ label: ic.label, css_classes: ['caption'], ellipsize: 3, max_width_chars: 9 });
        btnBox.append(lbl);
        const child = new Gtk.FlowBoxChild({ child: btnBox, tooltip_text: ic.label });
        child._iconId = ic.id;
        builtinFlow.append(child);
        builtinChildren.set(ic.id, child);
    }
    if (builtinChildren.has(draft.icon)) {
        builtinFlow.select_child(builtinChildren.get(draft.icon));
    }
    builtinFlow.connect('child-activated', (_fb, child) => {
        if (child?._iconId) {
            draft.icon = child._iconId;
            refreshPreview();
        }
    });
    builtinFlow.connect('selected-children-changed', () => {
        const sel = builtinFlow.get_selected_children();
        if (sel.length > 0 && sel[0]._iconId) {
            draft.icon = sel[0]._iconId;
            refreshPreview();
        }
    });
    iconModeStack.add_named(builtinFlow, 'builtin');

    // Mode 1: Text / Emoji
    const textIconBox = new Gtk.Box({ orientation: Gtk.Orientation.VERTICAL, spacing: 8, margin_top: 8 });
    const initialGlyph = draft.icon.startsWith('text:')
        ? draft.icon.slice(5)
        : (detectIconMode(draft.icon) === 1 ? draft.icon : 'Aa');
    const textIconEntry = new Adw.EntryRow({
        title: 'Emoji or Short Text (1–3 characters, e.g. 🎨, Aa, ±, ⌘)',
        text: initialGlyph,
    });
    textIconEntry.connect('changed', () => {
        const val = textIconEntry.text.trim();
        draft.icon = val ? `text:${val}` : 'custom';
        refreshPreview();
    });
    const textListBox = new Gtk.ListBox({ css_classes: ['boxed-list'], selection_mode: Gtk.SelectionMode.NONE });
    textListBox.append(textIconEntry);
    textIconBox.append(textListBox);

    const emojiQuickBox = new Gtk.Box({ spacing: 6, halign: Gtk.Align.START });
    for (const quick of ['Aa', '±', '🎨', '🎵', '✂️', '📐', '⚡', '🔖']) {
        const b = new Gtk.Button({ label: quick, css_classes: ['flat'] });
        b.connect('clicked', () => {
            textIconEntry.text = quick;
        });
        emojiQuickBox.append(b);
    }
    textIconBox.append(emojiQuickBox);
    iconModeStack.add_named(textIconBox, 'text');

    // Mode 2: System Symbolic Icon browser
    const symBox = new Gtk.Box({ orientation: Gtk.Orientation.VERTICAL, spacing: 8, margin_top: 8 });
    const initialSym = draft.icon.startsWith('symbolic:')
        ? draft.icon.slice(9)
        : draft.icon.startsWith('system:')
            ? draft.icon.slice(7)
            : '';
    const symSearch = new Gtk.SearchEntry({
        placeholder_text: 'Search Adwaita icons (e.g. play, camera, edit, folder, brush)...',
        text: initialSym,
    });
    symBox.append(symSearch);

    const symScroll = new Gtk.ScrolledWindow({ height_request: 140, hscrollbar_policy: Gtk.PolicyType.NEVER });
    const symFlow = new Gtk.FlowBox({
        selection_mode: Gtk.SelectionMode.SINGLE,
        max_children_per_line: 6,
        column_spacing: 6,
        row_spacing: 6,
        homogeneous: true,
    });
    symScroll.set_child(symFlow);
    symBox.append(symScroll);

    const allSymIcons = listSystemSymbolicIcons();
    const populateSymbolicGrid = (query) => {
        let child;
        while ((child = symFlow.get_first_child()) !== null) {
            symFlow.remove(child);
        }
        const q = (query || '').trim().toLowerCase();
        const matches = (q
            ? allSymIcons.filter((n) => n.toLowerCase().includes(q))
            : [
                'media-playback-start-symbolic',
                'media-skip-forward-symbolic',
                'audio-headphones-symbolic',
                'camera-photo-symbolic',
                'edit-cut-symbolic',
                'edit-copy-symbolic',
                'edit-find-symbolic',
                'document-save-symbolic',
                'folder-open-symbolic',
                'view-fullscreen-symbolic',
                'object-rotate-right-symbolic',
                'color-select-symbolic',
                'applications-graphics-symbolic',
                'preferences-system-symbolic',
                'system-search-symbolic',
                'starred-symbolic',
                'go-next-symbolic',
                'window-close-symbolic',
            ]
        ).slice(0, 48);

        for (const name of matches) {
            const spec = `symbolic:${name}`;
            const badge = makeIconBadge(spec, 36);
            const fbChild = new Gtk.FlowBoxChild({ child: badge, tooltip_text: name });
            fbChild._iconSpec = spec;
            symFlow.append(fbChild);
            if (draft.icon === spec) {
                symFlow.select_child(fbChild);
            }
        }
    };
    symFlow.connect('selected-children-changed', () => {
        const sel = symFlow.get_selected_children();
        if (sel.length > 0 && sel[0]._iconSpec) {
            draft.icon = sel[0]._iconSpec;
            refreshPreview();
        }
    });
    symSearch.connect('search-changed', () => populateSymbolicGrid(symSearch.text));
    populateSymbolicGrid(initialSym);
    iconModeStack.add_named(symBox, 'symbolic');

    // Mode 3: Custom SVG / PNG file
    const fileBox = new Gtk.Box({ orientation: Gtk.Orientation.VERTICAL, spacing: 8, margin_top: 8 });
    const fileList = new Gtk.ListBox({ css_classes: ['boxed-list'], selection_mode: Gtk.SelectionMode.NONE });

    const isMonoInitially = draft.icon.startsWith('mono:');
    const initialPath = draft.icon.startsWith('file:') || draft.icon.startsWith('mono:')
        ? draft.icon.slice(5)
        : (detectIconMode(draft.icon) === 3 ? draft.icon : '');

    const filePathRow = new Adw.EntryRow({
        title: 'Path to .svg or .png (or filename inside ~/.config/linux-wheel/icons/)',
        text: initialPath,
    });
    const browseBtn = new Gtk.Button({
        icon_name: 'document-open-symbolic',
        valign: Gtk.Align.CENTER,
        tooltip_text: 'Browse SVG / PNG icon file',
        css_classes: ['flat'],
    });
    filePathRow.add_suffix(browseBtn);
    fileList.append(filePathRow);

    const monoSwitchRow = new Adw.SwitchRow({
        title: 'Recolor icon to white',
        subtitle: 'Turn ON for black monochrome SVGs (Lucide, Tabler, Feather); OFF for colorful logos',
        active: isMonoInitially,
    });
    fileList.append(monoSwitchRow);
    fileBox.append(fileList);

    const syncFileIcon = () => {
        const p = filePathRow.text.trim();
        if (p) {
            draft.icon = `${monoSwitchRow.active ? 'mono:' : 'file:'}${p}`;
        }
        refreshPreview();
    };
    filePathRow.connect('changed', syncFileIcon);
    monoSwitchRow.connect('notify::active', syncFileIcon);

    browseBtn.connect('clicked', () => {
        const fd = new Gtk.FileDialog({ title: 'Select Icon File (SVG or PNG)' });
        const filter = new Gtk.FileFilter();
        filter.set_name('SVG & PNG Icons');
        filter.add_pattern('*.svg');
        filter.add_pattern('*.png');
        const listStore = Gio.ListStore.new(Gtk.FileFilter);
        listStore.append(filter);
        fd.set_filters(listStore);
        fd.open(parentWin, null, (src, res) => {
            try {
                const file = src.open_finish(res);
                if (file) {
                    filePathRow.text = file.get_path() || '';
                }
            } catch (_e) {
                // user cancelled
            }
        });
    });
    iconModeStack.add_named(fileBox, 'file');

    const syncIconModeVisibility = () => {
        const names = ['builtin', 'text', 'symbolic', 'file'];
        iconModeStack.set_visible_child_name(names[iconModeRow.selected] || 'builtin');
    };
    iconModeRow.connect('notify::selected', syncIconModeVisibility);
    syncIconModeVisibility();

    const iconStackWrap = new Gtk.Box({ orientation: Gtk.Orientation.VERTICAL });
    iconStackWrap.append(iconModeStack);
    iconGroup.add(iconStackWrap);
    mainBox.append(iconGroup);

    // --- Group 3: Action & Shortcuts (dynamic based on Tool Type) ---
    const actionGroup = new Adw.PreferencesGroup({ title: 'Action &amp; Sensitivity' });
    mainBox.append(actionGroup);

    const actionRows = [];
    const clearActionRows = () => {
        for (const r of actionRows) {
            actionGroup.remove(r);
        }
        actionRows.length = 0;
    };

    const addShortcutRow = (title, subtitle, keysProp) => {
        const row = new Adw.EntryRow({
            title,
            text: (draft[keysProp] || []).join(' + '),
            tooltip_text: subtitle,
        });
        row.connect('changed', () => {
            draft[keysProp] = parseKeysInput(row.text);
        });

        const recBtn = new Gtk.Button({
            label: 'Record',
            valign: Gtk.Align.CENTER,
            tooltip_text: 'Click and press your desired keyboard shortcut',
        });
        let recording = false;
        let keyCtrl = null;

        const stopRecording = () => {
            recording = false;
            recBtn.label = 'Record';
            recBtn.remove_css_class('destructive-action');
            if (keyCtrl) {
                dialog.remove_controller(keyCtrl);
                keyCtrl = null;
            }
        };

        recBtn.connect('clicked', () => {
            if (recording) {
                stopRecording();
                return;
            }
            recording = true;
            recBtn.label = 'Press keys...';
            recBtn.add_css_class('destructive-action');

            keyCtrl = new Gtk.EventControllerKey();
            keyCtrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE);
            keyCtrl.connect('key-pressed', (_c, keyval, _keycode, state) => {
                if (keyval === Gdk.KEY_Escape && !(state & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK | Gdk.ModifierType.SHIFT_MASK))) {
                    stopRecording();
                    return true;
                }
                const names = gdkKeyEventToEvdevNames(keyval, state);
                if (names) {
                    draft[keysProp] = names;
                    row.text = names.join(' + ');
                    stopRecording();
                }
                return true;
            });
            dialog.add_controller(keyCtrl);
        });

        const clearBtn = new Gtk.Button({
            icon_name: 'edit-clear-symbolic',
            valign: Gtk.Align.CENTER,
            css_classes: ['flat'],
            tooltip_text: 'Clear shortcut',
        });
        clearBtn.connect('clicked', () => {
            draft[keysProp] = [];
            row.text = '';
        });

        row.add_suffix(recBtn);
        row.add_suffix(clearBtn);
        actionGroup.add(row);
        actionRows.push(row);
    };

    const rebuildActionRows = () => {
        clearActionRows();

        if (draft.kind === 'custom') {
            addShortcutRow('Rotate Right (Clockwise)', 'Key chord for turning knob right', 'cw_keys');
            addShortcutRow('Rotate Left (Counter-Clockwise)', 'Key chord for turning knob left', 'ccw_keys');
            addShortcutRow(
                'Short Click (Hybrid / Hold / Toggle mode)',
                'Runs on a quick tap (< Hold Delay). Not used in Click-Toggle mode.',
                'click_keys'
            );
        } else if (draft.kind === 'zoom') {
            const idx = Math.max(0, ZOOM_METHODS.findIndex((m) => m.id === (draft.method || 'scroll')));
            const mRow = new Adw.ComboRow({
                title: 'Zoom Method',
                subtitle: escMarkup(ZOOM_METHODS[idx].desc),
                model: Gtk.StringList.new(ZOOM_METHODS.map((m) => m.label)),
                selected: idx,
            });
            mRow.connect('notify::selected', () => {
                const picked = ZOOM_METHODS[mRow.selected];
                draft.method = picked.id;
                mRow.subtitle = escMarkup(picked.desc);
            });
            actionGroup.add(mRow);
            actionRows.push(mRow);

            const amtRow = new Adw.SpinRow({
                title: 'Zoom Step Speed',
                subtitle: '1 = gentle, 2–3 = faster zoom per tick',
                adjustment: new Gtk.Adjustment({ lower: 1, upper: 5, step_increment: 1, value: draft.scroll_amount || 1 }),
            });
            amtRow.connect('notify::value', () => {
                draft.scroll_amount = Math.round(amtRow.value);
            });
            actionGroup.add(amtRow);
            actionRows.push(amtRow);
        } else if (draft.kind === 'volume') {
            const idx = Math.max(0, VOLUME_METHODS.findIndex((m) => m.id === (draft.method || 'uinput')));
            const mRow = new Adw.ComboRow({
                title: 'Volume Method',
                model: Gtk.StringList.new(VOLUME_METHODS.map((m) => m.label)),
                selected: idx,
            });
            mRow.connect('notify::selected', () => {
                draft.method = VOLUME_METHODS[mRow.selected].id;
            });
            actionGroup.add(mRow);
            actionRows.push(mRow);
        } else if (draft.kind === 'brightness') {
            const idx = Math.max(0, BRIGHTNESS_METHODS.findIndex((m) => m.id === (draft.method || 'uinput')));
            const mRow = new Adw.ComboRow({
                title: 'Brightness Method',
                model: Gtk.StringList.new(BRIGHTNESS_METHODS.map((m) => m.label)),
                selected: idx,
            });
            mRow.connect('notify::selected', () => {
                draft.method = BRIGHTNESS_METHODS[mRow.selected].id;
            });
            actionGroup.add(mRow);
            actionRows.push(mRow);
        } else if (draft.kind === 'scroll') {
            const amtRow = new Adw.SpinRow({
                title: 'Scroll Lines per Tick',
                adjustment: new Gtk.Adjustment({ lower: 1, upper: 10, step_increment: 1, value: draft.scroll_amount || 1 }),
            });
            amtRow.connect('notify::value', () => {
                draft.scroll_amount = Math.round(amtRow.value);
            });
            actionGroup.add(amtRow);
            actionRows.push(amtRow);
        }

        // Common controls for ALL tool types
        const sensRow = new Adw.SpinRow({
            title: 'Sensitivity (Step Threshold)',
            subtitle: 'Lower = more responsive (100 = smooth, 200 = balanced, 300 = deliberate)',
            adjustment: new Gtk.Adjustment({ lower: 50, upper: 800, step_increment: 50, value: draft.step_threshold || 200 }),
        });
        sensRow.connect('notify::value', () => {
            draft.step_threshold = Math.round(sensRow.value);
        });
        actionGroup.add(sensRow);
        actionRows.push(sensRow);

        const invRow = new Adw.SwitchRow({
            title: 'Invert Rotation Direction',
            active: Boolean(draft.invert),
        });
        invRow.connect('notify::active', () => {
            draft.invert = invRow.active;
        });
        actionGroup.add(invRow);
        actionRows.push(invRow);

        if (draft.kind !== 'custom') {
            addShortcutRow('Optional Click Shortcut Override', 'Leave empty for built-in click action (Mute, Reset Zoom, Undo)', 'click_keys');
        }
    };

    kindRow.connect('notify::selected', () => {
        const picked = TOOL_KINDS[kindRow.selected];
        if (!picked || picked.kind === draft.kind) return;
        const oldDef = TOOL_KINDS.find((k) => k.kind === draft.kind);
        draft.kind = picked.kind;
        // Update default label/icon only if user hadn't customized them away from previous type
        if (!draft.label || (oldDef && (draft.label === oldDef.label || draft.label === 'Custom'))) {
            draft.label = picked.kind === 'custom' ? 'Custom' : picked.label;
            labelRow.text = draft.label;
        }
        if (oldDef && draft.icon === oldDef.icon) {
            draft.icon = picked.icon;
            if (builtinChildren.has(draft.icon)) {
                builtinFlow.select_child(builtinChildren.get(draft.icon));
            }
        }
        draft.method = picked.method;
        draft.step_threshold = picked.step_threshold;
        rebuildActionRows();
        refreshPreview();
    });

    rebuildActionRows();

    clamp.set_child(mainBox);
    scrolled.set_child(clamp);
    toolbarView.set_content(scrolled);
    dialog.set_child(toolbarView);
    dialog.present(parentWin);
}

// ============================================================================
// Main Settings Application
// ============================================================================

GLib.set_prgname('dev.linuxwheel.Settings');
GLib.set_application_name('Linux Wheel Settings');

const app = new Adw.Application({
    application_id: 'dev.linuxwheel.Settings',
    flags: Gio.ApplicationFlags.FLAGS_NONE,
});

app.connect('activate', () => {
    Gtk.Window.set_default_icon_name('dev.linuxwheel.Settings');

    const css = new Gtk.CssProvider();
    css.load_from_string('row.combo popover listview { min-width: 220px; }');
    Gtk.StyleContext.add_provider_for_display(
        Gdk.Display.get_default(),
        css,
        Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    );
    let config;
    try {
        config = loadConfigFromDaemon();
    } catch (e) {
        printerr(`[settings] ${e}`);
        return;
    }

    // Normalize all app profiles to full 6-tool arrays for seamless editing
    config.app_profiles = (config.app_profiles || []).map((p) => ({
        name: p.name || p.app_match || 'App Profile',
        app_match: p.app_match || '',
        tools: resolveProfileToolsForEdit(p, config.tools),
        slot_overrides: [],
        label: null,
        icon: null,
        step_threshold: null,
        cw_keys: [],
        ccw_keys: [],
        click_keys: [],
    }));

    const win = new Adw.ApplicationWindow({
        application: app,
        title: 'Linux Wheel Settings',
        default_width: 680,
        default_height: 820,
    });

    const toastOverlay = new Adw.ToastOverlay();
    const toolbarView = new Adw.ToolbarView();
    const header = new Adw.HeaderBar();

    const viewStack = new Adw.ViewStack();
    const viewSwitcher = new Adw.ViewSwitcher({ stack: viewStack, policy: Adw.ViewSwitcherPolicy.WIDE });
    header.set_title_widget(viewSwitcher);

    const showToast = (msg) => {
        toastOverlay.add_toast(new Adw.Toast({ title: msg, timeout: 2 }));
    };

    const persistConfig = (toastMsg = 'Saved & applied') => {
        try {
            saveConfigViaDaemon(config);
            if (toastMsg) showToast(toastMsg);
        } catch (e) {
            showToast(`Save failed: ${e.message}`);
            printerr(`[settings] Save error: ${e}`);
        }
    };

    // Active preview context: null = Default Tools, or index into config.app_profiles
    let previewProfileIndex = null;
    let previewHighlightedIndex = 0;

    const getPreviewTools = () => {
        if (previewProfileIndex !== null && config.app_profiles[previewProfileIndex]) {
            return config.app_profiles[previewProfileIndex].tools;
        }
        return config.tools;
    };

    // --- Top Live Wheel Preview Card ---
    const previewCard = new Gtk.Box({
        orientation: Gtk.Orientation.HORIZONTAL,
        spacing: 20,
        halign: Gtk.Align.CENTER,
        margin_top: 12,
        margin_bottom: 4,
        margin_start: 16,
        margin_end: 16,
    });

    const wheelArea = new Gtk.DrawingArea({ content_width: 210, content_height: 210 });
    wheelArea.set_draw_func((_w, cr, w, h) => {
        const tools = getPreviewTools();
        const hi = Math.max(0, Math.min(tools.length - 1, previewHighlightedIndex));
        drawWheel(cr, w, h, { tools, highlighted_index: hi });
    });

    const clickGesture = new Gtk.GestureClick();
    clickGesture.connect('pressed', (_g, _n, x, y) => {
        const tools = getPreviewTools();
        const hit = hitTestWheelSlot(x, y, wheelArea.get_width(), wheelArea.get_height(), tools.length);
        if (hit >= 0) {
            previewHighlightedIndex = hit;
            updatePreviewMeta();
            wheelArea.queue_draw();
        }
    });
    wheelArea.add_controller(clickGesture);

    const previewInfoBox = new Gtk.Box({ orientation: Gtk.Orientation.VERTICAL, spacing: 6, valign: Gtk.Align.CENTER });
    const previewContextLabel = new Gtk.Label({ label: 'Default Wheel', halign: Gtk.Align.START, css_classes: ['title-3'] });
    const previewSelectedLabel = new Gtk.Label({ label: '', halign: Gtk.Align.START, css_classes: ['dim-label'], wrap: true, max_width_chars: 32 });
    const previewHintLabel = new Gtk.Label({
        label: 'Click any slot on the wheel to preview.\nAll changes save & apply instantly.',
        halign: Gtk.Align.START,
        css_classes: ['caption', 'dim-label'],
        margin_top: 4,
    });
    previewInfoBox.append(previewContextLabel);
    previewInfoBox.append(previewSelectedLabel);
    previewInfoBox.append(previewHintLabel);

    previewCard.append(wheelArea);
    previewCard.append(previewInfoBox);

    function updatePreviewMeta() {
        const tools = getPreviewTools();
        if (previewProfileIndex !== null && config.app_profiles[previewProfileIndex]) {
            const p = config.app_profiles[previewProfileIndex];
            previewContextLabel.label = `App Profile: ${p.name || p.app_match}`;
        } else {
            previewContextLabel.label = 'Default Tools';
        }
        const hi = Math.max(0, Math.min(tools.length - 1, previewHighlightedIndex));
        const t = tools[hi];
        previewSelectedLabel.label = t ? `Tool ${hi + 1}: ${summarizeTool(t)}` : '';
        wheelArea.queue_draw();
    }

    // --- Reusable 6-Tool Slot Editor List (Windows 11 style!) ---
    function buildToolRowsGroup(title, description, getToolsArray, onMutated) {
        const group = new Adw.PreferencesGroup({ title, description });
        const rowWidgets = [];

        const rebuild = () => {
            for (const r of rowWidgets) group.remove(r);
            rowWidgets.length = 0;

            const tools = getToolsArray();
            tools.forEach((tool, idx) => {
                const row = new Adw.ActionRow({
                    title: `Tool ${idx + 1}`,
                    subtitle: escMarkup(summarizeTool(tool)),
                });

                const badge = makeIconBadge(tool.icon, 32);
                row.add_prefix(badge);

                // Quick Tool Type Dropdown (identical UX to Windows 11 Settings > Wheel!)
                const dropdown = new Gtk.DropDown({
                    model: Gtk.StringList.new(TOOL_KINDS.map((k) => k.label)),
                    selected: Math.max(0, TOOL_KINDS.findIndex((k) => k.kind === tool.kind)),
                    valign: Gtk.Align.CENTER,
                });
                let suppressDrop = false;
                dropdown.connect('notify::selected', () => {
                    if (suppressDrop) return;
                    const picked = TOOL_KINDS[dropdown.selected];
                    if (!picked || picked.kind === tool.kind) return;
                    const replacement = makeDefaultTool(picked.kind, idx + 1);
                    tools[idx] = replacement;
                    previewHighlightedIndex = idx;
                    onMutated(`Tool ${idx + 1} set to ${replacement.label}`);
                    rebuild();
                });

                const editBtn = new Gtk.Button({
                    icon_name: 'document-edit-symbolic',
                    valign: Gtk.Align.CENTER,
                    tooltip_text: `Customize Tool ${idx + 1} (name, icon, shortcuts, sensitivity)`,
                });
                editBtn.connect('clicked', () => {
                    previewHighlightedIndex = idx;
                    updatePreviewMeta();
                    openToolEditorDialog(win, idx, tools[idx], (updated) => {
                        tools[idx] = updated;
                        previewHighlightedIndex = idx;
                        onMutated(`Updated Tool ${idx + 1} (${updated.label})`);
                        rebuild();
                    });
                });

                row.add_suffix(dropdown);
                row.add_suffix(editBtn);
                row.set_activatable_widget(editBtn);
                group.add(row);
                rowWidgets.push(row);
                suppressDrop = false;
            });
        };

        rebuild();
        return { group, rebuild };
    }

    // ========================================================================
    // Tab 1: Default Tools
    // ========================================================================
    const toolsPage = new Adw.PreferencesPage();
    const defaultToolsEditor = buildToolRowsGroup(
        'Choose your default tools',
        'Configure any of the 6 wheel slots. Use the dropdown to switch tool type, or click Edit to customize name, icon, shortcuts, and sensitivity.',
        () => config.tools,
        (msg) => {
            previewProfileIndex = null;
            updatePreviewMeta();
            persistConfig(msg);
        }
    );
    toolsPage.add(defaultToolsEditor.group);

    // ========================================================================
    // Tab 2: App Profiles (All 6 Tools per App / Browser Tab!)
    // ========================================================================
    const profilesPage = new Adw.PreferencesPage();

    const addProfileGroup = new Adw.PreferencesGroup({
        title: 'App Profiles',
        description: 'Override all 6 wheel tools automatically when a matching app or browser tab (e.g. Figma) is focused.',
    });

    const addRow = new Adw.ActionRow({
        title: 'Create App Profile',
        subtitle: 'Start from your default tools or a ready-made preset',
    });
    const presetDrop = new Gtk.DropDown({
        model: Gtk.StringList.new(['Copy Default Tools', 'Figma Preset', 'Firefox Preset', 'VS Code Preset']),
        valign: Gtk.Align.CENTER,
    });
    const addBtn = new Gtk.Button({
        label: 'Add',
        valign: Gtk.Align.CENTER,
        css_classes: ['suggested-action'],
    });
    addRow.add_suffix(presetDrop);
    addRow.add_suffix(addBtn);
    addProfileGroup.add(addRow);
    profilesPage.add(addProfileGroup);

    const profileListGroup = new Adw.PreferencesGroup({ title: 'Configured Profiles' });
    profilesPage.add(profileListGroup);

    let selectedProfileIdx = config.app_profiles.length > 0 ? 0 : null;
    const profileMetaGroup = new Adw.PreferencesGroup({ title: 'Selected Profile Settings' });
    profilesPage.add(profileMetaGroup);

    const profileToolsEditor = buildToolRowsGroup(
        'Profile Wheel Tools (All 6 Slots)',
        'Customize any or all 6 tools specifically for this application.',
        () => (selectedProfileIdx !== null && config.app_profiles[selectedProfileIdx]
            ? config.app_profiles[selectedProfileIdx].tools
            : []),
        (msg) => {
            previewProfileIndex = selectedProfileIdx;
            updatePreviewMeta();
            persistConfig(msg);
        }
    );
    profilesPage.add(profileToolsEditor.group);

    const profileListRows = [];
    const profileMetaRows = [];

    function rebuildProfilesUI() {
        for (const r of profileListRows) profileListGroup.remove(r);
        profileListRows.length = 0;
        for (const r of profileMetaRows) profileMetaGroup.remove(r);
        profileMetaRows.length = 0;

        if (config.app_profiles.length === 0) {
            selectedProfileIdx = null;
            const emptyRow = new Adw.ActionRow({
                title: 'No app profiles yet',
                subtitle: 'Add a profile above (for example, Figma, Firefox, GIMP, or VS Code).',
            });
            profileListGroup.add(emptyRow);
            profileListRows.push(emptyRow);
            profileMetaGroup.set_visible(false);
            profileToolsEditor.group.set_visible(false);
            if (viewStack.get_visible_child_name() === 'profiles') {
                previewProfileIndex = null;
                updatePreviewMeta();
            }
            return;
        }

        if (selectedProfileIdx === null || selectedProfileIdx >= config.app_profiles.length) {
            selectedProfileIdx = 0;
        }

        config.app_profiles.forEach((prof, idx) => {
            const isSel = idx === selectedProfileIdx;
            const row = new Adw.ActionRow({
                title: escMarkup(prof.name || prof.app_match || `Profile ${idx + 1}`),
                subtitle: escMarkup(`Matches app/tab containing: "${prof.app_match}"`),
            });
            if (isSel) {
                row.add_prefix(new Gtk.Image({ icon_name: 'object-select-symbolic' }));
            }

            const selectBtn = new Gtk.Button({
                label: isSel ? 'Editing' : 'Edit',
                valign: Gtk.Align.CENTER,
                css_classes: isSel ? ['suggested-action'] : [],
            });
            selectBtn.connect('clicked', () => {
                selectedProfileIdx = idx;
                previewProfileIndex = idx;
                rebuildProfilesUI();
                updatePreviewMeta();
            });

            const delBtn = new Gtk.Button({
                icon_name: 'user-trash-symbolic',
                valign: Gtk.Align.CENTER,
                css_classes: ['flat'],
                tooltip_text: 'Delete profile',
            });
            delBtn.connect('clicked', () => {
                const removedName = prof.name || prof.app_match;
                config.app_profiles.splice(idx, 1);
                if (selectedProfileIdx >= config.app_profiles.length) {
                    selectedProfileIdx = config.app_profiles.length > 0 ? config.app_profiles.length - 1 : null;
                }
                previewProfileIndex = selectedProfileIdx;
                persistConfig(`Deleted profile "${removedName}"`);
                rebuildProfilesUI();
                updatePreviewMeta();
            });

            row.add_suffix(selectBtn);
            row.add_suffix(delBtn);
            row.set_activatable_widget(selectBtn);
            profileListGroup.add(row);
            profileListRows.push(row);
        });

        // Selected profile metadata rows
        const activeProf = config.app_profiles[selectedProfileIdx];
        profileMetaGroup.set_visible(true);
        profileToolsEditor.group.set_visible(true);

        const nameEntry = new Adw.EntryRow({
            title: 'Profile Name',
            text: activeProf.name || '',
            show_apply_button: true,
        });
        nameEntry.connect('apply', () => {
            activeProf.name = nameEntry.text.trim() || activeProf.app_match;
            persistConfig(`Renamed profile to ${activeProf.name}`);
            rebuildProfilesUI();
            updatePreviewMeta();
        });
        profileMetaGroup.add(nameEntry);
        profileMetaRows.push(nameEntry);

        const matchEntry = new Adw.EntryRow({
            title: 'App or Browser Tab Match (case-insensitive substring, e.g. figma, firefox, gimp)',
            text: activeProf.app_match || '',
            show_apply_button: true,
        });
        matchEntry.connect('apply', () => {
            activeProf.app_match = matchEntry.text.trim();
            persistConfig(`Updated match filter to "${activeProf.app_match}"`);
            rebuildProfilesUI();
        });
        profileMetaGroup.add(matchEntry);
        profileMetaRows.push(matchEntry);

        profileToolsEditor.rebuild();
    }

    addBtn.connect('clicked', () => {
        const presetKeys = ['blank', 'figma', 'firefox', 'code'];
        const prof = makeStarterProfile(presetKeys[presetDrop.selected] || 'blank', config.tools);
        config.app_profiles.push(prof);
        selectedProfileIdx = config.app_profiles.length - 1;
        previewProfileIndex = selectedProfileIdx;
        persistConfig(`Added app profile "${prof.name}"`);
        rebuildProfilesUI();
        updatePreviewMeta();
    });

    rebuildProfilesUI();

    // ========================================================================
    // Tab 3: Behavior
    // ========================================================================
    const behaviorPage = new Adw.PreferencesPage();
    const behGroup = new Adw.PreferencesGroup({
        title: 'Knob &amp; Wheel Behavior',
        description: 'Tune how the radial wheel opens, responds to turns, and closes.',
    });

    const initialModeIdx = Math.max(0, MENU_MODES.findIndex((m) => m.id === config.behavior.menu_mode));
    const modeRow = new Adw.ComboRow({
        title: 'Menu Interaction Mode',
        subtitle: escMarkup(MENU_MODES[initialModeIdx].desc),
        model: Gtk.StringList.new(MENU_MODES.map((m) => m.label)),
        selected: initialModeIdx,
    });
    modeRow.connect('notify::selected', () => {
        const picked = MENU_MODES[modeRow.selected];
        config.behavior.menu_mode = picked.id;
        modeRow.subtitle = escMarkup(picked.desc);
        persistConfig(`Menu mode: ${picked.label}`);
    });
    behGroup.add(modeRow);

    const holdRow = new Adw.SpinRow({
        title: 'Hold Delay (ms)',
        subtitle: 'How long to hold the knob before the wheel opens (0 = instant)',
        adjustment: new Gtk.Adjustment({ lower: 0, upper: 800, step_increment: 20, value: config.behavior.hold_threshold_ms }),
    });
    holdRow.connect('notify::value', () => {
        config.behavior.hold_threshold_ms = Math.round(holdRow.value);
        persistConfig(null);
    });
    behGroup.add(holdRow);

    const stepRow = new Adw.SpinRow({
        title: 'Menu Step Threshold',
        subtitle: 'Units required to shift 1 slot (400 avoids press wobble on Dareu Flex 75)',
        adjustment: new Gtk.Adjustment({ lower: 100, upper: 1000, step_increment: 50, value: config.behavior.menu_step_threshold }),
    });
    stepRow.connect('notify::value', () => {
        config.behavior.menu_step_threshold = Math.round(stepRow.value);
        persistConfig(null);
    });
    behGroup.add(stepRow);

    const idleRow = new Adw.SpinRow({
        title: 'Auto-Close Timeout (ms)',
        subtitle: 'Close wheel automatically when left open (0 = never)',
        adjustment: new Gtk.Adjustment({ lower: 0, upper: 15000, step_increment: 500, value: config.behavior.menu_idle_timeout_ms }),
    });
    idleRow.connect('notify::value', () => {
        config.behavior.menu_idle_timeout_ms = Math.round(idleRow.value);
        persistConfig(null);
    });
    behGroup.add(idleRow);

    const openRotRow = new Adw.SwitchRow({
        title: 'Open Immediately on Hold + Rotate',
        subtitle: 'Turning while holding opens the wheel without waiting for Hold Delay',
        active: Boolean(config.behavior.open_on_hold_rotate),
    });
    openRotRow.connect('notify::active', () => {
        config.behavior.open_on_hold_rotate = openRotRow.active;
        persistConfig('Saved behavior');
    });
    behGroup.add(openRotRow);

    const invMenuRow = new Adw.SwitchRow({
        title: 'Invert Menu Rotation',
        active: Boolean(config.behavior.invert_menu_rotation),
    });
    invMenuRow.connect('notify::active', () => {
        config.behavior.invert_menu_rotation = invMenuRow.active;
        persistConfig('Saved behavior');
    });
    behGroup.add(invMenuRow);

    const persistRow = new Adw.SwitchRow({
        title: 'Remember Last Active Tool',
        subtitle: 'Restore your selected tool after reboot or restart',
        active: Boolean(config.behavior.persist_active_tool),
    });
    persistRow.connect('notify::active', () => {
        config.behavior.persist_active_tool = persistRow.active;
        persistConfig('Saved behavior');
    });
    behGroup.add(persistRow);

    behaviorPage.add(behGroup);

    // ========================================================================
    // Assemble ViewStack & Main Layout
    // ========================================================================
    viewStack.add_titled_with_icon(toolsPage, 'tools', 'Default Tools', 'view-grid-symbolic');
    viewStack.add_titled_with_icon(profilesPage, 'profiles', 'App Profiles', 'application-x-executable-symbolic');
    viewStack.add_titled_with_icon(behaviorPage, 'behavior', 'Behavior', 'preferences-system-symbolic');

    viewStack.connect('notify::visible-child-name', () => {
        const page = viewStack.get_visible_child_name();
        if (page === 'profiles' && selectedProfileIdx !== null) {
            previewProfileIndex = selectedProfileIdx;
        } else {
            previewProfileIndex = null;
        }
        updatePreviewMeta();
    });

    const contentBox = new Gtk.Box({ orientation: Gtk.Orientation.VERTICAL, spacing: 0 });
    contentBox.append(previewCard);
    contentBox.append(new Gtk.Separator({ orientation: Gtk.Orientation.HORIZONTAL, margin_top: 8 }));
    viewStack.set_vexpand(true);
    contentBox.append(viewStack);

    toolbarView.add_top_bar(header);
    toolbarView.set_content(contentBox);
    toastOverlay.set_child(toolbarView);
    win.set_content(toastOverlay);

    updatePreviewMeta();
    win.present();
});

app.run(null);

// Linux Wheel Active Window Watcher — KDE Plasma 5 & 6 KWin Script
// Reports the active window's resourceClass and caption (title) to linux-wheel-daemon
// via session D-Bus (dev.linuxwheel.Daemon.ReportActiveApp).

var trackedWindow = null;
var lastClass = null;
var lastTitle = null;

function sendActiveWindow(win) {
    var wmClass = "";
    var title = "";

    if (win) {
        if (win.resourceClass !== undefined && win.resourceClass !== null) {
            wmClass = String(win.resourceClass);
        } else if (win.resourceName !== undefined && win.resourceName !== null) {
            wmClass = String(win.resourceName);
        }
        if (win.caption !== undefined && win.caption !== null) {
            title = String(win.caption);
        }
    }

    if (wmClass === lastClass && title === lastTitle) {
        return;
    }
    lastClass = wmClass;
    lastTitle = title;

    try {
        callDBus(
            "dev.linuxwheel.Daemon",
            "/dev/linuxwheel/Daemon",
            "dev.linuxwheel.Daemon",
            "ReportActiveApp",
            wmClass,
            title
        );
    } catch (_e) {
        // Daemon may not be running yet; ignore safely.
    }
}

function onCaptionChanged() {
    sendActiveWindow(trackedWindow);
}

function attachWindow(win) {
    if (trackedWindow && trackedWindow.captionChanged) {
        try {
            trackedWindow.captionChanged.disconnect(onCaptionChanged);
        } catch (_e) {
            // window may already be closed
        }
    }
    trackedWindow = win || null;
    if (trackedWindow && trackedWindow.captionChanged) {
        try {
            trackedWindow.captionChanged.connect(onCaptionChanged);
        } catch (_e) {
            // ignore
        }
    }
    sendActiveWindow(trackedWindow);
}

// Plasma 6 API
if (workspace.windowActivated) {
    workspace.windowActivated.connect(attachWindow);
    if (workspace.activeWindow) {
        attachWindow(workspace.activeWindow);
    }
// Plasma 5 fallback API
} else if (workspace.clientActivated) {
    workspace.clientActivated.connect(attachWindow);
    if (workspace.activeClient) {
        attachWindow(workspace.activeClient);
    }
}

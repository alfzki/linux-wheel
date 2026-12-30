use crate::config::DeviceConfig;
use evdev::{Device, Key, RelativeAxisType};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

pub struct FoundDevice {
    pub path: PathBuf,
    pub device: Device,
}

/// Auto-discover the radial dial input device by Vendor/Product ID, name substring,
/// and required capabilities (BTN_0 + REL_DIAL).
pub fn find_dial_device(cfg: &DeviceConfig) -> Option<FoundDevice> {
    for (path, device) in evdev::enumerate() {
        let id = device.input_id();

        if let Some(v) = cfg.vendor_id {
            if id.vendor() != v {
                continue;
            }
        }
        if let Some(p) = cfg.product_id {
            if id.product() != p {
                continue;
            }
        }
        if let Some(ref needle) = cfg.name_contains {
            let name = device.name().unwrap_or("");
            if !name.to_lowercase().contains(&needle.to_lowercase()) {
                continue;
            }
        }

        let has_btn0 = device
            .supported_keys()
            .map(|keys| keys.contains(Key::BTN_0))
            .unwrap_or(false);
        let has_rel_dial = device
            .supported_relative_axes()
            .map(|axes| axes.contains(RelativeAxisType::REL_DIAL))
            .unwrap_or(false);

        if has_btn0 && has_rel_dial {
            return Some(FoundDevice { path, device });
        }
    }
    None
}

/// Passively discover sibling keyboard/media-key interfaces on the SAME physical USB device
/// (never grabbed!). Used to detect when Fn is released early on keyboards like Dareu Flex 75
/// (hardware knob falls back to KEY_VOLUMEUP/DOWN/MUTE) or when Esc is pressed to cancel.
pub fn find_companion_watch_devices(
    dial_path: &Path,
    vendor_id: u16,
    product_id: u16,
) -> Vec<FoundDevice> {
    if vendor_id == 0 && product_id == 0 {
        return Vec::new();
    }

    let mut result = Vec::new();
    for (path, device) in evdev::enumerate() {
        if path == dial_path {
            continue;
        }
        let name = device.name().unwrap_or("");
        if name.starts_with("linux-wheel-") {
            continue;
        }
        let id = device.input_id();
        if id.vendor() != vendor_id || id.product() != product_id {
            continue;
        }
        let Some(keys) = device.supported_keys() else {
            continue;
        };
        let has_media_vol = keys.contains(Key::KEY_VOLUMEUP)
            || keys.contains(Key::KEY_VOLUMEDOWN)
            || keys.contains(Key::KEY_MUTE);
        let has_esc = keys.contains(Key::KEY_ESC);

        if has_media_vol || has_esc {
            set_nonblocking(device.as_raw_fd());
            result.push(FoundDevice { path, device });
        }
    }
    result
}

fn set_nonblocking(fd: std::os::unix::io::RawFd) {
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags >= 0 {
            libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
}

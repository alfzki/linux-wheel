use crate::config::DeviceConfig;
use evdev::{Device, Key, RelativeAxisType};
use std::path::PathBuf;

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

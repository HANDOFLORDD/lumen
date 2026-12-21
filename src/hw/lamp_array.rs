//! Universal USB HID LampArray driver (HID Usage Page 0x0059).
//!
//! Supports Windows Dynamic Lighting and any standards-compliant HID LampArray
//! peripheral (keyboards, mice, ARGB controllers, light strips, and motherboards)
//! using standard HID Feature/Output reports without vendor-specific protocols.

use hidapi::{HidApi, HidDevice};
use std::collections::HashSet;

pub const USAGE_PAGE_LIGHTING: u16 = 0x0059;
#[allow(dead_code)]
pub const USAGE_LAMP_ARRAY: u16 = 0x0001;

const REPORT_ATTRIBUTES: u8 = 0x01;
const REPORT_MULTI_UPDATE: u8 = 0x04;
const REPORT_RANGE_UPDATE: u8 = 0x05;
const REPORT_AUTONOMOUS_MODE: u8 = 0x06;

const MULTI_UPDATE_MAX_LAMPS: usize = 8;
const MAX_LAMP_COUNT: usize = 160;
const ERROR_LIMIT: u32 = 12;

pub struct LampArrayDevice {
    pub id: String,
    pub name: String,
    pub vendor: String,
    #[allow(dead_code)]
    pub vid: u16,
    #[allow(dead_code)]
    pub pid: u16,
    pub kind: String,
    pub is_keyboard: bool,
    pub led_count: u32,
    pub detail: String,
    pub connected: bool,
    device: HidDevice,
    last_sent: Option<[u8; 3]>,
    consecutive_errors: u32,
}

impl LampArrayDevice {
    fn read_lamp_count(dev: &HidDevice) -> usize {
        let mut buf = [0u8; 32];
        buf[0] = REPORT_ATTRIBUTES;
        if let Ok(n) = dev.get_feature_report(&mut buf) {
            if n >= 3 {
                let count = u16::from_le_bytes([buf[1], buf[2]]) as usize;
                if (1..=MAX_LAMP_COUNT).contains(&count) {
                    return count;
                }
            }
        }
        // Safe fallback when firmware omits lamp count in report 0x01.
        16
    }

    fn set_autonomous(&self, autonomous: bool) {
        let report = [REPORT_AUTONOMOUS_MODE, u8::from(autonomous)];
        let _ = self.device.send_feature_report(&report);
    }

    /// Stream per-LED colors to this LampArray device.
    /// Uses LampRangeUpdate for solid/single-color frames (1 packet) and
    /// LampMultiUpdate chunks (up to 8 lamps per report) for spatial gradients.
    pub fn send_colors(&mut self, colors: &[[u8; 3]]) -> bool {
        if !self.connected || colors.is_empty() {
            return false;
        }
        let n = (self.led_count as usize).min(MAX_LAMP_COUNT).max(1);

        // Fast path: if all LEDs share the same RGB (or single-LED device), use LampRangeUpdate.
        let first = colors[0];
        let uniform = n == 1 || colors.iter().all(|&c| c == first);
        if uniform {
            if self.last_sent == Some(first) {
                return true;
            }
            let ok = self.send_range(0, (n - 1) as u16, first);
            if ok {
                self.last_sent = Some(first);
                self.consecutive_errors = 0;
            } else {
                self.record_error();
            }
            return ok;
        }

        self.last_sent = None;
        let mut all_ok = true;
        let mut start = 0usize;
        while start < n {
            let chunk = (n - start).min(MULTI_UPDATE_MAX_LAMPS);
            let is_last = start + chunk >= n;
            let mut pkt = [0u8; 51];
            pkt[0] = REPORT_MULTI_UPDATE;
            pkt[1] = chunk as u8;
            pkt[2] = if is_last { 0x01 } else { 0x00 }; // UpdateComplete flag
            for i in 0..chunk {
                let lamp_id = (start + i) as u16;
                let id_off = 3 + i * 2;
                pkt[id_off] = (lamp_id & 0xFF) as u8;
                pkt[id_off + 1] = (lamp_id >> 8) as u8;

                let src_idx = ((start + i) * colors.len()) / n;
                let [r, g, b] = colors[src_idx.min(colors.len() - 1)];
                let col_off = 19 + i * 4;
                pkt[col_off] = r;
                pkt[col_off + 1] = g;
                pkt[col_off + 2] = b;
                pkt[col_off + 3] = 0xFF; // Intensity
            }
            if self.device.send_feature_report(&pkt).is_err() && self.device.write(&pkt).is_err() {
                all_ok = false;
                break;
            }
            start += chunk;
        }

        if all_ok {
            self.consecutive_errors = 0;
        } else {
            self.record_error();
        }
        all_ok
    }

    fn send_range(&self, start_id: u16, end_id: u16, rgb: [u8; 3]) -> bool {
        let mut pkt = [0u8; 10];
        pkt[0] = REPORT_RANGE_UPDATE;
        pkt[1] = 0x01; // UpdateComplete
        pkt[2] = (start_id & 0xFF) as u8;
        pkt[3] = (start_id >> 8) as u8;
        pkt[4] = (end_id & 0xFF) as u8;
        pkt[5] = (end_id >> 8) as u8;
        pkt[6] = rgb[0];
        pkt[7] = rgb[1];
        pkt[8] = rgb[2];
        pkt[9] = 0xFF; // Intensity
        self.device.send_feature_report(&pkt).is_ok() || self.device.write(&pkt).is_ok()
    }

    pub fn send_blackout(&mut self) {
        if self.connected {
            let n = (self.led_count as usize).min(MAX_LAMP_COUNT).max(1);
            let _ = self.send_range(0, (n - 1) as u16, [0, 0, 0]);
            self.set_autonomous(true);
            self.last_sent = Some([0, 0, 0]);
        }
    }

    fn record_error(&mut self) {
        self.consecutive_errors = self.consecutive_errors.saturating_add(1);
        if self.consecutive_errors >= ERROR_LIMIT {
            self.connected = false;
        }
    }
}

impl Drop for LampArrayDevice {
    fn drop(&mut self) {
        if self.connected {
            self.set_autonomous(true);
        }
    }
}

/// Discover all USB HID LampArray (Usage Page 0x0059) devices not already claimed.
pub fn discover(api: &HidApi, claimed_vid_pid: &mut HashSet<(u16, u16)>) -> Vec<LampArrayDevice> {
    let mut found = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();

    for info in api.device_list() {
        if info.usage_page() != USAGE_PAGE_LIGHTING {
            continue;
        }
        let vid = info.vendor_id();
        let pid = info.product_id();
        if claimed_vid_pid.contains(&(vid, pid)) {
            continue;
        }
        let path_key = info.path().to_string_lossy().into_owned();
        if !seen_paths.insert(path_key) {
            continue;
        }

        let Ok(dev) = info.open_device(api) else {
            continue;
        };

        let lamp_count = LampArrayDevice::read_lamp_count(&dev);
        let raw_name = info
            .product_string()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("HID LampArray Device")
            .to_string();
        let vendor = info
            .manufacturer_string()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("HID LampArray")
            .to_string();

        let lower = raw_name.to_ascii_lowercase();
        let is_keyboard = lower.contains("keyboard")
            || lower.contains("keychron")
            || lower.contains("wooting")
            || lower.contains("huntsman")
            || lower.contains("blackwidow")
            || lower.contains("apex")
            || lower.contains("k70")
            || lower.contains("k100")
            || lower.contains("g915")
            || lower.contains("g815");
        let kind = if is_keyboard {
            "keyboard"
        } else if lower.contains("mouse")
            || lower.contains("viper")
            || lower.contains("deathadder")
            || lower.contains("basilisk")
            || lower.contains("g502")
            || lower.contains("aerox")
            || lower.contains("rival")
        {
            "mouse"
        } else if lower.contains("headset") || lower.contains("kraken") || lower.contains("g733") {
            "peripheral"
        } else {
            "controller"
        }
        .to_string();

        let dev_obj = LampArrayDevice {
            id: format!("lamparray:{vid:04x}:{pid:04x}:{}", found.len()),
            name: raw_name,
            vendor,
            vid,
            pid,
            kind,
            is_keyboard,
            led_count: lamp_count as u32,
            detail: format!("HID LampArray {vid:04X}:{pid:04X} · {lamp_count} LEDs"),
            connected: true,
            device: dev,
            last_sent: None,
            consecutive_errors: 0,
        };
        dev_obj.set_autonomous(false);
        claimed_vid_pid.insert((vid, pid));
        found.push(dev_obj);
    }

    found
}

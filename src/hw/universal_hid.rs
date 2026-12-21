//! Universal native Rust USB HID RGB drivers for major PC & peripheral ecosystems.
//!
//! Covers:
//! - MSI Mystic Light (VID 0x1462)
//! - Gigabyte / AORUS RGB Fusion 2.0 (VID 0x048D: ITE 5702/8297/5711)
//! - ASRock Polychrome USB (VID 0x26CE: 0x01A2)
//! - Corsair iCUE Hubs & Controllers (VID 0x1B1C: Lighting Node, Commander PRO/CORE)
//! - Lian Li Uni Fan / Strimer / L-Connect (VID 0x0CF2)
//! - NZXT Hue 2 / Smart Device V2 / RGB & Fan Controller / Kraken (VID 0x1E71)
//! - Razer Chroma USB HID (VID 0x1532: 90-byte protocol + XOR checksum)
//! - Logitech G Lightsync HID++ 2.0 (VID 0x046D: Feature 0x8070 / 0x8071)
//! - SteelSeries Prism (VID 0x1038)
//! - Cooler Master ARGB Controllers (VID 0x2516)
//! - Wooting HE Keyboards (VID 0x31E3)
//! - QMK OpenRGB Firmware Keyboards (Usage Page 0xFF60 / Usage 0x61)

use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::collections::HashSet;

const ERROR_LIMIT: u32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HidProtocol {
    MsiMysticLight,
    GigabyteRgbFusion,
    AsrockPolychrome,
    CorsairNode,
    LianLiUni,
    NzxtHue2,
    RazerChroma { tx_id: u8 },
    LogitechHidpp { feature_idx: u8, dev_idx: u8 },
    SteelSeriesPrism,
    CoolerMasterArgb,
    WootingDirect,
    QmkOpenRgb,
}

pub struct UniversalHidDevice {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub kind: String,
    pub is_keyboard: bool,
    #[allow(dead_code)]
    pub vid: u16,
    #[allow(dead_code)]
    pub pid: u16,
    pub led_count: u32,
    pub detail: String,
    pub connected: bool,
    device: HidDevice,
    protocol: HidProtocol,
    last_sent: Option<[u8; 3]>,
    consecutive_errors: u32,
}

impl UniversalHidDevice {
    pub fn send_colors(&mut self, colors: &[[u8; 3]]) -> bool {
        if !self.connected || colors.is_empty() {
            return false;
        }
        let avg = average_rgb(colors);
        let ok = match self.protocol {
            HidProtocol::MsiMysticLight => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_msi(avg)
            }
            HidProtocol::GigabyteRgbFusion => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_gigabyte(avg)
            }
            HidProtocol::AsrockPolychrome => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_asrock(avg)
            }
            HidProtocol::CorsairNode => self.send_corsair_node(colors),
            HidProtocol::LianLiUni => self.send_lian_li(colors),
            HidProtocol::NzxtHue2 => self.send_nzxt_hue2(colors),
            HidProtocol::RazerChroma { tx_id } => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_razer_chroma(tx_id, avg)
            }
            HidProtocol::LogitechHidpp {
                feature_idx,
                dev_idx,
            } => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_logitech_hidpp(dev_idx, feature_idx, avg)
            }
            HidProtocol::SteelSeriesPrism => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_steelseries(avg)
            }
            HidProtocol::CoolerMasterArgb => self.send_coolermaster(colors),
            HidProtocol::WootingDirect => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_wooting(avg)
            }
            HidProtocol::QmkOpenRgb => self.send_qmk_openrgb(colors),
        };

        if ok {
            self.last_sent = Some(avg);
            self.consecutive_errors = 0;
        } else {
            self.consecutive_errors = self.consecutive_errors.saturating_add(1);
            if self.consecutive_errors >= ERROR_LIMIT {
                self.connected = false;
            }
        }
        ok
    }

    pub fn send_blackout(&mut self) {
        if self.connected {
            self.last_sent = None;
            let _ = self.send_colors(&[[0, 0, 0]]);
        }
    }

    // --- MSI Mystic Light (185-byte Feature Report 0x52) -------------------
    fn send_msi(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 185];
        pkt[0] = 0x52; // Report ID
        // Set all mainboard/JRGB/JRAINBOW zone slots to static direct color.
        let zone_offsets = [1usize, 11, 21, 31, 41, 51, 61, 71, 81, 91, 101, 111];
        for &off in &zone_offsets {
            if off + 9 < pkt.len() {
                pkt[off] = 0x01; // Static effect
                pkt[off + 1] = r;
                pkt[off + 2] = g;
                pkt[off + 3] = b;
                pkt[off + 4] = 0x28; // Brightness max
                pkt[off + 5] = r;
                pkt[off + 6] = g;
                pkt[off + 7] = b;
                pkt[off + 8] = 0x80; // Sync flag
            }
        }
        if self.device.send_feature_report(&pkt).is_ok() {
            return true;
        }
        // Compact 72-byte Mystic Light fallback.
        let mut small = [0u8; 72];
        small[0] = 0x52;
        small[1] = 0x01;
        small[2] = r;
        small[3] = g;
        small[4] = b;
        small[5] = 0x28;
        self.device.send_feature_report(&small).is_ok() || self.device.write(&small).is_ok()
    }

    // --- Gigabyte / AORUS RGB Fusion 2.0 (ITE 8297/5702 64-byte Feature) ---
    fn send_gigabyte(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut any_ok = false;
        // Write zones 0x20..=0x27 (motherboard + D_LED1/D_LED2 headers), then apply 0x28.
        for zone in 0x20u8..=0x27u8 {
            let mut pkt = [0u8; 64];
            pkt[0] = 0xCC; // Report ID
            pkt[1] = zone;
            pkt[2] = 0x01 << (zone - 0x20);
            pkt[11] = 0x01; // Static
            pkt[12] = 0x64; // Max brightness
            pkt[14] = b;
            pkt[15] = g;
            pkt[16] = r;
            if self.device.send_feature_report(&pkt).is_ok() {
                any_ok = true;
            }
        }
        let mut apply = [0u8; 64];
        apply[0] = 0xCC;
        apply[1] = 0x28;
        apply[2] = 0xFF;
        let _ = self.device.send_feature_report(&apply);
        any_ok
    }

    // --- ASRock Polychrome USB (VID 0x26CE PID 0x01A2) ---------------------
    fn send_asrock(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 65];
        pkt[0] = 0x00;
        pkt[1] = 0x10; // Set zone command
        pkt[2] = 0x00;
        pkt[3] = 0x00; // All-zone broadcast
        pkt[4] = 0x01; // Static mode
        pkt[5] = r;
        pkt[6] = g;
        pkt[7] = b;
        pkt[8] = 0x00;
        pkt[9] = 0xFF; // All zones mask
        self.device.write(&pkt).is_ok() || self.device.send_feature_report(&pkt).is_ok()
    }

    // --- Corsair Lighting Node / Commander PRO (65-byte Output Reports) ----
    fn send_corsair_node(&self, colors: &[[u8; 3]]) -> bool {
        let n = (self.led_count as usize).min(50).max(1);
        let mut any_ok = false;
        for ch in 0u8..2u8 {
            // Send R, G, B channel packets (0x32), then commit (0x33).
            for (color_ch, comp) in [(0u8, 0usize), (1u8, 1usize), (2u8, 2usize)] {
                let mut pkt = [0u8; 65];
                pkt[0] = 0x00;
                pkt[1] = 0x32; // Write LED values
                pkt[2] = ch;
                pkt[3] = 0x00; // Start LED
                pkt[4] = n as u8;
                pkt[5] = color_ch;
                for i in 0..n {
                    let src = (i * colors.len()) / n;
                    pkt[6 + i] = colors[src.min(colors.len() - 1)][comp];
                }
                if self.device.write(&pkt).is_ok() {
                    any_ok = true;
                }
            }
            let mut commit = [0u8; 65];
            commit[0] = 0x00;
            commit[1] = 0x33;
            commit[2] = 0xFF;
            let _ = self.device.write(&commit);
        }
        any_ok
    }

    // --- Lian Li Uni Fan / Strimer (Report ID 0xE0) ------------------------
    fn send_lian_li(&self, colors: &[[u8; 3]]) -> bool {
        let n = (self.led_count as usize).min(48).max(1);
        let mut any_ok = false;
        for ch in 0u8..4u8 {
            let mut pkt = [0u8; 353];
            pkt[0] = 0xE0;
            pkt[1] = 0x30 + ch;
            for i in 0..n {
                let src = (i * colors.len()) / n;
                let [r, g, b] = colors[src.min(colors.len() - 1)];
                // Lian Li controllers expect RBG ordering.
                let off = 2 + i * 3;
                if off + 2 < pkt.len() {
                    pkt[off] = r;
                    pkt[off + 1] = b;
                    pkt[off + 2] = g;
                }
            }
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
            // Commit channel frame.
            let mut commit = [0u8; 65];
            commit[0] = 0xE0;
            commit[1] = 0x10 + ch;
            commit[2] = 0x01; // Direct mode
            commit[3] = 0x00;
            commit[4] = 0x00;
            commit[5] = 0x04; // Full brightness
            let _ = self.device.write(&commit);
        }
        any_ok
    }

    // --- NZXT Hue 2 / Smart Device V2 / RGB Controller (65-byte Output) ----
    fn send_nzxt_hue2(&self, colors: &[[u8; 3]]) -> bool {
        let n = (self.led_count as usize).min(20).max(1);
        let mut any_ok = false;
        for ch in 0u8..4u8 {
            let mut pkt = [0u8; 65];
            pkt[0] = 0x22; // Direct per-LED command
            pkt[1] = 0x10;
            pkt[2] = 1u8 << ch; // Channel bitmask
            pkt[3] = 0x00;
            for i in 0..n {
                let src = (i * colors.len()) / n;
                let [r, g, b] = colors[src.min(colors.len() - 1)];
                let off = 4 + i * 3;
                if off + 2 < pkt.len() {
                    // NZXT Hue 2 uses GRB ordering.
                    pkt[off] = g;
                    pkt[off + 1] = r;
                    pkt[off + 2] = b;
                }
            }
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
            let mut apply = [0u8; 65];
            apply[0] = 0x22;
            apply[1] = 0xA0;
            apply[2] = 1u8 << ch;
            apply[3] = 0x00;
            apply[4] = 0x01;
            apply[7] = 0x28;
            apply[10] = 0x80;
            apply[12] = 0x32;
            apply[15] = 0x01;
            let _ = self.device.write(&apply);
        }
        any_ok
    }

    // --- Razer Chroma (91-byte Feature Report 0x00 + XOR checksum) ---------
    fn send_razer_chroma(&self, tx_id: u8, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 91];
        pkt[0] = 0x00; // HID report ID
        pkt[1] = 0x00; // Status: new command
        pkt[2] = tx_id;
        pkt[3] = 0x00; // Remaining packets high
        pkt[4] = 0x00; // Remaining packets low
        pkt[5] = 0x00; // Protocol type
        pkt[6] = 0x09; // Data size
        pkt[7] = 0x0F; // Command class: Extended Matrix / Chroma
        pkt[8] = 0x02; // Command ID: Set Extended Matrix Effect
        pkt[9] = 0x00; // VARSTORE (volatile RAM — zero flash wear!)
        pkt[10] = 0x00; // LED ID: Zero / All
        pkt[11] = 0x01; // Effect ID: Static
        pkt[12] = 0x00;
        pkt[13] = 0x00;
        pkt[14] = 0x01; // Number of colors
        pkt[15] = r;
        pkt[16] = g;
        pkt[17] = b;

        // XOR checksum across protocol bytes [3..89] placed at pkt[89].
        let mut crc = 0u8;
        for &byte in &pkt[3..89] {
            crc ^= byte;
        }
        pkt[89] = crc;
        self.device.send_feature_report(&pkt).is_ok()
    }

    // --- Logitech G Lightsync HID++ 2.0 (Feature 0x8070 / 0x8071) ----------
    fn send_logitech_hidpp(&self, dev_idx: u8, feature_idx: u8, [r, g, b]: [u8; 3]) -> bool {
        let mut any_ok = false;
        for zone in 0u8..2u8 {
            let mut pkt = [0u8; 20];
            pkt[0] = 0x11; // Long HID++ 2.0 report
            pkt[1] = dev_idx;
            pkt[2] = feature_idx;
            pkt[3] = 0x1A; // Function 1 (setLedEffect) | software ID 0x0A
            pkt[4] = zone;
            pkt[5] = 0x01; // Fixed static color
            pkt[6] = r;
            pkt[7] = g;
            pkt[8] = b;
            pkt[16] = 0x01; // Volatile (do not write flash)
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        any_ok
    }

    // --- SteelSeries Prism (65-byte Output/Feature Report) -----------------
    fn send_steelseries(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 65];
        pkt[0] = 0x00;
        pkt[1] = 0x21; // Direct color zone command
        pkt[2] = 0xFF; // All zones
        pkt[3] = r;
        pkt[4] = g;
        pkt[5] = b;
        self.device.send_feature_report(&pkt).is_ok() || self.device.write(&pkt).is_ok()
    }

    // --- Cooler Master ARGB Controller (65-byte Output Report) -------------
    fn send_coolermaster(&self, colors: &[[u8; 3]]) -> bool {
        let [r, g, b] = average_rgb(colors);
        let mut pkt = [0u8; 65];
        pkt[0] = 0x00;
        pkt[1] = 0x80;
        pkt[2] = 0x0B;
        pkt[3] = 0x02;
        pkt[4] = r;
        pkt[5] = g;
        pkt[6] = b;
        self.device.write(&pkt).is_ok()
    }

    // --- Wooting Direct RGB (Report 0xD0 / 0x1E) ---------------------------
    fn send_wooting(&self, [r, g, b]: [u8; 3]) -> bool {
        // Wooting single-key / global direct RGB feature report.
        let r5 = (r >> 3) as u16;
        let g6 = (g >> 2) as u16;
        let b5 = (b >> 3) as u16;
        let rgb565 = (r5 << 11) | (g6 << 5) | b5;
        let lo = (rgb565 & 0xFF) as u8;
        let hi = (rgb565 >> 8) as u8;

        let mut any_ok = false;
        for part in 0u8..4u8 {
            let mut pkt = [0u8; 129];
            pkt[0] = 0x00;
            pkt[1] = 0xD0;
            pkt[2] = 0xDA;
            pkt[3] = 0x0B; // Raw color part
            pkt[4] = part;
            let mut i = 5usize;
            while i + 1 < pkt.len() {
                pkt[i] = lo;
                pkt[i + 1] = hi;
                i += 2;
            }
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        any_ok
    }

    // --- QMK OpenRGB Firmware Keyboards (Usage Page 0xFF60 / Usage 0x61) ---
    fn send_qmk_openrgb(&self, colors: &[[u8; 3]]) -> bool {
        let [r, g, b] = average_rgb(colors);
        let (h, s, v) = rgb_to_hsv(r, g, b);
        let mut pkt = [0u8; 65];
        pkt[0] = 0x00;
        pkt[1] = 0x06; // OPENRGB_DIRECT_MODE_SET_LEDS / SET_COLOR
        pkt[2] = 0x01; // Static / Direct
        pkt[3] = h;
        pkt[4] = s;
        pkt[5] = v;
        self.device.write(&pkt).is_ok()
    }
}

fn average_rgb(colors: &[[u8; 3]]) -> [u8; 3] {
    if colors.is_empty() {
        return [0, 0, 0];
    }
    let (mut r, mut g, mut b) = (0u64, 0u64, 0u64);
    for &[cr, cg, cb] in colors {
        r += cr as u64;
        g += cg as u64;
        b += cb as u64;
    }
    let n = colors.len() as u64;
    [(r / n) as u8, (g / n) as u8, (b / n) as u8]
}

fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let h = if delta <= 1e-6 {
        0.0
    } else if (max - rf).abs() < 1e-6 {
        60.0 * (((gf - bf) / delta).rem_euclid(6.0))
    } else if (max - gf).abs() < 1e-6 {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    let s = if max <= 1e-6 { 0.0 } else { delta / max };
    (
        ((h / 360.0) * 255.0).round().clamp(0.0, 255.0) as u8,
        (s * 255.0).round().clamp(0.0, 255.0) as u8,
        (max * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// Probe a Logitech HID++ 2.0 device for Feature 0x8071 or 0x8070 (RGB Effects).
fn probe_logitech_rgb_feature(dev: &HidDevice) -> Option<(u8, u8)> {
    let _ = dev.set_blocking_mode(true);
    for dev_idx in [0xFFu8, 0x01u8] {
        for feature_id in [0x8071u16, 0x8070u16] {
            let mut req = [0u8; 20];
            req[0] = 0x11;
            req[1] = dev_idx;
            req[2] = 0x00; // Root feature IRoot
            req[3] = 0x0A; // getFeature | swId 0xA
            req[4] = (feature_id >> 8) as u8;
            req[5] = (feature_id & 0xFF) as u8;
            if dev.write(&req).is_err() {
                continue;
            }
            let mut resp = [0u8; 20];
            if let Ok(n) = dev.read_timeout(&mut resp, 80) {
                if n >= 5 && resp[2] == 0x00 && resp[4] != 0x00 {
                    return Some((dev_idx, resp[4]));
                }
            }
        }
    }
    None
}

fn product_or(info: &DeviceInfo, fallback: &str) -> String {
    info.product_string()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

fn classify_device(info: &DeviceInfo) -> Option<(&'static str, &'static str, bool, u32, HidProtocol)> {
    let vid = info.vendor_id();
    let pid = info.product_id();
    let up = info.usage_page();
    let usage = info.usage();
    let iface = info.interface_number();

    match vid {
        // MSI Mystic Light motherboards
        0x1462 if matches!(pid, 0x7B00..=0x7FFF | 0x3FA4 | 0x4459) => {
            Some(("MSI", "motherboard", false, 32, HidProtocol::MsiMysticLight))
        }
        // Gigabyte / AORUS RGB Fusion 2.0 (ITE controllers)
        0x048D if matches!(pid, 0x5702 | 0x8297 | 0x5711 | 0x5701) => Some((
            "Gigabyte",
            "motherboard",
            false,
            32,
            HidProtocol::GigabyteRgbFusion,
        )),
        // ASRock Polychrome USB
        0x26CE if pid == 0x01A2 => Some((
            "ASRock",
            "motherboard",
            false,
            24,
            HidProtocol::AsrockPolychrome,
        )),
        // Corsair Lighting Node PRO/CORE & Commander PRO/CORE
        0x1B1C if matches!(pid, 0x0C0B | 0x0C10 | 0x0C1A | 0x0C1C | 0x0C1E | 0x0C23 | 0x0C2A | 0x0C32) => {
            Some(("Corsair", "controller", false, 36, HidProtocol::CorsairNode))
        }
        // Lian Li Uni Fan / Strimer / L-Connect controllers
        0x0CF2 if matches!(pid, 0x7750 | 0xA100..=0xA10A) => {
            Some(("Lian Li", "controller", false, 32, HidProtocol::LianLiUni))
        }
        // NZXT Hue 2 / Smart Device V2 / RGB & Fan Controller / Kraken
        0x1E71 if matches!(pid, 0x2001..=0x2025 | 0x3008 | 0x300C) => {
            Some(("NZXT", "controller", false, 20, HidProtocol::NzxtHue2))
        }
        // Razer Chroma controllers & peripherals (skip known non-RGB ultralight mice/dongles/audio)
        0x1532
            if (up >= 0xFF00 || (iface == 0 && up == 0x0001))
                && !matches!(
                    pid,
                    0x00A5 | 0x00A6 | 0x00B2 | 0x00B6 | 0x00B7 | 0x00C0 | 0x00C1 | 0x0306
                ) =>
        {
            let (kind, is_kb, tx_id, leds) = match pid {
                0x0F1F => ("controller", false, 0x3F, 40), // Razer Chroma ARGB Controller
                0x0220..=0x02B0 => ("keyboard", true, 0x1F, 84),
                0x0050..=0x00C5 => ("mouse", false, 0x1F, 4),
                _ => ("peripheral", false, 0x3F, 12),
            };
            Some(("Razer", kind, is_kb, leds, HidProtocol::RazerChroma { tx_id }))
        }
        // Logitech G Lightsync (HID++ 2.0 vendor collection 0xFF00 / 0xFF43)
        0x046D if (up == 0xFF00 || up == 0xFF43) && matches!(pid, 0xC080..=0xC09F | 0xC330..=0xC34F | 0xC539..=0xC54D | 0x0A78..=0x0AC0) => {
            let is_kb = matches!(pid, 0xC330..=0xC34F);
            let kind = if is_kb {
                "keyboard"
            } else if matches!(pid, 0xC080..=0xC09F) {
                "mouse"
            } else {
                "peripheral"
            };
            Some((
                "Logitech G",
                kind,
                is_kb,
                if is_kb { 84 } else { 4 },
                HidProtocol::LogitechHidpp {
                    feature_idx: 0,
                    dev_idx: 0xFF,
                },
            ))
        }
        // SteelSeries Prism (vendor page >= 0xFF00, interface 1+)
        0x1038 if up >= 0xFF00 && iface >= 1 => {
            let is_kb = matches!(pid, 0x1600..=0x1650);
            let kind = if is_kb { "keyboard" } else { "peripheral" };
            Some(("SteelSeries", kind, is_kb, if is_kb { 84 } else { 8 }, HidProtocol::SteelSeriesPrism))
        }
        // Cooler Master ARGB controllers
        0x2516 if matches!(pid, 0x0051 | 0x0109 | 0x0129 | 0x0145 | 0x0173) => {
            Some(("Cooler Master", "controller", false, 24, HidProtocol::CoolerMasterArgb))
        }
        // Wooting HE Keyboards
        0x31E3 if up >= 0xFF00 && matches!(pid, 0x1100..=0x1400) => {
            Some(("Wooting", "keyboard", true, 68, HidProtocol::WootingDirect))
        }
        // QMK OpenRGB Firmware Keyboards (standard QMK raw HID 0xFF60 / 0x61)
        _ if up == 0xFF60 && usage == 0x0061 => {
            Some(("QMK", "keyboard", true, 68, HidProtocol::QmkOpenRgb))
        }
        _ => None,
    }
}

/// Auto-discover all supported major-brand USB HID RGB controllers & peripherals.
pub fn discover(api: &HidApi, claimed_vid_pid: &mut HashSet<(u16, u16)>) -> Vec<UniversalHidDevice> {
    let mut devices = Vec::new();

    for info in api.device_list() {
        let vid = info.vendor_id();
        let pid = info.product_id();
        if claimed_vid_pid.contains(&(vid, pid)) {
            continue;
        }
        let Some((vendor, kind, is_keyboard, led_count, mut protocol)) = classify_device(info) else {
            continue;
        };

        let Ok(dev) = info.open_device(api) else {
            continue;
        };

        // Logitech HID++ 2.0 requires live feature index discovery (0x8071 / 0x8070);
        // skip non-RGB Logitech devices (like standard receivers or mice without RGB).
        if matches!(protocol, HidProtocol::LogitechHidpp { .. }) {
            let Some((dev_idx, feature_idx)) = probe_logitech_rgb_feature(&dev) else {
                continue;
            };
            protocol = HidProtocol::LogitechHidpp {
                feature_idx,
                dev_idx,
            };
        }

        // Razer non-RGB mice/dongles can safely be filtered by checking product string
        // if it clearly indicates a non-RGB receiver or dongle.
        let name = product_or(info, &format!("{vendor} RGB Device"));
        let lower = name.to_ascii_lowercase();
        if lower.contains("hyperpolling") || lower.contains("receiver") || lower.contains("dongle") {
            if !lower.contains("dock") && !lower.contains("chroma") {
                continue;
            }
        }

        claimed_vid_pid.insert((vid, pid));
        devices.push(UniversalHidDevice {
            id: format!("hid:{vid:04x}:{pid:04x}:{}", devices.len()),
            name,
            vendor: vendor.to_string(),
            kind: kind.to_string(),
            is_keyboard,
            vid,
            pid,
            led_count,
            detail: format!("USB HID {vid:04X}:{pid:04X} · {vendor}"),
            connected: true,
            device: dev,
            protocol,
            last_sent: None,
            consecutive_errors: 0,
        });
    }

    devices
}

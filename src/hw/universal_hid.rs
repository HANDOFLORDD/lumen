//! Universal native Rust USB HID RGB drivers for 700+ PC & peripheral devices.
//!
//! Powered by the verified `catalog` hardware table plus dynamic protocol probing
//! for Logitech HID++ 2.0 and QMK OpenRGB keyboards. Covers motherboards, ARGB
//! hubs, AIO coolers, fan controllers, keyboards, mice, headsets, and mousemats
//! across 21 major hardware ecosystems with zero telemetry and zero vendor bloat.

use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::collections::HashSet;

use super::catalog::{self, CatalogProto};
use super::ene_ram::crc8_smbus;

const ERROR_LIMIT: u32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsiVariant {
    Report185,
    Report162,
    Report112,
    Report761,
    Fallback72,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HidProtocol {
    MsiMysticLight { variant: MsiVariant },
    GigabyteRgbFusion,
    AsrockPolychrome,
    CorsairNode { channels: u8 },
    CorsairCommanderCore,
    CorsairPeripheralV1,
    CorsairBragi,
    LianLi { channels: u8, sl_inf: bool },
    NzxtHue2 { channels: u8 },
    RazerExtended { tx_id: u8, per_led: bool },
    RazerStandard { tx_id: u8 },
    RazerArgbController,
    LogitechHidpp { feature_idx: u8, dev_idx: u8 },
    LogitechG203L,
    LogitechG213,
    SteelSeriesPrism,
    SteelSeriesRival3,
    SteelSeriesQck,
    ThermaltakeRiing { ports: u8 },
    CoolerMasterArgb,
    CoolerMasterSmallArgb,
    AmdWraithPrism,
    NollieArgb { channels: u8 },
    SrgbmodsPico { channels: u8 },
    SkydimoHid,
    EkLoopConnect,
    HyperXDirect,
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
            HidProtocol::MsiMysticLight { variant } => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_msi(variant, avg)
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
            HidProtocol::CorsairNode { channels } => self.send_corsair_node(channels, colors),
            HidProtocol::CorsairCommanderCore => self.send_corsair_commander_core(colors),
            HidProtocol::CorsairPeripheralV1 => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_corsair_peripheral_v1(avg)
            }
            HidProtocol::CorsairBragi => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_corsair_bragi(avg)
            }
            HidProtocol::LianLi { channels, .. } => self.send_lian_li(channels, colors),
            HidProtocol::NzxtHue2 { channels } => self.send_nzxt_hue2(channels, colors),
            HidProtocol::RazerExtended { tx_id, per_led } => {
                if per_led && colors.len() > 1 {
                    self.send_razer_extended_matrix(tx_id, colors)
                        || self.send_razer_extended_static(tx_id, avg)
                } else {
                    if self.last_sent == Some(avg) {
                        return true;
                    }
                    self.send_razer_extended_static(tx_id, avg)
                }
            }
            HidProtocol::RazerStandard { tx_id } => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_razer_standard_static(tx_id, avg)
            }
            HidProtocol::RazerArgbController => self.send_razer_argb(colors),
            HidProtocol::LogitechHidpp {
                feature_idx,
                dev_idx,
            } => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_logitech_hidpp(dev_idx, feature_idx, avg)
            }
            HidProtocol::LogitechG203L => self.send_logitech_g203l(colors),
            HidProtocol::LogitechG213 => self.send_logitech_g213(colors),
            HidProtocol::SteelSeriesPrism => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_steelseries_prism(avg)
            }
            HidProtocol::SteelSeriesRival3 => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_steelseries_rival3(avg)
            }
            HidProtocol::SteelSeriesQck => self.send_steelseries_qck(colors),
            HidProtocol::ThermaltakeRiing { ports } => self.send_thermaltake_riing(ports, colors),
            HidProtocol::CoolerMasterArgb => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_coolermaster_argb(avg)
            }
            HidProtocol::CoolerMasterSmallArgb => self.send_coolermaster_small_argb(colors),
            HidProtocol::AmdWraithPrism => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_amd_wraith_prism(avg)
            }
            HidProtocol::NollieArgb { channels } => self.send_nollie(channels, colors),
            HidProtocol::SrgbmodsPico { channels } => self.send_srgbmods_pico(channels, colors),
            HidProtocol::SkydimoHid => self.send_skydimo(colors),
            HidProtocol::EkLoopConnect => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_ek_loop(avg)
            }
            HidProtocol::HyperXDirect => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_hyperx(avg)
            }
            HidProtocol::WootingDirect => self.send_wooting(colors),
            HidProtocol::QmkOpenRgb => {
                if self.last_sent == Some(avg) {
                    return true;
                }
                self.send_qmk_openrgb(avg)
            }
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

    // --- MSI Mystic Light (112 / 162 / 185 / 761 / 72-byte Feature Reports) ---
    fn send_msi(&self, variant: MsiVariant, [r, g, b]: [u8; 3]) -> bool {
        match variant {
            MsiVariant::Report185 | MsiVariant::Report162 | MsiVariant::Report112 => {
                let len = match variant {
                    MsiVariant::Report185 => 185,
                    MsiVariant::Report162 => 162,
                    _ => 112,
                };
                let mut pkt = vec![0u8; len];
                pkt[0] = 0x52;
                // Read-modify-write preserves board header/metadata fields cleanly.
                let _ = self.device.get_feature_report(&mut pkt);
                pkt[0] = 0x52;
                let mut off = 1usize;
                while off + 9 < len.min(121) {
                    pkt[off] = 0x01; // Static
                    pkt[off + 1] = r;
                    pkt[off + 2] = g;
                    pkt[off + 3] = b;
                    pkt[off + 4] = 0x28; // Max brightness
                    pkt[off + 5] = r;
                    pkt[off + 6] = g;
                    pkt[off + 7] = b;
                    pkt[off + 8] = 0x80; // Use custom color / sync
                    off += 10;
                }
                self.device.send_feature_report(&pkt).is_ok()
            }
            MsiVariant::Report761 => {
                // Modern AM5/X870/B850/Z890 MSI Mystic Light 761-byte feature report (0x51).
                let mut pkt = vec![0u8; 761];
                pkt[0] = 0x51;
                let _ = self.device.get_feature_report(&mut pkt);
                pkt[0] = 0x51;
                // Patch zone records (each zone starts with zone id + mode=0x01 + RGB).
                for base in (1usize..720).step_by(32) {
                    if pkt[base] != 0 {
                        pkt[base + 1] = 0x01;
                        pkt[base + 2] = r;
                        pkt[base + 3] = g;
                        pkt[base + 4] = b;
                        pkt[base + 5] = 0x64;
                    }
                }
                self.device.send_feature_report(&pkt).is_ok()
            }
            MsiVariant::Fallback72 => {
                let mut small = [0u8; 72];
                small[0] = 0x52;
                small[1] = 0x01;
                small[2] = r;
                small[3] = g;
                small[4] = b;
                small[5] = 0x28;
                self.device.send_feature_report(&small).is_ok() || self.device.write(&small).is_ok()
            }
        }
    }

    // --- Gigabyte / AORUS RGB Fusion 2.0 (ITE 8297/8950/5702/5711/5701) ----
    fn send_gigabyte(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut any_ok = false;
        for zone in 0x20u8..=0x27u8 {
            let mut pkt = [0u8; 64];
            pkt[0] = 0xCC;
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

    // --- ASRock Polychrome USB (0x26CE:0x01A2, 0x01A6) ---------------------
    fn send_asrock(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 65];
        pkt[0] = 0x00;
        pkt[1] = 0x10; // Set zone command
        pkt[3] = 0x00;
        pkt[4] = 0x01; // Static
        pkt[5] = r;
        pkt[6] = g;
        pkt[7] = b;
        pkt[8] = 0x00;
        pkt[9] = 0xFF;
        pkt[16] = 0x01; // All zones
        let ok = self.device.write(&pkt).is_ok() || self.device.send_feature_report(&pkt).is_ok();
        let mut commit = [0u8; 65];
        commit[1] = 0x12;
        let _ = self.device.write(&commit);
        ok
    }

    // --- Corsair Lighting Node PRO/CORE, Commander PRO & Zalman Z-Sync -----
    fn send_corsair_node(&self, channels: u8, colors: &[[u8; 3]]) -> bool {
        let n = (self.led_count as usize).clamp(1, 50);
        let ch_count = channels.clamp(1, 8);
        let mut any_ok = false;
        for ch in 0..ch_count {
            for (color_ch, comp) in [(0u8, 0usize), (1u8, 1usize), (2u8, 2usize)] {
                let mut pkt = [0u8; 65];
                pkt[1] = 0x32; // Direct per-LED write
                pkt[2] = ch;
                pkt[3] = 0x00;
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
        }
        let mut commit = [0u8; 65];
        commit[1] = 0x33;
        commit[2] = 0xFF;
        let _ = self.device.write(&commit);
        any_ok
    }

    // --- Corsair Commander CORE / CORE XT / Capellix -----------------------
    fn send_corsair_commander_core(&self, colors: &[[u8; 3]]) -> bool {
        let n = (self.led_count as usize).clamp(1, 204);
        let payload_len = n * 3 + 2;
        let mut payload = Vec::with_capacity(payload_len);
        payload.push(0x12); // RGB data type low
        payload.push(0x00); // RGB data type high
        for i in 0..n {
            let src = (i * colors.len()) / n;
            let [r, g, b] = colors[src.min(colors.len() - 1)];
            payload.push(r);
            payload.push(g);
            payload.push(b);
        }
        let mut any_ok = false;
        let mut offset = 0usize;
        let mut first = true;
        while offset < payload.len() {
            let mut pkt = [0u8; 97];
            pkt[0] = 0x00;
            pkt[1] = 0x08;
            if first {
                pkt[2] = 0x06; // Write start
                pkt[3] = 0x00; // Endpoint 0
                let total = payload.len() as u32;
                pkt[4..8].copy_from_slice(&total.to_le_bytes());
                let chunk = (payload.len() - offset).min(pkt.len() - 8);
                pkt[8..8 + chunk].copy_from_slice(&payload[offset..offset + chunk]);
                offset += chunk;
                first = false;
            } else {
                pkt[2] = 0x07; // Write continuation
                pkt[3] = 0x00;
                let chunk = (payload.len() - offset).min(pkt.len() - 4);
                pkt[4..4 + chunk].copy_from_slice(&payload[offset..offset + chunk]);
                offset += chunk;
            }
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        any_ok
    }

    // --- Corsair Peripherals V1 (0xFFC2: K70/K95/K65/M65/MM800/ST100) ------
    fn send_corsair_peripheral_v1(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut any_ok = false;
        for (idx, val) in [(1u8, r), (2u8, g), (3u8, b)] {
            let mut pkt = [0u8; 65];
            pkt[1] = 0x7F;
            pkt[2] = idx;
            pkt[3] = 0x3C; // 60 LEDs
            for slot in pkt.iter_mut().skip(5).take(60) {
                *slot = val;
            }
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        let mut commit = [0u8; 65];
        commit[1] = 0x07;
        commit[2] = 0x28;
        commit[3] = 0x02;
        commit[4] = 0x03;
        commit[5] = 0x01;
        let _ = self.device.write(&commit);
        any_ok
    }

    // --- Corsair Peripherals V2 Bragi (0xFF42: K100/K70 Pro/M65 Ultra/MM700) -
    fn send_corsair_bragi(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 65];
        pkt[1] = 0x08;
        pkt[2] = 0x06;
        pkt[3] = 0x00;
        pkt[4] = 0x36; // 54 bytes
        pkt[8] = 0x12;
        pkt[9] = 0x00;
        for i in 0..17 {
            let off = 10 + i * 3;
            pkt[off] = r;
            pkt[off + 1] = g;
            pkt[off + 2] = b;
        }
        self.device.write(&pkt).is_ok()
    }

    // --- Lian Li Uni Fan SL / AL / SL-Infinity / SL V2 / Strimer (0xE0) ----
    fn send_lian_li(&self, channels: u8, colors: &[[u8; 3]]) -> bool {
        let n = (self.led_count as usize).clamp(1, 48);
        let ch_count = channels.clamp(1, 8);
        let mut any_ok = false;
        for ch in 0..ch_count {
            let mut pkt = [0u8; 353];
            pkt[0] = 0xE0;
            pkt[1] = 0x30 + ch;
            for i in 0..n {
                let src = (i * colors.len()) / n;
                let [r, g, b] = colors[src.min(colors.len() - 1)];
                // Lian Li Uni Hubs expect R, B, G byte ordering.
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
            // Commit direct mode at 100% brightness (0x00 = 100%, 0x08 = off).
            let mut commit = [0u8; 65];
            commit[0] = 0xE0;
            commit[1] = 0x10 + ch;
            commit[2] = 0x01; // Direct/Static
            commit[3] = 0x00; // Speed
            commit[4] = 0x00; // Direction
            commit[5] = 0x00; // 100% brightness
            let _ = self.device.write(&commit);
        }
        any_ok
    }

    // --- NZXT Hue 2 / Smart Device V2 / RGB Controller / Kraken / N7 -------
    fn send_nzxt_hue2(&self, channels: u8, colors: &[[u8; 3]]) -> bool {
        let n = (self.led_count as usize).clamp(1, 20);
        let ch_count = channels.clamp(1, 6);
        let mut any_ok = false;
        for ch in 0..ch_count {
            let mut pkt = [0u8; 65];
            pkt[0] = 0x22;
            pkt[1] = 0x10;
            pkt[2] = 1u8 << ch;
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
            apply[4] = 0x01;
            apply[7] = 0x28;
            apply[10] = 0x80;
            apply[12] = 0x32;
            apply[15] = 0x01;
            let _ = self.device.write(&apply);
        }
        any_ok
    }

    // --- Razer Chroma (Extended Matrix, Standard Matrix & 6-Ch ARGB Hub) ---
    fn send_razer_extended_static(&self, tx_id: u8, [r, g, b]: [u8; 3]) -> bool {
        let pkt = build_razer_extended_static(tx_id, [r, g, b]);
        self.device.send_feature_report(&pkt).is_ok()
    }

    fn send_razer_extended_matrix(&self, tx_id: u8, colors: &[[u8; 3]]) -> bool {
        let cols = (self.led_count as usize).clamp(1, 22);
        let mut row_rgb = Vec::with_capacity(cols * 3);
        for i in 0..cols {
            let src = (i * colors.len()) / cols;
            let [r, g, b] = colors[src.min(colors.len() - 1)];
            row_rgb.push(r);
            row_rgb.push(g);
            row_rgb.push(b);
        }
        let frame_pkt = build_razer_extended_frame(tx_id, 0, (cols - 1) as u8, &row_rgb);
        let apply_pkt = build_razer_extended_custom_mode(tx_id);
        self.device.send_feature_report(&frame_pkt).is_ok()
            && self.device.send_feature_report(&apply_pkt).is_ok()
    }

    fn send_razer_standard_static(&self, tx_id: u8, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 91];
        pkt[2] = tx_id;
        pkt[6] = 0x04; // Data size
        pkt[7] = 0x03; // Command class: Standard Matrix
        pkt[8] = 0x0A; // Set Effect
        pkt[9] = 0x06; // Static
        pkt[10] = r;
        pkt[11] = g;
        pkt[12] = b;
        pkt[89] = razer_crc(&pkt);
        self.device.send_feature_report(&pkt).is_ok()
    }

    fn send_razer_argb(&self, colors: &[[u8; 3]]) -> bool {
        // Razer Chroma Addressable RGB Controller (0x1532:0x0F1F) — 6 ARGB channels.
        let n = (self.led_count as usize).clamp(1, 40);
        let mut any_ok = false;
        for ch in 0u8..6u8 {
            let mut pkt = [0u8; 321];
            pkt[0] = 0x00;
            pkt[1] = if ch < 5 { 0x04 } else { 0x84 };
            pkt[2] = ch;
            pkt[3] = ch;
            pkt[4] = 0x00;
            pkt[5] = (n - 1) as u8;
            for i in 0..n {
                let src = (i * colors.len()) / n;
                let [r, g, b] = colors[src.min(colors.len() - 1)];
                let off = 6 + i * 3;
                if off + 2 < pkt.len() {
                    pkt[off] = r;
                    pkt[off + 1] = g;
                    pkt[off + 2] = b;
                }
            }
            if self.device.send_feature_report(&pkt).is_ok() || self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        any_ok
    }

    // --- Logitech G Lightsync HID++ 2.0, G203L, G213 -----------------------
    fn send_logitech_hidpp(&self, dev_idx: u8, feature_idx: u8, [r, g, b]: [u8; 3]) -> bool {
        let mut any_ok = false;
        for zone in 0u8..2u8 {
            let mut pkt = [0u8; 20];
            pkt[0] = 0x11;
            pkt[1] = dev_idx;
            pkt[2] = feature_idx;
            pkt[3] = 0x1A; // setLedEffect | swId 0xA
            pkt[4] = zone;
            pkt[5] = 0x01; // Static fixed color
            pkt[6] = r;
            pkt[7] = g;
            pkt[8] = b;
            pkt[16] = 0x01; // Volatile (RAM only, zero flash wear)
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        any_ok
    }

    fn send_logitech_g203l(&self, colors: &[[u8; 3]]) -> bool {
        let mut any_ok = false;
        for led in 0u8..3u8 {
            let src = ((led as usize) * colors.len()) / 3;
            let [r, g, b] = colors[src.min(colors.len() - 1)];
            let mut pkt = [0u8; 20];
            pkt[0] = 0x11;
            pkt[1] = 0xFF;
            pkt[2] = 0x12;
            pkt[3] = 0x10;
            pkt[4] = led;
            pkt[5] = r;
            pkt[6] = g;
            pkt[7] = b;
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        let mut apply = [0u8; 20];
        apply[0] = 0x11;
        apply[1] = 0xFF;
        apply[2] = 0x12;
        apply[3] = 0x70;
        let _ = self.device.write(&apply);
        any_ok
    }

    fn send_logitech_g213(&self, colors: &[[u8; 3]]) -> bool {
        let mut any_ok = false;
        for zone in 1u8..=5u8 {
            let src = (((zone - 1) as usize) * colors.len()) / 5;
            let [r, g, b] = colors[src.min(colors.len() - 1)];
            let mut pkt = [0u8; 20];
            pkt[0] = 0x11;
            pkt[1] = 0xFF;
            pkt[2] = 0x0C;
            pkt[3] = 0x3A;
            pkt[4] = zone;
            pkt[5] = 0x01;
            pkt[6] = r;
            pkt[7] = g;
            pkt[8] = b;
            pkt[9] = 0x02;
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        any_ok
    }

    // --- SteelSeries Prism / Rival 3 & Aerox / QcK Prism -------------------
    fn send_steelseries_prism(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 65];
        pkt[1] = 0x21;
        pkt[2] = 0xFF;
        pkt[3] = r;
        pkt[4] = g;
        pkt[5] = b;
        self.device.send_feature_report(&pkt).is_ok() || self.device.write(&pkt).is_ok()
    }

    fn send_steelseries_rival3(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 65];
        pkt[1] = 0x21;
        pkt[2] = 0x07; // 3-zone bitmask (zones 0, 1, 2)
        pkt[3] = r;
        pkt[4] = g;
        pkt[5] = b;
        self.device.write(&pkt).is_ok() || self.device.send_feature_report(&pkt).is_ok()
    }

    fn send_steelseries_qck(&self, colors: &[[u8; 3]]) -> bool {
        let c0 = colors[0];
        let c1 = colors[colors.len() - 1];
        let mut pkt = [0u8; 525];
        pkt[0] = 0x00;
        pkt[1] = 0x0E;
        pkt[2] = 0x00;
        pkt[3] = 0x02; // 2 zones
        pkt[4] = c0[0];
        pkt[5] = c0[1];
        pkt[6] = c0[2];
        pkt[16] = 0x01;
        pkt[17] = c1[0];
        pkt[18] = c1[1];
        pkt[19] = c1[2];
        self.device.send_feature_report(&pkt).is_ok() || self.device.write(&pkt[..65]).is_ok()
    }

    // --- Thermaltake Riing Plus / Quad / Trio ------------------------------
    fn send_thermaltake_riing(&self, ports: u8, colors: &[[u8; 3]]) -> bool {
        let port_count = ports.clamp(1, 5);
        let leds_per_port = (self.led_count as usize).clamp(1, 18);
        let mut any_ok = false;
        for port in 1..=port_count {
            let mut pkt = [0u8; 65];
            pkt[1] = 0x32;
            pkt[2] = 0x52;
            pkt[3] = port;
            pkt[4] = 0x18; // Per-LED direct mode
            for i in 0..leds_per_port {
                let src = (i * colors.len()) / leds_per_port;
                let [r, g, b] = colors[src.min(colors.len() - 1)];
                let off = 5 + i * 3;
                if off + 2 < pkt.len() {
                    // Thermaltake Riing expects G, R, B order.
                    pkt[off] = g;
                    pkt[off + 1] = r;
                    pkt[off + 2] = b;
                }
            }
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        any_ok
    }

    // --- Cooler Master ARGB / Small ARGB / AMD Wraith Prism ----------------
    fn send_coolermaster_argb(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 65];
        pkt[1] = 0x80;
        pkt[2] = 0x0B;
        pkt[3] = 0x02;
        pkt[4] = r;
        pkt[5] = g;
        pkt[6] = b;
        self.device.write(&pkt).is_ok()
    }

    fn send_coolermaster_small_argb(&self, colors: &[[u8; 3]]) -> bool {
        let n = (self.led_count as usize).clamp(1, 16);
        let mut pkt = [0u8; 65];
        pkt[1] = 0x10;
        pkt[2] = 0x01;
        for i in 0..n {
            let src = (i * colors.len()) / n;
            let [r, g, b] = colors[src.min(colors.len() - 1)];
            let off = 4 + i * 3;
            if off + 2 < pkt.len() {
                pkt[off] = r;
                pkt[off + 1] = g;
                pkt[off + 2] = b;
            }
        }
        self.device.write(&pkt).is_ok()
    }

    fn send_amd_wraith_prism(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut any_ok = false;
        // Channels 0x00 (Logo), 0x01 (Fan), 0x02 (Ring) static direct mode.
        for ch in [0x00u8, 0x01u8, 0x02u8] {
            let mut pkt = [0u8; 65];
            pkt[1] = 0x51;
            pkt[2] = 0x2C;
            pkt[3] = 0x01;
            pkt[4] = 0x00;
            pkt[5] = ch;
            pkt[6] = 0xFF; // Speed
            pkt[7] = 0x01; // Static
            pkt[9] = 0xFF; // Brightness
            pkt[10] = r;
            pkt[11] = g;
            pkt[12] = b;
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        let mut apply = [0u8; 65];
        apply[1] = 0x51;
        apply[2] = 0x28;
        apply[5] = 0xE0;
        let _ = self.device.write(&apply);
        any_ok
    }

    // --- Nollie 1/8/16/32/Prism8 ARGB Controllers --------------------------
    fn send_nollie(&self, channels: u8, colors: &[[u8; 3]]) -> bool {
        let ch_count = channels.clamp(1, 16);
        let n = (self.led_count as usize).clamp(1, 64);
        let mut any_ok = false;
        for ch in 0..ch_count {
            let mut pkt = [0u8; 1025];
            pkt[1] = ch;
            pkt[2] = 0x00;
            pkt[3] = (n / 256) as u8;
            pkt[4] = (n % 256) as u8;
            for i in 0..n {
                let src = (i * colors.len()) / n;
                let [r, g, b] = colors[src.min(colors.len() - 1)];
                let off = 5 + i * 3;
                if off + 2 < pkt.len() {
                    // Nollie uses GRB LED ordering.
                    pkt[off] = g;
                    pkt[off + 1] = r;
                    pkt[off + 2] = b;
                }
            }
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        let mut commit = [0u8; 65];
        commit[1] = 0xFF;
        let _ = self.device.write(&commit);
        any_ok
    }

    // --- SRGBmods Pico & LED Controller v1 (0x16D0:0x1123, 0x1205) ---------
    fn send_srgbmods_pico(&self, channels: u8, colors: &[[u8; 3]]) -> bool {
        let ch_count = channels.clamp(1, 2);
        let n = (self.led_count as usize).clamp(1, 60);
        let per_pkt = 20usize;
        let total_pkts = n.div_ceil(per_pkt);
        let mut any_ok = false;
        for ch in 0..ch_count {
            for pkt_idx in 0..total_pkts {
                let start = pkt_idx * per_pkt;
                let count = (n - start).min(per_pkt);
                let mut pkt = [0u8; 65];
                pkt[1] = pkt_idx as u8;
                pkt[2] = u8::from(pkt_idx == 0);
                pkt[3] = (total_pkts - 1) as u8;
                pkt[4] = ch + 1;
                for i in 0..count {
                    let src = ((start + i) * colors.len()) / n;
                    let [r, g, b] = colors[src.min(colors.len() - 1)];
                    let off = 5 + i * 3;
                    pkt[off] = r;
                    pkt[off + 1] = g;
                    pkt[off + 2] = b;
                }
                if self.device.write(&pkt).is_ok() {
                    any_ok = true;
                }
            }
        }
        any_ok
    }

    // --- Skydimo SK0902 HID Ambient Strip (0x1A86:0xE316, CRC-8 poly 0x07) -
    fn send_skydimo(&self, colors: &[[u8; 3]]) -> bool {
        let n = 49usize;
        let mut frame = [0u8; 49 * 3];
        for i in 0..n {
            let src = (i * colors.len()) / n;
            let [r, g, b] = colors[src.min(colors.len() - 1)];
            frame[i * 3] = r;
            frame[i * 3 + 1] = g;
            frame[i * 3 + 2] = b;
        }
        let mut any_ok = false;
        let mut led = 0usize;
        while led < n {
            let chunk_leds = (n - led).min(20);
            let mut pkt = [0u8; 64];
            pkt[0] = 0x01;
            pkt[1] = led as u8;
            pkt[2] = 0x00;
            let bytes = chunk_leds * 3;
            pkt[3..3 + bytes].copy_from_slice(&frame[led * 3..led * 3 + bytes]);
            pkt[63] = crc8_smbus(&pkt[..63]);
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
            led += chunk_leds;
        }
        let mut end = [0u8; 64];
        end[0] = 0x01;
        end[1] = 0xFF;
        end[2] = 0xFF;
        end[3] = n as u8;
        end[60] = 0x1E;
        end[63] = crc8_smbus(&end[..63]);
        let _ = self.device.write(&end);
        any_ok
    }

    // --- EK-Loop Connect (0x0483:0x5750) -----------------------------------
    fn send_ek_loop(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 65];
        let hdr = [
            0x00, 0x10, 0x12, 0x29, 0xAA, 0x01, 0x10, 0xA2, 0x60, 0x00, 0x10, 0x20, 0x01, 0x01,
            0x00, 0xFF, 0x64,
        ];
        pkt[..hdr.len()].copy_from_slice(&hdr);
        pkt[17] = r;
        pkt[18] = g;
        pkt[19] = b;
        self.device.write(&pkt).is_ok()
    }

    // --- HyperX Keyboards & Mice (0x0951 / 0x03F0) -------------------------
    fn send_hyperx(&self, [r, g, b]: [u8; 3]) -> bool {
        let mut pkt = [0u8; 65];
        pkt[1] = 0x04;
        pkt[2] = 0xF2;
        pkt[3] = 0x00;
        pkt[4] = 0x01;
        pkt[8] = r;
        pkt[9] = g;
        pkt[10] = b;
        self.device.send_feature_report(&pkt).is_ok() || self.device.write(&pkt).is_ok()
    }

    // --- Wooting Direct RGB565 (0x31E3 & 0x03EB) ---------------------------
    fn send_wooting(&self, colors: &[[u8; 3]]) -> bool {
        let mut any_ok = false;
        let total_keys = 128usize;
        for part in 0u8..4u8 {
            let mut pkt = [0u8; 129];
            pkt[1] = 0xD0;
            pkt[2] = 0xDA;
            pkt[3] = 0x0B;
            pkt[4] = part;
            let mut i = 5usize;
            let mut k = (part as usize) * 32;
            while i + 1 < pkt.len() {
                let src = (k * colors.len()) / total_keys;
                let [r, g, b] = colors[src.min(colors.len() - 1)];
                let rgb565 =
                    ((u16::from(r >> 3)) << 11) | ((u16::from(g >> 2)) << 5) | u16::from(b >> 3);
                pkt[i] = (rgb565 & 0xFF) as u8;
                pkt[i + 1] = (rgb565 >> 8) as u8;
                i += 2;
                k += 1;
            }
            if self.device.write(&pkt).is_ok() {
                any_ok = true;
            }
        }
        any_ok
    }

    // --- QMK OpenRGB Firmware Keyboards (Usage Page 0xFF60 / Usage 0x0061) -
    fn send_qmk_openrgb(&self, [r, g, b]: [u8; 3]) -> bool {
        let (h, s, v) = rgb_to_hsv(r, g, b);
        let mut pkt = [0u8; 65];
        pkt[1] = 0x06; // QMK_OPENRGB_SET_MODE / DIRECT
        pkt[2] = 0x01;
        pkt[3] = h;
        pkt[4] = s;
        pkt[5] = v;
        self.device.write(&pkt).is_ok()
    }
}

/// XOR checksum across Razer 90-byte protocol payload (`pkt[3..89]`).
pub fn razer_crc(pkt: &[u8; 91]) -> u8 {
    pkt[3..89].iter().fold(0u8, |acc, &b| acc ^ b)
}

/// Build a Razer Chroma Extended Matrix Static report (volatile RAM, zero flash wear).
pub fn build_razer_extended_static(tx_id: u8, [r, g, b]: [u8; 3]) -> [u8; 91] {
    let mut pkt = [0u8; 91];
    pkt[2] = tx_id;
    pkt[6] = 0x09; // Data size
    pkt[7] = 0x0F; // Extended Matrix class
    pkt[8] = 0x02; // Set Extended Matrix Effect
    pkt[9] = 0x00; // VARSTORE (volatile)
    pkt[10] = 0x00; // All LEDs
    pkt[11] = 0x01; // Static
    pkt[14] = 0x01; // 1 color
    pkt[15] = r;
    pkt[16] = g;
    pkt[17] = b;
    pkt[89] = razer_crc(&pkt);
    pkt
}

/// Build a Razer Extended Matrix Custom Frame row report (`class 0x0F, cmd 0x03`).
pub fn build_razer_extended_frame(
    tx_id: u8,
    row_index: u8,
    stop_col: u8,
    rgb_data: &[u8],
) -> [u8; 91] {
    let mut pkt = [0u8; 91];
    let copy_len = rgb_data.len().min(75);
    pkt[2] = tx_id;
    pkt[6] = (copy_len + 5) as u8;
    pkt[7] = 0x0F;
    pkt[8] = 0x03;
    pkt[11] = row_index;
    pkt[12] = 0x00; // start_col
    pkt[13] = stop_col;
    pkt[14..14 + copy_len].copy_from_slice(&rgb_data[..copy_len]);
    pkt[89] = razer_crc(&pkt);
    pkt
}

/// Build a Razer Extended Matrix Custom Mode apply report (`class 0x0F, cmd 0x02, mode 0x08`).
pub fn build_razer_extended_custom_mode(tx_id: u8) -> [u8; 91] {
    let mut pkt = [0u8; 91];
    pkt[2] = tx_id;
    pkt[6] = 0x0C;
    pkt[7] = 0x0F;
    pkt[8] = 0x02;
    pkt[9] = 0x00;
    pkt[10] = 0x00;
    pkt[11] = 0x08; // Custom frame mode
    pkt[89] = razer_crc(&pkt);
    pkt
}

pub fn average_rgb(colors: &[[u8; 3]]) -> [u8; 3] {
    if colors.is_empty() {
        return [0, 0, 0];
    }
    let (mut r, mut g, mut b) = (0u64, 0u64, 0u64);
    for &[cr, cg, cb] in colors {
        r += u64::from(cr);
        g += u64::from(cg);
        b += u64::from(cb);
    }
    let n = colors.len() as u64;
    [(r / n) as u8, (g / n) as u8, (b / n) as u8]
}

pub fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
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

/// Probe a Logitech HID++ 2.0 device (wired 0xFF or wireless Lightspeed slots 0x01..=0x06)
/// for Feature 0x8071 (RGB Effects) or 0x8070 (Color LED Effects).
fn probe_logitech_rgb_feature(dev: &HidDevice) -> Option<(u8, u8)> {
    let _ = dev.set_blocking_mode(true);
    for dev_idx in [0xFFu8, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06] {
        for feature_id in [0x8071u16, 0x8070u16] {
            let mut req = [0u8; 20];
            req[0] = 0x11;
            req[1] = dev_idx;
            req[2] = 0x00; // IRoot
            req[3] = 0x0A; // getFeature | swId 0xA
            req[4] = (feature_id >> 8) as u8;
            req[5] = (feature_id & 0xFF) as u8;
            if dev.write(&req).is_err() {
                continue;
            }
            let mut resp = [0u8; 20];
            if let Ok(n) = dev.read_timeout(&mut resp, 60) {
                if n >= 5 && resp[2] == 0x00 && resp[4] != 0x00 {
                    return Some((dev_idx, resp[4]));
                }
            }
        }
    }
    None
}

/// Probe MSI Mystic Light report size (185 / 162 / 112 / 761 / 72 bytes).
fn probe_msi_variant(dev: &HidDevice) -> MsiVariant {
    let mut buf = [0u8; 200];
    buf[0] = 0x52;
    if let Ok(n) = dev.get_feature_report(&mut buf) {
        if (185..=186).contains(&n) {
            return MsiVariant::Report185;
        }
        if (162..=163).contains(&n) {
            return MsiVariant::Report162;
        }
        if (112..=113).contains(&n) {
            return MsiVariant::Report112;
        }
    }
    let mut enable = [0u8; 290];
    enable[0] = 0x50;
    if dev.get_feature_report(&mut enable).is_ok() {
        let mut probe761 = vec![0u8; 761];
        probe761[0] = 0x51;
        if dev.get_feature_report(&mut probe761).is_ok() {
            return MsiVariant::Report761;
        }
    }
    MsiVariant::Fallback72
}

/// Probe QMK Raw HID (0xFF60/0x0061) to confirm OpenRGB firmware protocol support.
fn probe_qmk_openrgb(dev: &HidDevice) -> bool {
    let _ = dev.set_blocking_mode(true);
    let mut req = [0u8; 65];
    req[1] = 0x01; // QMK_OPENRGB_GET_PROTOCOL_VERSION
    if dev.write(&req).is_err() {
        return false;
    }
    let mut resp = [0u8; 65];
    matches!(dev.read_timeout(&mut resp, 60), Ok(n) if n >= 2 && resp[0] == 0x01 && resp[1] >= 1)
}

/// Send one-time initialization packets for devices that require software-mode setup.
fn init_device(dev: &HidDevice, proto: HidProtocol) {
    match proto {
        HidProtocol::CorsairCommanderCore | HidProtocol::CorsairBragi => {
            let mut sw = [0u8; 65];
            sw[1] = 0x08;
            sw[2] = 0x01;
            sw[3] = 0x03;
            sw[4] = 0x00;
            sw[5] = 0x02; // Software control mode
            let _ = dev.write(&sw);
            let mut ep = [0u8; 65];
            ep[1] = 0x08;
            ep[2] = 0x0D;
            ep[3] = 0x00;
            ep[4] = 0x22; // Open lighting endpoint
            let _ = dev.write(&ep);
        }
        HidProtocol::CorsairNode { channels } => {
            for ch in 0..channels.clamp(1, 8) {
                let mut begin = [0u8; 65];
                begin[1] = 0x38;
                begin[2] = ch;
                begin[3] = 0x02; // Software mode
                let _ = dev.write(&begin);
            }
        }
        HidProtocol::LianLi { channels, sl_inf } => {
            for ch in 0..channels.clamp(1, 8) {
                let mut init = [0u8; 65];
                init[0] = 0xE0;
                init[1] = 0x10;
                init[2] = 0x60;
                if sl_inf {
                    init[3] = 1 + (ch / 2);
                    init[4] = 0x04;
                } else {
                    init[3] = (ch << 4) | 0x04;
                }
                let _ = dev.write(&init);
            }
        }
        HidProtocol::ThermaltakeRiing { .. } => {
            let mut init = [0u8; 65];
            init[1] = 0xFE;
            init[2] = 0x33;
            let _ = dev.write(&init);
        }
        HidProtocol::CorsairPeripheralV1 => {
            let mut sw = [0u8; 65];
            sw[1] = 0x07;
            sw[2] = 0x05;
            sw[3] = 0x02;
            let _ = dev.write(&sw);
        }
        _ => {}
    }
}

fn product_or(info: &DeviceInfo, fallback: &str) -> String {
    info.product_string()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

fn interface_matches(info: &DeviceInfo, req_iface: i16, req_up: u16) -> bool {
    if req_iface >= 0 && info.interface_number() != i32::from(req_iface) {
        return false;
    }
    if req_up != 0 && info.usage_page() != req_up {
        return false;
    }
    true
}

fn resolve_device(
    info: &DeviceInfo,
) -> Option<(String, String, String, bool, u32, CatalogProto, u8)> {
    let vid = info.vendor_id();
    let pid = info.product_id();
    let up = info.usage_page();
    let usage = info.usage();

    // 1. Exact verified match from the 700+ compiled-in hardware catalog.
    if let Some(spec) = catalog::lookup(vid, pid) {
        if matches!(
            spec.proto,
            CatalogProto::AsusAuraNative | CatalogProto::RoyuanNative
        ) {
            return None; // Handled by Layer 1 dedicated drivers.
        }
        if !interface_matches(info, spec.iface, spec.usage_page) {
            return None;
        }
        // For Razer devices without an explicit catalog usage_page, target the vendor/control page.
        if vid == 0x1532 && spec.usage_page == 0 && up < 0xFF00 && !(info.interface_number() == 0 && up == 0x0001) {
            return None;
        }
        // For Logitech HID++ devices, require vendor HID++ page (0xFF00 / 0xFF43 / 0xFFA0).
        if matches!(spec.proto, CatalogProto::LogitechHidpp)
            && !matches!(up, 0xFF00 | 0xFF43 | 0xFFA0)
        {
            return None;
        }
        let name = product_or(info, spec.model);
        return Some((
            name,
            spec.brand.to_string(),
            spec.kind.to_string(),
            spec.is_keyboard,
            u32::from(spec.leds),
            spec.proto,
            spec.param,
        ));
    }

    // 2. Dynamic universal fallback for any unlisted Logitech G HID++ 2.0 RGB device.
    if vid == 0x046D && matches!(up, 0xFF00 | 0xFF43 | 0xFFA0) {
        let name = product_or(info, "Logitech G Lightsync Device");
        let lower = name.to_ascii_lowercase();
        let is_kb = lower.contains("keyboard") || lower.contains("g915") || lower.contains("g815");
        let kind = if is_kb {
            "keyboard"
        } else if lower.contains("headset") {
            "peripheral"
        } else {
            "mouse"
        };
        return Some((
            name,
            "Logitech G".into(),
            kind.into(),
            is_kb,
            if is_kb { 85 } else { 4 },
            CatalogProto::LogitechHidpp,
            0,
        ));
    }

    // 3. Dynamic universal fallback for unlisted MSI Mystic Light boards (0x1462:0x7B00..0x7FFF).
    if vid == 0x1462 && (0x7B00..=0x7FFF).contains(&pid) && (up == 0x0001 || up >= 0xFF00) {
        return Some((
            product_or(info, "MSI Mystic Light Motherboard"),
            "MSI".into(),
            "motherboard".into(),
            false,
            32,
            CatalogProto::MsiMysticLight,
            0,
        ));
    }

    // 4. Universal QMK OpenRGB Firmware keyboards (standard raw HID 0xFF60 / 0x0061).
    if up == 0xFF60 && usage == 0x0061 {
        return Some((
            product_or(info, "QMK OpenRGB Keyboard"),
            "QMK".into(),
            "keyboard".into(),
            true,
            68,
            CatalogProto::WootingDirect, // Replaced with QmkOpenRgb below after handshake
            0xFF,
        ));
    }

    None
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
        let Some((name, vendor, kind, is_keyboard, led_count, proto_tag, param)) =
            resolve_device(info)
        else {
            continue;
        };

        let lower = name.to_ascii_lowercase();
        if (lower.contains("hyperpolling") || lower.contains("dongle"))
            && !lower.contains("dock")
            && !lower.contains("chroma")
            && !lower.contains("lightspeed")
        {
            continue;
        }

        let Ok(dev) = info.open_device(api) else {
            continue;
        };

        let protocol = if vendor == "QMK" && param == 0xFF {
            if !probe_qmk_openrgb(&dev) {
                continue;
            }
            HidProtocol::QmkOpenRgb
        } else {
            match proto_tag {
                CatalogProto::AsusAuraNative | CatalogProto::RoyuanNative => continue,
                CatalogProto::MsiMysticLight => HidProtocol::MsiMysticLight {
                    variant: probe_msi_variant(&dev),
                },
                CatalogProto::GigabyteRgbFusion => HidProtocol::GigabyteRgbFusion,
                CatalogProto::AsrockPolychrome => HidProtocol::AsrockPolychrome,
                CatalogProto::CorsairNode => HidProtocol::CorsairNode {
                    channels: param.max(1),
                },
                CatalogProto::CorsairCommanderCore => HidProtocol::CorsairCommanderCore,
                CatalogProto::CorsairPeripheralV1 => HidProtocol::CorsairPeripheralV1,
                CatalogProto::CorsairBragi => HidProtocol::CorsairBragi,
                CatalogProto::LianLiUni => HidProtocol::LianLi {
                    channels: param.max(4),
                    sl_inf: false,
                },
                CatalogProto::LianLiSlInf => HidProtocol::LianLi {
                    channels: param.max(8),
                    sl_inf: true,
                },
                CatalogProto::LianLiSlV2 => HidProtocol::LianLi {
                    channels: param.max(4),
                    sl_inf: false,
                },
                CatalogProto::NzxtHue2 => HidProtocol::NzxtHue2 {
                    channels: param.max(4),
                },
                CatalogProto::RazerExtended => HidProtocol::RazerExtended {
                    tx_id: if param == 0 { 0x1F } else { param },
                    per_led: kind == "mousemat" || kind == "controller",
                },
                CatalogProto::RazerStandard => HidProtocol::RazerStandard {
                    tx_id: if param == 0 { 0x3F } else { param },
                },
                CatalogProto::RazerArgbController => HidProtocol::RazerArgbController,
                CatalogProto::LogitechHidpp => {
                    let Some((dev_idx, feature_idx)) = probe_logitech_rgb_feature(&dev) else {
                        continue;
                    };
                    HidProtocol::LogitechHidpp {
                        feature_idx,
                        dev_idx,
                    }
                }
                CatalogProto::LogitechG203L => HidProtocol::LogitechG203L,
                CatalogProto::LogitechG213 => HidProtocol::LogitechG213,
                CatalogProto::SteelSeriesPrism => HidProtocol::SteelSeriesPrism,
                CatalogProto::SteelSeriesRival3 => HidProtocol::SteelSeriesRival3,
                CatalogProto::SteelSeriesQck => HidProtocol::SteelSeriesQck,
                CatalogProto::ThermaltakeRiing => HidProtocol::ThermaltakeRiing {
                    ports: param.max(5),
                },
                CatalogProto::CoolerMasterArgb => HidProtocol::CoolerMasterArgb,
                CatalogProto::CoolerMasterSmallArgb => HidProtocol::CoolerMasterSmallArgb,
                CatalogProto::AmdWraithPrism => HidProtocol::AmdWraithPrism,
                CatalogProto::NollieArgb => HidProtocol::NollieArgb {
                    channels: param.max(1),
                },
                CatalogProto::SrgbmodsPico => HidProtocol::SrgbmodsPico {
                    channels: param.max(2),
                },
                CatalogProto::SkydimoHid => HidProtocol::SkydimoHid,
                CatalogProto::EkLoopConnect => HidProtocol::EkLoopConnect,
                CatalogProto::HyperXDirect => HidProtocol::HyperXDirect,
                CatalogProto::WootingDirect => HidProtocol::WootingDirect,
            }
        };

        init_device(&dev, protocol);
        claimed_vid_pid.insert((vid, pid));

        devices.push(UniversalHidDevice {
            id: format!("hid:{vid:04x}:{pid:04x}:{}", devices.len()),
            name,
            vendor: vendor.clone(),
            kind,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn razer_static_and_frame_packets_have_valid_xor_crc() {
        let s = build_razer_extended_static(0x1F, [0x10, 0x80, 0xFF]);
        assert_eq!(s[2], 0x1F);
        assert_eq!(s[7], 0x0F);
        assert_eq!(s[8], 0x02);
        assert_eq!(s[15..18], [0x10, 0x80, 0xFF]);
        assert_eq!(s[89], razer_crc(&s));

        let f = build_razer_extended_frame(0x3F, 0, 1, &[255, 0, 0, 0, 255, 0]);
        assert_eq!(f[2], 0x3F);
        assert_eq!(f[8], 0x03);
        assert_eq!(f[13], 1);
        assert_eq!(f[89], razer_crc(&f));

        let c = build_razer_extended_custom_mode(0x3F);
        assert_eq!(c[11], 0x08);
        assert_eq!(c[89], razer_crc(&c));
    }

    #[test]
    fn average_rgb_and_hsv_handle_edge_cases() {
        assert_eq!(average_rgb(&[]), [0, 0, 0]);
        assert_eq!(average_rgb(&[[100, 200, 50], [200, 100, 150]]), [150, 150, 100]);
        assert_eq!(rgb_to_hsv(0, 0, 0), (0, 0, 0));
        assert_eq!(rgb_to_hsv(255, 0, 0), (0, 255, 255));
        assert_eq!(rgb_to_hsv(255, 255, 255), (0, 0, 255));
    }
}

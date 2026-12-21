//! Pure `hidapi` driver for Royuan / Attack Shark / Ajazz / Aula USB HID keyboards
//! (VID 0x3151 across HE and mechanical models, including R85HE PID 0x5029).
//!
//! Endpoint: interface 2, vendor usage page 0xFFFF, usage 0x0002. Uses 65-byte
//! HID Output Reports (with Feature Report fallback).

use hidapi::{DeviceInfo, HidApi, HidDevice};

pub const VENDOR_ID: u16 = 0x3151;
pub const PREFERRED_PRODUCT_ID: u16 = 0x5029;
const REPORT_LEN: usize = 65;
const MIN_WRITE_ACK: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transport {
    Output,
    Feature,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Protocol {
    Royuan,
    AttackSharkX68,
}

/// Royuan per-frame RGB packet (single logical zone), 65-byte report buffer.
pub fn build_royuan_color(r: u8, g: u8, b: u8) -> [u8; REPORT_LEN] {
    let mut pkt = [0u8; REPORT_LEN];
    pkt[0] = 0x00; // HID report id / zero padding
    pkt[1] = 0x0E; // color command
    pkt[2] = r;
    pkt[3] = g;
    pkt[4] = b;
    let sum = 0x0Eu16 + r as u16 + g as u16 + b as u16;
    pkt[8] = ((0xFFu16.wrapping_sub(sum)) & 0xFF) as u8;
    pkt
}

/// Attack Shark X68 Pro HE per-frame RGB packet, 65-byte report buffer.
pub fn build_attack_shark_color(r: u8, g: u8, b: u8) -> [u8; REPORT_LEN] {
    let mut pkt = [0u8; REPORT_LEN];
    pkt[0] = 0x00;
    pkt[1] = 0x07;
    pkt[2] = 0x01;
    pkt[3] = 0x04;
    pkt[4] = 0x04;
    pkt[5] = 0x07;
    pkt[6] = r;
    pkt[7] = g;
    pkt[8] = b;
    let sum: u16 = pkt[1..9].iter().map(|&v| v as u16).sum();
    pkt[9] = ((0xFFu16.wrapping_sub(sum)) & 0xFF) as u8;
    pkt
}

pub fn build_royuan_init() -> [u8; REPORT_LEN] {
    let mut pkt = [0u8; REPORT_LEN];
    pkt[0] = 0x00;
    pkt[1] = 0x07;
    pkt[2] = 0x15;
    pkt[3] = 0x04;
    pkt[4] = 0x04;
    pkt[5] = 0x07;
    pkt[6] = 0x00;
    pkt[7] = 0x00;
    pkt[8] = 0x00;
    let sum: u16 = pkt[1..9].iter().map(|&v| v as u16).sum();
    pkt[9] = ((0xFFu16.wrapping_sub(sum)) & 0xFF) as u8;
    pkt
}

pub struct KeyboardR85he {
    device: Option<HidDevice>,
    transport: Transport,
    protocol: Protocol,
    /// Last successfully transmitted RGB triple; avoids spamming identical
    /// static frames at 60 FPS.
    pub last_sent: Option<[u8; 3]>,
    pub connected: bool,
    pub product_id: u16,
    pub product_name: String,
    pub interface: i32,
    pub usage_page: u16,
    pub usage: u16,
    pub detail: String,
    pub last_error: String,
}

impl KeyboardR85he {
    fn empty() -> Self {
        Self {
            device: None,
            transport: Transport::Output,
            protocol: Protocol::Royuan,
            last_sent: None,
            connected: false,
            product_id: 0,
            product_name: String::new(),
            interface: -1,
            usage_page: 0,
            usage: 0,
            detail: "Royuan / Attack Shark USB · not detected".into(),
            last_error: String::new(),
        }
    }

    /// Enumerate VID 0x3151 keyboards (interface 2, UP 0xFFFF / usage 0x0002).
    pub fn open() -> Self {
        let mut kb = Self::empty();
        let api = match HidApi::new() {
            Ok(a) => a,
            Err(e) => {
                kb.last_error = format!("hidapi init failed: {e}");
                return kb;
            }
        };
        let mut candidates: Vec<DeviceInfo> = api
            .device_list()
            .filter(|d| {
                if d.vendor_id() != VENDOR_ID {
                    return false;
                }
                if d.interface_number() != 2 {
                    return false;
                }
                let up = d.usage_page();
                let usage = d.usage();
                (up == 0xFFFF && usage == 0x0002) || (d.product_id() == PREFERRED_PRODUCT_ID && up == 0)
            })
            .cloned()
            .collect();
        candidates.sort_by_key(|d| {
            let pid_rank = if d.product_id() == PREFERRED_PRODUCT_ID { 0 } else { 1 };
            let up_rank = if d.usage_page() == 0xFFFF && d.usage() == 0x0002 { 0 } else { 1 };
            (pid_rank, up_rank)
        });
        if candidates.is_empty() {
            kb.last_error = "no VID 3151 keyboard control interface detected".into();
            return kb;
        }

        for info in &candidates {
            let dev = match info.open_device(&api) {
                Ok(d) => d,
                Err(e) => {
                    kb.last_error = format!("open failed: {e}");
                    continue;
                }
            };
            let mut chosen: Option<(Transport, Protocol)> = None;
            for transport in [Transport::Output, Transport::Feature] {
                let init = build_royuan_init();
                if Self::send_via(&dev, transport, &init).is_ok()
                    && Self::send_via(&dev, transport, &build_royuan_color(0, 0, 0)).is_ok()
                {
                    chosen = Some((transport, Protocol::Royuan));
                    break;
                }
                if Self::send_via(&dev, transport, &build_attack_shark_color(0, 0, 0)).is_ok() {
                    chosen = Some((transport, Protocol::AttackSharkX68));
                    break;
                }
            }
            let Some((transport, protocol)) = chosen else {
                kb.last_error = "no working HID report transport (output/feature)".into();
                continue;
            };
            let pid = info.product_id();
            kb.product_id = pid;
            kb.product_name = info
                .product_string()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| {
                    if pid == PREFERRED_PRODUCT_ID {
                        "Attack Shark R85HE".into()
                    } else {
                        format!("USB Keyboard ({VENDOR_ID:04X}:{pid:04X})")
                    }
                });
            kb.interface = info.interface_number();
            kb.usage_page = info.usage_page();
            kb.usage = info.usage();
            kb.transport = transport;
            kb.protocol = protocol;
            kb.last_sent = None;
            kb.device = Some(dev);
            kb.connected = true;
            kb.detail = format!(
                "USB HID {VENDOR_ID:04X}:{pid:04X} · IF {} · {}",
                kb.interface,
                match protocol {
                    Protocol::Royuan => "Royuan",
                    Protocol::AttackSharkX68 => "X68",
                }
            );
            kb.last_error.clear();
            return kb;
        }
        kb.connected = false;
        kb.detail = "USB HID 3151:5029 · open failed".into();
        kb
    }

    fn send_via(
        dev: &HidDevice,
        transport: Transport,
        pkt: &[u8; REPORT_LEN],
    ) -> Result<(), String> {
        match transport {
            Transport::Output => match dev.write(pkt) {
                Ok(n) if n >= MIN_WRITE_ACK => Ok(()),
                Ok(n) => Err(format!("short output write ({n}/{REPORT_LEN})")),
                Err(e) => Err(e.to_string()),
            },
            Transport::Feature => dev
                .send_feature_report(pkt)
                .map_err(|e| e.to_string()),
        }
    }

    /// Write using the selected transport. For the Output transport, Feature
    /// reports are attempted ONLY if `dev.write` returns an OS `Err`.
    fn send_packet(&mut self, pkt: &[u8; REPORT_LEN]) -> Result<(), String> {
        let transport = self.transport;
        let mut switched_to_feature = false;
        let res = {
            let Some(dev) = self.device.as_ref() else {
                return Err("keyboard not open".into());
            };
            match transport {
                Transport::Output => match dev.write(pkt) {
                    Ok(n) if n >= MIN_WRITE_ACK => Ok(()),
                    Ok(n) => Err(format!("short output write ({n}/{REPORT_LEN})")),
                    Err(e) => match dev.send_feature_report(pkt) {
                        Ok(()) => {
                            switched_to_feature = true;
                            Ok(())
                        }
                        Err(fe) => Err(format!(
                            "output write failed ({e}); feature fallback failed ({fe})"
                        )),
                    },
                },
                Transport::Feature => dev
                    .send_feature_report(pkt)
                    .map_err(|e| e.to_string()),
            }
        };
        if switched_to_feature {
            self.transport = Transport::Feature;
        }
        res
    }

    /// Reset deduplication (e.g. on forced refresh / explicit resend).
    #[allow(dead_code)]
    pub fn reset_dedup(&mut self) {
        self.last_sent = None;
    }

    /// Send a single-zone RGB color using the selected protocol/transport.
    pub fn send_color(&mut self, r: u8, g: u8, b: u8) -> bool {
        let rgb = [r, g, b];
        if self.last_sent == Some(rgb) {
            return true;
        }
        if self.device.is_none() {
            return false;
        }
        let pkt = match self.protocol {
            Protocol::Royuan => build_royuan_color(r, g, b),
            Protocol::AttackSharkX68 => build_attack_shark_color(r, g, b),
        };
        match self.send_packet(&pkt) {
            Ok(()) => {
                self.last_sent = Some(rgb);
                self.last_error.clear();
                true
            }
            Err(e) => {
                // Last-resort protocol fallback; remember it if it works.
                let alt_proto = match self.protocol {
                    Protocol::Royuan => Protocol::AttackSharkX68,
                    Protocol::AttackSharkX68 => Protocol::Royuan,
                };
                let alt_pkt = match alt_proto {
                    Protocol::Royuan => build_royuan_color(r, g, b),
                    Protocol::AttackSharkX68 => build_attack_shark_color(r, g, b),
                };
                match self.send_packet(&alt_pkt) {
                    Ok(()) => {
                        self.protocol = alt_proto;
                        self.last_sent = Some(rgb);
                        self.last_error.clear();
                        true
                    }
                    Err(e2) => {
                        self.last_error = format!("color report failed: {e}; fallback: {e2}");
                        false
                    }
                }
            }
        }
    }

    /// Reduce the 85-key frame to one representative RGB color and send it.
    pub fn send_frame(&mut self, colors: &[[u8; 3]]) -> bool {
        let (r, g, b) = representative_color(colors);
        self.send_color(r, g, b)
    }
}

#[inline]
fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// Representative single-zone RGB color from an 85-LED frame:
/// spatial weighting toward the logical center plus linear-light luminance
/// weighting in linear space (so dark/sparse effects like Starfield/Nebula/
/// Visor pulse cleanly instead of being washed out by an sRGB threshold avg).
pub fn representative_color(colors: &[[u8; 3]]) -> (u8, u8, u8) {
    let n = colors.len();
    if n == 0 {
        return (0, 0, 0);
    }
    let mut acc = [0.0f64; 3];
    let mut wsum = 0.0f64;
    for (i, c) in colors.iter().enumerate() {
        let l = [
            srgb_to_linear(c[0] as f32 / 255.0) as f64,
            srgb_to_linear(c[1] as f32 / 255.0) as f64,
            srgb_to_linear(c[2] as f32 / 255.0) as f64,
        ];
        let lum = 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2];
        let t = if n <= 1 {
            0.5
        } else {
            i as f32 / (n - 1) as f32
        };
        // Gaussian center preference (sigma ~0.28 of keyboard length).
        let d = t - 0.5;
        let center = (-(d * d) / (2.0 * 0.28 * 0.28)).exp() as f64;
        // Linear-light luminance weight + tiny floor so dim frames still carry color.
        let w = center * (0.02 + lum);
        acc[0] += l[0] * w;
        acc[1] += l[1] * w;
        acc[2] += l[2] * w;
        wsum += w;
    }
    if wsum <= 0.0 {
        return (0, 0, 0);
    }
    let out = [
        linear_to_srgb((acc[0] / wsum) as f32),
        linear_to_srgb((acc[1] / wsum) as f32),
        linear_to_srgb((acc[2] / wsum) as f32),
    ];
    (
        (out[0] * 255.0).round().clamp(0.0, 255.0) as u8,
        (out[1] * 255.0).round().clamp(0.0, 255.0) as u8,
        (out[2] * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// Backwards-compatible alias for the representative color calculation.
#[allow(dead_code)]
pub fn average_color(colors: &[[u8; 3]]) -> (u8, u8, u8) {
    representative_color(colors)
}

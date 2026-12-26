//! Declarative JSON community device plugin loader (`%APPDATA%\LumenRGB\plugins\*.json`).
//!
//! Lets contributors add support for any USB HID RGB keyboard, mouse, strip, or
//! controller using a small declarative JSON file — no Rust compiler needed.
//!
//! Supported byte tokens in `init_packets` and `color_packet`:
//! - Hex literal: `"0x00"`, `"0E"`, `"FF"`
//! - Color channels: `"{R}"`, `"{G}"`, `"{B}"`
//! - Checksums over previously populated byte range `start..end` (end exclusive):
//!   - `"{SUM:1..9}"`      -> `(sum(bytes[1..9])) & 0xFF`
//!   - `"{INV_SUM:1..9}"`  -> `(0xFF - sum(bytes[1..9])) & 0xFF`
//!   - `"{XOR:2..88}"`     -> `xor(bytes[2..88])`

use hidapi::{HidApi, HidDevice};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::PathBuf;

use crate::state::config_dir;

const MAX_PLUGINS: usize = 64;
const MAX_REPORT_SIZE: usize = 256;
const ERROR_LIMIT: u32 = 12;

#[derive(Clone, Debug, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    pub vendor_id: String,
    pub product_ids: Vec<String>,
    #[serde(default)]
    pub interface: Option<i32>,
    #[serde(default)]
    pub usage_page: Option<String>,
    #[serde(default)]
    pub usage: Option<String>,
    #[serde(default = "default_transport")]
    pub transport: String,
    #[serde(default = "default_report_size")]
    pub report_size: usize,
    #[serde(default = "default_led_count")]
    pub led_count: u32,
    #[serde(default)]
    pub init_packets: Vec<Vec<String>>,
    pub color_packet: Vec<String>,
}

fn default_kind() -> String {
    "peripheral".into()
}
fn default_transport() -> String {
    "output".into()
}
fn default_report_size() -> usize {
    65
}
fn default_led_count() -> u32 {
    1
}

#[derive(Clone, Debug)]
enum PacketOp {
    Literal(u8),
    Red,
    Green,
    Blue,
    Sum(usize, usize),
    InvSum(usize, usize),
    Xor(usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PluginTransport {
    Output,
    Feature,
}

pub struct PluginDevice {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub kind: String,
    pub is_keyboard: bool,
    pub led_count: u32,
    pub detail: String,
    pub connected: bool,
    device: HidDevice,
    transport: PluginTransport,
    report_size: usize,
    color_ops: Vec<PacketOp>,
    last_sent: Option<[u8; 3]>,
    consecutive_errors: u32,
}

impl PluginDevice {
    pub fn send_colors(&mut self, colors: &[[u8; 3]]) -> bool {
        if !self.connected || colors.is_empty() {
            return false;
        }
        let rgb = avg_rgb(colors);
        if self.last_sent == Some(rgb) {
            return true;
        }
        let pkt = eval_packet(&self.color_ops, self.report_size, rgb);
        let res = match self.transport {
            PluginTransport::Output => self.device.write(&pkt).map(|_| ()),
            PluginTransport::Feature => self.device.send_feature_report(&pkt),
        };
        if res.is_ok() {
            self.last_sent = Some(rgb);
            self.consecutive_errors = 0;
            true
        } else {
            self.consecutive_errors = self.consecutive_errors.saturating_add(1);
            if self.consecutive_errors >= ERROR_LIMIT {
                self.connected = false;
            }
            false
        }
    }

    pub fn send_blackout(&mut self) {
        if self.connected {
            let pkt = eval_packet(&self.color_ops, self.report_size, [0, 0, 0]);
            let _ = match self.transport {
                PluginTransport::Output => self.device.write(&pkt).map(|_| ()),
                PluginTransport::Feature => self.device.send_feature_report(&pkt),
            };
            self.last_sent = Some([0, 0, 0]);
        }
    }
}

pub fn plugins_dir() -> PathBuf {
    config_dir().join("plugins")
}

fn parse_hex_u16(s: &str) -> Option<u16> {
    let t = s.trim();
    let hex = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    u16::from_str_radix(hex, 16).ok()
}

fn parse_hex_u8(s: &str) -> Option<u8> {
    let t = s.trim();
    let hex = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    u8::from_str_radix(hex, 16).ok()
}

fn parse_range(expr: &str) -> Option<(usize, usize)> {
    let (a, b) = expr.split_once("..")?;
    let start = a.trim().parse::<usize>().ok()?;
    let end = b.trim().parse::<usize>().ok()?;
    if start <= end && end <= MAX_REPORT_SIZE {
        Some((start, end))
    } else {
        None
    }
}

fn compile_ops(tokens: &[String]) -> Option<Vec<PacketOp>> {
    if tokens.is_empty() || tokens.len() > MAX_REPORT_SIZE {
        return None;
    }
    let mut ops = Vec::with_capacity(tokens.len());
    for tok in tokens {
        let t = tok.trim();
        let op = if t.eq_ignore_ascii_case("{R}") {
            PacketOp::Red
        } else if t.eq_ignore_ascii_case("{G}") {
            PacketOp::Green
        } else if t.eq_ignore_ascii_case("{B}") {
            PacketOp::Blue
        } else if let Some(inner) = t.strip_prefix("{SUM:").and_then(|s| s.strip_suffix('}')) {
            let (a, b) = parse_range(inner)?;
            PacketOp::Sum(a, b)
        } else if let Some(inner) = t
            .strip_prefix("{INV_SUM:")
            .and_then(|s| s.strip_suffix('}'))
        {
            let (a, b) = parse_range(inner)?;
            PacketOp::InvSum(a, b)
        } else if let Some(inner) = t.strip_prefix("{XOR:").and_then(|s| s.strip_suffix('}')) {
            let (a, b) = parse_range(inner)?;
            PacketOp::Xor(a, b)
        } else {
            PacketOp::Literal(parse_hex_u8(t)?)
        };
        ops.push(op);
    }
    Some(ops)
}

fn eval_packet(ops: &[PacketOp], report_size: usize, rgb: [u8; 3]) -> Vec<u8> {
    let len = report_size.max(ops.len()).min(MAX_REPORT_SIZE);
    let mut buf = vec![0u8; len];
    for (idx, op) in ops.iter().enumerate() {
        if idx >= len {
            break;
        }
        buf[idx] = match *op {
            PacketOp::Literal(v) => v,
            PacketOp::Red => rgb[0],
            PacketOp::Green => rgb[1],
            PacketOp::Blue => rgb[2],
            PacketOp::Sum(a, b) => {
                let end = b.min(idx).min(len);
                let start = a.min(end);
                let s: u16 = buf[start..end].iter().map(|&v| v as u16).sum();
                (s & 0xFF) as u8
            }
            PacketOp::InvSum(a, b) => {
                let end = b.min(idx).min(len);
                let start = a.min(end);
                let s: u16 = buf[start..end].iter().map(|&v| v as u16).sum();
                (0xFFu16.wrapping_sub(s) & 0xFF) as u8
            }
            PacketOp::Xor(a, b) => {
                let end = b.min(idx).min(len);
                let start = a.min(end);
                buf[start..end].iter().fold(0u8, |acc, &v| acc ^ v)
            }
        };
    }
    buf
}

fn avg_rgb(colors: &[[u8; 3]]) -> [u8; 3] {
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

/// Load `%APPDATA%\LumenRGB\plugins\*.json` (plus legacy `%APPDATA%\Lumen\plugins\*.json`)
/// and bind matching unclaimed USB HID devices.
pub fn discover(api: &HidApi, claimed_vid_pid: &mut HashSet<(u16, u16)>) -> (Vec<PluginDevice>, usize) {
    let dir = plugins_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut dirs = vec![dir];
    if let Some(legacy) = crate::state::legacy_config_dir() {
        let legacy_plugins = legacy.join("plugins");
        if legacy_plugins.is_dir() {
            dirs.push(legacy_plugins);
        }
    }

    let mut manifests = Vec::new();
    for scan_dir in dirs {
        let Ok(entries) = std::fs::read_dir(&scan_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if manifests.len() >= MAX_PLUGINS {
                break;
            }
            let path = entry.path();
            if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.eq_ignore_ascii_case("json"))
                != Some(true)
            {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Ok(manifest) = serde_json::from_str::<PluginManifest>(&text) {
                    manifests.push(manifest);
                }
            }
        }
    }

    let loaded_count = manifests.len();
    let mut devices = Vec::new();

    for m in manifests {
        let Some(vid) = parse_hex_u16(&m.vendor_id) else {
            continue;
        };
        let pids: Vec<u16> = m.product_ids.iter().filter_map(|p| parse_hex_u16(p)).collect();
        if pids.is_empty() {
            continue;
        }
        let Some(color_ops) = compile_ops(&m.color_packet) else {
            continue;
        };
        let init_ops: Vec<Vec<PacketOp>> = m
            .init_packets
            .iter()
            .filter_map(|p| compile_ops(p))
            .collect();
        let req_up = m.usage_page.as_deref().and_then(parse_hex_u16);
        let req_u = m.usage.as_deref().and_then(parse_hex_u16);
        let transport = if m.transport.eq_ignore_ascii_case("feature") {
            PluginTransport::Feature
        } else {
            PluginTransport::Output
        };
        let report_size = m.report_size.clamp(color_ops.len().max(8), MAX_REPORT_SIZE);

        for info in api.device_list() {
            if info.vendor_id() != vid || !pids.contains(&info.product_id()) {
                continue;
            }
            if claimed_vid_pid.contains(&(vid, info.product_id())) {
                continue;
            }
            if let Some(iface) = m.interface {
                if info.interface_number() != iface {
                    continue;
                }
            }
            if let Some(up) = req_up {
                if info.usage_page() != up {
                    continue;
                }
            }
            if let Some(u) = req_u {
                if info.usage() != u {
                    continue;
                }
            }

            let Ok(dev) = info.open_device(api) else {
                continue;
            };
            for init in &init_ops {
                let pkt = eval_packet(init, report_size, [0, 0, 0]);
                let _ = match transport {
                    PluginTransport::Output => dev.write(&pkt).map(|_| ()),
                    PluginTransport::Feature => dev.send_feature_report(&pkt),
                };
            }

            let pid = info.product_id();
            let is_keyboard = m.kind.eq_ignore_ascii_case("keyboard");
            let vendor = if m.vendor.trim().is_empty() {
                "Community Plugin".into()
            } else {
                m.vendor.trim().to_string()
            };
            claimed_vid_pid.insert((vid, pid));
            devices.push(PluginDevice {
                id: format!("plugin:{vid:04x}:{pid:04x}:{}", devices.len()),
                name: m.name.trim().to_string(),
                vendor,
                kind: m.kind.to_ascii_lowercase(),
                is_keyboard,
                led_count: m.led_count.clamp(1, 240),
                detail: format!("Plugin USB HID {vid:04X}:{pid:04X}"),
                connected: true,
                device: dev,
                transport,
                report_size,
                color_ops: color_ops.clone(),
                last_sent: None,
                consecutive_errors: 0,
            });
            break;
        }
    }

    (devices, loaded_count)
}

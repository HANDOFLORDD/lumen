//! Optional pure-Rust OpenRGB SDK TCP client (`127.0.0.1:6742`).
//!
//! Disabled by default so LumenRGB opens zero network sockets unless the user
//! explicitly enables the OpenRGB SDK Bridge in the Hardware view. When enabled,
//! streams LumenRGB's 60 FPS Oklab shaders to any controller exposed by a local
//! OpenRGB SDK server (GPUs, legacy boards, niche RAM/peripherals).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const MAGIC: &[u8; 4] = b"ORGB";
const PKT_REQUEST_CONTROLLER_COUNT: u32 = 0;
const PKT_REQUEST_CONTROLLER_DATA: u32 = 1;
const PKT_REQUEST_PROTOCOL_VERSION: u32 = 40;
const PKT_SET_CLIENT_NAME: u32 = 50;
const PKT_UPDATE_LEDS: u32 = 1050;
const PKT_SET_CUSTOM_MODE: u32 = 1100;

const CONNECT_TIMEOUT: Duration = Duration::from_millis(200);
const IO_TIMEOUT: Duration = Duration::from_millis(180);
const ERROR_LIMIT: u32 = 10;

#[derive(Clone, Debug)]
pub struct OpenRgbController {
    pub index: u32,
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub kind: String,
    pub is_keyboard: bool,
    pub led_count: u32,
    pub detail: String,
}

pub struct OpenRgbBridge {
    stream: Option<TcpStream>,
    #[allow(dead_code)]
    pub enabled: bool,
    pub connected: bool,
    pub controllers: Vec<OpenRgbController>,
    pub status: String,
    consecutive_errors: u32,
}

impl OpenRgbBridge {
    pub fn disabled() -> Self {
        Self {
            stream: None,
            enabled: false,
            connected: false,
            controllers: Vec::new(),
            status: "Disabled".into(),
            consecutive_errors: 0,
        }
    }

    /// Connect to a local OpenRGB SDK server on `127.0.0.1:6742` if enabled.
    pub fn open(enabled: bool) -> Self {
        if !enabled {
            return Self::disabled();
        }
        let addr: SocketAddr = "127.0.0.1:6742".parse().unwrap();
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) else {
            return Self {
                stream: None,
                enabled: true,
                connected: false,
                controllers: Vec::new(),
                status: "No local OpenRGB SDK server on 127.0.0.1:6742".into(),
                consecutive_errors: 0,
            };
        };
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

        // Negotiate protocol v3 (best-effort; falls back cleanly to v0..v3).
        let _ = send_packet(&mut stream, 0, PKT_REQUEST_PROTOCOL_VERSION, &3u32.to_le_bytes());
        let proto = match recv_packet(&mut stream) {
            Ok((_, payload)) if payload.len() >= 4 => {
                u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]).min(3)
            }
            _ => 0,
        };

        // Identify client.
        let _ = send_packet(&mut stream, 0, PKT_SET_CLIENT_NAME, b"LumenRGB\0");

        // Query controller count.
        if send_packet(&mut stream, 0, PKT_REQUEST_CONTROLLER_COUNT, &[]).is_err() {
            return Self::failed("Failed to query OpenRGB controller count");
        }
        let count = match recv_packet(&mut stream) {
            Ok((_, payload)) if payload.len() >= 4 => {
                u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]).min(32)
            }
            _ => return Self::failed("Invalid OpenRGB controller count reply"),
        };

        let mut controllers = Vec::new();
        for idx in 0..count {
            let req_body = if proto >= 1 {
                proto.to_le_bytes().to_vec()
            } else {
                Vec::new()
            };
            if send_packet(&mut stream, idx, PKT_REQUEST_CONTROLLER_DATA, &req_body).is_err() {
                continue;
            }
            let Ok((_, payload)) = recv_packet(&mut stream) else {
                continue;
            };
            if let Some(ctrl) = parse_controller_data(idx, &payload) {
                // Request Direct/Custom mode so per-LED streaming works immediately.
                let _ = send_packet(&mut stream, idx, PKT_SET_CUSTOM_MODE, &[]);
                controllers.push(ctrl);
            }
        }

        let n = controllers.len();
        Self {
            stream: Some(stream),
            enabled: true,
            connected: true,
            controllers,
            status: format!("Connected (v{proto}) · {n} device{}", if n == 1 { "" } else { "s" }),
            consecutive_errors: 0,
        }
    }

    fn failed(msg: &str) -> Self {
        Self {
            stream: None,
            enabled: true,
            connected: false,
            controllers: Vec::new(),
            status: msg.into(),
            consecutive_errors: 0,
        }
    }

    /// Stream one frame to a specific OpenRGB controller index.
    pub fn send_controller_colors(&mut self, index: u32, led_count: u32, colors: &[[u8; 3]]) -> bool {
        if !self.connected || colors.is_empty() || led_count == 0 {
            return false;
        }
        let Some(stream) = self.stream.as_mut() else {
            return false;
        };
        let n = (led_count as usize).min(512);
        let data_size = (4 + 2 + n * 4) as u32;
        let mut payload = Vec::with_capacity(data_size as usize);
        payload.extend_from_slice(&data_size.to_le_bytes());
        payload.extend_from_slice(&(n as u16).to_le_bytes());
        for i in 0..n {
            let src = (i * colors.len()) / n;
            let [r, g, b] = colors[src.min(colors.len() - 1)];
            payload.push(r);
            payload.push(g);
            payload.push(b);
            payload.push(0);
        }
        match send_packet(stream, index, PKT_UPDATE_LEDS, &payload) {
            Ok(()) => {
                self.consecutive_errors = 0;
                true
            }
            Err(_) => {
                self.consecutive_errors = self.consecutive_errors.saturating_add(1);
                if self.consecutive_errors >= ERROR_LIMIT {
                    self.connected = false;
                    self.stream = None;
                    self.status = "Disconnected".into();
                }
                false
            }
        }
    }

    pub fn send_blackout(&mut self) {
        if !self.connected {
            return;
        }
        let targets: Vec<(u32, u32)> = self
            .controllers
            .iter()
            .map(|c| (c.index, c.led_count))
            .collect();
        let black = [[0u8; 3]];
        for (idx, count) in targets {
            let _ = self.send_controller_colors(idx, count, &black);
        }
    }
}

fn send_packet(stream: &mut TcpStream, dev_idx: u32, pkt_id: u32, payload: &[u8]) -> std::io::Result<()> {
    let mut header = [0u8; 16];
    header[0..4].copy_from_slice(MAGIC);
    header[4..8].copy_from_slice(&dev_idx.to_le_bytes());
    header[8..12].copy_from_slice(&pkt_id.to_le_bytes());
    header[12..16].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    stream.write_all(&header)?;
    if !payload.is_empty() {
        stream.write_all(payload)?;
    }
    Ok(())
}

fn recv_packet(stream: &mut TcpStream) -> std::io::Result<(u32, Vec<u8>)> {
    let mut header = [0u8; 16];
    stream.read_exact(&mut header)?;
    if &header[0..4] != MAGIC {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "bad OpenRGB magic",
        ));
    }
    let pkt_id = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
    let size = u32::from_le_bytes([header[12], header[13], header[14], header[15]]) as usize;
    if size > 2 * 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "OpenRGB packet too large",
        ));
    }
    let mut buf = vec![0u8; size];
    if size > 0 {
        stream.read_exact(&mut buf)?;
    }
    Ok((pkt_id, buf))
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn u16(&mut self) -> Option<u16> {
        let s = self.data.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(u16::from_le_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        let s = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        if self.pos.checked_add(n)? > self.data.len() {
            return None;
        }
        self.pos += n;
        Some(())
    }
    fn string(&mut self) -> Option<String> {
        let len = self.u16()? as usize;
        let s = self.data.get(self.pos..self.pos + len)?;
        self.pos += len;
        let trimmed = s.strip_suffix(&[0]).unwrap_or(s);
        Some(String::from_utf8_lossy(trimmed).trim().to_string())
    }
}

fn parse_controller_data(index: u32, payload: &[u8]) -> Option<OpenRgbController> {
    let mut c = Cursor::new(payload);
    let _data_size = c.u32()?;
    let dev_type = c.u32()?;
    let name = c.string()?;
    let vendor = c.string().unwrap_or_default();
    let _description = c.string().unwrap_or_default();
    let _version = c.string().unwrap_or_default();
    let _serial = c.string().unwrap_or_default();
    let _location = c.string().unwrap_or_default();

    // Skip modes array.
    let mode_count = c.u16()? as usize;
    let _active_mode = c.u32()?;
    for _ in 0..mode_count {
        let _mname = c.string()?;
        c.skip(4 * 9)?; // value, flags, speed_min/max, brightness_min/max (or colors_min/max)
        // Protocol v3 includes brightness_min, brightness_max, direction, color_mode + colors.
        // Because mode field counts vary across v0..v3, parse zones/LEDs safely if layout differs.
        let color_count = match c.u16() {
            Some(v) if v <= 64 => v as usize,
            _ => return Some(fallback_controller(index, dev_type, name, vendor, 16)),
        };
        if c.skip(color_count * 4).is_none() {
            return Some(fallback_controller(index, dev_type, name, vendor, 16));
        }
    }

    // Zones array.
    let zone_count = c.u16().unwrap_or(0) as usize;
    let mut total_leds: u32 = 0;
    for _ in 0..zone_count.min(32) {
        if c.string().is_none() {
            break;
        }
        let _ztype = c.u32().unwrap_or(0);
        let _zmin = c.u32().unwrap_or(0);
        let _zmax = c.u32().unwrap_or(0);
        let zleds = c.u32().unwrap_or(0);
        total_leds = total_leds.saturating_add(zleds);
        let matrix_len = c.u16().unwrap_or(0) as usize;
        if c.skip(matrix_len).is_none() {
            break;
        }
    }

    if total_leds == 0 {
        if let Some(led_cnt) = c.u16() {
            total_leds = led_cnt as u32;
        }
    }
    let led_count = total_leds.clamp(1, 240);
    Some(fallback_controller(index, dev_type, name, vendor, led_count))
}

fn fallback_controller(
    index: u32,
    dev_type: u32,
    name: String,
    vendor: String,
    led_count: u32,
) -> OpenRgbController {
    let (kind, is_keyboard) = match dev_type {
        0 => ("motherboard", false),
        1 => ("ram", false),
        2 => ("gpu", false),
        3 => ("cooler", false),
        4 => ("strip", false),
        5 => ("keyboard", true),
        6 => ("mouse", false),
        7 => ("mousemat", false),
        8 | 9 => ("peripheral", false),
        _ => ("controller", false),
    };
    let clean_name = if name.is_empty() {
        format!("OpenRGB Device #{index}")
    } else {
        name
    };
    let clean_vendor = if vendor.is_empty() {
        "OpenRGB".into()
    } else {
        vendor
    };
    OpenRgbController {
        index,
        id: format!("openrgb:{index}"),
        name: clean_name,
        vendor: clean_vendor,
        kind: kind.into(),
        is_keyboard,
        led_count,
        detail: format!("OpenRGB SDK #{index} · {led_count} LEDs"),
    }
}

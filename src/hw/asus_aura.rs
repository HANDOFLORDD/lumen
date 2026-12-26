//! Pure `hidapi` driver for ASUS Aura USB HID motherboards and ARGB controllers
//! (VID 0x0B05 across AM4, AM5, LGA1200, LGA1700, LGA1851, and ROG Aura hubs).
//!
//! Uses Report ID `0xEC` with 64-byte Input/Output payloads (`[0xEC, cmd, ...]`).

use hidapi::{DeviceInfo, HidApi, HidDevice};

pub const VENDOR_ID: u16 = 0x0B05;
/// Known ASUS Aura USB HID motherboard, ARGB Gen2 hub, and controller Product IDs
/// (AM4, AM5, X870/B850, LGA1200, LGA1700, LGA1851/Z890, ROG Aura Terminal, Strix LC III).
pub const PRODUCT_IDS: &[u16] = &[
    0x19AF, 0x18F3, 0x1939, 0x1A52, 0x1A53, 0x1AA6, 0x1B11, 0x1B4C, 0x1BED, 0x1867, 0x1872,
    0x1889, 0x18A3, 0x18A5, 0x19B6, 0x1B29,
];

const REPORT_ID: u8 = 0xEC;
const ASUS_COMMAND_SETMODE: u8 = 0x35;
const ASUS_COMMAND_CONFIG: u8 = 0xB0;
const ASUS_COMMAND_DIRECTCONTROL: u8 = 0x40;
const ASUS_COMMAND_FIRMWARE: u8 = 0x82;
const ASUS_RESPONSE_FIRMWARE: u8 = 0x02;
const ASUS_RESPONSE_CONFIGTABLE: u8 = 0x30;
const ASUS_MODE_DIRECT: u8 = 0xFF;
const ASUS_MAINBOARD_DIRECTIDX: u8 = 4;

const PACKET_LED_LIMIT: usize = 20;
pub const CHANNEL_LED_LIMIT: usize = 120;
const WRITE_LEN: usize = 65;
const MIN_WRITE_ACK: usize = 64;

/// RGB permutations supported by the firmware (default RGB = [0,1,2]).
const ORDER_RGB: [usize; 3] = [0, 1, 2];

pub struct AsusAura {
    device: Option<HidDevice>,
    pub connected: bool,
    pub product_id: u16,
    pub product_name: String,
    pub model: String,
    pub argb_channels: usize,
    pub main_leds: usize,
    pub header_leds: usize,
    pub polymo: bool,
    pub interface: i32,
    pub detail: String,
    pub last_error: String,
    /// Highest LED index count previously streamed per ARGB channel (0..2),
    /// used to zero-pad trailing LEDs when a zone shrinks or is disabled.
    pub last_sent_counts: [usize; 3],
}

impl AsusAura {
    fn empty() -> Self {
        Self {
            device: None,
            connected: false,
            product_id: 0,
            product_name: String::new(),
            model: String::new(),
            argb_channels: 3,
            main_leds: 2,
            header_leds: 1,
            polymo: false,
            interface: -1,
            detail: "ASUS Aura USB · not detected".into(),
            last_error: String::new(),
            last_sent_counts: [0; 3],
        }
    }

    /// Enumerate and initialize any supported ASUS Aura USB controller. Never panics.
    pub fn open() -> Self {
        let mut aura = Self::empty();
        let api = match HidApi::new() {
            Ok(a) => a,
            Err(e) => {
                aura.last_error = format!("hidapi init failed: {e}");
                return aura;
            }
        };

        // Match any known ASUS Aura USB PID, preferring interface 2 and vendor usage page 0xFF72.
        let mut candidates: Vec<DeviceInfo> = api
            .device_list()
            .filter(|d| {
                d.vendor_id() == VENDOR_ID
                    && PRODUCT_IDS.contains(&d.product_id())
                    && (d.interface_number() == 2
                        || d.interface_number() == 0
                        || d.usage_page() == 0xFF72)
            })
            .cloned()
            .collect();
        candidates.sort_by_key(|d| {
            let iface_rank = if d.interface_number() == 2 { 0 } else { 1 };
            let up_rank = if d.usage_page() == 0xFF72 {
                0
            } else if d.usage_page() >= 0xFF00 {
                1
            } else {
                2
            };
            (iface_rank, up_rank)
        });

        if candidates.is_empty() {
            aura.last_error = "no ASUS Aura USB controller detected".into();
            return aura;
        }

        for info in &candidates {
            let dev = match info.open_device(&api) {
                Ok(d) => d,
                Err(e) => {
                    aura.last_error = format!("open failed: {e}");
                    continue;
                }
            };
            match Self::initialize(&dev, &mut aura, info.interface_number()) {
                Ok(()) => {
                    let pid = info.product_id();
                    aura.product_id = pid;
                    aura.product_name = info
                        .product_string()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| {
                            if aura.model.is_empty() {
                                "ASUS Aura Motherboard".into()
                            } else {
                                format!("ASUS Aura ({})", aura.model)
                            }
                        });
                    aura.device = Some(dev);
                    aura.connected = true;
                    aura.detail = format!("USB HID 0B05:{pid:04X} · {}", aura.model);
                    aura.last_error.clear();
                    return aura;
                }
                Err(e) => {
                    aura.last_error = e;
                }
            }
        }
        aura.connected = false;
        aura.detail = "ASUS Aura USB · busy / no response".into();
        aura
    }

    fn initialize(dev: &HidDevice, aura: &mut AsusAura, interface: i32) -> Result<(), String> {
        aura.interface = interface;
        // Keep the HID handle in BLOCKING mode: on Windows `read_timeout` only
        // honors its timeout argument when blocking mode is enabled. Non-blocking
        // mode turns the 350 ms / 10 ms drain loop into a busy spin and breaks
        // response capture.
        Self::clear_read_buffer(dev);

        // 1. Query firmware/model: [EC 82] -> [EC 02 model(16 ascii)].
        Self::write_report(dev, &[REPORT_ID, ASUS_COMMAND_FIRMWARE])
            .map_err(|e| format!("firmware query write failed: {e}"))?;
        let mut firmware_ok = false;
        let mut model = String::new();
        if let Some(data) = Self::read_response(dev, ASUS_RESPONSE_FIRMWARE) {
            if data[1] == ASUS_RESPONSE_FIRMWARE {
                firmware_ok = true;
                model = Self::ascii_slice(&data[2..18]);
                aura.model = model.clone();
            }
        }

        // 2. Config table: [EC B0] -> [EC 30 table...].
        Self::clear_read_buffer(dev);
        Self::write_report(dev, &[REPORT_ID, ASUS_COMMAND_CONFIG])
            .map_err(|e| format!("config query write failed: {e}"))?;
        let cfg = Self::read_response(dev, ASUS_RESPONSE_CONFIGTABLE);
        let config_ok = cfg
            .as_ref()
            .map(|t| t[1] == ASUS_RESPONSE_CONFIGTABLE)
            .unwrap_or(false);
        if !firmware_ok && !config_ok {
            return Err("no valid firmware (0x02) or config (0x30) response".into());
        }
        Self::parse_config(
            &model,
            if config_ok { cfg.as_ref() } else { None },
            aura,
        );

        // 3. Disable Gen-2 mode.
        Self::write_report(dev, &[REPORT_ID, 0x52, 0x53, 0x00, 0x01])
            .map_err(|e| format!("gen2 disable write failed: {e}"))?;

        // 4. Put mainboard (mode channel 0) and all ARGB channels into direct mode.
        //    Mode-set channel numbers: 0 = mainboard, 1..=3 = ARGB headers
        //    (with Polymo enabled, one extra channel is offset by +1).
        //    Direct color packets address ARGB as 0..=2 and mainboard+12V as channel 4.
        Self::set_channel_mode_direct(dev, 0)
            .map_err(|e| format!("direct mode ch0 failed: {e}"))?;
        let mode_channels = if aura.polymo {
            (aura.argb_channels + 1).min(4)
        } else {
            aura.argb_channels.min(3)
        };
        for ch in 1..=mode_channels {
            Self::set_channel_mode_direct(dev, ch as u8)
                .map_err(|e| format!("direct mode ch{ch} failed: {e}"))?;
        }
        Ok(())
    }

    /// Parse the config table exactly like the reference driver
    /// (`data[0]` = 0xEC report id, `data[1]` = 0x30, table follows).
    fn parse_config(model: &str, cfg: Option<&[u8; WRITE_LEN]>, aura: &mut AsusAura) {
        let mut argb = 3usize;
        let mut main_leds = 2usize;
        let mut header_leds = 1usize;
        let mut polymo = false;
        let mut have_valid = false;

        if let Some(t) = cfg {
            let channel_field = t[0x06];
            if channel_field == 4 {
                argb = 3;
                polymo = true;
            } else if channel_field > 0 && channel_field <= 4 {
                argb = channel_field as usize;
            }
            let headers_field = t[33];
            let main_field = t[31];
            if headers_field == 3 {
                header_leds = 1;
                main_leds = if main_field != 0 {
                    main_field.saturating_sub(1) as usize
                } else {
                    0
                };
            } else {
                header_leds = headers_field as usize;
                main_leds = (main_field as usize).saturating_sub(headers_field as usize);
            }
            have_valid = true;
        }

        // Firmware model override table / target profile.
        let mut model_matched = true;
        match model.trim() {
            "AULA3-AR32-0309" => {
                // Standard 3-channel Aura Gen2 fallback when config table is unreadable.
                argb = 3;
                main_leds = 2;
                header_leds = 1;
                polymo = false;
            }
            "AULA3-AR32-0207" => {
                argb = 3;
                main_leds = 3;
                header_leds = 1;
                polymo = false;
            }
            "AULA3-AR32-0213" => {
                argb = 3;
                main_leds = 2;
                header_leds = 1;
                polymo = false;
            }
            "AULA3-AR32-0218" => {
                argb = 3;
                main_leds = 5;
                header_leds = 1;
                polymo = false;
            }
            _ => {
                model_matched = false;
            }
        }

        if !have_valid && !model_matched {
            // Safe target defaults when the config table could not be read.
            argb = 3;
            main_leds = 2;
            header_leds = 1;
            polymo = false;
        }

        aura.argb_channels = argb.clamp(0, 4);
        aura.main_leds = main_leds.min(8);
        aura.header_leds = header_leds.min(4);
        aura.polymo = polymo;
    }

    fn ascii_slice(bytes: &[u8]) -> String {
        bytes
            .iter()
            .take_while(|&&b| b != 0)
            .filter(|&&b| (0x20..0x7F).contains(&b))
            .map(|&b| b as char)
            .collect::<String>()
            .trim()
            .to_string()
    }

    fn clear_read_buffer(dev: &HidDevice) {
        let mut buf = [0u8; WRITE_LEN];
        for _ in 0..64 {
            match dev.read_timeout(&mut buf, 10) {
                Ok(0) => break,
                Ok(_) => continue,
                Err(_) => break,
            }
        }
    }

    /// Write one 65-byte HID report and verify the backend accepted it whole.
    fn write_packet(dev: &HidDevice, pkt: &[u8; WRITE_LEN]) -> Result<(), String> {
        match dev.write(pkt) {
            Ok(n) if n >= MIN_WRITE_ACK => Ok(()),
            Ok(n) => Err(format!("short HID write ({n}/{WRITE_LEN})")),
            Err(e) => Err(e.to_string()),
        }
    }

    fn write_report(dev: &HidDevice, prefix: &[u8]) -> Result<(), String> {
        let mut pkt = [0u8; WRITE_LEN];
        let n = prefix.len().min(WRITE_LEN);
        pkt[..n].copy_from_slice(&prefix[..n]);
        Self::write_packet(dev, &pkt)
    }

    /// Normalize a raw input report to `[0xEC, response, payload..]`.
    /// Accepts the confirmed `[0xEC, resp, ...]` layout, a leading-zero
    /// `[0x00, 0xEC, resp, ...]` layout, and report-id-stripped replies.
    fn normalize_response(buf: &[u8], n: usize, expected: u8) -> Option<[u8; WRITE_LEN]> {
        let n = n.min(buf.len());
        let mut data = [0u8; WRITE_LEN];
        // Layout A: [0xEC, expected, payload...]
        if n >= 2 && buf[0] == REPORT_ID && buf[1] == expected {
            let m = n.min(WRITE_LEN);
            data[..m].copy_from_slice(&buf[..m]);
            return Some(data);
        }
        // Layout B: [0x00, 0xEC, expected, payload...] -> strip leading zero.
        if n >= 3 && buf[0] == 0x00 && buf[1] == REPORT_ID && buf[2] == expected {
            let m = (n - 1).min(WRITE_LEN);
            data[..m].copy_from_slice(&buf[1..1 + m]);
            return Some(data);
        }
        // Layout C: [expected, payload...] (report id stripped by backend).
        if n >= 1 && buf[0] == expected {
            let m = (n - 1).min(WRITE_LEN - 2);
            data[0] = REPORT_ID;
            data[1] = expected;
            data[2..2 + m].copy_from_slice(&buf[1..1 + m]);
            return Some(data);
        }
        // Layout D: [0x00, expected, payload...].
        if n >= 2 && buf[0] == 0x00 && buf[1] == expected {
            let m = (n - 2).min(WRITE_LEN - 2);
            data[0] = REPORT_ID;
            data[1] = expected;
            data[2..2 + m].copy_from_slice(&buf[2..2 + m]);
            return Some(data);
        }
        None
    }

    /// Read one 65-byte response and normalize it to `[0xEC, response, payload..]`.
    fn read_response(dev: &HidDevice, expected: u8) -> Option<[u8; WRITE_LEN]> {
        let mut buf = [0u8; WRITE_LEN];
        for _ in 0..4 {
            if let Ok(n) = dev.read_timeout(&mut buf, 350) {
                if n == 0 {
                    continue;
                }
                if let Some(data) = Self::normalize_response(&buf, n, expected) {
                    return Some(data);
                }
            }
        }
        None
    }

    fn set_channel_mode_direct(dev: &HidDevice, channel: u8) -> Result<(), String> {
        Self::write_report(
            dev,
            &[
                REPORT_ID,
                ASUS_COMMAND_SETMODE,
                channel,
                0x00,
                0x00,
                ASUS_MODE_DIRECT,
            ],
        )
    }

    fn stream_direct(
        dev: &HidDevice,
        channel: u8,
        colors: &[[u8; 3]],
        order: [usize; 3],
    ) -> Result<(), String> {
        let total = colors.len().min(CHANNEL_LED_LIMIT);
        if total == 0 {
            return Ok(());
        }
        let mut sent = 0usize;
        let mut remaining = total;
        while remaining > 0 {
            let count = remaining.min(PACKET_LED_LIMIT);
            remaining -= count;
            let apply = remaining == 0;
            let mut pkt = [0u8; WRITE_LEN];
            pkt[0] = REPORT_ID;
            pkt[1] = ASUS_COMMAND_DIRECTCONTROL;
            pkt[2] = if apply { 0x80 | channel } else { channel };
            pkt[3] = sent as u8;
            pkt[4] = count as u8;
            for i in 0..count {
                let c = colors[sent + i];
                let base = 5 + i * 3;
                pkt[base] = c[order[0]];
                pkt[base + 1] = c[order[1]];
                pkt[base + 2] = c[order[2]];
            }
            Self::write_packet(dev, &pkt)?;
            sent += count;
        }
        Ok(())
    }

    /// Send a complete lighting frame:
    /// 1) fixed/mainboard + 12V frame on direct channel 4,
    /// 2) each ARGB channel 0.. on direct channels 0..2 (+1 offset for Polymo).
    ///
    /// Every channel is attempted independently so one transient write failure
    /// never aborts the remaining zones. Returns true only if all attempted
    /// channels succeeded.
    pub fn send_frame(
        &mut self,
        mobo: &[[u8; 3]],
        argb1: &[[u8; 3]],
        argb2: &[[u8; 3]],
        argb3: &[[u8; 3]],
    ) -> bool {
        let Some(dev) = self.device.as_ref() else {
            return false;
        };
        let mut all_ok = true;
        let mut errors: Vec<String> = Vec::new();

        let fixed_total = (self.main_leds + self.header_leds).clamp(1, CHANNEL_LED_LIMIT);
        let mut fixed: Vec<[u8; 3]> = mobo.iter().take(fixed_total).copied().collect();
        while fixed.len() < fixed_total {
            fixed.push([0, 0, 0]);
        }
        if let Err(e) = Self::stream_direct(dev, ASUS_MAINBOARD_DIRECTIDX, &fixed, ORDER_RGB) {
            all_ok = false;
            errors.push(format!("fixed: {e}"));
        }

        let zones: [&[[u8; 3]]; 3] = [argb1, argb2, argb3];
        let channels = self.argb_channels.min(3);
        for ch in 0..channels {
            let prev = self.last_sent_counts[ch].min(CHANNEL_LED_LIMIT);
            let src = zones[ch];
            let mut colors: Vec<[u8; 3]> =
                src.iter().take(CHANNEL_LED_LIMIT).copied().collect();
            // Shrink blackout: if the zone got shorter (or was disabled/emptied),
            // extend with black up to what was previously streamed so tail LEDs
            // are turned off cleanly.
            if colors.len() < prev {
                colors.resize(prev, [0, 0, 0]);
            }
            let direct_ch = if self.polymo {
                (ch as u8).saturating_add(1)
            } else {
                ch as u8
            };
            match Self::stream_direct(dev, direct_ch, &colors, ORDER_RGB) {
                Ok(()) => {
                    self.last_sent_counts[ch] = colors.len();
                }
                Err(e) => {
                    all_ok = false;
                    errors.push(format!("ARGB ch{ch}: {e}"));
                }
            }
        }

        if all_ok {
            self.last_error.clear();
        } else {
            self.last_error = errors.join("; ");
        }
        all_ok
    }
}

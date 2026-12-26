//! LumenRGB v2 2D spatial Oklab shader engine and dual preview/hardware renderer.

use serde::Serialize;
use std::f32::consts::{PI, TAU};

use crate::state::{
    canonical_direction, canonical_effect, zone_led_cap, EffectConfig, ZoneConfig, ZonesState,
};

pub const AMBIENT_GRID_W: usize = 16;
pub const AMBIENT_GRID_H: usize = 9;
pub const AMBIENT_GRID_CELLS: usize = AMBIENT_GRID_W * AMBIENT_GRID_H;
pub type AmbientGrid = [[f32; 3]; AMBIENT_GRID_CELLS];

/// Non-identify zones are dimmed to 10% while a zone is being identified.
pub const IDENTIFY_DIM_FACTOR: f32 = 0.10;

// ---------------------------------------------------------------------------
// Frame structures
// ---------------------------------------------------------------------------

/// Per-zone LED colors for one frame (used for both preview and hardware).
#[derive(Clone, Debug, Serialize, Default, PartialEq, Eq)]
pub struct FrameColors {
    pub mobo: Vec<[u8; 3]>,
    pub argb1: Vec<[u8; 3]>,
    pub argb2: Vec<[u8; 3]>,
    pub argb3: Vec<[u8; 3]>,
    pub ram1: Vec<[u8; 3]>,
    pub ram2: Vec<[u8; 3]>,
    pub keyboard: Vec<[u8; 3]>,
}

impl FrameColors {
    #[allow(dead_code)]
    pub fn iter(&self) -> [(&'static str, &Vec<[u8; 3]>); 7] {
        [
            ("mobo", &self.mobo),
            ("argb1", &self.argb1),
            ("argb2", &self.argb2),
            ("argb3", &self.argb3),
            ("ram1", &self.ram1),
            ("ram2", &self.ram2),
            ("keyboard", &self.keyboard),
        ]
    }

    pub fn iter_mut(&mut self) -> [(&'static str, &mut Vec<[u8; 3]>); 7] {
        [
            ("mobo", &mut self.mobo),
            ("argb1", &mut self.argb1),
            ("argb2", &mut self.argb2),
            ("argb3", &mut self.argb3),
            ("ram1", &mut self.ram1),
            ("ram2", &mut self.ram2),
            ("keyboard", &mut self.keyboard),
        ]
    }

    pub fn to_frame(&self, audio: f32, temp: i32, ram_mb: f64) -> Frame {
        Frame {
            mobo: self.mobo.clone(),
            argb1: self.argb1.clone(),
            argb2: self.argb2.clone(),
            argb3: self.argb3.clone(),
            ram1: self.ram1.clone(),
            ram2: self.ram2.clone(),
            keyboard: self.keyboard.clone(),
            audio,
            temp,
            ram_mb,
        }
    }
}

/// Both display-encoded preview colors and real LED PWM hardware colors.
#[derive(Clone, Debug, Serialize, Default)]
pub struct RenderedPair {
    /// sRGB display-encoded colors for the OLED WebView canvas.
    pub preview: FrameColors,
    /// Linear-light + LED gamma PWM colors for physical ARGB/RAM/keyboard LEDs.
    pub hardware: FrameColors,
}

/// Frame payload consumed by `HardwareManager` and the UI frame JSON.
#[derive(Clone, Debug, Serialize, Default)]
pub struct Frame {
    pub mobo: Vec<[u8; 3]>,
    pub argb1: Vec<[u8; 3]>,
    pub argb2: Vec<[u8; 3]>,
    pub argb3: Vec<[u8; 3]>,
    pub ram1: Vec<[u8; 3]>,
    pub ram2: Vec<[u8; 3]>,
    pub keyboard: Vec<[u8; 3]>,
    pub audio: f32,
    pub temp: i32,
    pub ram_mb: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneConfig {
    pub pc: EffectConfig,
    pub keyboard: EffectConfig,
    pub sync_keyboard_with_pc: bool,
    pub lights_out: bool,
    pub zones: ZonesState,
}

pub fn is_static_mode(mode: &str) -> bool {
    mode == "static" || mode == "lights_out"
}

impl SceneConfig {
    pub fn from_state(st: &crate::state::AppState) -> Self {
        Self {
            pc: st.pc_effect.clone(),
            keyboard: st.keyboard_effect.clone(),
            sync_keyboard_with_pc: st.sync_keyboard_with_pc,
            lights_out: st.lights_out,
            zones: st.zones.clone(),
        }
    }

    pub fn pc_mode(&self) -> &str {
        if self.lights_out || self.pc.brightness == 0 {
            "lights_out"
        } else {
            self.pc.effect.as_str()
        }
    }

    pub fn kb_mode(&self) -> &str {
        if self.lights_out {
            "lights_out"
        } else if self.sync_keyboard_with_pc {
            self.pc_mode()
        } else if self.keyboard.brightness == 0 {
            "lights_out"
        } else {
            self.keyboard.effect.as_str()
        }
    }

    pub fn is_parked(&self) -> bool {
        is_static_mode(self.pc_mode()) && is_static_mode(self.kb_mode())
    }

    /// Parking is only allowed when no zone-identify flash is active.
    pub fn should_park(&self, identify_active: bool) -> bool {
        !identify_active && self.is_parked()
    }

    pub fn is_parked_with_identify(&self, identify_zone: Option<&str>) -> bool {
        let identify_active = matches!(identify_zone, Some(z) if !z.trim().is_empty());
        self.should_park(identify_active)
    }

    pub fn needs_audio(&self) -> bool {
        matches!(self.pc_mode(), "audio_horizon" | "audio")
            || matches!(self.kb_mode(), "audio_horizon" | "audio")
    }

    pub fn needs_ambient(&self) -> bool {
        self.pc_mode() == "ambient" || self.kb_mode() == "ambient"
    }
}

/// Snapshot of everything the renderer needs from the sensor threads.
#[derive(Clone, Debug)]
pub struct SensorsSnapshot {
    /// Seconds since the current effect started.
    pub t: f32,
    /// Raw normalized WASAPI loopback level 0..1 (no reactivity applied).
    pub audio: f32,
    /// Smoothed screen ambience RGB 0..1 (display sRGB average).
    pub ambient: [f32; 3],
    /// Linearized 16x9 screen grid (row-major, top-down) from `AmbientSensor`.
    pub ambient_grid: Option<AmbientGrid>,
    /// GPU temperature in Celsius (0 if unavailable).
    pub temp_c: i32,
}

impl Default for SensorsSnapshot {
    fn default() -> Self {
        Self {
            t: 0.0,
            audio: 0.0,
            ambient: [0.0, 0.0, 0.0],
            ambient_grid: None,
            temp_c: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Color science: strict ASCII hex + sRGB <-> Linear <-> Oklab
// ---------------------------------------------------------------------------

/// Strict zero-panic ASCII hex parser. Accepts optional `#`, 6-digit or
/// 3-digit hex; never slices UTF-8 bytes and rejects non-ASCII input.
pub fn parse_hex_ascii(hex: &str) -> Option<[u8; 3]> {
    let trimmed = hex.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if !hex.is_ascii() {
        return None;
    }
    let bytes = hex.as_bytes();
    let nibble = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    match bytes.len() {
        6 => {
            let r = (nibble(bytes[0])? << 4) | nibble(bytes[1])?;
            let g = (nibble(bytes[2])? << 4) | nibble(bytes[3])?;
            let b = (nibble(bytes[4])? << 4) | nibble(bytes[5])?;
            Some([r, g, b])
        }
        3 => {
            let r = nibble(bytes[0])?;
            let g = nibble(bytes[1])?;
            let b = nibble(bytes[2])?;
            Some([r * 17, g * 17, b * 17])
        }
        _ => None,
    }
}

/// Legacy helper returning `[f32; 3]` in 0..255 with a cyan fallback.
#[allow(dead_code)]
pub fn hex_to_rgb(hex: &str) -> [f32; 3] {
    match parse_hex_ascii(hex) {
        Some([r, g, b]) => [r as f32, g as f32, b as f32],
        None => [0.0, 229.0, 255.0],
    }
}

#[inline]
fn finite01(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub fn srgb_to_linear(c: f32) -> f32 {
    let x = finite01(c);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb(c: f32) -> f32 {
    let x = finite01(c);
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

/// sRGB 0..1 -> Oklab `[L, a, b]`.
#[allow(clippy::excessive_precision)]
pub fn rgb_to_oklab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let lr = srgb_to_linear(r);
    let lg = srgb_to_linear(g);
    let lb = srgb_to_linear(b);
    let l = (0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb).cbrt();
    let m = (0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb).cbrt();
    let s = (0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

/// Oklab `[L, a, b]` -> linear sRGB (unclamped).
#[allow(clippy::excessive_precision)]
pub fn oklab_to_linear_rgb(lab: [f32; 3]) -> [f32; 3] {
    let l_ = lab[0] + 0.3963377774 * lab[1] + 0.2158037573 * lab[2];
    let m_ = lab[0] - 0.1055613458 * lab[1] - 0.0638541728 * lab[2];
    let s_ = lab[0] - 0.0894841775 * lab[1] - 1.2914855480 * lab[2];
    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ]
}

/// Linear RGB channel -> display sRGB byte (preview).
pub fn linear_to_srgb_u8(c: f32) -> u8 {
    let s = linear_to_srgb(finite01(c));
    (finite01(s) * 255.0).round() as u8
}

/// Linear RGB channel -> physical LED PWM byte. `gamma` is `led_gamma`
/// (1.0..=3.0, default 2.2); gamma 2.2 maps to linear duty, lower lifts
/// shadows, higher deepens obsidian blacks.
pub fn linear_to_led_pwm_u8(c: f32, gamma: f32) -> u8 {
    let g = if gamma.is_finite() {
        gamma.clamp(1.0, 3.0)
    } else {
        2.2
    };
    let x = finite01(c).powf(g / 2.2);
    (finite01(x) * 255.0).round() as u8
}

// ---------------------------------------------------------------------------
// Oklab palette (pre-parsed once per frame)
// ---------------------------------------------------------------------------

struct Palette {
    stops: Vec<[f32; 3]>,
}

impl Palette {
    fn from_colors(colors: &[String]) -> Self {
        let mut stops = Vec::with_capacity(colors.len().clamp(1, 5));
        for raw in colors.iter().take(5) {
            if let Some([r, g, b]) = parse_hex_ascii(raw) {
                stops.push(rgb_to_oklab(
                    r as f32 / 255.0,
                    g as f32 / 255.0,
                    b as f32 / 255.0,
                ));
            }
        }
        if stops.is_empty() {
            let [r, g, b] = parse_hex_ascii("#00E5FF").unwrap_or([0, 229, 255]);
            stops.push(rgb_to_oklab(
                r as f32 / 255.0,
                g as f32 / 255.0,
                b as f32 / 255.0,
            ));
        }
        Self { stops }
    }

    fn len(&self) -> usize {
        self.stops.len()
    }

    fn sample(&self, t: f32, wrap: bool) -> [f32; 3] {
        let n = self.stops.len();
        if n == 1 {
            return self.stops[0];
        }
        let safe_t = if t.is_finite() { t } else { 0.0 };
        let u = if wrap {
            let f = safe_t - safe_t.floor();
            if f < 0.0 {
                f + 1.0
            } else {
                f
            }
        } else {
            finite01(safe_t)
        };
        let scaled = if wrap {
            u * n as f32
        } else {
            u * (n - 1) as f32
        };
        let floor = scaled.floor();
        let i0 = ((floor as i32).max(0) as usize) % n;
        let i1 = if wrap {
            (i0 + 1) % n
        } else {
            (i0 + 1).min(n - 1)
        };
        let f = finite01(scaled - floor);
        // Smoothstep for silk transitions.
        let s = f * f * (3.0 - 2.0 * f);
        let c0 = self.stops[i0];
        let c1 = self.stops[i1];
        [
            c0[0] + (c1[0] - c0[0]) * s,
            c0[1] + (c1[1] - c0[1]) * s,
            c0[2] + (c1[2] - c0[2]) * s,
        ]
    }
}

// ---------------------------------------------------------------------------
// 2D spatial helpers (mirrors ui/app.js mathematically)
// ---------------------------------------------------------------------------

#[inline]
fn clamp01(x: f32) -> f32 {
    finite01(x)
}

#[inline]
fn fract(x: f32) -> f32 {
    let f = x - x.floor();
    if f < 0.0 {
        f + 1.0
    } else {
        f
    }
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn hash2(x: f32, y: f32) -> f32 {
    let n = (x * 127.1 + y * 311.7).sin() * 43_758.547;
    n - n.floor()
}

fn vnoise(x: f32, y: f32) -> f32 {
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash2(ix, iy);
    let b = hash2(ix + 1.0, iy);
    let c = hash2(ix, iy + 1.0);
    let d = hash2(ix + 1.0, iy + 1.0);
    a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy
}

fn fbm(mut x: f32, mut y: f32) -> f32 {
    let mut v = 0.0;
    let mut amp = 0.54;
    for _ in 0..3 {
        v += amp * vnoise(x, y);
        x = x * 2.03 + 13.7;
        y = y * 2.01 + 7.3;
        amp *= 0.5;
    }
    v
}

fn transform_coords(x: f32, y: f32, direction: &str) -> (f32, f32) {
    match direction {
        "reverse" => (1.0 - x, y),
        "diagonal" => ((x + y) * 0.7, (y - x + 1.0) * 0.7),
        "radial_out" | "radial_in" => {
            let dx = x - 0.5;
            let dy = y - 0.5;
            let r = (dx * dx + dy * dy).sqrt() * 1.42;
            let a = dy.atan2(dx) / (2.0 * PI) + 0.5;
            if direction == "radial_out" {
                (r, a)
            } else {
                (1.0 - r, a)
            }
        }
        _ => (x, y),
    }
}

/// True 2D LED coordinate `(lx, ly)` in `[0,1]^2` for LED `index` of `count`
/// in a zone, derived from `(x, y, width, height, angle)`.
/// `x,y` are the zone center; the strip length is `height` when vertical
/// (angle near 90/270) and `width` otherwise, rotated by `angle`.
pub fn zone_led_coord(zone: &ZoneConfig, index: usize, count: usize) -> (f32, f32) {
    let n = count.max(1);
    let norm = if n <= 1 {
        0.5
    } else {
        index as f32 / (n - 1) as f32
    };
    let angle_deg = if zone.angle.is_finite() {
        zone.angle.rem_euclid(360.0)
    } else {
        0.0
    };
    let vertical = (angle_deg - 90.0).abs() < 45.0 || (angle_deg - 270.0).abs() < 45.0;
    let length = if vertical { zone.height } else { zone.width };
    let length = if length.is_finite() && length > 0.0 {
        length
    } else {
        0.1
    };
    let local = (norm - 0.5) * length;
    let rad = angle_deg.to_radians();
    let cx = if zone.x.is_finite() { zone.x } else { 0.5 };
    let cy = if zone.y.is_finite() { zone.y } else { 0.5 };
    let lx = (cx + local * rad.cos()).clamp(0.0, 1.0);
    let ly = (cy + local * rad.sin()).clamp(0.0, 1.0);
    (lx, ly)
}

/// Bilinear sample of the linearized 16x9 ambient grid at normalized (x,y).
pub fn sample_ambient_grid(grid: &AmbientGrid, x: f32, y: f32) -> [f32; 3] {
    let x = clamp01(x);
    let y = clamp01(y);
    let gx = x * (AMBIENT_GRID_W as f32 - 1.0);
    let gy = y * (AMBIENT_GRID_H as f32 - 1.0);
    let x_floor = gx.floor();
    let y_floor = gy.floor();
    let x0 = (x_floor as usize).min(AMBIENT_GRID_W - 1);
    let y0 = (y_floor as usize).min(AMBIENT_GRID_H - 1);
    let x1 = (x0 + 1).min(AMBIENT_GRID_W - 1);
    let y1 = (y0 + 1).min(AMBIENT_GRID_H - 1);
    let tx = finite01(gx - x_floor);
    let ty = finite01(gy - y_floor);
    let c00 = grid[y0 * AMBIENT_GRID_W + x0];
    let c10 = grid[y0 * AMBIENT_GRID_W + x1];
    let c01 = grid[y1 * AMBIENT_GRID_W + x0];
    let c11 = grid[y1 * AMBIENT_GRID_W + x1];
    let top = lerp3(c00, c10, tx);
    let bottom = lerp3(c01, c11, tx);
    lerp3(top, bottom, ty)
}

fn sample_ambient_linear(
    sensors: &SensorsSnapshot,
    x: f32,
    y: f32,
    palette: &Palette,
) -> [f32; 3] {
    if let Some(grid) = sensors.ambient_grid.as_ref() {
        return sample_ambient_grid(grid, x, y);
    }
    let a = sensors.ambient;
    let maxc = a[0].max(a[1]).max(a[2]);
    if maxc.is_finite() && maxc > 0.004 {
        let norm = [a[0] / maxc, a[1] / maxc, a[2] / maxc];
        let luma = 0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2];
        let lit = (0.035 + 0.965 * luma.sqrt()).min(1.0);
        [
            srgb_to_linear(norm[0] * lit),
            srgb_to_linear(norm[1] * lit),
            srgb_to_linear(norm[2] * lit),
        ]
    } else {
        let lab = palette.sample(0.0, false);
        let lin = oklab_to_linear_rgb([lab[0] * 0.35, lab[1], lab[2]]);
        [
            finite01(lin[0]),
            finite01(lin[1]),
            finite01(lin[2]),
        ]
    }
}

// ---------------------------------------------------------------------------
// Shader evaluation (all 18 v2 2D spatial shaders)
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn eval_shader_linear(
    cfg: &EffectConfig,
    mode: &str,
    direction: &str,
    pal: &Palette,
    x: f32,
    y: f32,
    t: f32,
    sensors: &SensorsSnapshot,
) -> [f32; 3] {
    if mode == "lights_out" {
        return [0.0, 0.0, 0.0];
    }

    if mode == "ambient" {
        let sampled = sample_ambient_linear(sensors, x, y, pal);
        let bright = cfg.brightness.min(100) as f32 / 100.0;
        return [
            finite01(sampled[0] * bright),
            finite01(sampled[1] * bright),
            finite01(sampled[2] * bright),
        ];
    }

    let spd = 0.15 + (cfg.speed.min(100) as f32 / 100.0) * 1.65;
    let scl = 0.6 + (cfg.scale.clamp(10, 100) as f32 / 100.0) * 2.8;
    let contrast = cfg.contrast.min(100) as f32 / 100.0;
    let (ux, uy) = transform_coords(x, y, direction);
    let time = t * spd;

    let mut sample_t: f32;
    let mut luma_boost: f32;
    let mut glint = 0.0_f32;

    match mode {
        "nebula" => {
            let qx = fbm(ux * scl * 1.1 + time * 0.18, uy * scl * 1.1 - time * 0.12);
            let qy = fbm(
                ux * scl * 1.1 - time * 0.14 + 5.2,
                uy * scl * 1.1 + time * 0.16 + 1.3,
            );
            let n = fbm(
                ux * scl + 1.6 * qx + time * 0.08,
                uy * scl + 1.6 * qy - time * 0.06,
            );
            sample_t = clamp01((n - 0.18) * 1.45);
            luma_boost = 0.22 + sample_t.max(0.0).powf(0.9 + contrast * 1.3) * 1.15;
            let sx = (x * 26.0).floor();
            let sy = (y * 16.0).floor();
            let h = hash2(sx, sy);
            if h > 0.945 {
                let tw = (0.5 + 0.5 * (time * 2.8 + h * 90.0).sin())
                    .max(0.0)
                    .powf(6.0);
                glint = tw * 0.55;
            }
        }
        "jade_flow" => {
            let curl = (ux * scl * 2.4
                + time * 0.7
                + (uy * scl * 2.1 - time * 0.45).cos() * 1.8)
                .sin();
            let w = fbm(
                ux * scl * 1.25 + curl * 0.45 + time * 0.22,
                uy * scl * 1.25 - time * 0.15,
            );
            let vein = (1.0 - (w * 2.0 - 1.05).abs()).max(0.0).powf(2.2);
            sample_t = clamp01(w * 0.75 + vein * 0.35);
            luma_boost = 0.14
                + sample_t.max(0.0).powf(1.0 + contrast * 1.4) * 1.15
                + vein * 0.25;
        }
        "ripples" => {
            let c1x = 0.5 + 0.24 * (time * 0.45).sin();
            let c1y = 0.5 + 0.22 * (time * 0.38).cos();
            let c2x = 0.5 - 0.26 * (time * 0.33).cos();
            let c2y = 0.5 + 0.24 * (time * 0.51).sin();
            let d1 = ((x - c1x) * (x - c1x) + (y - c1y) * (y - c1y)).sqrt();
            let d2 = ((x - c2x) * (x - c2x) + (y - c2y) * (y - c2y)).sqrt();
            let freq = 5.5 * scl;
            let r1 = 0.5 + 0.5 * (d1 * freq - time * 2.4).sin();
            let r2 = 0.5 + 0.5 * (d2 * freq - time * 2.0 + 1.7).sin();
            let v = r1 * 0.58 + r2 * 0.42;
            sample_t = clamp01(v);
            luma_boost = 0.16 + v.max(0.0).powf(1.1 + contrast * 1.4) * 1.1;
        }
        "aurora" => {
            let wave = (ux * scl * 2.6 + time * 0.55).sin() * 0.22
                + (ux * scl * 4.7 - time * 0.85).sin() * 0.10;
            let dist = ((uy - 0.5) - wave).abs();
            let curtain = (-dist * dist * (8.0 + contrast * 14.0)).exp();
            let shimmer = 0.75 + 0.25 * (ux * 14.0 + time * 2.1 + uy * 4.0).sin();
            sample_t = clamp01(ux * 0.45 + curtain * 0.55 + 0.12 * (time * 0.3).sin());
            luma_boost = 0.12 + curtain * shimmer * 1.18;
        }
        "storm" => {
            let cloud = fbm(ux * scl * 1.4 + time * 0.35, uy * scl * 1.4 - time * 0.12);
            sample_t = clamp01(cloud * 0.85);
            let bolt_bucket = (time * 1.6).floor();
            let bolt_seed = hash2(bolt_bucket, 3.17);
            let mut flash = 0.0_f32;
            if bolt_seed > 0.62 {
                let phase = time * 1.6 - bolt_bucket;
                let env = (-phase * 7.5).exp();
                let bx = hash2(bolt_bucket, 9.2);
                let d = (ux - bx - (uy * 9.0 + bolt_bucket).sin() * 0.08).abs();
                flash = env * (-d * 14.0).exp();
            }
            luma_boost = 0.16 + cloud.max(0.0).powf(1.2 + contrast) * 0.95 + flash * 1.4;
            if flash > 0.35 {
                sample_t = (sample_t + flash * 0.65).min(1.0);
            }
            glint = flash * 0.55;
        }
        "visor" => {
            let scan = 0.5 + 0.46 * (time * 1.75).sin();
            let d = (ux - scan).abs();
            let beam = (-d * d * (24.0 + contrast * 52.0)).exp();
            let trail = (-d * 6.5).exp() * 0.45;
            sample_t = clamp01(0.2 + beam * 0.8);
            luma_boost = 0.04 + beam * 1.25 + trail * 0.5;
            glint = beam.max(0.0).powf(4.0) * 0.35;
        }
        "liquid" => {
            let a = (ux * scl * 2.2 + time * 0.75).sin();
            let b = (uy * scl * 2.2 - time * 0.6).cos();
            let c = ((ux + uy) * scl * 1.8 + time * 0.55).sin();
            let d = ((((ux - 0.5) * (ux - 0.5) + (uy - 0.5) * (uy - 0.5)).sqrt() * scl * 3.2)
                - time * 0.9)
                .cos();
            let v = 0.5 + 0.5 * ((a + b + c + d) * 0.25);
            sample_t = fract(v + time * 0.06);
            luma_boost = 0.24 + v.max(0.0).powf(0.8 + contrast * 1.1) * 1.05;
        }
        "ember" => {
            let rise = fbm(ux * scl * 1.8, (1.0 - uy) * scl * 1.6 - time * 1.05);
            let heat = clamp01((1.0 - uy) * 0.75 + rise * 0.65 - 0.22);
            sample_t = heat;
            luma_boost = 0.10 + heat.max(0.0).powf(1.1 + contrast * 1.2) * 1.25;
        }
        "starfield" => {
            let bg = fbm(ux * 1.6 + time * 0.06, uy * 1.6) * 0.35;
            sample_t = bg;
            luma_boost = 0.16 + bg * 0.45;
            let gx = (x * 20.0).floor();
            let gy = (y * 12.0).floor();
            let h = hash2(gx, gy);
            if h > 0.80 {
                let pulse = (0.5 + 0.5 * (time * (1.2 + h * 2.6) + h * 50.0).sin())
                    .max(0.0)
                    .powf(5.0);
                if pulse > 0.12 {
                    sample_t = (0.55 + pulse * 0.45).min(1.0);
                    luma_boost = luma_boost.max(0.25 + pulse * 1.15);
                    glint = pulse * 0.45;
                }
            }
        }
        "prism" => {
            let wave =
                ux * 0.75 + uy * 0.35 + 0.15 * (uy * scl * 3.0 + time * 0.8).sin() - time * 0.28;
            let caustic = 0.5 + 0.5 * (ux * scl * 3.5 - uy * scl * 2.5 + time * 1.1).sin();
            sample_t = fract(wave);
            luma_boost = 0.35 + caustic.max(0.0).powf(0.8 + contrast) * 0.85;
        }
        "multizone" => {
            let drift = 0.06 * (time * 0.4).sin();
            sample_t = clamp01(ux * 0.8 + uy * 0.2 + drift);
            luma_boost = 0.78 + 0.22 * (1.0 - contrast * 0.4);
        }
        "breathe" => {
            let phase = time * 0.65 - (ux * 0.35 + uy * 0.35);
            let br = (0.5 + 0.5 * phase.sin()).max(0.0).powf(1.6 + contrast);
            sample_t = clamp01(0.2 + br * 0.75);
            luma_boost = 0.14 + br * 1.02;
        }
        "meteor" => {
            let lane = (uy * 4.0 + 0.5).floor();
            let offset = hash2(lane, 11.3);
            let head = (time * (0.55 + offset * 0.4) + offset).rem_euclid(1.35) - 0.15;
            let d = head - ux;
            let tail = if (0.0..0.52).contains(&d) {
                (-d * (6.5 + contrast * 6.0)).exp()
            } else {
                0.0
            };
            sample_t = clamp01(0.15 + tail * 0.85);
            luma_boost = 0.08 + tail * 1.25;
            glint = tail.max(0.0).powf(4.0) * 0.4;
        }
        "audio_horizon" => {
            let raw_audio = if sensors.audio.is_finite() {
                clamp01(sensors.audio)
            } else {
                0.0
            };
            // Reactivity applied exactly once to the raw normalized sensor level.
            let react_gain = 0.5 + cfg.reactivity.min(100) as f32 / 60.0;
            let level = (raw_audio * react_gain).min(1.0);
            let synth = 0.32
                + 0.28 * (time * 3.4).sin() * (time * 1.7 + ux * 4.0).sin();
            let amp = level.max(synth * 0.7);
            let bar = (-(uy - 0.5).abs() * (4.5 - amp * 3.2)).exp();
            sample_t = clamp01(ux * 0.65 + bar * 0.35);
            luma_boost = 0.14 + bar * (0.55 + amp * 0.85);
        }
        "thermal" => {
            let temp = if sensors.temp_c > 0 {
                sensors.temp_c as f32
            } else {
                46.0
            };
            let norm = clamp01((temp - 32.0) / 52.0);
            sample_t = clamp01(norm + 0.08 * (ux * 4.0 + time * 1.1).sin());
            luma_boost = 0.72 + 0.28 * (0.5 + 0.5 * (time * 1.4 - uy * 2.0).sin());
        }
        _ => {
            sample_t = if pal.len() > 1 {
                clamp01(ux * 0.85 + uy * 0.15)
            } else {
                0.0
            };
            luma_boost = 0.96;
        }
    }

    let wrap = mode == "prism" || mode == "liquid";
    let lab = pal.sample(sample_t, wrap);
    let bright = cfg.brightness.min(100) as f32 / 100.0;
    let l = clamp01(lab[0] * luma_boost * (0.35 + 0.65 * bright) + glint);
    let chroma_scale = (luma_boost * (1.0 - glint * 0.6)).clamp(0.25, 1.15);
    let lin = oklab_to_linear_rgb([l, lab[1] * chroma_scale, lab[2] * chroma_scale]);
    [
        clamp01(lin[0]),
        clamp01(lin[1]),
        clamp01(lin[2]),
    ]
}

// ---------------------------------------------------------------------------
// Zone & frame renderer
// ---------------------------------------------------------------------------

fn effective_count(key: &str, count: u32) -> usize {
    count.clamp(1, zone_led_cap(key)) as usize
}

#[allow(clippy::too_many_arguments)]
fn render_zone_pair(
    cfg: &EffectConfig,
    mode: &str,
    pal: &Palette,
    zone: &ZoneConfig,
    led_count: usize,
    t: f32,
    sensors: &SensorsSnapshot,
    gamma: f32,
    blackout: bool,
) -> (Vec<[u8; 3]>, Vec<[u8; 3]>) {
    let n = led_count.max(1);
    if blackout
        || mode == "lights_out"
        || !zone.enabled
        || zone.brightness == 0
        || cfg.brightness == 0
    {
        return (vec![[0, 0, 0]; n], vec![[0, 0, 0]; n]);
    }

    let direction = canonical_direction(&cfg.direction);
    let zone_factor = zone.brightness.min(100) as f32 / 100.0;
    let mut preview = Vec::with_capacity(n);
    let mut hardware = Vec::with_capacity(n);

    for i in 0..n {
        let (lx, ly) = zone_led_coord(zone, i, n);
        let lin = eval_shader_linear(cfg, mode, direction, pal, lx, ly, t, sensors);
        let r = finite01(lin[0] * zone_factor);
        let g = finite01(lin[1] * zone_factor);
        let b = finite01(lin[2] * zone_factor);
        preview.push([
            linear_to_srgb_u8(r),
            linear_to_srgb_u8(g),
            linear_to_srgb_u8(b),
        ]);
        hardware.push([
            linear_to_led_pwm_u8(r, gamma),
            linear_to_led_pwm_u8(g, gamma),
            linear_to_led_pwm_u8(b, gamma),
        ]);
    }
    (preview, hardware)
}

fn apply_identify(colors: &mut FrameColors, target: &str, t: f32) {
    // Cosine pulse starting at full white [255,255,255] at t=0, oscillating
    // between 56% and 100% brightness for crisp visual identification.
    let pulse = 0.78 + 0.22 * (t * TAU * 2.0).cos();
    let white = (finite01(pulse) * 255.0).round() as u8;
    let dim = |v: u8| -> u8 { ((v as f32) * IDENTIFY_DIM_FACTOR).round().clamp(0.0, 255.0) as u8 };
    for (key, leds) in colors.iter_mut() {
        if key == target {
            for px in leds.iter_mut() {
                *px = [white, white, white];
            }
        } else {
            for px in leds.iter_mut() {
                px[0] = dim(px[0]);
                px[1] = dim(px[1]);
                px[2] = dim(px[2]);
            }
        }
    }
}

/// Render one complete scene into both display-preview and physical-LED
/// hardware color frames. Palettes are parsed once per call; no per-LED
/// string parsing or EffectConfig cloning occurs.
pub fn render_frame_pair(
    scene: &SceneConfig,
    sensors: &SensorsSnapshot,
    gamma: f32,
    identify_zone: Option<&str>,
) -> RenderedPair {
    let gamma = if gamma.is_finite() {
        gamma.clamp(1.0, 3.0)
    } else {
        2.2
    };

    let pc_pal = Palette::from_colors(&scene.pc.colors);
    let kb_pal = Palette::from_colors(&scene.keyboard.colors);

    let pc_mode = canonical_effect(scene.pc_mode());
    let kb_mode = canonical_effect(scene.kb_mode());
    let blackout = scene.lights_out;

    let z = &scene.zones;
    let t = sensors.t;

    let mobo_n = effective_count("mobo", z.mobo.led_count);
    let argb1_n = effective_count("argb1", z.argb1.led_count);
    let argb2_n = effective_count("argb2", z.argb2.led_count);
    let argb3_n = effective_count("argb3", z.argb3.led_count);
    let ram1_n = effective_count("ram1", z.ram1.led_count);
    let ram2_n = effective_count("ram2", z.ram2.led_count);
    let kb_n = effective_count("keyboard", z.keyboard.led_count);

    let (mobo_p, mobo_h) = render_zone_pair(
        &scene.pc, pc_mode, &pc_pal, &z.mobo, mobo_n, t, sensors, gamma, blackout,
    );
    let (argb1_p, argb1_h) = render_zone_pair(
        &scene.pc, pc_mode, &pc_pal, &z.argb1, argb1_n, t, sensors, gamma, blackout,
    );
    let (argb2_p, argb2_h) = render_zone_pair(
        &scene.pc, pc_mode, &pc_pal, &z.argb2, argb2_n, t, sensors, gamma, blackout,
    );
    let (argb3_p, argb3_h) = render_zone_pair(
        &scene.pc, pc_mode, &pc_pal, &z.argb3, argb3_n, t, sensors, gamma, blackout,
    );
    let (ram1_p, ram1_h) = render_zone_pair(
        &scene.pc, pc_mode, &pc_pal, &z.ram1, ram1_n, t, sensors, gamma, blackout,
    );
    let (ram2_p, ram2_h) = render_zone_pair(
        &scene.pc, pc_mode, &pc_pal, &z.ram2, ram2_n, t, sensors, gamma, blackout,
    );
    let (kb_p, kb_h) = if blackout {
        (vec![[0, 0, 0]; kb_n], vec![[0, 0, 0]; kb_n])
    } else if scene.sync_keyboard_with_pc {
        render_zone_pair(
            &scene.pc, kb_mode, &pc_pal, &z.keyboard, kb_n, t, sensors, gamma, blackout,
        )
    } else {
        render_zone_pair(
            &scene.keyboard,
            kb_mode,
            &kb_pal,
            &z.keyboard,
            kb_n,
            t,
            sensors,
            gamma,
            blackout,
        )
    };

    let mut pair = RenderedPair {
        preview: FrameColors {
            mobo: mobo_p,
            argb1: argb1_p,
            argb2: argb2_p,
            argb3: argb3_p,
            ram1: ram1_p,
            ram2: ram2_p,
            keyboard: kb_p,
        },
        hardware: FrameColors {
            mobo: mobo_h,
            argb1: argb1_h,
            argb2: argb2_h,
            argb3: argb3_h,
            ram1: ram1_h,
            ram2: ram2_h,
            keyboard: kb_h,
        },
    };

    if let Some(target) = identify_zone {
        let target = target.trim();
        if !target.is_empty() {
            apply_identify(&mut pair.preview, target, t);
            apply_identify(&mut pair.hardware, target, t);
        }
    }

    pair
}

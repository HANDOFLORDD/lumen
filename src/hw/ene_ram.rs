//! Pure-Rust universal DDR4/DDR5 SMBus RGB RAM driver via PawnIO.
//!
//! Transport: PawnIO (`PawnIOLib.dll` loaded strictly from trusted system paths
//! `%ProgramFiles%\PawnIO\PawnIOLib.dll` or `%SystemRoot%\System32\PawnIOLib.dll`)
//! with automatic SMBus host controller selection across AMD PIIX4
//! (`SmbusPIIX4.bin`), Intel PCH (`SmbusI801.bin`), Intel IMC
//! (`SmbusIntelSkylakeIMC.bin`), and Nuvoton (`SmbusNCT6793.bin`), serialized
//! through `Global\Access_SMBUS.HTP.Method` with a bounded 300 ms timeout.
//!
//! Supported RGB RAM families (zero-risk signature verification before any LED write):
//! 1. **ENE Aura DDR4 / DDR5** (G.Skill Trident Z/Neo/Royal/Z5, TeamGroup T-Force
//!    Delta, XPG Spectrix, Biwin, Patriot Viper, Silicon Power, GeIL)
//! 2. **Corsair DRAM DDR4 / DDR5** (Vengeance RGB Pro / Pro SL / RS / DDR5,
//!    Dominator Platinum RGB DDR4 / DDR5, Dominator Titanium RGB DDR5)
//! 3. **Kingston Fury DDR4 / DDR5** (Fury Beast, Fury Beast White, Fury Renegade)
//! 4. **Crucial Ballistix RGB DDR4** (Micron / Ballistix Tactical Tracer & RGB)
//!
//! PawnIO modules embedded in `assets/Smbus*.bin` are unmodified signed binaries
//! from the official `namazso/PawnIO.Modules` v0.2.12 release (see
//! `docs/PAWNIO_MODULES.md` for upstream source and SHA-256 checksums).

use libloading::Library;
use std::ffi::{c_char, c_void};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

const SMBUS_PIIX4_BIN: &[u8] = include_bytes!("../../assets/SmbusPIIX4.bin");
const SMBUS_I801_BIN: &[u8] = include_bytes!("../../assets/SmbusI801.bin");
const SMBUS_SKYLAKE_IMC_BIN: &[u8] = include_bytes!("../../assets/SmbusIntelSkylakeIMC.bin");
const SMBUS_NCT6793_BIN: &[u8] = include_bytes!("../../assets/SmbusNCT6793.bin");

const SMBUS_MUTEX_NAME: windows::core::PCWSTR = w!("Global\\Access_SMBUS.HTP.Method");
const SMBUS_MUTEX_TIMEOUT_MS: u32 = 300;
const ERR_MUTEX_UNAVAILABLE: i32 = -101;
const ERR_MUTEX_TIMEOUT: i32 = -102;

/// Primary 7-bit ENE Aura SMBus addresses (0x71/0x73 probed first for A2/B2 dual-channel kits).
pub const ENE_PRIMARY_ADDRS: [u8; 8] = [0x71, 0x73, 0x70, 0x72, 0x74, 0x75, 0x76, 0x77];
/// Extended ENE Aura SMBus addresses (verified with strict 0xA0..0xAF counter check first).
const ENE_EXTRA_ADDRS: [u8; 8] = [0x4F, 0x66, 0x67, 0x39, 0x3A, 0x3B, 0x3C, 0x3D];
/// Corsair Vengeance Pro / Dominator Platinum / Titanium DDR4 & DDR5 SMBus addresses.
const CORSAIR_DRAM_ADDRS: [u8; 16] = [
    0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E,
    0x1F,
];
/// Kingston Fury Beast / Renegade DDR5 (0x60..0x67) and DDR4 (0x58..0x5F) SMBus addresses.
const KINGSTON_DDR5_ADDRS: [u8; 8] = [0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67];
const KINGSTON_DDR4_ADDRS: [u8; 8] = [0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F];
/// Crucial Ballistix RGB DDR4 SMBus addresses.
const CRUCIAL_DRAM_ADDRS: [u8; 8] = [0x39, 0x3A, 0x3B, 0x3C, 0x20, 0x21, 0x22, 0x23];

const MAX_STICKS: usize = 4;

const I2C_SMBUS_WRITE: u8 = 0;
const I2C_SMBUS_READ: u8 = 1;
const I2C_SMBUS_BYTE_DATA: u8 = 2;
const I2C_SMBUS_WORD_DATA: u8 = 3;
const I2C_SMBUS_BLOCK_DATA: u8 = 5;

// ENE Aura registers
const REG_DEVICE_NAME: u16 = 0x1000;
const REG_CONFIG_TABLE: u16 = 0x1C00;
const REG_DIRECT_MODE: u16 = 0x8020;
const REG_DIRECT_MODE_2: u16 = 0x8021;
const REG_COLOR_APPLY_REF: u16 = 0x802F;
const REG_COLOR_APPLY_DDR5: u16 = 0x80A0;
const REG_COLOR_V1: u16 = 0x8000;
const REG_COLOR_V2: u16 = 0x8100;

// Corsair DRAM registers
const CORSAIR_REG_COLOR_BLOCK_1: u8 = 0x31;
const CORSAIR_REG_COLOR_BLOCK_2: u8 = 0x32;
const CORSAIR_REG_SIG_1: u8 = 0x43;
const CORSAIR_REG_SIG_2: u8 = 0x44;

// Kingston Fury registers
const FURY_REG_MODEL: u8 = 0x06;
const FURY_REG_APPLY: u8 = 0x08;
const FURY_REG_MODE: u8 = 0x09;
const FURY_REG_BASE_RED: u8 = 0x50;
const FURY_BEGIN_TRANSFER: u8 = 0x53;
const FURY_END_TRANSFER: u8 = 0x44;
const FURY_MODE_DIRECT: u8 = 0x10;

// Crucial Ballistix registers
const CRUCIAL_REG_MICRON_1: u16 = 0x1025;
const CRUCIAL_REG_MICRON_2: u16 = 0x1030;
const CRUCIAL_REG_DIRECT_R: u16 = 0x8300;
const CRUCIAL_REG_DIRECT_G: u16 = 0x8340;
const CRUCIAL_REG_DIRECT_B: u16 = 0x8380;

/// Minimum spacing between RAM color frames (~25 Hz) so the SMBus never saturates.
const RAM_MIN_FRAME_INTERVAL: Duration = Duration::from_millis(40);
/// Kingston Fury uses byte writes with bus turnaround; cap at ~10 Hz.
const FURY_MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);
/// Consecutive streaming errors before a stick is marked offline.
const RAM_WRITE_ERROR_THRESHOLD: u32 = 8;

type PawnioOpen = unsafe extern "system" fn(*mut *mut c_void) -> i32;
type PawnioLoad = unsafe extern "system" fn(*mut c_void, *const u8, usize) -> i32;
type PawnioExecute = unsafe extern "system" fn(
    *mut c_void,
    *const c_char,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
type PawnioClose = unsafe extern "system" fn(*mut c_void) -> i32;

/// RAII guard for the global SMBus mutex with a bounded 300 ms wait.
/// Never waits `INFINITE` and never runs unlocked SMBus traffic.
struct SmbusGuard {
    handle: HANDLE,
}

impl SmbusGuard {
    fn acquire(mutex: Option<HANDLE>) -> Result<Self, i32> {
        let Some(handle) = mutex else {
            return Err(ERR_MUTEX_UNAVAILABLE);
        };
        if handle.0.is_null() {
            return Err(ERR_MUTEX_UNAVAILABLE);
        }
        let r = unsafe { WaitForSingleObject(handle, SMBUS_MUTEX_TIMEOUT_MS) };
        if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
            Ok(Self { handle })
        } else {
            Err(ERR_MUTEX_TIMEOUT)
        }
    }
}

impl Drop for SmbusGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.handle);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RamProto {
    EneV1,
    EneV2,
    CorsairDram,
    KingstonFury,
    CrucialBallistix,
}

#[derive(Clone, Debug)]
pub struct StickInfo {
    /// 7-bit SMBus target address passed to PawnIO.
    pub addr7: u8,
    pub present: bool,
    pub device_name: String,
    pub leds: u32,
    pub color_base: u16,
    pub apply_reg: u16,
    pub proto: RamProto,
    pub detail: String,
    pub last_error: String,
    pub consecutive_errors: u32,
    /// Per-LED last sent colors (used to skip redundant byte writes on Kingston Fury).
    last_rgb: Vec<[u8; 3]>,
}

impl StickInfo {
    fn absent(addr7: u8) -> Self {
        Self {
            addr7,
            present: false,
            device_name: String::new(),
            leds: 8,
            color_base: REG_COLOR_V2,
            apply_reg: REG_COLOR_APPLY_DDR5,
            proto: RamProto::EneV2,
            detail: format!("SMBus 0x{addr7:02X} · not detected"),
            last_error: String::new(),
            consecutive_errors: 0,
            last_rgb: Vec::new(),
        }
    }

    fn running_detail(&self) -> String {
        format!(
            "SMBus 0x{:02X} · {} LEDs · PawnIO ({})",
            self.addr7, self.leds, self.device_name
        )
    }
}

pub struct EneRam {
    _lib: Option<Library>,
    exec_fn: Option<PawnioExecute>,
    close_fn: Option<PawnioClose>,
    handle: *mut c_void,
    handle_open: bool,
    smbus_mutex: Option<HANDLE>,
    pub pawnio_ok: bool,
    pub pawnio_error: String,
    pub bus_name: String,
    pub sticks: Vec<StickInfo>,
    last_write: Option<Instant>,
}

#[inline]
pub fn swap16(reg: u16) -> u16 {
    reg.swap_bytes()
}

/// Standard SMBus CRC-8 (polynomial 0x07, init 0x00) used by Corsair DRAM.
pub fn crc8_smbus(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &byte in data {
        crc ^= byte;
        for _ in 0..8 {
            if (crc & 0x80) != 0 {
                crc = (crc << 1) ^ 0x07;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn proto_from_ene_name(name: &str) -> Option<(RamProto, u16)> {
    match name.trim() {
        // V1 (ColorCtl = 0x8000)
        "LED-0116" | "AUMA0-E8K4-0101" | "DIMM_LED-0102" | "DIMM_LED-0103" => {
            Some((RamProto::EneV1, REG_COLOR_V1))
        }
        // V2 (ColorCtl = 0x8100)
        "AUDA0-E6K5-0101" | "AUDA0-E6K5-0102" | "AUDA0-E6K5-0103" | "AUMA0-E6K5-0104"
        | "AUMA0-E6K5-0105" | "AUMA0-E6K5-0106" | "AUMA0-E6K5-0107" | "AUMA0-E6K5-0108"
        | "AUMA0-E6K5-0109" => Some((RamProto::EneV2, REG_COLOR_V2)),
        _ => None,
    }
}

/// Resolve trusted absolute paths to `PawnIOLib.dll` (never searches CWD).
fn trusted_pawnio_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        paths.push(PathBuf::from(pf).join("PawnIO").join("PawnIOLib.dll"));
    } else {
        paths.push(PathBuf::from(r"C:\Program Files\PawnIO\PawnIOLib.dll"));
    }
    if let Some(sr) = std::env::var_os("SystemRoot") {
        paths.push(PathBuf::from(sr).join("System32").join("PawnIOLib.dll"));
    }
    paths
}

impl EneRam {
    /// Load PawnIO, auto-select the host SMBus controller, and probe all 4
    /// supported RGB RAM families. Never panics if PawnIO or RAM is absent.
    pub fn open() -> Self {
        let mut loaded_lib: Option<Library> = None;
        let mut last_load_err = String::new();
        for path in trusted_pawnio_paths() {
            if !path.is_file() {
                continue;
            }
            match unsafe { Library::new(&path) } {
                Ok(lib) => {
                    loaded_lib = Some(lib);
                    break;
                }
                Err(e) => {
                    last_load_err = format!("{e}");
                }
            }
        }
        let Some(lib) = loaded_lib else {
            let msg = if last_load_err.is_empty() {
                "PawnIOLib.dll load failed (not installed)".into()
            } else {
                format!("PawnIOLib.dll load failed: {last_load_err}")
            };
            return Self::unavailable(msg);
        };

        let (open_fn, load_fn, exec_fn, close_fn) = {
            let syms = unsafe {
                (
                    lib.get::<PawnioOpen>(b"pawnio_open\0"),
                    lib.get::<PawnioLoad>(b"pawnio_load\0"),
                    lib.get::<PawnioExecute>(b"pawnio_execute\0"),
                    lib.get::<PawnioClose>(b"pawnio_close\0"),
                )
            };
            match syms {
                (Ok(o), Ok(l), Ok(e), Ok(c)) => (*o, *l, *e, *c),
                _ => {
                    return Self::unavailable("PawnIOLib exports missing".into());
                }
            }
        };

        let mut ram = Self {
            _lib: Some(lib),
            exec_fn: Some(exec_fn),
            close_fn: Some(close_fn),
            handle: std::ptr::null_mut(),
            handle_open: false,
            smbus_mutex: None,
            pawnio_ok: false,
            pawnio_error: String::new(),
            bus_name: String::new(),
            sticks: vec![StickInfo::absent(0x71), StickInfo::absent(0x73)],
            last_write: None,
        };

        // The global SMBus mutex is mandatory: never run unlocked traffic.
        match unsafe { CreateMutexW(None, false, SMBUS_MUTEX_NAME) } {
            Ok(h) if !h.0.is_null() => {
                ram.smbus_mutex = Some(h);
            }
            Ok(_) => {
                ram.pawnio_error = "SMBus mutex creation returned null handle".into();
                ram.mark_sticks_unavailable();
                return ram;
            }
            Err(e) => {
                ram.pawnio_error = format!("SMBus mutex unavailable: {e}");
                ram.mark_sticks_unavailable();
                return ram;
            }
        }

        let candidates: [(&str, &[u8], bool); 4] = [
            ("AMD PIIX4", SMBUS_PIIX4_BIN, true),
            ("Intel I801", SMBUS_I801_BIN, false),
            ("Intel IMC", SMBUS_SKYLAKE_IMC_BIN, false),
            ("Nuvoton NCT6793", SMBUS_NCT6793_BIN, false),
        ];

        let mut last_err = String::new();
        for (bus_label, bin, is_piix4) in candidates {
            let mut handle: *mut c_void = std::ptr::null_mut();
            let hr = unsafe { open_fn(&mut handle) };
            if hr != 0 || handle.is_null() {
                last_err = format!("pawnio_open failed (0x{:08X})", hr as u32);
                break;
            }
            let hr_load = unsafe { load_fn(handle, bin.as_ptr(), bin.len()) };
            if hr_load != 0 {
                unsafe {
                    let _ = close_fn(handle);
                }
                last_err = format!("{bus_label} load failed (0x{:08X})", hr_load as u32);
                continue;
            }
            if is_piix4 {
                let input = [0u64; 1];
                let mut out = [0u64; 1];
                let mut ret = 0usize;
                let port_hr = match SmbusGuard::acquire(ram.smbus_mutex) {
                    Ok(_guard) => unsafe {
                        exec_fn(
                            handle,
                            c"ioctl_piix4_port_sel".as_ptr(),
                            input.as_ptr(),
                            1,
                            out.as_mut_ptr(),
                            1,
                            &mut ret,
                        )
                    },
                    Err(e) => e,
                };
                if port_hr != 0 {
                    unsafe {
                        let _ = close_fn(handle);
                    }
                    last_err = format!("{bus_label} port select failed (0x{:08X})", port_hr as u32);
                    continue;
                }
            }
            ram.handle = handle;
            ram.handle_open = true;
            ram.pawnio_ok = true;
            ram.bus_name = bus_label.into();
            ram.probe_all();
            if ram.sticks.iter().any(|s| s.present) {
                return ram;
            }
            if bus_label == "AMD PIIX4" || bus_label == "Intel I801" {
                return ram;
            }
            ram.close_executor();
            ram.pawnio_ok = false;
        }

        if !ram.pawnio_ok {
            ram.pawnio_error = if last_err.is_empty() {
                "No compatible SMBus controller detected".into()
            } else {
                last_err
            };
            ram.mark_sticks_unavailable();
        }
        ram
    }

    fn unavailable(err: String) -> Self {
        let mut ram = Self {
            _lib: None,
            exec_fn: None,
            close_fn: None,
            handle: std::ptr::null_mut(),
            handle_open: false,
            smbus_mutex: None,
            pawnio_ok: false,
            pawnio_error: err,
            bus_name: String::new(),
            sticks: vec![StickInfo::absent(0x71), StickInfo::absent(0x73)],
            last_write: None,
        };
        ram.mark_sticks_unavailable();
        ram
    }

    fn close_executor(&mut self) {
        if self.handle_open && !self.handle.is_null() {
            if let Some(close_fn) = self.close_fn {
                unsafe {
                    let _ = close_fn(self.handle);
                }
            }
            self.handle_open = false;
            self.handle = std::ptr::null_mut();
        }
    }

    fn mark_sticks_unavailable(&mut self) {
        for s in &mut self.sticks {
            s.present = false;
            s.detail = if self.pawnio_error.is_empty() {
                format!("SMBus 0x{:02X} · not detected", s.addr7)
            } else {
                format!("SMBus 0x{:02X} · PawnIO unavailable", s.addr7)
            };
        }
    }

    /// Execute one PawnIO ioctl. Caller must hold `SmbusGuard`.
    fn execute_ioctl_raw(
        &mut self,
        name: &std::ffi::CStr,
        input: &[u64],
        out: &mut [u64],
    ) -> Result<usize, i32> {
        if !self.pawnio_ok || self.handle.is_null() {
            return Err(-1);
        }
        let Some(exec_fn) = self.exec_fn else {
            return Err(-1);
        };
        let mut ret = 0usize;
        let hr = unsafe {
            exec_fn(
                self.handle,
                name.as_ptr(),
                input.as_ptr(),
                input.len(),
                out.as_mut_ptr(),
                out.len(),
                &mut ret,
            )
        };
        if hr == 0 {
            Ok(ret)
        } else {
            Err(hr)
        }
    }

    fn xfer_raw(
        &mut self,
        addr7: u8,
        rw: u8,
        command: u8,
        protocol: u8,
        data: [u64; 5],
    ) -> Result<u64, i32> {
        let mut input = [0u64; 9];
        input[0] = addr7 as u64;
        input[1] = rw as u64;
        input[2] = command as u64;
        input[3] = protocol as u64;
        input[4..9].copy_from_slice(&data);
        let mut out = [0u64; 5];
        self.execute_ioctl_raw(c"ioctl_smbus_xfer", &input, &mut out)?;
        Ok(out[0])
    }

    fn smbus_write_word_raw(&mut self, addr7: u8, command: u8, word: u16) -> Result<(), i32> {
        let mut data = [0u64; 5];
        data[0] = word as u64;
        self.xfer_raw(addr7, I2C_SMBUS_WRITE, command, I2C_SMBUS_WORD_DATA, data)
            .map(|_| ())
    }

    fn smbus_read_word_raw(&mut self, addr7: u8, command: u8) -> Result<u16, i32> {
        let data = [0u64; 5];
        let out = self.xfer_raw(addr7, I2C_SMBUS_READ, command, I2C_SMBUS_WORD_DATA, data)?;
        Ok((out & 0xFFFF) as u16)
    }

    fn smbus_write_byte_raw(&mut self, addr7: u8, command: u8, value: u8) -> Result<(), i32> {
        let mut data = [0u64; 5];
        data[0] = value as u64;
        self.xfer_raw(addr7, I2C_SMBUS_WRITE, command, I2C_SMBUS_BYTE_DATA, data)
            .map(|_| ())
    }

    fn smbus_read_byte_raw(&mut self, addr7: u8, command: u8) -> Result<u8, i32> {
        let data = [0u64; 5];
        let out = self.xfer_raw(addr7, I2C_SMBUS_READ, command, I2C_SMBUS_BYTE_DATA, data)?;
        Ok((out & 0xFF) as u8)
    }

    fn smbus_write_block_raw(&mut self, addr7: u8, command: u8, bytes: &[u8]) -> Result<(), i32> {
        if bytes.is_empty() || bytes.len() > 32 {
            return Err(-1);
        }
        let mut raw = [0u8; 40];
        raw[0] = bytes.len() as u8;
        raw[1..1 + bytes.len()].copy_from_slice(bytes);
        let mut data = [0u64; 5];
        for (i, cell) in data.iter_mut().enumerate() {
            let mut v = 0u64;
            for b in 0..8 {
                v |= (raw[i * 8 + b] as u64) << (b * 8);
            }
            *cell = v;
        }
        self.xfer_raw(addr7, I2C_SMBUS_WRITE, command, I2C_SMBUS_BLOCK_DATA, data)
            .map(|_| ())
    }

    // --- ENE / Crucial indexed-register primitives ---

    fn ene_read_reg_locked(&mut self, addr7: u8, reg: u16) -> Result<u8, i32> {
        self.smbus_write_word_raw(addr7, 0x00, swap16(reg))?;
        self.smbus_read_byte_raw(addr7, 0x81)
    }

    fn ene_write_reg_locked(&mut self, addr7: u8, reg: u16, value: u8) -> Result<(), i32> {
        self.smbus_write_word_raw(addr7, 0x00, swap16(reg))?;
        self.smbus_write_byte_raw(addr7, 0x01, value)
    }

    fn ene_write_block_locked(&mut self, addr7: u8, reg: u16, bytes: &[u8]) -> Result<(), i32> {
        self.smbus_write_word_raw(addr7, 0x00, swap16(reg))?;
        self.smbus_write_block_raw(addr7, 0x03, bytes)
    }

    fn ene_read_reg(&mut self, addr7: u8, reg: u16) -> Result<u8, i32> {
        let _guard = SmbusGuard::acquire(self.smbus_mutex)?;
        self.ene_read_reg_locked(addr7, reg)
    }

    fn ene_write_reg(&mut self, addr7: u8, reg: u16, value: u8) -> Result<(), i32> {
        let _guard = SmbusGuard::acquire(self.smbus_mutex)?;
        self.ene_write_reg_locked(addr7, reg, value)
    }

    /// Strict read-only test for ENE / Crucial register table `0xA0..0xAF == 0x00..0x0F`.
    fn verify_ene_counter_table(&mut self, addr7: u8) -> bool {
        let Ok(_guard) = SmbusGuard::acquire(self.smbus_mutex) else {
            return false;
        };
        for i in 0u8..16u8 {
            match self.smbus_read_byte_raw(addr7, 0xA0 + i) {
                Ok(v) if v == i => {}
                _ => return false,
            }
        }
        true
    }

    fn probe_all(&mut self) {
        let mut found: Vec<StickInfo> = Vec::new();
        let mut claimed_addrs = [false; 128];

        // 1. Primary ENE Aura DDR4/DDR5 addresses (0x70..0x77, A2/B2 first).
        for &addr in &ENE_PRIMARY_ADDRS {
            if found.len() >= MAX_STICKS {
                break;
            }
            if let Some(info) = self.probe_ene_stick(addr) {
                claimed_addrs[addr as usize] = true;
                found.push(info);
            }
        }

        // 2. Corsair Vengeance Pro / Dominator Platinum / Titanium DDR4 & DDR5 (read-only sig).
        if found.len() < MAX_STICKS {
            for &addr in &CORSAIR_DRAM_ADDRS {
                if found.len() >= MAX_STICKS {
                    break;
                }
                if claimed_addrs[addr as usize] {
                    continue;
                }
                if let Some(info) = self.probe_corsair_stick(addr) {
                    claimed_addrs[addr as usize] = true;
                    found.push(info);
                }
            }
        }

        // 3. Crucial Ballistix RGB DDR4 (strict 0xA0..0xAF + "Micron" check).
        if found.len() < MAX_STICKS {
            for &addr in &CRUCIAL_DRAM_ADDRS {
                if found.len() >= MAX_STICKS {
                    break;
                }
                if claimed_addrs[addr as usize] {
                    continue;
                }
                if let Some(info) = self.probe_crucial_stick(addr) {
                    claimed_addrs[addr as usize] = true;
                    found.push(info);
                }
            }
        }

        // 4. Extended ENE Aura addresses (only after 0xA0..0xAF counter verification).
        if found.len() < MAX_STICKS {
            for &addr in &ENE_EXTRA_ADDRS {
                if found.len() >= MAX_STICKS {
                    break;
                }
                if claimed_addrs[addr as usize] {
                    continue;
                }
                if self.verify_ene_counter_table(addr) {
                    if let Some(info) = self.probe_ene_stick(addr) {
                        claimed_addrs[addr as usize] = true;
                        found.push(info);
                    }
                }
            }
        }

        // 5. Kingston Fury DDR5 (0x60..0x67) & DDR4 (unclaimed 0x58..0x5F) — only if no
        //    sticks found yet or remaining slots exist.
        if found.is_empty() {
            for (&addr, is_ddr5) in KINGSTON_DDR5_ADDRS
                .iter()
                .map(|a| (a, true))
                .chain(KINGSTON_DDR4_ADDRS.iter().map(|a| (a, false)))
            {
                if found.len() >= MAX_STICKS {
                    break;
                }
                if claimed_addrs[addr as usize] {
                    continue;
                }
                if let Some(info) = self.probe_kingston_fury_stick(addr, is_ddr5) {
                    claimed_addrs[addr as usize] = true;
                    found.push(info);
                }
            }
        }

        while found.len() < 2 {
            let fallback_addr = if found.is_empty() { 0x71 } else { 0x73 };
            let mut s = StickInfo::absent(fallback_addr);
            if !self.pawnio_ok {
                s.detail = format!("SMBus 0x{fallback_addr:02X} · PawnIO unavailable");
            }
            found.push(s);
        }
        self.sticks = found;

        // Initialize direct mode for each detected stick family.
        for idx in 0..self.sticks.len() {
            if !self.sticks[idx].present {
                continue;
            }
            let addr = self.sticks[idx].addr7;
            let proto = self.sticks[idx].proto;
            let mut err_msg: Option<String> = None;

            match proto {
                RamProto::EneV1 | RamProto::EneV2 => {
                    if let Err(e) = self.ene_write_reg(addr, REG_DIRECT_MODE, 0x01) {
                        err_msg = Some(format!("0x8020 write err {e}"));
                    }
                    if let Err(e) = self.ene_write_reg(addr, REG_DIRECT_MODE_2, 0x01) {
                        if err_msg.is_none() {
                            err_msg = Some(format!("0x8021 write err {e}"));
                        }
                    }
                }
                RamProto::KingstonFury => {
                    if let Ok(_guard) = SmbusGuard::acquire(self.smbus_mutex) {
                        let _ = self.smbus_write_byte_raw(addr, FURY_REG_APPLY, FURY_BEGIN_TRANSFER);
                        std::thread::sleep(Duration::from_millis(5));
                        if let Err(e) = self.smbus_write_byte_raw(addr, FURY_REG_MODE, FURY_MODE_DIRECT) {
                            err_msg = Some(format!("fury direct mode err {e}"));
                        }
                        let _ = self.smbus_write_byte_raw(addr, FURY_REG_APPLY, FURY_END_TRANSFER);
                    } else {
                        err_msg = Some("mutex unavailable".into());
                    }
                }
                RamProto::CorsairDram | RamProto::CrucialBallistix => {}
            }

            let s = &mut self.sticks[idx];
            s.consecutive_errors = 0;
            match err_msg {
                Some(msg) => {
                    s.present = false;
                    s.last_error = msg.clone();
                    s.detail = format!("SMBus 0x{:02X} · init failed: {}", s.addr7, msg);
                }
                None => {
                    s.last_error.clear();
                    s.detail = s.running_detail();
                }
            }
        }
    }

    fn probe_ene_stick(&mut self, addr7: u8) -> Option<StickInfo> {
        let mut name_bytes = Vec::new();
        let mut ok_reads = 0usize;
        let mut last_err = 0i32;
        for i in 0..16u16 {
            match self.ene_read_reg(addr7, REG_DEVICE_NAME + i) {
                Ok(v) => {
                    ok_reads += 1;
                    if v != 0 {
                        name_bytes.push(v);
                    }
                }
                Err(e) => {
                    last_err = e;
                    if ok_reads == 0 {
                        break;
                    }
                }
            }
        }
        if ok_reads == 0 || (!name_bytes.is_empty() && name_bytes.iter().all(|&b| b == 0xFF)) {
            return None;
        }
        let device_name: String = name_bytes
            .iter()
            .filter(|&&b| (0x20..0x7F).contains(&b))
            .map(|&b| b as char)
            .collect();
        let device_name = device_name.trim().to_string();
        if device_name.is_empty() {
            return None;
        }

        let mapped = proto_from_ene_name(&device_name);
        let known = mapped.is_some();
        let prefixed = device_name.starts_with("AUDA")
            || device_name.starts_with("AURA")
            || device_name.starts_with("AUMA");
        if !known && !prefixed {
            return None;
        }
        let (proto, color_base) = mapped.unwrap_or((RamProto::EneV2, REG_COLOR_V2));

        let mut leds = 0u32;
        for attempt in 0..20 {
            let a = self.ene_read_reg(addr7, REG_CONFIG_TABLE + 0x02);
            std::thread::sleep(Duration::from_millis(10));
            let b = self.ene_read_reg(addr7, REG_CONFIG_TABLE + 0x03);
            std::thread::sleep(Duration::from_millis(10));
            match (a, b) {
                (Ok(x), Ok(y)) => {
                    let count = u32::from(x.max(y));
                    if (1..=32).contains(&count) {
                        leds = count;
                        if count != 5 || attempt >= 4 {
                            break;
                        }
                    }
                }
                (Err(e), _) | (_, Err(e)) => {
                    last_err = e;
                }
            }
        }
        if leds == 0 || leds > 32 {
            leds = 8;
        }
        let ddr5_apply = device_name.starts_with("AUDA0-E6K5");
        let apply_reg = if ddr5_apply {
            REG_COLOR_APPLY_DDR5
        } else {
            REG_COLOR_APPLY_REF
        };
        let mut info = StickInfo {
            addr7,
            present: true,
            device_name: device_name.clone(),
            leds,
            color_base,
            apply_reg,
            proto,
            detail: String::new(),
            last_error: if known {
                String::new()
            } else {
                format!("ENE fallback '{device_name}' (err {last_err})")
            },
            consecutive_errors: 0,
            last_rgb: Vec::new(),
        };
        info.detail = info.running_detail();
        Some(info)
    }

    /// Strict read-only probe for Corsair Vengeance RGB Pro / Dominator Platinum / Titanium DDR4 & DDR5.
    fn probe_corsair_stick(&mut self, addr7: u8) -> Option<StickInfo> {
        let (sig1, sig2) = {
            let _guard = SmbusGuard::acquire(self.smbus_mutex).ok()?;
            let s1 = self.smbus_read_byte_raw(addr7, CORSAIR_REG_SIG_1).ok()?;
            let s2 = self.smbus_read_byte_raw(addr7, CORSAIR_REG_SIG_2).ok()?;
            (s1, s2)
        };
        if !matches!(sig1, 0x1A..=0x1C) || !matches!(sig2, 0x01 | 0x03 | 0x04) {
            return None;
        }
        // Protocol 4 supports direct per-LED SMBus streaming (10 LEDs Vengeance / 12 LEDs Dominator).
        if sig2 < 0x04 {
            return None;
        }
        let (name, leds) = match sig1 {
            0x1B => ("Corsair Dominator RGB", 12),
            0x1C => ("Corsair Vengeance DDR5 RGB", 10),
            _ => ("Corsair Vengeance Pro RGB", 10),
        };
        let mut info = StickInfo {
            addr7,
            present: true,
            device_name: name.into(),
            leds,
            color_base: 0,
            apply_reg: 0,
            proto: RamProto::CorsairDram,
            detail: String::new(),
            last_error: String::new(),
            consecutive_errors: 0,
            last_rgb: Vec::new(),
        };
        info.detail = info.running_detail();
        Some(info)
    }

    /// Strict read-only probe for Crucial Ballistix RGB DDR4 (`0xA0..0xAF` + `"Micron"`).
    fn probe_crucial_stick(&mut self, addr7: u8) -> Option<StickInfo> {
        if !self.verify_ene_counter_table(addr7) {
            return None;
        }
        let mut is_micron = false;
        for base in [CRUCIAL_REG_MICRON_1, CRUCIAL_REG_MICRON_2] {
            let mut buf = [0u8; 6];
            let mut ok = true;
            for (i, slot) in buf.iter_mut().enumerate() {
                match self.ene_read_reg(addr7, base + i as u16) {
                    Ok(v) => *slot = v,
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok && &buf == b"Micron" {
                is_micron = true;
                break;
            }
        }
        if !is_micron {
            return None;
        }
        let mut info = StickInfo {
            addr7,
            present: true,
            device_name: "Crucial Ballistix RGB".into(),
            leds: 8,
            color_base: CRUCIAL_REG_DIRECT_R,
            apply_reg: 0,
            proto: RamProto::CrucialBallistix,
            detail: String::new(),
            last_error: String::new(),
            consecutive_errors: 0,
            last_rgb: Vec::new(),
        };
        info.detail = info.running_detail();
        Some(info)
    }

    /// Probe for Kingston Fury Beast / Renegade DDR4 & DDR5 (`"FURY"` signature + model ID).
    fn probe_kingston_fury_stick(&mut self, addr7: u8, is_ddr5: bool) -> Option<StickInfo> {
        // First confirm an SMBus device responds read-only before opening a Fury transaction.
        {
            let _guard = SmbusGuard::acquire(self.smbus_mutex).ok()?;
            self.smbus_read_byte_raw(addr7, 0x00).ok()?;
        }

        let (sig_ok, model_code) = {
            let _guard = SmbusGuard::acquire(self.smbus_mutex).ok()?;
            if self
                .smbus_write_byte_raw(addr7, FURY_REG_APPLY, FURY_BEGIN_TRANSFER)
                .is_err()
            {
                return None;
            }
            std::thread::sleep(Duration::from_millis(8));
            let expected = b"FURY";
            let mut matched = true;
            for (i, &want) in expected.iter().enumerate() {
                match self.smbus_read_word_raw(addr7, (i + 1) as u8) {
                    Ok(w) if ((w >> 8) as u8) == want => {}
                    _ => {
                        matched = false;
                        break;
                    }
                }
            }
            let model = if matched {
                self.smbus_read_word_raw(addr7, FURY_REG_MODEL)
                    .ok()
                    .map(|w| (w >> 8) as u8)
            } else {
                None
            };
            let _ = self.smbus_write_byte_raw(addr7, FURY_REG_APPLY, FURY_END_TRANSFER);
            std::thread::sleep(Duration::from_millis(5));
            (matched, model)
        };

        if !sig_ok {
            return None;
        }
        let code = model_code?;
        let valid_model = if is_ddr5 {
            matches!(code, 0x10 | 0x11 | 0x12 | 0x15)
        } else {
            matches!(code, 0x21 | 0x23)
        };
        if !valid_model {
            return None;
        }

        let name = match code {
            0x10 => "Kingston Fury Beast DDR5",
            0x11 => "Kingston Fury Renegade DDR5",
            0x12 => "Kingston Fury Beast White DDR5",
            0x15 => "Kingston Fury Beast V2 DDR5",
            0x21 => "Kingston Fury Beast White DDR4",
            0x23 => "Kingston Fury Beast DDR4",
            _ => "Kingston Fury RGB",
        };
        let leds = if is_ddr5 { 12 } else { 10 };
        let mut info = StickInfo {
            addr7,
            present: true,
            device_name: name.into(),
            leds,
            color_base: 0,
            apply_reg: 0,
            proto: RamProto::KingstonFury,
            detail: String::new(),
            last_error: String::new(),
            consecutive_errors: 0,
            last_rgb: Vec::new(),
        };
        info.detail = info.running_detail();
        Some(info)
    }

    /// Stream all present sticks with rate limiting. Returns true if at least one
    /// stick accepted the frame (or the call was rate-limited).
    pub fn send_frame(&mut self, ram1: &[[u8; 3]], ram2: &[[u8; 3]]) -> bool {
        self.send_frame_inner(ram1, ram2, false)
    }

    /// Force an all-black frame to every present stick, bypassing the rate limit.
    pub fn send_blackout(&mut self) -> bool {
        let zeros = [[0u8; 3]; 32];
        self.send_frame_inner(&zeros, &zeros, true)
    }

    fn send_frame_inner(&mut self, ram1: &[[u8; 3]], ram2: &[[u8; 3]], force: bool) -> bool {
        if !self.pawnio_ok {
            return false;
        }
        let has_fury = self
            .sticks
            .iter()
            .any(|s| s.present && s.proto == RamProto::KingstonFury);
        let min_interval = if has_fury {
            FURY_MIN_FRAME_INTERVAL
        } else {
            RAM_MIN_FRAME_INTERVAL
        };
        let now = Instant::now();
        if !force {
            if let Some(last) = self.last_write {
                if now.duration_since(last) < min_interval {
                    return true;
                }
            }
        }
        let mut any = false;
        for idx in 0..self.sticks.len() {
            if !self.sticks[idx].present {
                continue;
            }
            let addr = self.sticks[idx].addr7;
            let base = self.sticks[idx].color_base;
            let apply = self.sticks[idx].apply_reg;
            let proto = self.sticks[idx].proto;
            let leds = self.sticks[idx].leds.clamp(1, 32) as usize;
            let src = if idx % 2 == 0 { ram1 } else { ram2 };

            let colors: Vec<[u8; 3]> = (0..leds)
                .map(|i| src.get(i).copied().unwrap_or([0, 0, 0]))
                .collect();

            let err_msg: Option<String> = match proto {
                RamProto::EneV1 | RamProto::EneV2 => {
                    // ENE Aura RAM expects R, B, G byte ordering.
                    let mut data = Vec::with_capacity(leds * 3);
                    for c in &colors {
                        data.push(c[0]);
                        data.push(c[2]);
                        data.push(c[1]);
                    }
                    match SmbusGuard::acquire(self.smbus_mutex) {
                        Ok(_guard) => {
                            let mut err = None;
                            let mut offset = 0usize;
                            while offset < data.len() {
                                let len = (data.len() - offset).min(15);
                                let reg = base.wrapping_add(offset as u16);
                                if let Err(e) =
                                    self.ene_write_block_locked(addr, reg, &data[offset..offset + len])
                                {
                                    err = Some(format!("write block err {e}"));
                                    break;
                                }
                                offset += len;
                            }
                            if err.is_none() {
                                if let Err(e) = self.ene_write_reg_locked(addr, apply, 0x01) {
                                    err = Some(format!("apply err {e}"));
                                }
                            }
                            err
                        }
                        Err(e) => Some(format!("mutex err {e}")),
                    }
                }
                RamProto::CorsairDram => {
                    let pkt = build_corsair_dram_packet(&colors);
                    match SmbusGuard::acquire(self.smbus_mutex) {
                        Ok(_guard) => {
                            let first = pkt.len().min(32);
                            if let Err(e) =
                                self.smbus_write_block_raw(addr, CORSAIR_REG_COLOR_BLOCK_1, &pkt[..first])
                            {
                                Some(format!("corsair blk1 err {e}"))
                            } else if pkt.len() > 32 {
                                self.smbus_write_block_raw(addr, CORSAIR_REG_COLOR_BLOCK_2, &pkt[32..])
                                    .err()
                                    .map(|e| format!("corsair blk2 err {e}"))
                            } else {
                                None
                            }
                        }
                        Err(e) => Some(format!("mutex err {e}")),
                    }
                }
                RamProto::CrucialBallistix => {
                    let mut r_blk = [0u8; 8];
                    let mut g_blk = [0u8; 8];
                    let mut b_blk = [0u8; 8];
                    for i in 0..leds.min(8) {
                        r_blk[i] = colors[i][0];
                        g_blk[i] = colors[i][1];
                        b_blk[i] = colors[i][2];
                    }
                    match SmbusGuard::acquire(self.smbus_mutex) {
                        Ok(_guard) => self
                            .ene_write_block_locked(addr, CRUCIAL_REG_DIRECT_R, &r_blk)
                            .and_then(|()| self.ene_write_block_locked(addr, CRUCIAL_REG_DIRECT_G, &g_blk))
                            .and_then(|()| self.ene_write_block_locked(addr, CRUCIAL_REG_DIRECT_B, &b_blk))
                            .err()
                            .map(|e| format!("crucial write err {e}")),
                        Err(e) => Some(format!("mutex err {e}")),
                    }
                }
                RamProto::KingstonFury => {
                    if !force && self.sticks[idx].last_rgb == colors {
                        any = true;
                        continue;
                    }
                    match SmbusGuard::acquire(self.smbus_mutex) {
                        Ok(_guard) => {
                            let mut err = self
                                .smbus_write_byte_raw(addr, FURY_REG_APPLY, FURY_BEGIN_TRANSFER)
                                .err()
                                .map(|e| format!("fury begin err {e}"));
                            if err.is_none() {
                                for (i, c) in colors.iter().enumerate().take(12) {
                                    let base_reg = FURY_REG_BASE_RED + (i as u8) * 3;
                                    if let Err(e) = self
                                        .smbus_write_byte_raw(addr, base_reg, c[0])
                                        .and_then(|()| self.smbus_write_byte_raw(addr, base_reg + 1, c[1]))
                                        .and_then(|()| self.smbus_write_byte_raw(addr, base_reg + 2, c[2]))
                                    {
                                        err = Some(format!("fury led{i} err {e}"));
                                        break;
                                    }
                                }
                                let _ = self.smbus_write_byte_raw(addr, FURY_REG_APPLY, FURY_END_TRANSFER);
                            }
                            if err.is_none() {
                                self.sticks[idx].last_rgb = colors;
                            }
                            err
                        }
                        Err(e) => Some(format!("mutex err {e}")),
                    }
                }
            };

            match err_msg {
                None => {
                    any = true;
                    let s = &mut self.sticks[idx];
                    s.consecutive_errors = 0;
                    s.last_error.clear();
                    s.detail = s.running_detail();
                }
                Some(msg) => {
                    let s = &mut self.sticks[idx];
                    s.consecutive_errors = s.consecutive_errors.saturating_add(1);
                    s.last_error = msg.clone();
                    if s.consecutive_errors >= RAM_WRITE_ERROR_THRESHOLD {
                        s.present = false;
                        s.detail = format!(
                            "SMBus 0x{:02X} · offline after {} write errors ({})",
                            s.addr7, s.consecutive_errors, msg
                        );
                    } else {
                        s.detail = format!(
                            "SMBus 0x{:02X} · write error ({}/{}): {}",
                            s.addr7, s.consecutive_errors, RAM_WRITE_ERROR_THRESHOLD, msg
                        );
                    }
                }
            }
        }
        self.last_write = Some(now);
        any
    }
}

/// Build a Corsair DRAM direct-mode SMBus payload (`[led_count, R0, G0, B0, ..., crc8]`).
pub fn build_corsair_dram_packet(colors: &[[u8; 3]]) -> Vec<u8> {
    let n = colors.len().clamp(1, 16);
    let mut pkt = Vec::with_capacity(n * 3 + 2);
    pkt.push(n as u8);
    for c in &colors[..n] {
        pkt.push(c[0]);
        pkt.push(c[1]);
        pkt.push(c[2]);
    }
    let crc = crc8_smbus(&pkt);
    pkt.push(crc);
    pkt
}

impl Drop for EneRam {
    fn drop(&mut self) {
        self.close_executor();
        if let Some(h) = self.smbus_mutex.take() {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc8_smbus_matches_standard_vector() {
        assert_eq!(crc8_smbus(b"123456789"), 0xF4);
        assert_eq!(crc8_smbus(&[]), 0x00);
    }

    #[test]
    fn corsair_dram_packet_encodes_count_rgb_and_crc() {
        let colors = [[255, 0, 128], [10, 20, 30]];
        let pkt = build_corsair_dram_packet(&colors);
        assert_eq!(pkt.len(), 2 * 3 + 2);
        assert_eq!(pkt[0], 2);
        assert_eq!(&pkt[1..7], &[255, 0, 128, 10, 20, 30]);
        assert_eq!(pkt[7], crc8_smbus(&pkt[..7]));
    }

    #[test]
    fn swap16_swaps_register_bytes() {
        assert_eq!(swap16(0x8020), 0x2080);
        assert_eq!(swap16(0x1000), 0x0010);
    }
}

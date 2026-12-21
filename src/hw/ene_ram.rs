//! Pure-Rust ENE Aura DDR4/DDR5 SMBus RAM driver via PawnIO.
//!
//! Transport: PawnIO (`PawnIOLib.dll`) with automatic SMBus controller
//! selection across AMD PIIX4 (`SmbusPIIX4.bin`), Intel PCH (`SmbusI801.bin`),
//! Intel IMC (`SmbusIntelSkylakeIMC.bin`), and Nuvoton (`SmbusNCT6793.bin`),
//! serialized through the Windows named mutex `Global\Access_SMBUS.HTP.Method`.

use libloading::Library;
use std::ffi::{c_char, c_void};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

const SMBUS_PIIX4_BIN: &[u8] = include_bytes!("../../assets/SmbusPIIX4.bin");
const SMBUS_I801_BIN: &[u8] = include_bytes!("../../assets/SmbusI801.bin");
const SMBUS_SKYLAKE_IMC_BIN: &[u8] = include_bytes!("../../assets/SmbusIntelSkylakeIMC.bin");
const SMBUS_NCT6793_BIN: &[u8] = include_bytes!("../../assets/SmbusNCT6793.bin");

const PAWNIO_DLL: &str = r"C:\Program Files\PawnIO\PawnIOLib.dll";
const SMBUS_MUTEX_NAME: windows::core::PCWSTR = w!("Global\\Access_SMBUS.HTP.Method");
const SMBUS_MUTEX_TIMEOUT_MS: u32 = 300;
const ERR_MUTEX_UNAVAILABLE: i32 = -101;
const ERR_MUTEX_TIMEOUT: i32 = -102;

/// Standard 7-bit ENE Aura SMBus addresses probed across 2-DIMM and 4-DIMM kits
/// (0x71 / 0x73 checked first for common dual-channel A2/B2 slots).
pub const SCAN_ADDRS: [u8; 8] = [0x71, 0x73, 0x70, 0x72, 0x74, 0x75, 0x76, 0x77];
const MAX_STICKS: usize = 4;

const I2C_SMBUS_WRITE: u8 = 0;
const I2C_SMBUS_READ: u8 = 1;
const I2C_SMBUS_BYTE_DATA: u8 = 2;
const I2C_SMBUS_WORD_DATA: u8 = 3;
const I2C_SMBUS_BLOCK_DATA: u8 = 5;

const REG_DEVICE_NAME: u16 = 0x1000;
const REG_CONFIG_TABLE: u16 = 0x1C00;
const REG_DIRECT_MODE: u16 = 0x8020;
const REG_DIRECT_MODE_2: u16 = 0x8021;
const REG_COLOR_APPLY_REF: u16 = 0x802F;
const REG_COLOR_APPLY_DDR5: u16 = 0x80A0;
const REG_COLOR_V1: u16 = 0x8000;
const REG_COLOR_V2: u16 = 0x8100;

/// Minimum spacing between RAM color frames (~25 Hz) so the SMBus never saturates.
const RAM_MIN_FRAME_INTERVAL: Duration = Duration::from_millis(40);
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
pub enum EneProto {
    V1,
    V2,
}

#[derive(Clone, Debug)]
pub struct StickInfo {
    /// 7-bit SMBus target address actually passed to PawnIO (0x71 / 0x73).
    pub addr7: u8,
    /// Legacy alias kept for `--test-hw` in main.rs until it is migrated to `addr7`.
    #[doc(hidden)]
    pub addr8: u8,
    pub present: bool,
    pub device_name: String,
    pub leds: u32,
    pub color_base: u16,
    pub apply_reg: u16,
    pub proto: EneProto,
    #[allow(dead_code)]
    pub ddr5_apply: bool,
    pub detail: String,
    pub last_error: String,
    pub consecutive_errors: u32,
}

impl StickInfo {
    fn absent(addr7: u8) -> Self {
        Self {
            addr7,
            addr8: addr7,
            present: false,
            device_name: String::new(),
            leds: 8,
            color_base: REG_COLOR_V2,
            apply_reg: REG_COLOR_APPLY_DDR5,
            proto: EneProto::V2,
            ddr5_apply: true,
            detail: format!("SMBus 0x{addr7:02X} · not detected"),
            last_error: String::new(),
            consecutive_errors: 0,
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
fn swap16(reg: u16) -> u16 {
    ((reg << 8) & 0xFF00) | ((reg >> 8) & 0x00FF)
}

fn proto_from_name(name: &str) -> Option<(EneProto, u16)> {
    match name.trim() {
        // V1 (ColorCtl = 0x8000)
        "LED-0116" | "AUMA0-E8K4-0101" | "DIMM_LED-0102" | "DIMM_LED-0103" => {
            Some((EneProto::V1, REG_COLOR_V1))
        }
        // V2 (ColorCtl = 0x8100)
        "AUDA0-E6K5-0101" | "AUMA0-E6K5-0104" | "AUMA0-E6K5-0105" | "AUMA0-E6K5-0106"
        | "AUMA0-E6K5-0107" => Some((EneProto::V2, REG_COLOR_V2)),
        _ => None,
    }
}

impl EneRam {
    /// Load PawnIO, load the PIIX4 module, select port 0, probe 0x71/0x73 and
    /// enable direct mode. Never panics if PawnIO or the sticks are absent.
    pub fn open() -> Self {
        let lib = match unsafe { Library::new(PAWNIO_DLL) } {
            Ok(l) => l,
            Err(e) => {
                // Fall back to the library search path if the default location moved.
                match unsafe { Library::new("PawnIOLib.dll") } {
                    Ok(l) => l,
                    Err(_) => {
                        return Self::unavailable(format!("PawnIOLib.dll load failed: {e}"));
                    }
                }
            }
        };

        // Resolve the four PawnIOLib exports (function pointers copied before
        // moving the library into the struct).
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
                ram.pawnio_error =
                    format!("SMBus mutex unavailable: {e}");
                ram.mark_sticks_unavailable();
                return ram;
            }
        }

        // Auto-select the host platform's SMBus PawnIO module (AMD PIIX4, Intel I801, Intel IMC, Nuvoton).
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
                            b"ioctl_piix4_port_sel\0".as_ptr() as *const c_char,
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
            // Loaded cleanly with 0 sticks found: keep first working bus if none later find sticks.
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
    /// Returns the HRESULT/NTSTATUS from PawnIO (0 = success).
    fn execute_ioctl_raw(
        &mut self,
        name: &[u8],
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
                name.as_ptr() as *const c_char,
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
        // Fixed target addresses 0x71 / 0x73 are passed directly to PawnIO's
        // 7-bit SMBus target address passed to PawnIO `ioctl_smbus_xfer`.
        input[0] = addr7 as u64;
        input[1] = rw as u64;
        input[2] = command as u64;
        input[3] = protocol as u64;
        input[4..9].copy_from_slice(&data);
        let mut out = [0u64; 5];
        self.execute_ioctl_raw(b"ioctl_smbus_xfer\0", &input, &mut out)?;
        Ok(out[0])
    }

    fn smbus_write_word_raw(&mut self, addr7: u8, command: u8, word: u16) -> Result<(), i32> {
        let mut data = [0u64; 5];
        data[0] = word as u64;
        self.xfer_raw(addr7, I2C_SMBUS_WRITE, command, I2C_SMBUS_WORD_DATA, data)
            .map(|_| ())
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
        // PawnIO unpacks 5 u64 cells (40 bytes) little-endian into in_data[33]:
        // in_data[0] = length, in_data[1..=len] = block bytes.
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

    // --- ENE indexed-register primitives ---
    // `_locked` variants require the caller to already hold the SMBus guard.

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

    /// Complete pointer + read transaction under one SMBus mutex acquisition.
    fn ene_read_reg(&mut self, addr7: u8, reg: u16) -> Result<u8, i32> {
        let _guard = SmbusGuard::acquire(self.smbus_mutex)?;
        self.ene_read_reg_locked(addr7, reg)
    }

    /// Complete pointer + write transaction under one SMBus mutex acquisition.
    fn ene_write_reg(&mut self, addr7: u8, reg: u16, value: u8) -> Result<(), i32> {
        let _guard = SmbusGuard::acquire(self.smbus_mutex)?;
        self.ene_write_reg_locked(addr7, reg, value)
    }

    /// Complete pointer + block-write transaction under one SMBus mutex acquisition.
    #[allow(dead_code)]
    fn ene_write_block(&mut self, addr7: u8, reg: u16, bytes: &[u8]) -> Result<(), i32> {
        let _guard = SmbusGuard::acquire(self.smbus_mutex)?;
        self.ene_write_block_locked(addr7, reg, bytes)
    }

    fn probe_all(&mut self) {
        let mut found: Vec<StickInfo> = Vec::new();
        for &addr in &SCAN_ADDRS {
            if found.len() >= MAX_STICKS {
                break;
            }
            if let Some(info) = self.probe_stick(addr, found.len()) {
                found.push(info);
            }
        }
        // Keep at least 2 slots so ram1/ram2 UI indices always exist cleanly.
        while found.len() < 2 {
            let fallback_addr = if found.is_empty() { 0x71 } else { 0x73 };
            let mut s = StickInfo::absent(fallback_addr);
            if !self.pawnio_ok {
                s.detail = format!("SMBus 0x{fallback_addr:02X} · PawnIO unavailable");
            }
            found.push(s);
        }
        self.sticks = found;

        // Enable direct mode on every present stick (0x8020 & 0x8021).
        for idx in 0..self.sticks.len() {
            if !self.sticks[idx].present {
                continue;
            }
            let addr = self.sticks[idx].addr7;
            let mut err_msg: Option<String> = None;
            if let Err(e) = self.ene_write_reg(addr, REG_DIRECT_MODE, 0x01) {
                err_msg = Some(format!("0x8020 write err {e}"));
            }
            if let Err(e) = self.ene_write_reg(addr, REG_DIRECT_MODE_2, 0x01) {
                if err_msg.is_none() {
                    err_msg = Some(format!("0x8021 write err {e}"));
                }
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

    fn probe_stick(&mut self, addr7: u8, index: usize) -> Option<StickInfo> {
        // Read device name 0x1000..0x100F.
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
        if ok_reads == 0 {
            return None;
        }
        if !name_bytes.is_empty() && name_bytes.iter().all(|&b| b == 0xFF) {
            return None;
        }
        // Validate a non-empty printable ASCII name (ignore trailing padding).
        let device_name: String = name_bytes
            .iter()
            .filter(|&&b| (0x20..0x7F).contains(&b))
            .map(|&b| b as char)
            .collect();
        let device_name = device_name.trim().to_string();
        if device_name.is_empty() {
            return None;
        }

        let mapped = proto_from_name(&device_name);
        let known = mapped.is_some();
        let prefixed = device_name.starts_with("AUDA")
            || device_name.starts_with("AURA")
            || device_name.starts_with("AUMA");
        if !known && !prefixed {
            return None;
        }
        let (proto, color_base) = match mapped {
            Some((p, base)) => (p, base),
            None => (EneProto::V2, REG_COLOR_V2),
        };

        // LED count: max(configTable[0x02], configTable[0x03]) with retry.
        let mut leds = 0u32;
        for attempt in 0..20 {
            let a = self.ene_read_reg(addr7, REG_CONFIG_TABLE + 0x02);
            std::thread::sleep(Duration::from_millis(10));
            let b = self.ene_read_reg(addr7, REG_CONFIG_TABLE + 0x03);
            std::thread::sleep(Duration::from_millis(10));
            match (a, b) {
                (Ok(x), Ok(y)) => {
                    let count = (x.max(y)) as u32;
                    if count >= 1 && count <= 32 {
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
            // Default to 8 LEDs per stick if the config table is unreadable.
            leds = 8;
        }
        let ddr5_apply =
            device_name == "AUDA0-E6K5-0101" || device_name.starts_with("AUDA0-E6K5");
        let apply_reg = if ddr5_apply {
            REG_COLOR_APPLY_DDR5
        } else {
            REG_COLOR_APPLY_REF
        };
        let _ = index;
        let mut info = StickInfo {
            addr7,
            addr8: addr7,
            present: true,
            device_name: device_name.clone(),
            leds,
            color_base,
            apply_reg,
            proto,
            ddr5_apply,
            detail: String::new(),
            last_error: if known {
                String::new()
            } else {
                format!(
                    "unknown ENE name '{}' -> V2 fallback (err {last_err})",
                    device_name
                )
            },
            consecutive_errors: 0,
        };
        info.detail = info.running_detail();
        Some(info)
    }

    /// Stream both sticks at most every 40 ms (~25 Hz). Returns true if at least
    /// one stick accepted the frame (or the call was rate-limited).
    pub fn send_frame(&mut self, ram1: &[[u8; 3]], ram2: &[[u8; 3]]) -> bool {
        self.send_frame_inner(ram1, ram2, false)
    }

    /// Force an all-black frame to every present stick, bypassing the rate limit.
    pub fn send_blackout(&mut self) -> bool {
        let zeros = [[0u8; 3]; 32];
        self.send_frame_inner(&zeros, &zeros, true)
    }

    fn send_frame_inner(
        &mut self,
        ram1: &[[u8; 3]],
        ram2: &[[u8; 3]],
        force: bool,
    ) -> bool {
        if !self.pawnio_ok {
            return false;
        }
        let now = Instant::now();
        if !force {
            if let Some(last) = self.last_write {
                if now.duration_since(last) < RAM_MIN_FRAME_INTERVAL {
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
            let leds = self.sticks[idx].leds.clamp(1, 32) as usize;
            let src = if idx % 2 == 0 { ram1 } else { ram2 };

            // ENE Aura RAM expects R, B, G byte ordering.
            let mut data = Vec::with_capacity(leds * 3);
            for i in 0..leds {
                let c = src.get(i).copied().unwrap_or([0, 0, 0]);
                data.push(c[0]);
                data.push(c[2]);
                data.push(c[1]);
            }

            let mut err_msg: Option<String> = None;
            match SmbusGuard::acquire(self.smbus_mutex) {
                Ok(_guard) => {
                    let mut offset = 0usize;
                    while offset < data.len() {
                        let len = (data.len() - offset).min(15);
                        let reg = base.wrapping_add(offset as u16);
                        if let Err(e) =
                            self.ene_write_block_locked(addr, reg, &data[offset..offset + len])
                        {
                            err_msg = Some(format!("write block err {e}"));
                            break;
                        }
                        offset += len;
                    }
                    if err_msg.is_none() {
                        if let Err(e) = self.ene_write_reg_locked(addr, apply, 0x01) {
                            err_msg = Some(format!("apply err {e}"));
                        }
                    }
                }
                Err(e) => {
                    err_msg = Some(format!("mutex err {e}"));
                }
            }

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
                            s.addr7,
                            s.consecutive_errors,
                            RAM_WRITE_ERROR_THRESHOLD,
                            msg
                        );
                    }
                }
            }
        }
        self.last_write = Some(now);
        any
    }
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

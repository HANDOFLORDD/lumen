//! Lightweight on-demand sensors:
//! - WASAPI loopback audio energy (only alive while an `audio` effect is active)
//! - 16x9 GDI screen ambience sampler (only alive while an `ambient` effect is active)
//! - NVML GPU temperature via `nvml.dll` (polled every 2 s)
//! - Process working set via K32GetProcessMemoryInfo

use libloading::Library;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
    SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC, HGDIOBJ, SRCCOPY,
};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

/// Initialize COM (MTA) for the calling thread. Safe to call once per worker thread.
pub fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

// ---------------------------------------------------------------------------
// Working set memory
// ---------------------------------------------------------------------------

/// Current process working set in MB.
pub fn process_working_set_mb() -> f64 {
    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb).is_ok() {
            pmc.WorkingSetSize as f64 / (1024.0 * 1024.0)
        } else {
            0.0
        }
    }
}

// ---------------------------------------------------------------------------
// NVML GPU temperature (any NVIDIA GPU via nvml.dll)
// ---------------------------------------------------------------------------

type NvmlInit = unsafe extern "C" fn() -> i32;
type NvmlShutdown = unsafe extern "C" fn() -> i32;
type NvmlGetHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type NvmlGetTemperature = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;

struct NvmlState {
    _lib: Option<Library>,
    handle: *mut c_void,
    get_temp: Option<NvmlGetTemperature>,
    shutdown: Option<NvmlShutdown>,
    available: bool,
}

impl NvmlState {
    fn unavailable() -> Self {
        Self {
            _lib: None,
            handle: ptr::null_mut(),
            get_temp: None,
            shutdown: None,
            available: false,
        }
    }
}

impl Drop for NvmlState {
    fn drop(&mut self) {
        if self.available {
            if let Some(s) = self.shutdown {
                unsafe {
                    let _ = s();
                }
            }
            self.available = false;
        }
    }
}

pub struct NvmlGpu {
    state: RefCell<NvmlState>,
    last_init_attempt: Cell<Instant>,
    retry_after: Duration,
    pub available: bool,
    #[allow(dead_code)]
    pub name: String,
    pub error: String,
}

impl NvmlGpu {
    fn try_init() -> Result<NvmlState, String> {
        // Load nvml.dll strictly from trusted Windows system / NVIDIA driver paths.
        let mut candidates = Vec::new();
        if let Some(sr) = std::env::var_os("SystemRoot") {
            candidates.push(PathBuf::from(sr).join("System32").join("nvml.dll"));
        } else {
            candidates.push(PathBuf::from(r"C:\Windows\System32\nvml.dll"));
        }
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            candidates.push(
                PathBuf::from(pf)
                    .join("NVIDIA Corporation")
                    .join("NVSMI")
                    .join("nvml.dll"),
            );
        }
        let mut loaded: Option<Library> = None;
        let mut last_err = String::from("nvml.dll not found");
        for path in candidates {
            if !path.is_file() {
                continue;
            }
            match unsafe { Library::new(&path) } {
                Ok(lib) => {
                    loaded = Some(lib);
                    break;
                }
                Err(e) => {
                    last_err = format!("{e}");
                }
            }
        }
        let lib = loaded.ok_or_else(|| format!("nvml.dll load failed: {last_err}"))?;
        let (init, get_handle, get_temp, shutdown) = {
            let syms = unsafe {
                (
                    lib.get::<NvmlInit>(b"nvmlInit_v2\0"),
                    lib.get::<NvmlGetHandle>(b"nvmlDeviceGetHandleByIndex_v2\0"),
                    lib.get::<NvmlGetTemperature>(b"nvmlDeviceGetTemperature\0"),
                    lib.get::<NvmlShutdown>(b"nvmlShutdown\0"),
                )
            };
            match syms {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (*a, *b, *c, *d),
                _ => return Err("nvml exports missing".into()),
            }
        };
        unsafe {
            let rc = init();
            if rc != 0 {
                return Err(format!("nvmlInit_v2 failed ({rc})"));
            }
            let mut handle: *mut c_void = ptr::null_mut();
            let rc = get_handle(0, &mut handle);
            if rc != 0 || handle.is_null() {
                let _ = shutdown();
                return Err(format!("nvmlDeviceGetHandleByIndex_v2 failed ({rc})"));
            }
            Ok(NvmlState {
                _lib: Some(lib),
                handle,
                get_temp: Some(get_temp),
                shutdown: Some(shutdown),
                available: true,
            })
        }
    }

    pub fn new() -> Self {
        let now = Instant::now();
        let (state, error) = match Self::try_init() {
            Ok(s) => (s, String::new()),
            Err(e) => (NvmlState::unavailable(), e),
        };
        let available = state.available;
        Self {
            state: RefCell::new(state),
            last_init_attempt: Cell::new(now),
            retry_after: Duration::from_secs(2),
            available,
            name: String::new(),
            error,
        }
    }

    /// Explicitly retry initialization if it previously failed, updating the
    /// public status fields as well.
    #[allow(dead_code)]
    pub fn refresh(&mut self) -> bool {
        if self.state.get_mut().available {
            self.available = true;
            return true;
        }
        self.last_init_attempt.set(Instant::now());
        match Self::try_init() {
            Ok(s) => {
                *self.state.get_mut() = s;
                self.available = true;
                self.error.clear();
                true
            }
            Err(e) => {
                self.available = false;
                self.error = e;
                false
            }
        }
    }

    #[allow(dead_code)]
    pub fn is_available(&self) -> bool {
        self.state.borrow().available
    }

    /// NVML_TEMPERATURE_GPU (sensor 0) in degrees Celsius.
    /// Re-probes NVML lazily if initialization failed initially.
    pub fn temperature(&self) -> Option<i32> {
        let is_available = self.state.borrow().available;
        if !is_available
            && self.last_init_attempt.get().elapsed() >= self.retry_after
        {
            self.last_init_attempt.set(Instant::now());
            if let Ok(s) = Self::try_init() {
                *self.state.borrow_mut() = s;
            }
        }
        let st = self.state.borrow();
        if !st.available {
            return None;
        }
        let f = st.get_temp?;
        let mut temp: u32 = 0;
        let rc = unsafe { f(st.handle, 0, &mut temp) };
        if rc == 0 {
            Some(temp as i32)
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// WASAPI loopback audio energy
// ---------------------------------------------------------------------------

const AUDIO_ERROR_THRESHOLD: u32 = 8;

#[derive(Clone, Copy, Debug, Default)]
pub struct AudioPoll {
    pub level: f32,
    #[allow(dead_code)]
    pub invalidated: bool,
}

pub struct AudioSensor {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    format: *mut WAVEFORMATEX,
    channels: usize,
    bits: u16,
    is_float: bool,
    level: f32,
    invalidated: bool,
    consecutive_errors: u32,
    #[allow(dead_code)]
    pub last_error: String,
}

impl AudioSensor {
    /// Attach to the default render endpoint in loopback mode.
    pub fn new() -> Result<Self, String> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("MMDeviceEnumerator: {e}"))?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|e| format!("GetDefaultAudioEndpoint: {e}"))?;
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("IAudioClient activate: {e}"))?;
            let format = client
                .GetMixFormat()
                .map_err(|e| format!("GetMixFormat: {e}"))?;
            if format.is_null() {
                return Err("GetMixFormat returned null".into());
            }
            let fmt: WAVEFORMATEX = ptr::read(format);
            let tag = fmt.wFormatTag;
            let channels = fmt.nChannels.max(1) as usize;
            let bits = fmt.wBitsPerSample;
            let mut is_float = tag == 3; // WAVE_FORMAT_IEEE_FLOAT
            if tag == 0xFFFE {
                // WAVE_FORMAT_EXTENSIBLE: SubFormat GUID starts at byte 24.
                let p = format as *const u8;
                let mut sub = [0u8; 4];
                ptr::copy_nonoverlapping(p.add(24), sub.as_mut_ptr(), 4);
                is_float = u32::from_le_bytes(sub) == 3;
            }
            if let Err(e) = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                0,
                0,
                format,
                None,
            ) {
                CoTaskMemFree(Some(format as *const c_void));
                return Err(format!("IAudioClient::Initialize: {e}"));
            }
            let capture: IAudioCaptureClient = match client.GetService() {
                Ok(c) => c,
                Err(e) => {
                    CoTaskMemFree(Some(format as *const c_void));
                    return Err(format!("GetService(IAudioCaptureClient): {e}"));
                }
            };
            if let Err(e) = client.Start() {
                CoTaskMemFree(Some(format as *const c_void));
                return Err(format!("IAudioClient::Start: {e}"));
            }
            Ok(Self {
                client,
                capture,
                format,
                channels,
                bits,
                is_float,
                level: 0.0,
                invalidated: false,
                consecutive_errors: 0,
                last_error: String::new(),
            })
        }
    }

    fn note_ok(&mut self) {
        self.consecutive_errors = 0;
    }

    fn note_error(&mut self, e: &windows::core::Error) {
        self.consecutive_errors = self.consecutive_errors.saturating_add(1);
        self.last_error = format!("{e}");
        if e.code() == AUDCLNT_E_DEVICE_INVALIDATED
            || self.consecutive_errors >= AUDIO_ERROR_THRESHOLD
        {
            self.invalidated = true;
        }
    }

    #[allow(dead_code)]
    pub fn is_invalidated(&self) -> bool {
        self.invalidated
    }

    /// Drain available loopback packets and return the raw normalized level
    /// (0..1) together with an invalidation flag. Reactivity is intentionally
    /// NOT applied here — `effects.rs` applies it once.
    pub fn poll_status(&mut self) -> AudioPoll {
        if self.invalidated {
            self.level = 0.0;
            return AudioPoll {
                level: 0.0,
                invalidated: true,
            };
        }
        let mut sum_sq = 0.0f64;
        let mut peak = 0.0f64;
        let mut count = 0usize;
        unsafe {
            for _ in 0..64 {
                let packet_frames = match self.capture.GetNextPacketSize() {
                    Ok(0) => {
                        self.note_ok();
                        break;
                    }
                    Ok(n) => n,
                    Err(e) => {
                        self.note_error(&e);
                        break;
                    }
                };
                if packet_frames == 0 {
                    break;
                }
                let mut data: *mut u8 = ptr::null_mut();
                let mut frames: u32 = 0;
                let mut flags: u32 = 0;
                if let Err(e) =
                    self.capture
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                {
                    self.note_error(&e);
                    break;
                }
                if frames > 0 {
                    let silent = (flags & 0x2) != 0; // AUDCLNT_BUFFERFLAGS_SILENT
                    if !silent && !data.is_null() {
                        let samples = frames as usize * self.channels;
                        if self.is_float {
                            let s = std::slice::from_raw_parts(data as *const f32, samples);
                            for &v in s {
                                let d = v as f64;
                                sum_sq += d * d;
                                let a = d.abs();
                                if a > peak {
                                    peak = a;
                                }
                            }
                            count += samples;
                        } else if self.bits == 16 {
                            let s = std::slice::from_raw_parts(data as *const i16, samples);
                            for &v in s {
                                let d = v as f64 / 32768.0;
                                sum_sq += d * d;
                                let a = d.abs();
                                if a > peak {
                                    peak = a;
                                }
                            }
                            count += samples;
                        } else if self.bits == 24 {
                            let s = std::slice::from_raw_parts(data, samples * 3);
                            for ch in s.as_chunks::<3>().0 {
                                let raw = (ch[0] as i32)
                                    | ((ch[1] as i32) << 8)
                                    | ((ch[2] as i8 as i32) << 16);
                                let d = raw as f64 / 8_388_608.0;
                                sum_sq += d * d;
                                let a = d.abs();
                                if a > peak {
                                    peak = a;
                                }
                            }
                            count += samples;
                        } else if self.bits == 32 {
                            let s = std::slice::from_raw_parts(data as *const i32, samples);
                            for &v in s {
                                let d = v as f64 / 2_147_483_648.0;
                                sum_sq += d * d;
                                let a = d.abs();
                                if a > peak {
                                    peak = a;
                                }
                            }
                            count += samples;
                        }
                    }
                }
                if let Err(e) = self.capture.ReleaseBuffer(frames) {
                    self.note_error(&e);
                    break;
                }
                self.note_ok();
            }
        }
        if self.invalidated {
            self.level = 0.0;
            return AudioPoll {
                level: 0.0,
                invalidated: true,
            };
        }
        let rms = if count > 0 {
            (sum_sq / count as f64).sqrt()
        } else {
            0.0
        };
        // Raw normalized energy (RMS / peak), no reactivity gain here.
        let energy = rms.max(peak * 0.5);
        let target = (energy * 5.0).clamp(0.0, 1.0) as f32;
        if target > self.level {
            self.level = self.level * 0.35 + target * 0.65;
        } else {
            self.level = self.level * 0.80 + target * 0.20;
        }
        if count == 0 {
            self.level *= 0.86;
        }
        if self.level < 0.001 {
            self.level = 0.0;
        }
        AudioPoll {
            level: self.level,
            invalidated: false,
        }
    }

    /// Backwards-compatible wrapper; `_reactivity` is ignored here because
    /// reactivity is applied once in the effects renderer.
    #[allow(dead_code)]
    pub fn poll(&mut self, _reactivity: f32) -> f32 {
        self.poll_status().level
    }
}

impl Drop for AudioSensor {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            if !self.format.is_null() {
                CoTaskMemFree(Some(self.format as *const c_void));
                self.format = ptr::null_mut();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// GDI 16x9 screen ambience sampler
// ---------------------------------------------------------------------------

const AMB_W: i32 = 16;
const AMB_H: i32 = 9;
const AMB_CELLS: usize = (AMB_W as usize) * (AMB_H as usize);

#[inline]
fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub struct AmbientSensor {
    screen_dc: HDC,
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    avg: [f32; 3],
    /// Linearized 16x9 RGB screen grid in row-major (top-down) order.
    pub grid: [[f32; 3]; AMB_CELLS],
    valid: bool,
}

impl AmbientSensor {
    pub fn new() -> Option<Self> {
        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.0.is_null() {
                return None;
            }
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            if mem_dc.0.is_null() {
                let _ = ReleaseDC(None, screen_dc);
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: AMB_W,
                    biHeight: -AMB_H, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                ..Default::default()
            };
            let mut bits_ptr: *mut c_void = ptr::null_mut();
            let bitmap = match CreateDIBSection(
                Some(mem_dc),
                &bmi,
                DIB_RGB_COLORS,
                &mut bits_ptr,
                None,
                0,
            ) {
                Ok(b) => b,
                Err(_) => {
                    let _ = DeleteDC(mem_dc);
                    let _ = ReleaseDC(None, screen_dc);
                    return None;
                }
            };
            if bitmap.0.is_null() || bits_ptr.is_null() {
                if !bitmap.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(bitmap.0));
                }
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(None, screen_dc);
                return None;
            }
            let old_obj = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
            let _ = SetStretchBltMode(mem_dc, HALFTONE);
            let _ = SetBrushOrgEx(mem_dc, 0, 0, None);
            Some(Self {
                screen_dc,
                mem_dc,
                bitmap,
                old_obj,
                bits: bits_ptr as *mut u8,
                avg: [0.0, 0.0, 0.0],
                grid: [[0.0; 3]; AMB_CELLS],
                valid: false,
            })
        }
    }

    /// Capture the whole desktop into the 16x9 DIB and return smoothed RGB (0..1).
    /// `smoothing` is the UI reactivity slider (higher = smoother).
    /// Also updates the linearized 16x9 `grid` for spatial sampling.
    pub fn sample(&mut self, smoothing: f32) -> [f32; 3] {
        unsafe {
            let sw = GetSystemMetrics(SM_CXSCREEN);
            let sh = GetSystemMetrics(SM_CYSCREEN);
            if sw <= 0 || sh <= 0 {
                return self.avg;
            }
            let blt_ok = StretchBlt(
                self.mem_dc,
                0,
                0,
                AMB_W,
                AMB_H,
                Some(self.screen_dc),
                0,
                0,
                sw,
                sh,
                SRCCOPY,
            )
            .as_bool();
            if !blt_ok {
                return self.avg;
            }
            let _ = GdiFlush();
            let len = (AMB_W * AMB_H * 4) as usize;
            let slice = std::slice::from_raw_parts(self.bits, len);
            let mut sr = 0.0f32;
            let mut sg = 0.0f32;
            let mut sb = 0.0f32;
            let mut new_grid = [[0.0f32; 3]; AMB_CELLS];
            for (i, px) in slice.as_chunks::<4>().0.iter().enumerate().take(AMB_CELLS) {
                let b = px[0] as f32;
                let g = px[1] as f32;
                let r = px[2] as f32;
                sb += b;
                sg += g;
                sr += r;
                new_grid[i] = [
                    srgb_to_linear(r / 255.0),
                    srgb_to_linear(g / 255.0),
                    srgb_to_linear(b / 255.0),
                ];
            }
            let n = (AMB_W * AMB_H) as f32 * 255.0;
            let new = [sr / n, sg / n, sb / n];
            let alpha = (0.55 - 0.47 * smoothing.clamp(0.0, 1.0)).clamp(0.06, 0.55);
            if !self.valid {
                self.avg = new;
                self.grid = new_grid;
                self.valid = true;
            } else {
                for i in 0..3 {
                    self.avg[i] += (new[i] - self.avg[i]) * alpha;
                }
                for cell in 0..AMB_CELLS {
                    for ch in 0..3 {
                        self.grid[cell][ch] += (new_grid[cell][ch] - self.grid[cell][ch]) * alpha;
                    }
                }
            }
            self.avg
        }
    }

    /// Copy of the linearized 16x9 RGB grid for spatial `(x, y)` sampling.
    #[allow(dead_code)]
    pub fn sample_grid(&self) -> [[f32; 3]; AMB_CELLS] {
        self.grid
    }
}

impl Drop for AmbientSensor {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.mem_dc, self.old_obj);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.mem_dc);
            let _ = ReleaseDC(None, self.screen_dc);
        }
    }
}

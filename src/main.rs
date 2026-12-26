#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod effects;
mod hw;
mod sensors;
mod state;

use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use effects::{
    render_frame_pair, AmbientGrid, Frame, SceneConfig, SensorsSnapshot,
};
use hw::HardwareManager;
use sensors::{init_com, process_working_set_mb, AmbientSensor, AudioSensor, NvmlGpu};
use state::{
    builtin_profiles, normalize_gamma, set_startup_enabled, startup_enabled, AppState,
    EffectConfig, Profile, Shared,
};

use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Icon as TaoWindowIcon, Window, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{
    Icon as TrayIconImage, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};
use windows::core::w;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE,
};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

const APP_TITLE: &str = "LumenRGB — Pure-Rust RGB Studio";
const WINDOW_W: f64 = 1180.0;
const WINDOW_H: f64 = 760.0;

type PanelFrameKey = (
    Vec<[u8; 3]>,
    Vec<[u8; 3]>,
    Vec<[u8; 3]>,
    Vec<[u8; 3]>,
    Vec<[u8; 3]>,
);
type RamFrameKey = (Vec<[u8; 3]>, Vec<[u8; 3]>);

// ---------------------------------------------------------------------------
// User events routed into the tao event loop
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum UserEvent {
    /// Open/focus the Studio window (tray click, second launch, tray menu).
    Show,
    /// Left click on the tray icon.
    TrayClick,
    /// Tray menu item activated (menu id).
    Menu(String),
    /// Raw JSON message from window.ipc.postMessage.
    Ipc(String),
}

// ---------------------------------------------------------------------------
// Procedural 32x32 glowing cyan / obsidian orb icon
// ---------------------------------------------------------------------------

fn orb_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let c = (size as f32 - 1.0) * 0.5;
    let rmax = c;
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 - c) / rmax;
            let dy = (y as f32 - c) / rmax;
            let d = (dx * dx + dy * dy).sqrt();
            let idx = ((y * size + x) * 4) as usize;
            if d >= 1.0 {
                continue;
            }
            // Obsidian body with a bright cyan gaussian ring + core glow.
            let ring = (-((d - 0.58) * 4.6).powi(2)).exp();
            let core = (-(d * d) * 4.0).exp();
            let light = (ring * 0.95 + core * 0.32 + 0.08).clamp(0.0, 1.0);
            let cyan = [0.0f32, 229.0, 255.0];
            let obsidian = [8.0f32, 10.0, 18.0];
            let r = (obsidian[0] + (cyan[0] - obsidian[0]) * light).clamp(0.0, 255.0);
            let g = (obsidian[1] + (cyan[1] - obsidian[1]) * light).clamp(0.0, 255.0);
            let b = (obsidian[2] + (cyan[2] - obsidian[2]) * light).clamp(0.0, 255.0);
            let edge = ((1.0 - d) * 16.0).clamp(0.0, 1.0);
            let alpha = if d > 0.88 {
                edge * 255.0
            } else {
                255.0
            };
            out[idx] = r.round() as u8;
            out[idx + 1] = g.round() as u8;
            out[idx + 2] = b.round() as u8;
            out[idx + 3] = alpha.round() as u8;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// HTML inlining
// ---------------------------------------------------------------------------

fn inline_html() -> String {
    const HTML: &str = include_str!("../ui/index.html");
    const CSS: &str = include_str!("../ui/styles.css");
    const JS: &str = include_str!("../ui/app.js");

    // Replace the exact asset tags present in ui/index.html with inline
    // <style>/<script> blocks so the WebView needs no file:// fetches.
    HTML.replacen(
        "<link rel=\"stylesheet\" href=\"styles.css\" />",
        &format!("<style>\n{CSS}\n</style>"),
        1,
    )
    .replacen(
        "<script src=\"app.js\"></script>",
        &format!("<script>\n{JS}\n</script>"),
        1,
    )
}

// ---------------------------------------------------------------------------
// Dedicated hardware output thread (latest-frame mailbox)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct HwSlot {
    latest: Option<(Frame, bool)>,
    reopen: bool,
    export_diag: bool,
    stop: bool,
}

struct HwQueue {
    slot: Mutex<HwSlot>,
    cv: Condvar,
}

impl HwQueue {
    fn new() -> Self {
        Self {
            slot: Mutex::new(HwSlot::default()),
            cv: Condvar::new(),
        }
    }

    /// Non-blocking latest-frame mailbox: slow HID/SMBus writes never stall
    /// sensor polling or frame pacing in the render engine.
    fn submit(&self, frame: Frame, send_ram_now: bool) {
        let mut s = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        s.latest = Some((frame, send_ram_now));
        self.cv.notify_one();
    }

    fn reopen(&self) {
        let mut s = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        s.reopen = true;
        self.cv.notify_one();
    }

    fn export_diagnostics(&self) {
        let mut s = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        s.export_diag = true;
        self.cv.notify_one();
    }

    fn stop(&self) {
        let mut s = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        s.stop = true;
        s.latest = None;
        self.cv.notify_one();
    }
}

fn hardware_main(shared: Arc<Shared>, queue: Arc<HwQueue>) {
    init_com();

    let openrgb_on = {
        let st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        st.openrgb_bridge
    };
    let mut hw = Some(HardwareManager::open(openrgb_on));
    if let Some(h) = hw.as_ref() {
        sync_hw_zones(&shared, h);
    }
    let mut last_ram = Instant::now() - Duration::from_secs(1);
    let mut last_panel_key: Option<PanelFrameKey> = None;
    let mut last_ram_key: Option<RamFrameKey> = None;

    loop {
        let (reopen, export_diag, job) = {
            let mut slot = queue.slot.lock().unwrap_or_else(|e| e.into_inner());
            while slot.latest.is_none() && !slot.reopen && !slot.export_diag && !slot.stop {
                slot = queue.cv.wait(slot).unwrap_or_else(|e| e.into_inner());
            }
            if slot.stop {
                drop(slot);
                if let Some(h) = hw.as_mut() {
                    let _ = h.send_blackout();
                }
                break;
            }
            let reopen = slot.reopen;
            let export_diag = slot.export_diag;
            slot.reopen = false;
            slot.export_diag = false;
            let job = slot.latest.take();
            (reopen, export_diag, job)
        };

        if reopen {
            drop(hw.take());
            let openrgb_on = {
                let st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                st.openrgb_bridge
            };
            let opened = HardwareManager::open(openrgb_on);
            sync_hw_zones(&shared, &opened);
            hw = Some(opened);
            last_ram = Instant::now() - Duration::from_secs(1);
            last_panel_key = None;
            last_ram_key = None;
        }

        if export_diag {
            if let Some(h) = hw.as_ref() {
                let _ = h.export_diagnostics();
            }
        }

        if let Some((frame, send_ram_now)) = job {
            if let Some(h) = hw.as_mut() {
                let panel_key = (
                    frame.mobo.clone(),
                    frame.argb1.clone(),
                    frame.argb2.clone(),
                    frame.argb3.clone(),
                    frame.keyboard.clone(),
                );
                if send_ram_now || last_panel_key.as_ref() != Some(&panel_key) {
                    let disabled: HashSet<String> = {
                        let st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                        st.disabled_extra_ids.iter().cloned().collect()
                    };
                    let _ = h.send_panel_frame(&frame, &disabled);
                    last_panel_key = Some(panel_key);
                }
                let ram_key = (frame.ram1.clone(), frame.ram2.clone());
                if (send_ram_now || last_ram.elapsed() >= Duration::from_millis(40))
                    && (send_ram_now || last_ram_key.as_ref() != Some(&ram_key))
                {
                    let _ = h.send_ram_frame(&frame);
                    last_ram = Instant::now();
                    last_ram_key = Some(ram_key);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Background threads: RGB engine, telemetry, persistence
// ---------------------------------------------------------------------------

fn engine_main(shared: Arc<Shared>, done_tx: Sender<()>) {
    init_com();

    let queue = Arc::new(HwQueue::new());
    let hw_handle: Option<JoinHandle<()>> = {
        let q = queue.clone();
        let s = shared.clone();
        std::thread::Builder::new()
            .name("lumenrgb-hw".into())
            .spawn(move || hardware_main(s, q))
            .ok()
    };

    let (mut scene, mut gamma) = {
        let st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        (SceneConfig::from_state(&st), normalize_gamma(st.led_gamma))
    };
    let mut last_gen = shared.config_gen.load(Ordering::SeqCst);
    // Continuous shader clock: never reset on brightness/speed/color/zone edits (E5).
    let t0 = Instant::now();

    let mut audio_sensor: Option<AudioSensor> = None;
    let mut audio_retry = Instant::now();
    let mut ambient_sensor: Option<AmbientSensor> = None;
    let mut ambient_retry = Instant::now();
    let mut ambient = [0.0f32; 3];
    let mut ambient_grid: Option<AmbientGrid> = None;
    let mut last_ambient = Instant::now() - Duration::from_secs(1);
    let mut dirty = true;

    let mut fps_window_start = Instant::now();
    let mut fps_frames: u32 = 0;

    loop {
        if shared.quit.load(Ordering::SeqCst) {
            break;
        }

        // Hardware rescan / diagnostics export request from UI / tray.
        if shared.rescan.swap(false, Ordering::SeqCst) {
            queue.reopen();
            dirty = true;
        }
        if shared.export_diag.swap(false, Ordering::SeqCst) {
            queue.export_diagnostics();
        }

        // Configuration generation changed -> rebuild scene (keep t0 continuous).
        let gen = shared.config_gen.load(Ordering::SeqCst);
        if gen != last_gen {
            let (new_scene, new_gamma) = {
                let st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                (SceneConfig::from_state(&st), normalize_gamma(st.led_gamma))
            };
            if new_scene != scene || new_gamma != gamma {
                scene = new_scene;
                gamma = new_gamma;
                dirty = true;
            }
            last_gen = gen;
        }

        // --- On-demand sensor lifecycle -----------------------------------
        let needs_audio = scene.needs_audio();
        if needs_audio {
            if audio_sensor.is_none() && Instant::now() >= audio_retry {
                match AudioSensor::new() {
                    Ok(sensor) => audio_sensor = Some(sensor),
                    Err(_) => {
                        audio_sensor = None;
                        audio_retry = Instant::now() + Duration::from_secs(2);
                    }
                }
            }
        } else if audio_sensor.is_some() {
            audio_sensor = None;
            shared.set_audio(0.0);
        }

        let mut audio = if needs_audio {
            if let Some(sensor) = audio_sensor.as_mut() {
                // Raw normalized WASAPI level; reactivity is applied once in effects.rs.
                let poll = sensor.poll_status();
                if poll.invalidated || sensor.is_invalidated() {
                    -1.0
                } else {
                    poll.level
                }
            } else {
                0.0
            }
        } else {
            0.0
        };
        if needs_audio && audio < 0.0 {
            // S1: audio endpoint invalidated/error -> drop and retry after 2s backoff.
            audio_sensor = None;
            audio_retry = Instant::now() + Duration::from_secs(2);
            audio = 0.0;
        }
        shared.set_audio(audio);

        let needs_ambient = scene.needs_ambient();
        if needs_ambient {
            if ambient_sensor.is_none() && Instant::now() >= ambient_retry {
                match AmbientSensor::new() {
                    Some(sensor) => {
                        ambient_sensor = Some(sensor);
                        last_ambient = Instant::now() - Duration::from_secs(1);
                    }
                    None => {
                        // S3: ambient capture init failed -> retry with 3s backoff.
                        ambient_sensor = None;
                        ambient_retry = Instant::now() + Duration::from_secs(3);
                    }
                }
            }
            if ambient_sensor.is_some() && last_ambient.elapsed() >= Duration::from_millis(83) {
                if let Some(sensor) = ambient_sensor.as_mut() {
                    let smoothing = if scene.pc_mode() == "ambient" {
                        scene.pc.reactivity
                    } else {
                        scene.keyboard.reactivity
                    } as f32
                        / 100.0;
                    ambient = sensor.sample(smoothing);
                    ambient_grid = Some(sensor.grid);
                    last_ambient = Instant::now();
                }
            }
        } else {
            if ambient_sensor.is_some() {
                ambient_sensor = None;
            }
            ambient = [0.0, 0.0, 0.0];
            ambient_grid = None;
        }

        // Active 1.5s zone-identify pulse keeps the engine out of park.
        let identify = shared.active_identify();
        let identify_ref = identify.as_deref();

        // --- Static / Lights Out zero-CPU parking -------------------------
        if scene.is_parked_with_identify(identify_ref) {
            if dirty {
                let temp = shared.gpu_temp_c();
                let ram_mb = shared.ram_mb();
                let sensors = SensorsSnapshot {
                    t: 0.0,
                    audio: 0.0,
                    ambient: [0.0, 0.0, 0.0],
                    ambient_grid: None,
                    temp_c: temp,
                };
                let pair = render_frame_pair(&scene, &sensors, gamma, None);
                let hw_frame = pair.hardware.to_frame(0.0, temp, ram_mb);
                queue.submit(hw_frame, true);
                let preview = pair.preview.to_frame(0.0, temp, ram_mb);
                *shared
                    .latest_frame
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(preview);
                dirty = false;
            }
            if shared.measured_fps() != 0 {
                shared.set_measured_fps(0);
            }
            fps_frames = 0;
            fps_window_start = Instant::now();

            // True zero-CPU park (E7): block on the condvar without timeout.
            let mut g = shared.wake_mu.lock().unwrap_or_else(|e| e.into_inner());
            while *g == last_gen
                && !shared.quit.load(Ordering::SeqCst)
                && !shared.rescan.load(Ordering::SeqCst)
                && !shared.export_diag.load(Ordering::SeqCst)
                && shared.active_identify().is_none()
            {
                g = shared
                    .wake_cv
                    .wait(g)
                    .unwrap_or_else(|e| e.into_inner());
            }
            drop(g);
            continue;
        }

        // --- 60 FPS dynamic rendering -------------------------------------
        let frame_start = Instant::now();
        let temp = shared.gpu_temp_c();
        let ram_mb = shared.ram_mb();
        let sensors = SensorsSnapshot {
            t: t0.elapsed().as_secs_f32(),
            audio,
            ambient,
            ambient_grid,
            temp_c: temp,
        };
        let pair = render_frame_pair(&scene, &sensors, gamma, identify_ref);

        let hw_frame = pair.hardware.to_frame(audio, temp, ram_mb);
        queue.submit(hw_frame, false);

        let preview = pair.preview.to_frame(audio, temp, ram_mb);
        *shared
            .latest_frame
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(preview);
        dirty = false;

        // Measure real rendered FPS once per wall-clock second.
        fps_frames = fps_frames.saturating_add(1);
        let fps_elapsed = fps_window_start.elapsed();
        if fps_elapsed >= Duration::from_secs(1) {
            let secs = fps_elapsed.as_secs_f32();
            let fps = if secs > 0.0 {
                ((fps_frames as f32) / secs).round() as u32
            } else {
                0
            };
            shared.set_measured_fps(fps.min(999));
            fps_frames = 0;
            fps_window_start = Instant::now();
        }

        let target = Duration::from_micros(16_667);
        let elapsed = frame_start.elapsed();
        if elapsed < target {
            std::thread::sleep(target - elapsed);
        }
    }

    // Graceful shutdown: stop hardware worker (sends blackout before drop) then
    // signal the UI thread that engine + blackout are complete.
    queue.stop();
    if let Some(handle) = hw_handle {
        let _ = handle.join();
    }
    let _ = done_tx.send(());
}

fn sync_hw_zones(shared: &Shared, hw: &HardwareManager) {
    let changed = {
        let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        hw.sync_into_state(&mut st)
    };
    if changed {
        shared.touch_state();
        shared.notify_engine();
    }
}

fn telemetry_main(shared: Arc<Shared>) {
    let mut gpu = NvmlGpu::new();
    let mut last_gpu_poll = Instant::now() - Duration::from_secs(3);

    loop {
        if shared.quit.load(Ordering::SeqCst) {
            break;
        }
        shared.set_ram_mb(process_working_set_mb());
        if last_gpu_poll.elapsed() >= Duration::from_secs(2) {
            // S8: periodically retry NVML if it was initially unavailable.
            if !gpu.available {
                let _ = gpu.refresh();
            }
            if gpu.available {
                shared.set_gpu_temp(gpu.temperature().unwrap_or(0));
            } else {
                shared.set_gpu_temp(0);
            }
            last_gpu_poll = Instant::now();
        }
        for _ in 0..4 {
            if shared.quit.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

fn persistence_main(shared: Arc<Shared>) {
    loop {
        if shared.has_pending_save() && !shared.save_now() {
            std::thread::sleep(Duration::from_millis(400));
        }
        if shared.quit.load(Ordering::SeqCst) {
            if shared.has_pending_save() {
                let _ = shared.save_now();
            }
            break;
        }

        let g = shared.persist_mu.lock().unwrap_or_else(|e| e.into_inner());
        if shared.has_pending_save() || shared.quit.load(Ordering::SeqCst) {
            continue;
        }
        let (_guard, _) = shared
            .persist_cv
            .wait_timeout(g, Duration::from_secs(1))
            .unwrap_or_else(|e| e.into_inner());
    }
}

// ---------------------------------------------------------------------------
// --test-hw probe
// ---------------------------------------------------------------------------

fn run_list_supported() {
    let counts = hw::catalog::brand_counts();
    let total = hw::catalog::HARDWARE_CATALOG.len();
    println!(
        "LumenRGB v{} — Supported Hardware Catalog",
        env!("CARGO_PKG_VERSION")
    );
    println!("================================================");
    println!("Verified native USB HID models: {total} across {} brands:", counts.len());
    for (brand, count) in counts {
        println!("  - {:<24} {:>4} models", brand, count);
    }
    println!("\nUniversal & Dynamic Hardware Layers:");
    println!("  - Windows Dynamic Lighting / USB HID LampArray (Usage Page 0x0059)");
    println!("  - Logitech G HID++ 2.0 universal wired & Lightspeed wireless probe (0x046D)");
    println!("  - QMK OpenRGB Firmware keyboards (Usage Page 0xFF60 / Usage 0x0061)");
    println!("  - DDR4/DDR5 SMBus RAM via PawnIO: ENE Aura, Corsair DRAM, Kingston Fury, Crucial Ballistix");
    println!("  - Declarative JSON Plugins (%APPDATA%\\LumenRGB\\plugins\\*.json)");
    println!("  - Optional OpenRGB SDK v3 Bridge (127.0.0.1:6742, disabled by default)");
}

fn run_help() {
    println!(
        "LumenRGB v{} — Ultra-lightweight pure-Rust SignalRGB alternative for Windows",
        env!("CARGO_PKG_VERSION")
    );
    println!();
    println!("USAGE:");
    println!("  lumenrgb [OPTIONS]");
    println!();
    println!("OPTIONS:");
    println!("  --tray            Launch minimized directly in the system tray (~2-5 MB RAM)");
    println!("  --test-hw         Run a read-only hardware probe and print detected RGB devices");
    println!("  --list-supported  Print the built-in verified hardware catalog summary");
    println!("  -V, --version     Print version information");
    println!("  -h, --help        Print this help message");
}

fn run_test_hw() {
    println!(
        "LumenRGB Universal Hardware Probe (v{})",
        env!("CARGO_PKG_VERSION")
    );
    println!("==========================================");
    println!(
        "Built-in native catalog: {} verified USB HID models + 4 SMBus RAM families + HID LampArray + QMK",
        hw::catalog::HARDWARE_CATALOG.len()
    );

    let hw = HardwareManager::open(false);

    println!(
        "ASUS Aura USB Controller: {}",
        if hw.asus.connected {
            format!("CONNECTED ({})", hw.asus.detail)
        } else {
            "not detected".into()
        }
    );
    if hw.asus.connected {
        println!(
            "  model: {}, interface: {}, argb_channels: {}, main_leds: {}, header_leds: {}, polymo: {}",
            hw.asus.model, hw.asus.interface, hw.asus.argb_channels, hw.asus.main_leds, hw.asus.header_leds, hw.asus.polymo
        );
    }

    println!("SMBus / PawnIO: {}", hw.pawnio_status_text());
    for (idx, stick) in hw.ram.sticks.iter().enumerate() {
        if stick.present {
            println!(
                "  RAM Slot {} (0x{:02X}): CONNECTED ({}, {} LEDs, {:?})",
                idx + 1,
                stick.addr7,
                stick.device_name,
                stick.leds,
                stick.proto
            );
        }
    }

    println!(
        "Royuan / Attack Shark Keyboard: {}",
        if hw.keyboard.connected {
            format!("CONNECTED ({} · {})", hw.keyboard.product_name, hw.keyboard.detail)
        } else {
            "not detected".into()
        }
    );

    println!("HID LampArray Devices: {}", hw.lamp_arrays.len());
    for d in &hw.lamp_arrays {
        println!("  - {} ({})", d.name, d.detail);
    }

    println!("Universal HID Vendor Devices: {}", hw.hid_devices.len());
    for d in &hw.hid_devices {
        println!("  - {} [{}] ({})", d.name, d.vendor, d.detail);
    }

    println!(
        "Community JSON Plugins: {} loaded, {} active",
        hw.plugins_loaded,
        hw.plugin_devices.len()
    );
    for d in &hw.plugin_devices {
        println!("  - {} ({})", d.name, d.detail);
    }

    let mut st = AppState::default();
    hw.sync_into_state(&mut st);
    println!("Core Zones:");
    for (key, z) in st.zones.iter() {
        println!(
            "  {:<8} {:<13} | LEDs: {:>3}/{:<3} | {} | {}",
            key,
            if z.connected { "CONNECTED" } else { "offline" },
            z.led_count,
            z.max_leds,
            z.label,
            z.detail
        );
    }

    let gpu = NvmlGpu::new();
    if gpu.available {
        match gpu.temperature() {
            Some(t) => println!("NVML GPU 0 temperature: {} C", t),
            None => println!("NVML GPU 0: present (temperature unavailable)"),
        }
    } else {
        println!("NVML GPU: unavailable (non-NVIDIA or driver absent)");
    }

    println!("Process working set: {:.1} MB", process_working_set_mb());
}

// ---------------------------------------------------------------------------
// Tray setup
// ---------------------------------------------------------------------------

fn build_tray(proxy: EventLoopProxy<UserEvent>) -> (Option<TrayIcon>, Option<Menu>) {
    let rgba = orb_rgba(32);
    let icon = match TrayIconImage::from_rgba(rgba, 32, 32) {
        Ok(i) => i,
        Err(_) => return (None, None),
    };

    let menu = Menu::new();
    let open = MenuItem::with_id("open", "Open LumenRGB Studio", true, None);
    let lights_out = MenuItem::with_id("toggle_lights_out", "Lights Out", true, None);
    let sync_kb = MenuItem::with_id("toggle_sync", "Sync Keyboard with PC", true, None);
    let _ = menu.append(&open);
    let _ = menu.append(&lights_out);
    let _ = menu.append(&sync_kb);
    let _ = menu.append(&PredefinedMenuItem::separator());
    for p in builtin_profiles() {
        let item = MenuItem::with_id(
            format!("profile:{}", p.id),
            p.name.as_str(),
            true,
            None,
        );
        let _ = menu.append(&item);
    }
    let _ = menu.append(&PredefinedMenuItem::separator());
    let quit = MenuItem::with_id("quit", "Quit LumenRGB", true, None);
    let _ = menu.append(&quit);

    let tray = TrayIconBuilder::new()
        .with_tooltip("LumenRGB — Pure-Rust RGB Studio")
        .with_icon(icon)
        .with_menu(Box::new(menu.clone()))
        .with_menu_on_left_click(false)
        .with_menu_on_right_click(true)
        .build()
        .ok();

    let proxy_click = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = proxy_click.send_event(UserEvent::TrayClick);
        }
    }));

    let proxy_menu = proxy;
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let _ = proxy_menu.send_event(UserEvent::Menu(event.id.0.clone()));
    })));

    (tray, Some(menu))
}

// ---------------------------------------------------------------------------
// Main application / window controller
// ---------------------------------------------------------------------------

struct App {
    shared: Arc<Shared>,
    proxy: EventLoopProxy<UserEvent>,
    tray: Option<TrayIcon>,
    _menu: Option<Menu>,
    // Drop order matters: WebView must be dropped before its Window.
    webview: Option<WebView>,
    window: Option<Window>,
    last_state_rev: u64,
    last_frame_push: Instant,
    force_state: bool,
    engine_done: Option<Receiver<()>>,
    shutting_down: bool,
}

impl App {
    fn new(
        shared: Arc<Shared>,
        proxy: EventLoopProxy<UserEvent>,
        tray: Option<TrayIcon>,
        menu: Option<Menu>,
        engine_done: Receiver<()>,
    ) -> Self {
        Self {
            shared,
            proxy,
            tray,
            _menu: menu,
            webview: None,
            window: None,
            last_state_rev: 0,
            last_frame_push: Instant::now() - Duration::from_secs(1),
            force_state: false,
            engine_done: Some(engine_done),
            shutting_down: false,
        }
    }

    fn open_window(&mut self, elwt: &EventLoopWindowTarget<UserEvent>) {
        if let Some(win) = self.window.as_ref() {
            win.set_minimized(false);
            win.set_visible(true);
            win.set_focus();
            if let Some(wv) = self.webview.as_ref() {
                let _ = wv.focus();
            }
            return;
        }

        let icon_rgba = orb_rgba(32);
        let icon = TaoWindowIcon::from_rgba(icon_rgba, 32, 32).ok();

        let window = match WindowBuilder::new()
            .with_title(APP_TITLE)
            .with_inner_size(LogicalSize::new(WINDOW_W, WINDOW_H))
            .with_decorations(false)
            .with_resizable(false)
            .with_visible(true)
            .with_focused(true)
            .with_background_color((0, 0, 0, 255))
            .with_window_icon(icon)
            .build(elwt)
        {
            Ok(w) => w,
            Err(_) => return,
        };

        // Center on the primary monitor.
        if let Some(monitor) = elwt.primary_monitor() {
            let ms = monitor.size();
            let mp = monitor.position();
            let ws = window.outer_size();
            let x = mp.x + ((ms.width as i32 - ws.width as i32) / 2).max(0);
            let y = mp.y + ((ms.height as i32 - ws.height as i32) / 2).max(0);
            window.set_outer_position(PhysicalPosition::new(x, y));
        }

        let html = inline_html();
        let proxy = self.proxy.clone();
        let wv_dir = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("LumenRGB")
            .join("WebView2");
        let _ = std::fs::create_dir_all(&wv_dir);
        let mut web_context = WebContext::new(Some(wv_dir));
        let builder = WebViewBuilder::new_with_web_context(&mut web_context)
            .with_additional_browser_args("--host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE localhost\" --proxy-server=\"direct://\" --disable-extensions --disable-sync --disable-background-networking --disable-component-update --disable-domain-reliability --disable-client-side-phishing-detection --no-pings --metrics-recording-only --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,msEdgeAccountConsistency,msEdgeSignin,msEdgeTokenBinding,OptimizationHints,MediaRouter --renderer-process-limit=1")
            .with_html(html)
            .with_background_color((0, 0, 0, 255))
            .with_devtools(cfg!(debug_assertions))
            .with_ipc_handler(move |req: wry::http::Request<String>| {
                let _ = proxy.send_event(UserEvent::Ipc(req.body().clone()));
            });

        let webview = match builder.build(&window) {
            Ok(wv) => wv,
            Err(_) => {
                drop(window);
                return;
            }
        };

        self.window = Some(window);
        self.webview = Some(webview);
        // Fresh page: last_state_rev = 0 guarantees one initial state push
        // because state_rev starts at 1 and only ever increases.
        self.last_state_rev = 0;
        self.last_frame_push = Instant::now() - Duration::from_secs(1);
    }

    fn close_window(&mut self) {
        if let Some(wv) = self.webview.take() {
            drop(wv);
        }
        if let Some(win) = self.window.take() {
            drop(win);
        }
        self.last_state_rev = 0;
    }

    fn shutdown(&mut self) {
        if self.shutting_down {
            return;
        }
        self.shutting_down = true;
        self.shared.quit.store(true, Ordering::SeqCst);
        self.shared.notify_engine();
        self.shared.notify_persistence();

        // Wait briefly for the engine to drain hardware and send blackout (C12).
        if let Some(rx) = self.engine_done.take() {
            let _ = rx.recv_timeout(Duration::from_millis(1200));
        }

        // Wait briefly for graceful save, then force one final atomic save.
        let deadline = Instant::now() + Duration::from_millis(600);
        while self.shared.has_pending_save() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        if self.shared.has_pending_save() {
            let _ = self.shared.save_now();
        }

        self.close_window();
        self.tray = None;
    }

    fn tick(&mut self) {
        if self.window.is_none() || self.webview.is_none() {
            return;
        }
        let now = Instant::now();

        // U1: push full state ONLY on actual state revision change or explicit
        // get_state — never on a blind 1-second timer.
        let rev = self.shared.state_rev.load(Ordering::SeqCst);
        if self.force_state || rev != self.last_state_rev {
            let json = self.shared.state_json();
            if let Some(wv) = self.webview.as_ref() {
                let script = format!("window.__LUMEN_STATE__ && window.__LUMEN_STATE__({json});");
                let _ = wv.evaluate_script(&script);
            }
            self.last_state_rev = rev;
            self.force_state = false;
        }

        // Push live preview frames at ~25 FPS while visible and not minimized.
        let visible = self
            .window
            .as_ref()
            .map(|w| !w.is_minimized() && w.is_visible())
            .unwrap_or(false);
        if visible && now.duration_since(self.last_frame_push) >= Duration::from_millis(40) {
            let mut frame = {
                let guard = self
                    .shared
                    .latest_frame
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                guard.clone().unwrap_or_default()
            };
            frame.ram_mb = self.shared.ram_mb();
            frame.temp = self.shared.gpu_temp_c();
            frame.audio = self.shared.audio();
            let identifying = self.shared.active_identify();
            let mut val = match serde_json::to_value(&frame) {
                Ok(v) => v,
                Err(_) => serde_json::Value::Null,
            };
            if let Some(obj) = val.as_object_mut() {
                obj.insert(
                    "fps".into(),
                    serde_json::json!(self.shared.measured_fps()),
                );
                obj.insert(
                    "identifying".into(),
                    match identifying {
                        Some(zone) => serde_json::Value::String(zone),
                        None => serde_json::Value::Null,
                    },
                );
            }
            if let Ok(json) = serde_json::to_string(&val) {
                if let Some(wv) = self.webview.as_ref() {
                    let script =
                        format!("window.__LUMEN_FRAME__ && window.__LUMEN_FRAME__({json});");
                    let _ = wv.evaluate_script(&script);
                }
            }
            self.last_frame_push = now;
        }
    }

    fn handle_ipc(&mut self, elwt: &EventLoopWindowTarget<UserEvent>, body: &str) {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(body) else {
            return;
        };
        let ty = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match ty {
            "get_state" => {
                self.force_state = true;
            }
            "identify_zone" => {
                let zone = msg.get("zone").and_then(|v| v.as_str()).unwrap_or("");
                let _ = self.shared.trigger_identify(zone);
            }
            "window_action" => {
                let action = msg.get("action").and_then(|v| v.as_str()).unwrap_or("");
                match action {
                    "minimize" => {
                        if let Some(w) = self.window.as_ref() {
                            w.set_minimized(true);
                        }
                    }
                    "maximize" => {
                        if let Some(w) = self.window.as_ref() {
                            w.set_maximized(!w.is_maximized());
                        }
                    }
                    "close_to_tray" => self.close_window(),
                    "drag" => {
                        if let Some(w) = self.window.as_ref() {
                            let _ = w.drag_window();
                        }
                    }
                    _ => {}
                }
            }
            "rescan_hardware" => {
                self.shared.rescan.store(true, Ordering::SeqCst);
                self.shared.notify_engine();
            }
            "export_hardware_report" => {
                self.shared.export_diag.store(true, Ordering::SeqCst);
                self.shared.notify_engine();
            }
            "set_openrgb_bridge" => {
                let enabled = msg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
                {
                    let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
                    st.openrgb_bridge = enabled;
                }
                self.shared.touch_and_persist();
                self.shared.rescan.store(true, Ordering::SeqCst);
                self.shared.notify_engine();
            }
            "toggle_extra_device" => {
                let id = msg.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                let enabled = msg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                if !id.is_empty() {
                    {
                        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
                        if enabled {
                            st.disabled_extra_ids.retain(|x| x != &id);
                        } else if !st.disabled_extra_ids.contains(&id) {
                            st.disabled_extra_ids.push(id.clone());
                        }
                        for dev in &mut st.universal_devices {
                            if dev.id == id {
                                dev.enabled = enabled;
                            }
                        }
                    }
                    self.shared.bump();
                }
            }
            _ => {
                let mut engine_changed = false;
                let mut state_changed = false;
                let mut persist_changed = false;
                {
                    let mut st = self
                        .shared
                        .state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    match ty {
                        "set_effect" => {
                            let target =
                                msg.get("target").and_then(|v| v.as_str()).unwrap_or("pc");
                            if let Some(cfg_val) = msg.get("config") {
                                if let Ok(mut cfg) =
                                    serde_json::from_value::<EffectConfig>(cfg_val.clone())
                                {
                                    cfg.normalize();
                                    if target == "keyboard" {
                                        st.keyboard_effect = cfg;
                                    } else {
                                        st.pc_effect = cfg;
                                    }
                                    st.active_profile_id.clear();
                                    engine_changed = true;
                                }
                            }
                        }
                        "set_sync_keyboard" => {
                            if let Some(v) = msg.get("synced").and_then(|v| v.as_bool()) {
                                st.sync_keyboard_with_pc = v;
                                engine_changed = true;
                            }
                        }
                        "set_zone" => {
                            let zone = msg.get("zone").and_then(|v| v.as_str()).unwrap_or("");
                            if st.zones.get_mut(zone).is_some() {
                                let enabled =
                                    msg.get("enabled").and_then(|v| v.as_bool());
                                let brightness = msg
                                    .get("brightness")
                                    .and_then(|v| v.as_u64())
                                    .and_then(|v| u32::try_from(v).ok());
                                let led_count = msg
                                    .get("led_count")
                                    .and_then(|v| v.as_u64())
                                    .and_then(|v| u32::try_from(v).ok());
                                let x = msg
                                    .get("x")
                                    .and_then(|v| v.as_f64())
                                    .and_then(|v| {
                                        let f = v as f32;
                                        if f.is_finite() {
                                            Some(f)
                                        } else {
                                            None
                                        }
                                    });
                                let y = msg
                                    .get("y")
                                    .and_then(|v| v.as_f64())
                                    .and_then(|v| {
                                        let f = v as f32;
                                        if f.is_finite() {
                                            Some(f)
                                        } else {
                                            None
                                        }
                                    });
                                let angle = msg
                                    .get("angle")
                                    .and_then(|v| v.as_f64())
                                    .and_then(|v| {
                                        let f = v as f32;
                                        if f.is_finite() {
                                            Some(f)
                                        } else {
                                            None
                                        }
                                    });
                                if let Some(z) = st.zones.get_mut(zone) {
                                    if let Some(v) = enabled {
                                        z.enabled = v;
                                    }
                                    if let Some(v) = brightness {
                                        z.set_brightness(v);
                                    }
                                    if let Some(v) = led_count {
                                        z.set_led_count(zone, v);
                                    }
                                    if let Some(v) = x {
                                        z.x = v.clamp(0.0, 1.0);
                                    }
                                    if let Some(v) = y {
                                        z.y = v.clamp(0.0, 1.0);
                                    }
                                    if let Some(v) = angle {
                                        z.angle = v.rem_euclid(360.0);
                                    }
                                    engine_changed = true;
                                }
                            }
                        }
                        "set_gamma" => {
                            if let Some(g) = msg.get("gamma").and_then(|v| v.as_f64()) {
                                st.led_gamma = normalize_gamma(g as f32);
                                engine_changed = true;
                            }
                        }
                        "apply_profile" => {
                            let id = msg.get("id").and_then(|v| v.as_str()).unwrap_or("");
                            if st.apply_profile(id) {
                                engine_changed = true;
                            }
                        }
                        "save_profile" => {
                            let id = msg
                                .get("id")
                                .and_then(|v| v.as_str())
                                .map(|s| s.trim())
                                .filter(|s| !s.is_empty())
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| {
                                    let ms = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|d| d.as_millis())
                                        .unwrap_or(0);
                                    format!("custom-{}", ms)
                                });
                            let name = msg
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Custom Profile")
                                .trim()
                                .to_string();
                            let name = if name.is_empty() {
                                "Custom Profile".to_string()
                            } else {
                                name
                            };
                            let subtitle = msg
                                .get("subtitle")
                                .and_then(|v| v.as_str())
                                .map(|s| s.trim().to_string());
                            let sync = st.sync_keyboard_with_pc;
                            let pc_eff = st.pc_effect.clone();
                            let kb_eff = st.keyboard_effect.clone();
                            if let Some(existing) = st
                                .profiles
                                .iter_mut()
                                .find(|p| p.id == id && !p.builtin)
                            {
                                existing.name = name;
                                if let Some(sub) = subtitle.clone() {
                                    existing.subtitle = sub;
                                }
                                existing.sync_keyboard_with_pc = sync;
                                existing.pc_effect = pc_eff;
                                existing.keyboard_effect = kb_eff;
                                existing.normalize();
                            } else if !st.profiles.iter().any(|p| p.id == id) {
                                let mut profile = Profile {
                                    id: id.clone(),
                                    name,
                                    subtitle: subtitle.unwrap_or_default(),
                                    category: "saved".into(),
                                    builtin: false,
                                    sync_keyboard_with_pc: sync,
                                    pc_effect: pc_eff,
                                    keyboard_effect: kb_eff,
                                };
                                profile.normalize();
                                st.profiles.push(profile);
                            }
                            st.active_profile_id = id;
                            state_changed = true;
                            persist_changed = true;
                        }
                        "delete_profile" => {
                            let id = msg.get("id").and_then(|v| v.as_str()).unwrap_or("");
                            let before = st.profiles.len();
                            st.profiles.retain(|p| p.builtin || p.id != id);
                            if st.profiles.len() != before {
                                if st.active_profile_id == id {
                                    st.active_profile_id.clear();
                                }
                                state_changed = true;
                                persist_changed = true;
                            }
                        }
                        "toggle_lights_out" => {
                            // U4: pure global blackout toggle, independent of shaders.
                            st.lights_out = !st.lights_out;
                            engine_changed = true;
                        }
                        "set_startup" => {
                            let enabled =
                                msg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
                            let _ = set_startup_enabled(enabled);
                            st.launch_on_startup = startup_enabled();
                            state_changed = true;
                        }
                        _ => {}
                    }
                }
                if engine_changed {
                    self.shared.bump();
                } else if persist_changed {
                    self.shared.touch_and_persist();
                } else if state_changed {
                    self.shared.touch_state();
                }
                let _ = elwt;
            }
        }
    }

    fn handle_menu(&mut self, elwt: &EventLoopWindowTarget<UserEvent>, id: &str) {
        match id {
            "open" => self.open_window(elwt),
            "quit" => {
                self.shutdown();
            }
            "toggle_lights_out" => {
                {
                    let mut st = self
                        .shared
                        .state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    st.lights_out = !st.lights_out;
                }
                self.shared.bump();
            }
            "toggle_sync" => {
                {
                    let mut st = self
                        .shared
                        .state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    st.sync_keyboard_with_pc = !st.sync_keyboard_with_pc;
                }
                self.shared.bump();
            }
            other => {
                if let Some(profile_id) = other.strip_prefix("profile:") {
                    let applied = {
                        let mut st = self
                            .shared
                            .state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        st.apply_profile(profile_id)
                    };
                    if applied {
                        self.shared.bump();
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let show_version = args.iter().any(|a| a == "--version" || a == "-V");
    let show_help = args.iter().any(|a| a == "--help" || a == "-h");
    let list_supported = args.iter().any(|a| a == "--list-supported");
    let test_hw = args.iter().any(|a| a == "--test-hw");
    let start_in_tray = args.iter().any(|a| a == "--tray");

    if show_version || show_help || list_supported || test_hw {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        if show_version {
            println!("lumenrgb {}", env!("CARGO_PKG_VERSION"));
        } else if show_help {
            run_help();
        } else if list_supported {
            run_list_supported();
        } else {
            run_test_hw();
        }
        return;
    }

    // U8: create the show event BEFORE the single-instance mutex so a second
    // launch never races ahead of the event's creation.
    let show_event_name = w!("Local\\LumenRGBShowEvent");
    let show_event = unsafe { CreateEventW(None, false, false, show_event_name) };
    let instance_mutex =
        unsafe { CreateMutexW(None, false, w!("Local\\LumenRGBSingleInstance")) };
    if instance_mutex.is_ok() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        let mut signaled = false;
        for _ in 0..50 {
            if let Ok(ev) = unsafe { OpenEventW(EVENT_MODIFY_STATE, false, show_event_name) } {
                unsafe {
                    let _ = SetEvent(ev);
                    let _ = CloseHandle(ev);
                }
                signaled = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if !signaled {
            if let Ok(ev) = show_event.as_ref() {
                unsafe {
                    let _ = SetEvent(*ev);
                }
            }
        }
        std::process::exit(0);
    }
    let _instance_mutex = instance_mutex;

    let state = AppState::load();
    let shared = Arc::new(Shared::new(state));

    let (engine_done_tx, engine_done_rx) = mpsc::channel::<()>();

    // Engine thread (60 FPS RGB output + parked zero-CPU mode + HW thread).
    {
        let s = shared.clone();
        let _ = std::thread::Builder::new()
            .name("lumenrgb-engine".into())
            .spawn(move || engine_main(s, engine_done_tx));
    }
    // Telemetry thread (300 ms RAM, 2 s NVML GPU temp with retry).
    {
        let s = shared.clone();
        let _ = std::thread::Builder::new()
            .name("lumenrgb-telemetry".into())
            .spawn(move || telemetry_main(s));
    }
    // Revision-checked atomic persistence thread.
    {
        let s = shared.clone();
        let _ = std::thread::Builder::new()
            .name("lumenrgb-persist".into())
            .spawn(move || persistence_main(s));
    }

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    // Watch the named show event so a second launch brings up the window.
    if let Ok(ev) = show_event {
        let ev_addr = ev.0 as usize;
        let proxy_show = proxy.clone();
        let s = shared.clone();
        let _ = std::thread::Builder::new()
            .name("lumenrgb-instance".into())
            .spawn(move || {
                let handle = HANDLE(ev_addr as *mut c_void);
                loop {
                    if s.quit.load(Ordering::SeqCst) {
                        break;
                    }
                    let r = unsafe { WaitForSingleObject(handle, INFINITE) };
                    if r == WAIT_OBJECT_0 {
                        if proxy_show.send_event(UserEvent::Show).is_err() {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            });
    }

    let (tray, menu) = build_tray(proxy.clone());
    let mut app = App::new(shared.clone(), proxy, tray, menu, engine_done_rx);

    event_loop.run(move |event, elwt, control_flow| {
        match event {
            Event::NewEvents(StartCause::Init) => {
                if !start_in_tray {
                    app.open_window(elwt);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                // Destroy-on-close: drop WebView + Window completely.
                app.close_window();
            }
            Event::UserEvent(UserEvent::Show) => {
                app.open_window(elwt);
            }
            Event::UserEvent(UserEvent::TrayClick) => {
                app.open_window(elwt);
            }
            Event::UserEvent(UserEvent::Menu(id)) => {
                app.handle_menu(elwt, &id);
            }
            Event::UserEvent(UserEvent::Ipc(body)) => {
                app.handle_ipc(elwt, &body);
            }
            Event::MainEventsCleared => {
                if app.shared.quit.load(Ordering::SeqCst) {
                    *control_flow = ControlFlow::ExitWithCode(0);
                    return;
                }
                app.tick();
                if app.window.is_some() {
                    *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(40));
                } else {
                    *control_flow = ControlFlow::Wait;
                }
            }
            Event::LoopDestroyed => {
                app.shutdown();
            }
            _ => {}
        }
    });
}

# LumenRGB Architecture

LumenRGB is a pure-Rust, zero-bloat SignalRGB alternative for Windows designed to deliver studio-grade 2D spatial lighting at **~2–5 MB RAM idle (tray)** and **~25–35 MB RAM with the Studio UI open** — an order of magnitude lighter than 500 MB+ Electron/Chromium RGB suites.

## High-Level Pipeline

```
  [ 24 Curated Scenes / Studio UI (WebView2, Destroy-on-Close, Offline Flags) ]
                               │  JSON IPC
                               ▼
            [ AppState + Atomic Persistence (%APPDATA%\LumenRGB\config.json) ]
                               │  Lock-free generation counter + Condvar
                               ▼
              [ 60 FPS 2D Spatial Oklab Shader Engine (src/effects.rs) ]
               ├─ Zero-CPU Condvar parking on Static / Lights Out / Brightness 0
               ├─ On-demand WASAPI Audio & 16×9 GDI Ambience sensors
               └─ Linear-light LED PWM Gamma calibration (1.0 – 3.0)
                               │  Latest-frame non-blocking mailbox + frame dedup
                               ▼
              [ Universal 5-Layer Hardware Manager (src/hw/) ]
               ├─ Layer 1: Dedicated High-Speed Drivers
               │           • ASUS Aura USB (0x0B05, 16 PIDs)
               │           • Universal PawnIO SMBus RAM (ENE Aura, Corsair DRAM,
               │             Kingston Fury DDR4/DDR5, Crucial Ballistix)
               │           • Royuan / Attack Shark / Ajazz / Aula (0x3151)
               ├─ Layer 2: Universal Standard USB HID LampArray (0x0059 / Windows Dynamic Lighting)
               ├─ Layer 3: Compiled 708-Model Native USB HID Suite across 21 Brands (src/hw/catalog.rs)
               ├─ Layer 4: Declarative Community JSON Device Plugins (%APPDATA%\LumenRGB\plugins\*.json)
               └─ Layer 5: Optional OpenRGB SDK v3 TCP Bridge (127.0.0.1:6742, disabled by default)
```

## Memory & Safety Invariants

- **Destroy-on-Close WebView2:** Closing the Studio window drops both `wry::WebView` and `tao::Window`, freeing WebView2 memory while keeping the 60 FPS Rust hardware daemon running in ~2–5 MB RAM.
- **No WinRing0:** SMBus RAM control uses **PawnIO** (`Global\Access_SMBUS.HTP.Method` mutex-serialized with bounded 300 ms timeouts), compatible with modern anti-cheats and Windows Defender.
- **Trusted Library Paths:** Optional `PawnIOLib.dll` and `nvml.dll` are loaded strictly from explicit `%ProgramFiles%` and `%SystemRoot%\System32` system paths.
- **Zero Telemetry & Zero Network by Default:** LumenRGB makes zero outbound network calls. Even the optional local OpenRGB SDK client (`127.0.0.1:6742`) is strictly disabled until toggled on.
- **Clean Shutdown:** Quitting LumenRGB gracefully blacks out every connected LED zone before exiting.

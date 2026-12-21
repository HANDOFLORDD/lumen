# Lumen Architecture

Lumen is a pure-Rust, zero-bloat RGB studio for Windows designed to deliver studio-grade 2D spatial lighting at **~2–5 MB RAM idle (tray)** and **~25–35 MB RAM with the Studio UI open** — an order of magnitude lighter than 500 MB+ Electron/Chromium RGB suites.

## High-Level Pipeline

```
  [ 24 Curated Scenes / Studio UI (WebView2, Destroy-on-Close) ]
                               │  JSON IPC
                               ▼
              [ AppState + Atomic Persistence (%APPDATA%\Lumen\config.json) ]
                               │  Lock-free generation counter + Condvar
                               ▼
              [ 60 FPS 2D Spatial Oklab Shader Engine (src/effects.rs) ]
               ├─ Zero-CPU Condvar parking on Static / Lights Out
               ├─ On-demand WASAPI Audio & 16×9 GDI Ambience sensors
               └─ Linear-light LED PWM Gamma calibration (1.0 – 3.0)
                               │  Latest-frame non-blocking mailbox
                               ▼
              [ Universal 5-Layer Hardware Manager (src/hw/) ]
               ├─ Layer 1: Dedicated High-Speed Drivers (ASUS Aura, ENE SMBus RAM via PawnIO, Royuan/Attack Shark)
               ├─ Layer 2: Universal Standard USB HID LampArray (Usage Page 0x0059 / Windows Dynamic Lighting)
               ├─ Layer 3: Major Vendor Native USB HID (MSI, Gigabyte, ASRock, Corsair, Lian Li, NZXT, Razer, Logitech G, SteelSeries, Cooler Master, Wooting, QMK)
               ├─ Layer 4: Declarative Community JSON Device Plugins (%APPDATA%\Lumen\plugins\*.json)
               └─ Layer 5: Optional OpenRGB SDK v3 TCP Bridge (127.0.0.1:6742, disabled by default)
```

## Memory & Safety Invariants

- **Destroy-on-Close WebView2:** Closing the Studio window drops both `wry::WebView` and `tao::Window`, freeing WebView2 memory while keeping the 60 FPS Rust hardware daemon running in ~2–5 MB RAM.
- **No WinRing0:** SMBus RAM control uses **PawnIO** (`Global\Access_SMBUS.HTP.Method` mutex-serialized with bounded 300 ms timeouts), compatible with modern anti-cheats and Windows Defender.
- **Zero Telemetry & Zero Network by Default:** Lumen makes zero outbound network calls. Even the optional local OpenRGB SDK client (`127.0.0.1:6742`) is strictly disabled until toggled on.
- **Clean Shutdown:** Quitting Lumen gracefully blacks out every connected LED zone before exiting.

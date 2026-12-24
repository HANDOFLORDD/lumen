<div align="center">

<img src="assets/lumen-logo.png" width="136" height="136" alt="Lumen logo" />

# LUMEN

### Universal PC RGB Lighting Controller for Windows — Built in Rust
**Control your Case Fans, RGB RAM, Motherboard, Keyboard, Mouse & LED Strips in one tiny app.**  
**~30 MB RAM instead of 500 MB+ · Zero Subscriptions · Zero Telemetry · Anti-Cheat Safe**

[![Release](https://img.shields.io/github/v/release/HANDOFLORDD/lumen?color=10b981&label=Download&style=for-the-badge)](https://github.com/HANDOFLORDD/lumen/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-8b5cf6?style=for-the-badge)](LICENSE)
[![Tray RAM](https://img.shields.io/badge/Tray%20RAM-~2%E2%80%935%20MB-06b6d4?style=for-the-badge)](#lumen-vs-signalrgb-icue--openrgb)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-f97316?style=for-the-badge&logo=rust&logoColor=white)](#building-from-source)
[![Windows 10/11](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0ea5e9?style=for-the-badge)](#quick-start-30-seconds)

[Download Latest Release](https://github.com/HANDOFLORDD/lumen/releases/latest) · [Compare vs. SignalRGB & iCUE](#lumen-vs-signalrgb-icue--openrgb) · [Supported Hardware](#supported-hardware) · [Add Your Device](CONTRIBUTING_DEVICES.md)

<br />

<img src="assets/lumen-hero.jpg" width="100%" alt="Lumen synchronizing RGB case fans, DDR5 RAM, motherboard, mechanical keyboard, mouse, and desk strip in one seamless spatial wave" />

</div>

---

## What Is Lumen?

Tired of installing **five different bloated RGB apps** (Armoury Crate, Corsair iCUE, Razer Synapse, MSI Center, SignalRGB) just to sync your PC lighting — and watching them burn **500 MB to 1.2 GB of RAM**, nag you for Pro subscriptions, phone home with telemetry, or trigger anti-cheat warnings?

**Lumen replaces all of them with one free, open-source Rust app.**  
Open Lumen, let it auto-detect your RGB hardware, pick from **24 curated lighting scenes** (or Audio Visualizer / Screen Ambilight / Instant Blackout), minimize it to the system tray at **~2–5 MB RAM**, and forget it's even running.

- **~2–5 MB RAM** running in the system tray (background)
- **~25–35 MB RAM** with the Studio UI open
- **0.0% CPU** on Static & Blackout (thread parks on a `Condvar`)
- **60 FPS** smooth 2D spatial lighting rendered in perceptual Oklab color space
- **100% Free & Open Source (GPL-3.0)** — no Pro paywalls, no ads, no accounts, 100% offline

---

## Quick Start (30 Seconds)

1. **Download** `Lumen-v1.0.0-windows-x64.zip` from [**GitHub Releases**](https://github.com/HANDOFLORDD/lumen/releases/latest) and extract `lumen.exe`.
2. **Close conflicting vendor RGB apps** (Armoury Crate, iCUE, Synapse, MSI Center, SignalRGB) so they don't fight over your USB/SMBus ports.
3. **Run `lumen.exe`** — Lumen automatically scans your PC's RGB hardware. Click any of the **24 built-in scenes** and your entire desk syncs instantly.

> **Have RGB RAM (DDR4/DDR5)?** Install [**PawnIO**](https://pawnio.eu/) once (free, Microsoft-signed, anti-cheat-safe SMBus driver), then click **Rescan Bus** inside Lumen's Hardware tab. All USB keyboards, mice, motherboards, AIOs, and fan hubs work out of the box without PawnIO.

---

## Lumen vs. SignalRGB, iCUE & OpenRGB

| | **Lumen** | SignalRGB | Vendor Suites (iCUE / Armoury Crate / Synapse) | OpenRGB |
| --- | --- | --- | --- | --- |
| **Background RAM (Tray)** | **~2 – 5 MB** | 350 – 800+ MB | 400 – 1,200+ MB (combined) | ~30 – 80 MB |
| **UI Open RAM** | **~25 – 35 MB** | 500 – 1,200+ MB | 600 – 1,500+ MB | ~50 – 100 MB |
| **Static / Blackout CPU** | **0.0%** (parked) | 1 – 5% continuous | 1 – 5% continuous | Low |
| **2D Spatial Shaders & Audio/Screen Sync** | **Yes (60 FPS Oklab, free)** | Paywalled Pro features | Limited / per-brand only | Plugin required |
| **Price & Subscriptions** | **100% Free (GPL-3.0)** | Monthly Pro subscription + ads | Free (locked to 1 brand) | Free (GPL-2.0) |
| **Anti-Cheat Safety (Vanguard / FACEIT / EAC)** | **PawnIO (safe)** | Mixed | Mixed | Legacy WinRing0 (often flagged) |
| **Accounts & Telemetry** | **Zero (100% offline)** | Account + cloud telemetry | Account + heavy background services | Zero |

*(Lumen is an independent open-source project and is not affiliated with or endorsed by SignalRGB / WhirlwindFX, OpenRGB, or any hardware vendor listed here.)*

---

## Supported Hardware

Lumen ships with **native drivers for all major PC RGB brands**, **Windows Dynamic Lighting (`HID LampArray`)**, **zero-code JSON plugins**, and an optional **OpenRGB SDK Bridge** for 300+ extra devices:

| Category | Supported Brands & Devices |
| --- | --- |
| **Motherboards & ARGB Headers** | **ASUS Aura** (X870, X670, B650, Z890, Z790, B550, X570, ROG Aura Terminal — full per-LED mainboard + up to 3 Gen2 ARGB headers), **MSI Mystic Light**, **Gigabyte / AORUS RGB Fusion 2.0**, **ASRock Polychrome USB** |
| **RGB RAM (DDR4 / DDR5)** | **ENE Aura RGB RAM** via anti-cheat-safe **PawnIO** across 2-DIMM & 4-DIMM kits (**G.Skill, Biwin, TeamGroup, XPG, Silicon Power, Patriot**, etc.) on **AMD PIIX4**, **Intel I801**, **Intel IMC**, and **Nuvoton** SMBus controllers |
| **Case Fans, Hubs & AIO Coolers** | **Corsair** (Lighting Node PRO/CORE, Commander PRO/CORE), **Lian Li** (Uni Fan, Strimer, L-Connect), **NZXT** (Hue 2, Smart Device V2, Kraken), **Cooler Master ARGB** |
| **Keyboards & Mice** | **Razer Chroma** (BlackWidow, Huntsman, Viper, DeathAdder, Basilisk, Firefly, ARGB Controller), **Logitech G Lightsync** (HID++ 2.0), **SteelSeries Prism**, **Wooting HE**, **QMK OpenRGB Firmware**, **Royuan / Attack Shark / Ajazz / Aula**, plus **any Windows Dynamic Lighting (`HID LampArray`)** peripheral |
| **Everything Else (+300 Devices)** | Drop a ~20-line **JSON Device Plugin** into `%APPDATA%\Lumen\plugins\`, or toggle **OpenRGB Bridge** ON in Hardware settings to stream Lumen's 60 FPS scenes to any local OpenRGB SDK server (`127.0.0.1:6742`) |

<details>
<summary><strong>Technical Details: 5-Layer Universal Hardware Detection Engine</strong></summary>

Lumen scans across 5 conflict-free hardware layers without double-opening HID handles:

1. **Layer 1 — Dedicated High-Speed Native Drivers:** ASUS Aura USB (`0x0B05`), ENE Aura DDR4/DDR5 RAM via PawnIO SMBus, Royuan / Attack Shark / Ajazz / Aula (`0x3151`).
2. **Layer 2 — Universal USB HID LampArray (`Usage Page 0x0059`):** Auto-discovers any keyboard, mouse, controller, light strip, or motherboard supporting the open Windows Dynamic Lighting standard.
3. **Layer 3 — Major Brand Native USB HID Drivers:** MSI (`0x1462`), Gigabyte (`0x048D`), ASRock (`0x26CE`), Corsair (`0x1B1C`), Lian Li (`0x0CF2`), NZXT (`0x1E71`), Cooler Master (`0x2516`), Razer (`0x1532`), Logitech G (`0x046D`), SteelSeries (`0x1038`), Wooting (`0x31E3`), QMK OpenRGB (`0xFF60/0x0061`).
4. **Layer 4 — Community JSON Device Plugins:** Add any new USB HID keyboard, mouse, or controller in ~20 lines of JSON with no Rust required — see [`CONTRIBUTING_DEVICES.md`](CONTRIBUTING_DEVICES.md) and [`plugins/examples/`](plugins/examples/).
5. **Layer 5 — Optional OpenRGB SDK Bridge:** Streams Lumen's 60 FPS scenes to `127.0.0.1:6742`. Strictly **off by default** (zero sockets opened unless enabled).

</details>

---

## Features Built for Real Setups

- **24 Curated Lighting Scenes:** *Jade Obsidian, Neon Nebula, Galaxy Ripples, Dark Magic, Neon Storm, Poison Bloom, Deep Space, Boreal Curtain, Sunset Drive, Obsidian Ember, Warm Tungsten*, and more — zero ugly rainbow presets.
- **18 Real-Time 2D Spatial Shaders (Oklab Color Science):** *Nebula, Jade Flow, Ripples, Aurora, Storm, Visor, Liquid, Ember, Starfield, Prism, Multizone, Breathe, Meteor, Static*, plus reactive modes:
  - **Audio Visualizer (WASAPI Loopback)** — syncs your PC to your music or game audio
  - **16×9 Screen Ambilight** — mirrors your monitor's edge colors onto your desk & PC
  - **GPU Thermal Mode (NVML)** — shifts color smoothly with your NVIDIA GPU temperature
  - **Instant Blackout** — 1-click pitch-black mode for watching movies or gaming in the dark (0.0% CPU)
- **Per-LED Gamma Calibration (`1.0 – 3.0`):** Fixes the washed-out pastel look on cheap PWM ARGB fans and strips so deep colors look rich and accurate.
- **Sync All or Split Keyboard Mode:** Sync your entire desk in 1 click, or keep a calm static color on your keyboard while your PC case animates.
- **1-Click Device Identify:** Click **Identify** on any channel to flash only that fan/strip/stick white for 1.5 seconds so you know which header is which.
- **1-Click Privacy-Safe Hardware Report:** Missing a device? Click **Export Report** in the Hardware tab to copy a scrubbed USB `VID:PID` list (zero serial numbers, zero usernames, zero file paths) straight into a GitHub Issue.

---

## Anti-Cheat & Privacy Guarantee

- **No WinRing0:** Many legacy RGB tools still ship vulnerable `WinRing0.sys` kernel drivers that get flagged by Windows Defender, Valorant Vanguard, FACEIT, and Easy Anti-Cheat. Lumen uses [**PawnIO**](https://pawnio.eu/) strictly for optional SMBus RGB RAM control — zero unsigned or vulnerable kernel drivers.
- **100% Offline:** Lumen makes **zero outbound network requests**. No account logins, no telemetry, no analytics, no auto-ads.

---

## Building From Source

Requires Windows 10/11 (x64), [Rust](https://rustup.rs/) (stable MSVC toolchain), and Microsoft Edge WebView2 Runtime (pre-installed on Windows 11).

```powershell
git clone https://github.com/HANDOFLORDD/lumen.git
cd lumen
cargo build --release
.\target\release\lumen.exe --test-hw
```

**CLI Flags:**
- `--tray` — Launch minimized directly into the system tray (~2–5 MB RAM).
- `--test-hw` — Run a read-only hardware probe and print all detected RGB devices.

---

## Contributing & Adding Devices

Pull requests, new scenes, and device plugins are very welcome!
- **Add your keyboard, mouse, or fan hub in 5 minutes:** See [`CONTRIBUTING_DEVICES.md`](CONTRIBUTING_DEVICES.md) (JSON plugin guide) or open a PR in `src/hw/`.
- **Contribute themes, shaders, or UI polish:** See [`CONTRIBUTING.md`](CONTRIBUTING.md).

---

## License

Lumen is licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [`LICENSE`](LICENSE).

- Free to download, inspect, fork, modify, and contribute pull requests.
- Strong copyleft: nobody can take Lumen closed-source or lock forks behind a paywall — any modified or redistributed version **must** remain free and open source under GPL-3.0.

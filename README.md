<div align="center">

<img src="assets/lumen-logo.png" width="136" height="136" alt="LumenRGB logo" />

# LUMENRGB

### Ultra-Lightweight SignalRGB Alternative for Windows — Built in Pure Rust
**Sync 700+ RGB Motherboards, Case Fans, DDR4/DDR5 RAM, AIO Coolers, Keyboards, Mice & LED Strips in one tiny app.**  
**~2–5 MB Tray RAM instead of 500 MB+ · Zero Subscriptions · Zero Telemetry · Anti-Cheat Safe**

[![Release](https://img.shields.io/github/v/release/HANDOFLORDD/lumenrgb?color=10b981&label=Download&style=for-the-badge)](https://github.com/HANDOFLORDD/lumenrgb/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-8b5cf6?style=for-the-badge)](LICENSE)
[![Tray RAM](https://img.shields.io/badge/Tray%20RAM-~2%E2%80%935%20MB-06b6d4?style=for-the-badge)](#lumenrgb-vs-signalrgb-icue--openrgb)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-f97316?style=for-the-badge&logo=rust&logoColor=white)](#building-from-source)
[![Windows 10/11](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0ea5e9?style=for-the-badge)](#quick-start-30-seconds)

[Download Latest Release](https://github.com/HANDOFLORDD/lumenrgb/releases/latest) · [Compare vs. SignalRGB & iCUE](#lumenrgb-vs-signalrgb-icue--openrgb) · [Supported Hardware (700+ Models)](#supported-hardware) · [Add Your Device](CONTRIBUTING_DEVICES.md)

<br />

<img src="assets/lumen-hero.jpg" width="100%" alt="LumenRGB synchronizing RGB case fans, DDR5 RAM, motherboard, mechanical keyboard, mouse, and desk strip in one seamless spatial wave" />

</div>

---

## What Is LumenRGB?

Tired of installing **five bloated RGB suites** (Armoury Crate, Corsair iCUE, Razer Synapse, MSI Center, SignalRGB) just to synchronize your PC lighting — and watching them burn **500 MB to 1.2 GB of RAM**, paywall effects behind monthly Pro subscriptions, collect telemetry, or trigger anti-cheat warnings?

**LumenRGB** (formerly *Lumen*) replaces all of them with a single free, open-source pure-Rust desktop application. Open LumenRGB, let it auto-detect your hardware out of the box across **700+ verified native USB HID devices**, **4 DDR4/DDR5 SMBus RAM families**, **Windows Dynamic Lighting (`HID LampArray`)**, and **QMK OpenRGB keyboards**, pick from **24 curated scenes** (plus WASAPI Audio Visualizer, 16×9 Screen Ambilight, GPU Thermal, and Instant Blackout), and close the window to the **system tray at ~2–5 MB RAM**.

- **Single Portable Binary (`lumenrgb.exe`):** Extract anywhere and run — zero installer bloat or background vendor services.
- **System Tray Daemon (~2–5 MB RAM):** Closing the Studio window destroys the UI surface while the 60 FPS Rust hardware engine stays in the Windows system tray.
- **0.0% CPU on Static & Blackout:** The render thread parks on a `Condvar` when lighting is static or blacked out.
- **Perceptual 60 FPS 2D Spatial Shaders:** Real-time Oklab color-space lighting with per-LED PWM gamma calibration (`1.0 – 3.0`).
- **Works 100% Offline, No Account, Zero Telemetry:** LumenRGB makes zero outbound network requests, requires no sign-in or account, and stores all settings in a human-readable JSON config file (`%APPDATA%\LumenRGB\config.json`).
- **Extensible with Declarative JSON Plugins:** Drop a 20-line JSON device plugin into `%APPDATA%\LumenRGB\plugins\` to add custom USB HID hardware without writing Rust.

---

## Quick Start (30 Seconds)

1. **Download** `LumenRGB-v2.0.0-win64-portable.zip` from [**GitHub Releases**](https://github.com/HANDOFLORDD/lumenrgb/releases/latest) and extract `lumenrgb.exe`.
2. **Close conflicting vendor RGB apps** (Armoury Crate, iCUE, Synapse, MSI Center, SignalRGB) so they do not contend for USB HID or SMBus ports.
3. **Run `lumenrgb.exe`** — LumenRGB automatically detects your connected RGB hardware. Choose any of the **24 built-in scenes** and your entire desk synchronizes immediately.

> **Have DDR4/DDR5 RGB RAM?** Install [**PawnIO**](https://pawnio.eu/) once (free, Microsoft-signed, anti-cheat-safe SMBus driver), then click **Rescan Bus** in LumenRGB's Hardware tab. All USB motherboards, fan hubs, AIOs, keyboards, mice, and light strips work out of the box without PawnIO.

---

## LumenRGB vs. SignalRGB, iCUE & OpenRGB

| | **LumenRGB** | SignalRGB | Vendor Suites (iCUE / Armoury Crate / Synapse) | OpenRGB |
| --- | --- | --- | --- | --- |
| **Background RAM (Tray)** | **~2 – 5 MB** | 350 – 800+ MB | 400 – 1,200+ MB (combined) | ~30 – 80 MB |
| **UI Open RAM** | **~25 – 35 MB** | 500 – 1,200+ MB | 600 – 1,500+ MB | ~50 – 100 MB |
| **Static / Blackout CPU** | **0.0%** (parked) | 1 – 5% continuous | 1 – 5% continuous | Low |
| **2D Spatial Shaders, Audio & Ambilight** | **Yes (60 FPS Oklab, free)** | Paywalled Pro features | Limited / per-brand only | Plugin required |
| **Price & Subscriptions** | **100% Free (GPL-3.0)** | Monthly Pro subscription + ads | Free (locked to 1 brand) | Free (GPL-2.0) |
| **Anti-Cheat Safety (Vanguard / FACEIT / EAC)** | **PawnIO (safe)** | Mixed | Mixed | Legacy WinRing0 (often flagged) |
| **Accounts & Telemetry** | **Zero (100% offline)** | Account + cloud telemetry | Account + heavy background services | Zero |

*(LumenRGB is an independent open-source project and is not affiliated with or endorsed by SignalRGB / WhirlwindFX, OpenRGB, or any hardware vendor listed here.)*

---

## Supported Hardware

LumenRGB ships with a compiled-in catalog of **708 verified native USB HID models across 21 brands**, **4 DDR4/DDR5 SMBus RAM families via PawnIO**, **Windows Dynamic Lighting (`HID LampArray`)**, **QMK OpenRGB**, **JSON device plugins**, and an optional **OpenRGB SDK v3 Bridge**:

| Category | Natively Supported Brands & Hardware Out of the Box |
| --- | --- |
| **Motherboards & ARGB Headers** | **ASUS Aura USB** (16 PIDs: X870/B850/Z890 `0x1BED`, X670/B650/Z790/B550/X570, ROG Aura Terminal, Strix LC III — full per-LED mainboard + 3 Gen2 ARGB channels), **MSI Mystic Light** (123 verified boards across 112/162/185/761-byte protocols, both `0x1462` & AM5/X870/Z890 `0x0DB0:0x0076`), **Gigabyte / AORUS RGB Fusion 2.0** (ITE 8297/8950/5702/5711/5701 + `0x0414:0xA100`), **ASRock Polychrome USB** (`0x01A2` & DeskMini `0x01A6`), **NZXT N7 Motherboards** |
| **DDR4 / DDR5 RGB RAM (PawnIO SMBus)** | **ENE Aura RAM** (G.Skill Trident Z/Neo/Royal/Z5, TeamGroup T-Force Delta, XPG Spectrix, Biwin, Patriot Viper, Silicon Power, GeIL), **Corsair DRAM** (Vengeance RGB Pro / Pro SL / RS / DDR5, Dominator Platinum DDR4/DDR5, Dominator Titanium DDR5), **Kingston Fury** (Fury Beast & Renegade DDR4/DDR5), **Crucial Ballistix RGB** — across **AMD PIIX4**, **Intel I801**, **Intel IMC**, and **Nuvoton NCT6793** buses |
| **Case Fans, ARGB Hubs & AIO Coolers** | **Corsair** (Lighting Node PRO/CORE, Commander PRO, Commander CORE all 6 revisions, Commander CORE XT, LS100, LT100, 1000D, SPEC-OMEGA), **Lian Li** (Uni Hub SL, AL, SL-Infinity, SL V2, AL V2, Strimer L-Connect), **NZXT** (22 PIDs: Hue 2, Smart Device V2, RGB & Fan Controller 2019–2024, Kraken X3 & 2024 Elite/Plus), **Thermaltake** (51 Riing Plus, Riing Quad, Riing Trio controllers), **Nollie** (18 models: Nollie 1/8/16/32/OS2/Plus & Prism8), **Cooler Master** (ARGB, Small ARGB, ARGB Gen 2 A1/V2/Mini), **AMD Wraith Prism**, **Razer Chroma ARGB Controller (`0x0F1F`)**, **SRGBmods Pico & v1**, **Zalman Z-Sync**, **EK-Loop Connect**, **Skydimo SK0902** |
| **Keyboards, Mice, Headsets & Mats** | **Razer Chroma** (203 verified keyboards, mice, mats, headsets, docks & speakers with exact per-device `tx_id` and Extended/Standard Matrix support), **Corsair Peripherals** (80 verified V1 & V2 Bragi keyboards, mice, MM700/MM800, ST100), **SteelSeries Prism** (61 verified Rival, Aerox, Sensei, Apex, QcK Prism & Arctis models), **Logitech G Lightsync** (37 named devices + universal HID++ 2.0 wired & Lightspeed receiver slots `0x01..0x06`, plus G203 Lightsync & G213), **Wooting** (35 PIDs: One, Two, Two HE, 60HE, 60HE+, 60HE v2, 80HE, UwU RGB), **HyperX** (14 Alloy Origins & Pulsefire models), **Royuan / Attack Shark / Ajazz / Aula**, **QMK OpenRGB Firmware** (`0xFF60/0x0061`), plus **any Windows Dynamic Lighting (`HID LampArray` `0x0059`)** peripheral |
| **Custom & Extended (+300 Devices)** | Drop a declarative **JSON Device Plugin** into `%APPDATA%\LumenRGB\plugins\`, or toggle **OpenRGB Bridge** ON in Hardware settings to stream LumenRGB's 60 FPS scenes to any local OpenRGB SDK server (`127.0.0.1:6742`) |

Run `lumenrgb.exe --list-supported` from a terminal to print the complete built-in brand breakdown.

<details>
<summary><strong>Technical Details: 5-Layer Universal Hardware Detection Engine</strong></summary>

LumenRGB scans across 5 conflict-free hardware layers without double-opening HID handles:

1. **Layer 1 — Dedicated High-Speed Native Drivers:** ASUS Aura USB (`0x0B05`), Universal PawnIO SMBus RAM (ENE Aura, Corsair DRAM, Kingston Fury, Crucial Ballistix), Royuan / Attack Shark / Ajazz / Aula (`0x3151`).
2. **Layer 2 — Universal USB HID LampArray (`Usage Page 0x0059`):** Auto-discovers any keyboard, mouse, controller, light strip, or motherboard supporting Windows Dynamic Lighting.
3. **Layer 3 — Compiled 708-Model Native USB HID Driver Suite:** 22 clean-room native Rust HID protocols across 21 major hardware brands plus dynamic probing for MSI report sizes, Logitech HID++ 2.0 wireless slots, and QMK OpenRGB firmware.
4. **Layer 4 — Community JSON Device Plugins:** Add any USB HID keyboard, mouse, or controller in ~20 lines of JSON with no Rust required — see [`CONTRIBUTING_DEVICES.md`](CONTRIBUTING_DEVICES.md) and [`plugins/examples/`](plugins/examples/).
5. **Layer 5 — Optional OpenRGB SDK v3 Bridge:** Streams LumenRGB's 60 FPS scenes to `127.0.0.1:6742`. Strictly **off by default** (zero sockets opened unless enabled).

</details>

---

## Features Built for Real Setups

- **24 Curated Lighting Scenes & Custom Themes:** *Jade Obsidian, Neon Nebula, Galaxy Ripples, Dark Magic, Neon Storm, Poison Bloom, Deep Space, Boreal Curtain, Sunset Drive, Obsidian Ember, Warm Tungsten*, plus unlimited saved custom scenes and color grading palettes.
- **18 Real-Time 2D Spatial Shaders (Oklab Color Science):** *Nebula, Jade Flow, Ripples, Aurora, Storm, Visor, Liquid, Ember, Starfield, Prism, Multizone, Breathe, Meteor, Static*, plus reactive modes:
  - **Audio Visualizer (WASAPI Loopback)** — syncs your PC to your music or game audio
  - **16×9 Screen Ambilight** — mirrors your monitor's edge colors onto your desk & PC
  - **GPU Thermal Mode (NVML)** — shifts color smoothly with your NVIDIA GPU temperature
  - **Instant Blackout** — 1-click pitch-black mode for watching movies or gaming in the dark (0.0% CPU)
- **Per-LED Gamma Calibration (`1.0 – 3.0`):** Fixes the washed-out pastel look on linear PWM ARGB fans and strips so deep colors look rich and accurate.
- **Sync All or Split Keyboard Mode:** Sync your entire desk in 1 click, or keep a calm static color on your keyboard while your PC case animates.
- **1-Click Device Identify:** Click **Identify** on any channel to flash only that fan, strip, or RAM stick white for 1.5 seconds.
- **1-Click Privacy-Safe Hardware Report:** Missing a device? Click **Export Report** in the Hardware tab to copy a scrubbed USB `VID:PID` list (zero serial numbers, zero usernames, zero file paths) straight into a GitHub Issue.

---

## Anti-Cheat & Privacy Guarantee

- **No WinRing0:** Many legacy RGB tools still ship vulnerable `WinRing0.sys` kernel drivers flagged by Windows Defender, Valorant Vanguard, FACEIT, and Easy Anti-Cheat. LumenRGB uses [**PawnIO**](https://pawnio.eu/) strictly for optional SMBus RGB RAM control — zero unsigned or vulnerable kernel drivers. See [`docs/PAWNIO_MODULES.md`](docs/PAWNIO_MODULES.md) for upstream hashes of the bundled signed PawnIO SMBus modules.
- **100% Offline & Zero Telemetry:** LumenRGB makes **zero outbound network requests**. No accounts, no analytics, no background update nags, no ads.

---

## Building From Source

Requires Windows 10/11 (x64), [Rust](https://rustup.rs/) (stable MSVC toolchain), and Microsoft Edge WebView2 Runtime (pre-installed on Windows 11).

```powershell
git clone https://github.com/HANDOFLORDD/lumenrgb.git
cd lumenrgb
cargo test --locked
cargo build --release --locked
.\target\release\lumenrgb.exe --test-hw
```

**CLI Flags:**
- `--tray` — Launch minimized directly into the system tray (~2–5 MB RAM).
- `--test-hw` — Run a read-only hardware probe and print all detected RGB devices.
- `--list-supported` — Print the built-in 708-model hardware catalog summary.
- `--version` / `-V` — Print version information.
- `--help` / `-h` — Print CLI usage information.

---

## Contributing & Adding Devices

Pull requests, new scenes, and device plugins are very welcome!
- **Add your keyboard, mouse, or fan hub in 5 minutes:** See [`CONTRIBUTING_DEVICES.md`](CONTRIBUTING_DEVICES.md) (JSON plugin guide) or open a PR in `src/hw/`.
- **Contribute themes, shaders, or UI polish:** See [`CONTRIBUTING.md`](CONTRIBUTING.md).

---

## License

LumenRGB is licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [`LICENSE`](LICENSE).

- Free to download, inspect, fork, modify, and contribute pull requests.
- Strong copyleft: nobody can take LumenRGB closed-source or lock forks behind a paywall — any modified or redistributed version **must** remain free and open source under GPL-3.0.

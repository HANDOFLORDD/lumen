# LUMEN — Universal OLED RGB Studio

**SignalRGB-tier 2D spatial lighting — running in ~30 MB RAM instead of 500 MB+.**

Lumen is a **100% free, open-source (GPL-3.0)**, pure-Rust RGB lighting studio for Windows. Built from the ground up for zero bloat, zero subscriptions, zero telemetry, and zero WinRing0 anti-cheat bans.

> **~2–5 MB RAM** in the background (tray) · **~25–35 MB RAM** with the Studio UI open · **0% CPU** on Static & Blackout · **60 FPS** perceptual Oklab 2D shaders.

---

## Why Lumen?

| | Lumen (v1.0) | Typical Electron/Chromium RGB Suites |
|---|---|---|
| **Background RAM (Tray)** | **~2 – 5 MB** | 350 – 800+ MB |
| **Studio UI Open RAM** | **~25 – 35 MB** | 500 – 1,200+ MB |
| **Static / Blackout CPU** | **0.0%** (Condvar parked) | 1 – 5% continuous |
| **Price & Subscriptions** | **100% Free & Open Source (GPL-3.0)** | Paywalled Pro effects & ads |
| **Kernel Driver Safety** | **PawnIO** (anti-cheat & Defender safe) | Legacy WinRing0 (often flagged) |
| **Telemetry & Accounts** | **Zero** (100% offline) | Account login & cloud telemetry |

*(Independent open-source project; not affiliated with or endorsed by SignalRGB / WhirlwindFX or any hardware vendor listed below.)*

---

## Quick Start (3 Steps)

1. **Download** the latest `Lumen-v1.0.0-windows-x64.zip` from [**Releases**](https://github.com/HANDOFLORDD/lumen/releases) and extract `lumen.exe`.
2. **Close conflicting vendor RGB apps** (Armoury Crate, iCUE, Synapse, MSI Center, etc.) so they don't fight over the USB/SMBus port.
3. **Run `lumen.exe`** — Lumen automatically scans your RGB hardware. Click any of the **24 built-in OLED scenes** and you're done.

> **Using RGB RAM (SMBus)?** Install [PawnIO](https://pawnio.eu/) (free, signed, anti-cheat-safe SMBus driver) once, then click **Rescan Bus** in Lumen's Hardware tab. All USB keyboards, mice, motherboards, and hubs work without PawnIO.

---

## Universal 5-Layer Hardware Detection

Lumen automatically scans across **5 hardware layers** with zero double-open conflicts:

### Layer 1 — Dedicated High-Speed Native Drivers
- **ASUS Aura USB Motherboards & Gen2 ARGB Hubs** (`VID 0x0B05`: X870, X670, B650, Z790, Z890, B550, X570, ROG Aura Terminal — full per-LED direct control across mainboard + up to 3 Gen2 ARGB headers)
- **ENE Aura DDR4 / DDR5 RGB RAM** via **PawnIO** (auto-detects **AMD PIIX4**, **Intel I801**, **Intel IMC**, and **Nuvoton** SMBus controllers across 2-DIMM and 4-DIMM kits: G.Skill, Biwin, TeamGroup, XPG, Silicon Power, Patriot, etc.)
- **Royuan / Attack Shark / Ajazz / Aula USB HID Keyboards** (`VID 0x3151`)

### Layer 2 — Universal Standard: Windows Dynamic Lighting (`HID LampArray`)
- Automatically discovers and syncs **any** USB HID `Usage Page 0x0059` LampArray device (keyboards, mice, controllers, light strips, and motherboards supporting the open USB LampArray standard).

### Layer 3 — Major Brand Native USB HID Drivers
- **Motherboards:** MSI Mystic Light (`0x1462`), Gigabyte / AORUS RGB Fusion 2.0 (`0x048D`), ASRock Polychrome USB (`0x26CE`)
- **Fan Hubs & AIOs:** Corsair Lighting Node PRO/CORE & Commander PRO/CORE (`0x1B1C`), Lian Li Uni Fan / Strimer / L-Connect (`0x0CF2`), NZXT Hue 2 / Smart Device V2 / Kraken (`0x1E71`), Cooler Master ARGB (`0x2516`)
- **Peripherals:** Razer Chroma USB HID (`0x1532` — ARGB Controller, BlackWidow, Huntsman, Viper, DeathAdder, Basilisk, Firefly), Logitech G Lightsync HID++ 2.0 (`0x046D`), SteelSeries Prism (`0x1038`), Wooting HE (`0x31E3`), QMK OpenRGB Firmware Keyboards (`0xFF60/0x0061`)

### Layer 4 — Community JSON Device Plugins (No Rust Required)
Drop any `.json` device plugin into `%APPDATA%\Lumen\plugins\` to add a new USB HID keyboard, mouse, or controller in ~20 lines of JSON. See [`CONTRIBUTING_DEVICES.md`](CONTRIBUTING_DEVICES.md) and [`plugins/examples/`](plugins/examples/).

### Layer 5 — Optional OpenRGB SDK Bridge (300+ Extra Devices)
Have a niche GPU, RAM kit, or legacy controller supported by OpenRGB? Toggle **OpenRGB Bridge** ON in Lumen's Hardware tab to stream Lumen's 60 FPS Oklab scenes directly to any local OpenRGB SDK server (`127.0.0.1:6742`). Strictly **off by default** (zero sockets opened unless enabled).

---

## Built-In Features

- **24 Curated Studio Scenes:** *Jade Obsidian, Neon Nebula, Galaxy Ripples, Dark Magic, Neon Storm, Poison Bloom, Deep Space, Boreal Curtain, Sunset Drive, Obsidian Ember, Warm Tungsten*, and more.
- **18 Real-Time 2D Spatial Shaders (Oklab Color Science):** Nebula, Jade Flow, Ripples, Aurora, Storm, Visor, Liquid, Ember, Starfield, Prism, Multizone, Breathe, Meteor, Static, WASAPI Audio Horizon, 16×9 Screen Ambience, NVML Thermal, and Instant Blackout.
- **Per-LED Gamma Calibration (`1.0 – 3.0`):** Fixes the washed-out pastel look on linear PWM ARGB strips so shadows stay deep and highlights pop.
- **PC + Keyboard Sync or Split Mode:** Sync your entire desk in 1 click, or run an independent calm color on your keyboard while your chassis animates.
- **1-Click Identify:** Click **Identify** on any channel to flash only that device white for 1.5 seconds.
- **1-Click Privacy-Safe Hardware Report:** Missing a device? Click **Export Report** in the Hardware tab to copy a privacy-scrubbed USB VID:PID table (zero serials, zero usernames, zero paths) straight into a GitHub Issue.

---

## Building From Source

Requires Windows 10/11 (x64), [Rust](https://rustup.rs/) (stable MSVC toolchain), and Microsoft Edge WebView2 Runtime (pre-installed on Windows 11).

```powershell
git clone https://github.com/HANDOFLORDD/lumen.git
cd lumen
cargo build --release
.\target\release\lumen.exe --test-hw
```

CLI flags:
- `--tray` — Start minimized in the system tray (~2–5 MB RAM).
- `--test-hw` — Run a read-only hardware probe and print all detected RGB layers.

---

## Contributing & Adding Devices

Pull requests are welcome!
- Want to add your keyboard, mouse, or fan hub? Check [`CONTRIBUTING_DEVICES.md`](CONTRIBUTING_DEVICES.md) — you can add a JSON plugin in 5 minutes or submit a native Rust driver in `src/hw/`.
- Want to share new themes, shaders, or UI improvements? See [`CONTRIBUTING.md`](CONTRIBUTING.md).

---

## License

Lumen is licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [`LICENSE`](LICENSE).

- Free to use forever for personal and commercial setups.
- Free to inspect, fork, modify, and contribute pull requests.
- Any modified or redistributed version **must remain open source under GPL-3.0**.

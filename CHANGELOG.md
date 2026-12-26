# Changelog

All notable changes to **LumenRGB** are documented in this file.

## [2.0.0] — 2026-12-26

### Renamed to LumenRGB
- Rebranded **Lumen** to **LumenRGB** (`lumenrgb.exe`, `%APPDATA%\LumenRGB\config.json`) to clearly identify it as a pure-Rust SignalRGB alternative.
- Seamless automatic config and plugin migration from legacy `%APPDATA%\Lumen\` installations.

### Massive Hardware Compatibility Expansion (708+ Native USB HID Models + 4 SMBus RAM Families)
- Added compiled-in verified hardware catalog (`src/hw/catalog.rs`) with **708 native USB HID models across 21 brands**:
  - **ASUS Aura USB:** Added `0x1BED` (X870/B850/Z890), `0x1889` (ROG Aura Terminal), and `0x1B29` (ROG Strix LC III).
  - **MSI Mystic Light:** Added 123 verified boards across 112/162/185-byte read-modify-write (`0x52`) and modern 761-byte X870/B850/Z890 (`0x51`) protocols, including `0x0DB0:0x0076`.
  - **Gigabyte / AORUS RGB Fusion 2.0:** Added `0x048D:0x8950` and `0x0414:0xA100` alongside ITE 8297/5702/5711/5701.
  - **ASRock Polychrome USB:** Added DeskMini ARGB (`0x26CE:0x01A6`) alongside `0x01A2`.
  - **Corsair:** Added dedicated **Commander CORE / CORE XT / Capellix** protocol (`0x0C1C`, `0x0C1D`, `0x0C2A`, `0x0C32`, `0x0C3C..0x0C3E`), expanded Lighting Node PRO/CORE (`0x1D00`, `0x1D04`), plus **80 Corsair V1 & V2 Bragi peripherals**.
  - **Lian Li:** Fixed brightness byte (`0x00` = 100%) and added channel fan-count initialization across Uni Hub SL, AL, SL-Infinity (8-ch), SL V2, AL V2, and Strimer L-Connect.
  - **NZXT:** Expanded to all 22 Hue 2, Smart Device V2, RGB & Fan Controller (2019–2024), Kraken X3 / 2024 Elite / Plus, and N7 Motherboard PIDs.
  - **Razer Chroma:** Added **203 verified devices** with exact per-device `tx_id`, real per-LED Extended Matrix Custom Frame, Standard Matrix support, and 6-channel **Razer Chroma ARGB Controller (`0x0F1F`)**.
  - **Logitech G Lightsync:** Added multi-slot Lightspeed wireless receiver probing (`0x01..=0x06` + `0xFF`) for HID++ 2.0 RGB features `0x8071`/`0x8070`, plus dedicated **G203 Lightsync** and **G213** drivers.
  - **SteelSeries Prism:** Added 61 verified Rival, Aerox, Sensei, Apex, QcK Prism, and Arctis models with dedicated Rival 3/Aerox and QcK 2-zone protocols.
  - **Thermaltake Riing:** Added 51 verified Riing Plus, Riing Quad, and Riing Trio controllers.
  - **Nollie ARGB:** Added 18 verified Nollie 1/8/16/32/OS2/Plus and Prism8 controllers.
  - **Cooler Master & AMD:** Added dedicated **AMD Wraith Prism** (`0x2516:0x0051`) cooler protocol plus 15 Cooler Master ARGB / Small ARGB / Gen 2 A1 controllers & peripherals.
  - **HyperX, Wooting, SRGBmods, Zalman, EKWB, Skydimo & QMK:** Added 14 HyperX models, 35 Wooting HE & Legacy PIDs (all XInput/DInput/No-Gamepad modes), SRGBmods Pico & v1, Zalman Z-Sync, EK-Loop Connect, Skydimo SK0902, and live QMK OpenRGB handshake verification.
- Upgraded **PawnIO SMBus RGB RAM Engine** (`src/hw/ene_ram.rs`) to auto-detect and drive **4 major DDR4/DDR5 RAM families** with strict read-only signature checks:
  - **ENE Aura DDR4/DDR5** (G.Skill, TeamGroup, XPG, Biwin, Patriot, Silicon Power, GeIL)
  - **Corsair DRAM DDR4/DDR5** (Vengeance RGB Pro / SL / RS / DDR5, Dominator Platinum / Titanium)
  - **Kingston Fury DDR4/DDR5** (Fury Beast & Fury Renegade)
  - **Crucial Ballistix RGB DDR4**

### Core Fixes, Security Hardening & CLI
- Fixed Windows logon autostart registry key writing (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\LumenRGB`).
- Hardened dynamic library loading (`PawnIOLib.dll` and `nvml.dll` loaded strictly from trusted `%ProgramFiles%` and `%SystemRoot%\System32` paths).
- Deduplicated identical consecutive panel and RAM frames and treated `brightness == 0` as zero-CPU blackout.
- Disabled WebView2 background networking/telemetry flags for strict offline operation.
- Added `--version`, `--help`, and `--list-supported` CLI flags, unit tests, zero-warning Clippy checks, and GitHub Build Provenance Attestation.

## [1.0.0] — 2026-12-21

- Initial release of Lumen — pure-Rust OLED RGB studio with 24 curated scenes, 18 Oklab 2D shaders, WASAPI audio visualizer, 16×9 screen ambilight, NVML thermal mode, and initial 5-layer hardware stack.

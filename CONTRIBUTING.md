# Contributing to Lumen

Thank you for helping make Lumen the fastest, cleanest open-source RGB studio on Windows!

## Ways to Contribute

1. **Add Hardware Support** — Submit a declarative JSON plugin (`plugins/examples/`) or a native Rust driver under `src/hw/`. See [`CONTRIBUTING_DEVICES.md`](CONTRIBUTING_DEVICES.md).
2. **Request Hardware Support** — Open a **Device Support Request** issue and paste the output of Lumen's **Hardware → Export Report** button (automatically scrubbed of serial numbers, usernames, and file paths).
3. **Add Themes & Shaders** — Curated Oklab scenes live in `src/state.rs` (`builtin_profiles`) and 2D spatial shaders live in `src/effects.rs`.
4. **Bug Reports & Polish** — Open an issue with steps to reproduce and your Lumen version.

## Development Rules

- **Keep Lumen lightweight:** No heavy background polling, no Electron/Node runtime dependencies, no telemetry, and no outbound network requests.
- **No WinRing0:** Any low-level bus access must use safe signed drivers like PawnIO with bounded mutex timeouts.
- **Clean-room code only:** Never paste proprietary/copyrighted third-party driver files into this repository. All contributions must be original clean-room implementations compatible with `GPL-3.0-or-later`.
- **Verify before opening a PR:**
  ```powershell
  cargo check
  cargo build --release
  .\target\release\lumen.exe --test-hw
  ```

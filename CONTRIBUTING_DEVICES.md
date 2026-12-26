# Adding New RGB Devices to LumenRGB

You don't need to know Rust to add a new USB HID keyboard, mouse, strip, or controller to LumenRGB.

## Option 1: Zero-Code JSON Device Plugin (5 Minutes)

1. Open LumenRGB → **Hardware** → click **Export Report** to get your device's exact `VID:PID`, `Interface`, `Usage Page`, and `Usage`.
2. Create a `.json` file inside `%APPDATA%\LumenRGB\plugins\` (example below).
3. Click **Rescan Bus** in LumenRGB — your device appears and syncs immediately!
4. Open a Pull Request adding your tested `.json` file under `plugins/examples/` so everyone gets it.

### JSON Plugin Schema

```json
{
  "name": "Example USB RGB Keyboard",
  "vendor": "ExampleBrand",
  "kind": "keyboard",
  "vendor_id": "0x3151",
  "product_ids": ["0x5029"],
  "interface": 2,
  "usage_page": "0xFFFF",
  "usage": "0x0002",
  "transport": "output",
  "report_size": 65,
  "led_count": 85,
  "init_packets": [
    ["0x00", "0x07", "0x15", "0x04", "0x04", "0x07", "0x00", "0x00", "0x00", "{INV_SUM:1..9}"]
  ],
  "color_packet": [
    "0x00", "0x0E", "{R}", "{G}", "{B}", "0x00", "0x00", "0x00", "{INV_SUM:1..8}"
  ]
}
```

### Supported Packet Tokens

| Token | Meaning |
|---|---|
| `"0x00"` .. `"0xFF"` | Literal byte value |
| `"{R}"`, `"{G}"`, `"{B}"` | Red, Green, Blue channel (`0..255`, gamma-calibrated) |
| `"{SUM:a..b}"` | Low 8 bits of sum of bytes `[a..b)` |
| `"{INV_SUM:a..b}"` | `(0xFF - sum(bytes[a..b))) & 0xFF` |
| `"{XOR:a..b}"` | Bitwise XOR of bytes `[a..b)` |

- `transport`: `"output"` (standard HID `write`) or `"feature"` (HID `send_feature_report`).
- `kind`: `"keyboard"`, `"mouse"`, `"controller"`, `"motherboard"`, `"strip"`, or `"peripheral"`. Setting `"keyboard"` automatically links the device to LumenRGB's **PC/Keyboard Split** toggle!

## Option 2: Native Multi-Zone Rust Driver

For addressable per-LED devices (multi-zone fans, keyboards, RAM, motherboards), add a verified entry in `src/hw/catalog.rs` and a clean-room driver inside `src/hw/universal_hid.rs` (or a dedicated module under `src/hw/`) and register it in `src/hw/mod.rs`.

//! Privacy-scrubbed hardware diagnostics exporter for GitHub device requests.
//!
//! Strictly excludes serial numbers, Windows usernames, computer names, file
//! paths, and network addresses. Outputs only USB VID:PID, HID interface/usage
//! metadata, generic manufacturer/product descriptors, and LumenRGB driver status.

use hidapi::HidApi;
use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::state::config_dir;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

const CF_UNICODETEXT: u32 = 13;

fn sanitize_descriptor(s: Option<&str>) -> String {
    let raw = s.unwrap_or("").trim();
    if raw.is_empty() {
        return "—".into();
    }
    raw.chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .take(48)
        .collect()
}

/// Build a privacy-safe Markdown hardware report ready to paste into a GitHub issue.
pub fn build_hardware_report(detected_summary: &[String], pawnio_status: &str) -> String {
    let mut out = String::new();
    out.push_str("# LumenRGB Hardware Support Report\n\n");
    out.push_str("_Privacy note: serial numbers, paths, usernames, and hostnames are excluded._\n\n");
    out.push_str(&format!("- **LumenRGB Version:** `{}`\n", env!("CARGO_PKG_VERSION")));
    out.push_str(&format!("- **SMBus / PawnIO:** {}\n\n", pawnio_status));

    out.push_str("## Currently Detected by LumenRGB\n");
    if detected_summary.is_empty() {
        out.push_str("- _(none detected)_\n");
    } else {
        for line in detected_summary {
            out.push_str(&format!("- {line}\n"));
        }
    }

    out.push_str("\n## Connected USB HID Interfaces (RGB & Vendor Pages)\n");
    out.push_str("| VID:PID | Interface | Usage Page | Usage | Manufacturer | Product |\n");
    out.push_str("|---|---|---|---|---|---|\n");

    if let Ok(api) = HidApi::new() {
        let mut rows: BTreeSet<String> = BTreeSet::new();
        for d in api.device_list() {
            let up = d.usage_page();
            // Include HID LampArray (0x0059) and vendor-defined pages (>= 0xFF00) or unknown (0).
            if up != 0x0059 && up < 0xFF00 && up != 0 {
                continue;
            }
            let row = format!(
                "| `{:04X}:{:04X}` | `{}` | `0x{:04X}` | `0x{:04X}` | {} | {} |",
                d.vendor_id(),
                d.product_id(),
                d.interface_number(),
                up,
                d.usage(),
                sanitize_descriptor(d.manufacturer_string()),
                sanitize_descriptor(d.product_string()),
            );
            rows.insert(row);
        }
        if rows.is_empty() {
            out.push_str("| — | — | — | — | No vendor/LampArray HID interfaces found | — |\n");
        } else {
            for r in rows {
                out.push_str(&r);
                out.push('\n');
            }
        }
    } else {
        out.push_str("| — | — | — | — | HID enumeration unavailable | — |\n");
    }

    out
}

/// Write the privacy-safe report to `%APPDATA%\LumenRGB\hardware-report.md` and copy to clipboard.
pub fn export_hardware_report(detected_summary: &[String], pawnio_status: &str) -> (PathBuf, bool) {
    let report = build_hardware_report(detected_summary, pawnio_status);
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("hardware-report.md");
    let _ = std::fs::write(&path, &report);
    let copied = copy_text_to_clipboard(&report);
    (path, copied)
}

fn copy_text_to_clipboard(text: &str) -> bool {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let byte_len = wide.len() * 2;

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let Ok(hmem): Result<HGLOBAL, _> = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            let _ = CloseClipboard();
            return false;
        };
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(Some(hmem));
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);

        let ok = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hmem.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(hmem));
        }
        let _ = CloseClipboard();
        ok
    }
}

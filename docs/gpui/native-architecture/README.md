# Native frontend isolation

`apps/desktop-gpui/tools/check-architecture.py` inspects every shared crate manifest,
including target-specific, dev/build and renamed workspace dependencies, to catch GPUI
dependencies escaping the frontend. From the separate locked GPUI workspace it checks
that the selected production graph includes GPUI and does not include Tauri, Wry,
WebKitGTK, or the WebView2 wrapper. The existing Tauri fallback is a different workspace.

Local offline checks on the recovered M9 workspace (2026-12-21, Rust 1.100.1):

| Selected graph | Distinct package names | Shared crate manifests | Native webview packages |
|---|---:|---:|---:|
| Linux x86_64 (host) | 568 | 14 | 0 |
| Windows x86_64 GNU | 436 | 14 | 0 |
| macOS aarch64 | 447 | 14 | 0 |

All three contain GPUI; none of those 14 shared manifests depends on a GPUI crate.
These are **dependency declarations and graphs**, not native compilation or execution
on the named operating systems. They say nothing about GPU decoding or installed codecs.

```sh
python3 apps/desktop-gpui/tools/test_architecture.py
python3 apps/desktop-gpui/tools/check-architecture.py
python3 apps/desktop-gpui/tools/check-architecture.py --target x86_64-pc-windows-gnu
python3 apps/desktop-gpui/tools/check-architecture.py --target aarch64-apple-darwin
```

The check itself always uses `cargo tree --locked --offline`. Run the usual locked
dependency fetch on a trusted connection first for each target whose cache is missing.

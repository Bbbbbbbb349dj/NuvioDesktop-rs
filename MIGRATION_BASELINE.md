# Migration baseline

This document and `IMPORT_ASSETS.tsv` record the original import. The desktop fallback was subsequently removed. See the [current build guide](apps/desktop-gpui/README.md) for GPUI.

This private repository starts from the project source of NuvioDesktop-rs M17, commit `ce51e1eda94bf6b13a13f87cba831d9e9dbceb82` (tree `d2a0861fe3986dcb761cd0e6a90c26942c769d47`). No history, previous workflows, real account data, credentials, or running installations were imported. The old repository and both its gpui and main branches remain unchanged. The native application, Rust crates, both dependency lockfiles and Tauri fallback **source** are included. This is a source-integrity checkpoint, not a new successful build or a final release.

## Asset and acceptance boundaries

- [Asset inventory](IMPORT_ASSETS.tsv): exact or sanitized project icons versus omitted files. PNG evidence of the original release/native comparisons and earlier fallback-only audit notes are not included here. Historical M17 measurements do not transfer to the new revision. Unpublished post-M17 work is not verified by this import.
- We do not bundle JetBrains Sans. An independently installed, legitimately obtained copy is optional; GPUI otherwise prefers an already installed exact Inter family, then the platform UI font; the Tauri fallback retains its operating-system font selection. No external font downloads are made.
- The GPUI splash/auth/profile/player identity slot uses native GPUI layout with the cleared square application mark and ordinary system-font product text instead of the original wide wordmark. Some fallback icon previews also use a generic mark or the opaque copper icon. Navigation feedback tones are newly synthesized, not the original WAVs. These are known visual/audio differences. They are **not** accepted evidence of original parity.
- Seven included PNGs have sanitized metadata and six single-representation themed ICNS containers have been corrected without changing the displayed RGBA pixels. These file checks do not prove a native package works.
- No current Windows/macOS GUI, 4K hardware playback, physical display, or whole-screen parity result is asserted. Run real native launch, interaction, decoder, error, packaging and cross-platform checks, then remeasure against the actual 0.1.44-beta release. Keep final acceptance open until an independent reviewer gives at least 8/10 with no required area missing.

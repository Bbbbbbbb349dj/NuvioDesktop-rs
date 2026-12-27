# GPUI native application evidence

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

These are unmodified Linux GPUI headless Vulkan renders, 1024×576 physical and logical pixels, 1× scale, bundled JetBrains Sans. The local HTTP fixture returns one real PNG poster and one FFmpeg video. No production service or personal account was used.

- Sign-in / guest entry (`auth.png`), native profile editor (`edit-profile.png`), two real guest profiles (`profiles-two.png`)
- Home / actual HTTP poster (`home.png`), hover-expanded navigation (`home-nav-hover.png`), Details (`details.png`)
- Integrated player with decoded video (`playing.png`), persisted Library (`library.png`)

Run `bash apps/desktop-gpui/tools/verify-desktop.sh` to recreate both flows in disposable directories. Assertions check native key input and selection, two coordinate-level navigation clicks, SQLite library and progress after Escape, the rendered poster’s known pixel color, and revoked database access after guest sign-out. Capture existence alone is not proof of behavior.

[Measured shell anchors](shell-geometry.json) come from `tools/verify-shell-geometry.py` and the release Kotlin source: four centered 56 dp rows, 38 dp selected box, 15 dp left inset. These are not screenshot-to-screenshot reference comparisons and do not certify the full layout, interaction timings, physical OS access or all network providers.

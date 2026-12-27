# M12 Settings Back control

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

Linux GPUI offscreen, 1100×860 / 1×. The exact linked native
`real_desktop_settings_persist_native_actions` fixture passed **1/1 in 5.94 s**
with fresh config/cache and generated local media. It opens real Settings
controls and uses the same 36×36 Back button to return from Video and Audio
through Playback to Settings. The release image is the unmodified packaged
0.1.44-beta Media → Playback capture (`../native-m11-reference/settings-playback.png`).
The native capture (`settings-playback-root-native.png`) and
[raw comparator output](MEASUREMENTS.json) are unmodified.

| Back ink bounds, half-open pixels | Original | Native M12 |
| --- | --- | --- |
| Bright, minimum RGB channel ≥205 (normal gate) | [400,124,406,136] | [400,124,408,136] |
| Visible shaft and head, minimum channel ≥112 | [400,124,412,136] | [400,124,412,136] |
| Visible shaft and head, minimum channel ≥80 | [400,124,413,136] | [400,124,413,136] |

The bright-ink delta **[0,0,+2,0]** meets the strict 2 px bounds without a
signed exception. The earlier M12 stock arrow measured [0,0,+6,0]:
its shaft was brighter than Compose, not displaced. The Settings-specific
arrow preserves its directional head, a visible full-width shaft, and the
existing hitbox; only the shaft was thinned. Differences remain in glyph
rasterization and Playback text. The whole scoped Playback comparison has
4.1057% of pixels with maximum channel difference above 16; this is not
whole-screen parity.

Reproduce from the repo root:

```bash
python3 apps/desktop-gpui/tools/reference-app/compare-settings-playback.py \
  docs/gpui/native-m11-reference/settings-playback.png \
  docs/gpui/native-settings-back/settings-playback-root-native.png
```

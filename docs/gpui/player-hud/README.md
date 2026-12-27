# Paused player: reference vs native GPUI

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

The reference is NuvioDesktop **0.1.44-beta** (`e0625970a7e5770780c90afb5daf435492607394`). Its actual HTML, CSS and JavaScript were verified against release Git blobs, then rendered in sandboxed Chromium with all requests intercepted, the shipped fonts, and a neutral video backdrop. The other column is the real GPUI Player view rasterized by GPUI's headless renderer on Linux using software Vulkan. It is not a mock drawing or a physical screen capture. Both use a 1× device scale, the same viewport and a controlled paused frame at 5s of 20s; the 480px row is PiP. Native captures are losslessly stored as RGB after checking they were opaque.

| Viewport | Anchors | Worst center delta | Worst edge delta | Pixels differing by >16 in any channel | Images |
|---|---:|---:|---:|---:|---|
| 1440×810 | 14 | 1 px | 1 px | 0.27% | `reference-1440.png` · `gpui-1440.png` |
| 1024×576 | 14 | 1 px | 1 px | 0.48% | `reference-1024.png` · `gpui-1024.png` |
| 768×432 | 14 | 1 px | 1 px | 0.82% | `reference-768.png` · `gpui-768.png` |
| 640×360 | 13 | 1 px | 2 px | 1.09% | `reference-640.png` · `gpui-640.png` |
| 480×270 | 9 | 1 px | 1 px | 0.94% | `reference-480.png` · `gpui-480.png` |

The two-pixel gate applies to the painted foreground bounds inside each declared search region, not every individual pixel. Whole-image color differences are reported separately and include text rasterization and gradients. [All anchor bounds, offsets, masks and pixel measurements](measurements.json). See [the reproduction commands](../../../apps/desktop-gpui/README.md). This fixture does not test native window stacking, hardware presentation, live audio, HDR, hover or animation.

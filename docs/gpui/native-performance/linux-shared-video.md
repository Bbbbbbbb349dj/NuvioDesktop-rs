# Video on the graphics card on Linux

libmpv draws with OpenGL into textures that it shares with GPUI's Vulkan renderer as DMA-BUFs
(`src/shared_video.rs`, `vendor/gpui_renderer_wgpu/src/shared_picture.rs`). Without Vulkan, EGL or a card, with
`NUVIO_GPUI_VIDEO=software` or `LIBGL_ALWAYS_SOFTWARE=1`, or when GPUI turns the pictures down, the video goes on
through the software renderer.

Tried on 2026-12-23 on Ubuntu 24.04 with an integrated Intel card (Alder Lake-N, Mesa 25.2.8, mpv 0.37), in
sessions without a screen on that card: Sway and Weston for Wayland, Xwayland with openbox for X11. Release
build, videos without sound of about 22 s, processor time in shares of one core.

| Video | Window | Processor, card | Processor, software | Picture, card | Picture, software |
| --- | --- | ---: | ---: | ---: | ---: |
| H.264 1080p60 | 1280 x 720 | 9 % | 107 % | 2.0 ms | 5.9 ms |
| H.264 1080p60 | 1920 x 1080 | 8 % | 143-145 % | 4.0 ms | 7.9 ms |
| HEVC 1080p60 | 1280 x 720 | 9 % | 108 % | 2.3 ms | not noted |
| HEVC 1080p60 | 1920 x 1080 | 9 % | 143 % | 4.2 ms | 8.2 ms |
| HEVC 4K60 | 1280 x 720 | 11 % | 129 % | 2.8 ms | 14.4 ms |
| HEVC 4K60 | 1920 x 1080 | 12 % | 136 % | 3.9 ms | 17.8 ms |

4K60 shows 60 pictures a second instead of 12. The picture, its colors and its sharpness at the scales 1, 1.25, 1.5
and 2, resizing, subtitles, fullscreen, the floating window, trailers and 88 videos in a row (139 to 183 MB) passed,
and Vulkan's validation has nothing about the shared textures.

- Integrated cards use libmpv's fast profile, as on Windows. With the other one 4K60 reached about 25 pictures a
  second there. The picture differs only when it is made larger or smaller, and gradients have no dithering.
- Not tried: AMD and NVIDIA cards, computers with two cards, a real screen and desktop, sound in step, HDR.

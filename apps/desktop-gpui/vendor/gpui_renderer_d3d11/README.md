# gpui_renderer_d3d11 0.3.0, with one change

This is the published crate (Apache-2.0, `LICENSE-APACHE`) without its lockfile and `Cargo.toml.orig`.
The only change is in `src/directx_renderer.rs`, marked with `Nuvio:`: `CreateTargetForHwnd` is asked
for a visual in front of the window's child windows instead of behind them.

libmpv draws the player's picture into a child window (`src/video_surface.rs`). GPUI's controls have
to be on top of it. Windows without child windows look the same either way.

When GPUI is updated: copy the new crate, apply the marked change again and keep the version in step
with `gpui`. If GPUI gains native views on Windows (`Window::attach_native_view` works on macOS
only in 0.3.0), use those and drop this folder.

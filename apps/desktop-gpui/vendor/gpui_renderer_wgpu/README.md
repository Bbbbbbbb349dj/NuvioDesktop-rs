# gpui_renderer_wgpu 0.3.0, with shared pictures

This is the published crate (Apache-2.0, `LICENSE-APACHE`) without its lockfile, `Cargo.toml.orig`, benchmark
and the dependency of that. GPUI draws with it on Linux. The changes are marked with `Nuvio:`.

- `src/shared_picture.rs` is new. An image of GPUI's can stand for a picture that another graphics API drew
  into a DMA-BUF of the same card. The atlas then makes that memory a texture instead of uploading bytes.
- `src/wgpu_atlas.rs` asks it for each new image, and `push_texture` is cut in two for that.
- `src/wgpu_renderer.rs` keeps hold of the pictures it shows until the card is done with them, so that nobody
  draws into them meanwhile.
- `src/wgpu_context.rs` says which card GPUI uses.

libmpv draws the player's picture that way (`src/shared_video.rs`). Images without a registered picture take
the same path as before.

When GPUI is updated: copy the new crate, apply the marked changes again and keep the version in step with
`gpui`.

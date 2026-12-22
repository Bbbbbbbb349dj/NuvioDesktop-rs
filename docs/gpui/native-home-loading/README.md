# Progressive Home loading

`home-progressive.png` is an unmodified native Linux GPUI capture from
`desktop::home::native_fixture::real_desktop_home_progressive_and_route_cancellation`
using Mesa's Vulkan software renderer. The fixture started two loopback addon
providers, deliberately held the first provider response, and observed content
from the second provider in Home before releasing the first. It then navigated
to Library, released the held response, and checked that the active route
remained Library and the stale Home shelf was not added. The captured run
passed in 3.62 seconds; a fresh build of the same fixture passed in 5.07 seconds.

Run the fixture on a Linux host configured for GPUI's offscreen Vulkan renderer:

```sh
cargo test --locked --offline --features offscreen-fixtures \
  real_desktop_home_progressive_and_route_cancellation -- --ignored --test-threads=1
```

This tests a local fixture, not third-party availability, physical GPU
performance or visual parity with the release. The opt-in hero trailer action
opens an advertised YouTube trailer's canonical watch page on a click; it does
not extract, autoplay, or play video inside Home.

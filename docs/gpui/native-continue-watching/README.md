# Native Continue Watching

Home reads actual progress and watched state from the active profile and uses
the shared tracker ordering, Next Up seed validation and stored preferences.
A verified provider cache can supply progress; an enrichment cache alone
does not establish progress or authorize playback. Local completed series
playback can update Next Up using metadata already loaded for that series,
without new requests or persisting stream URLs.

Settings → Layout → Home Layout → Continue Watching controls shelf visibility,
Card/Wide/Poster layout, episode artwork, spoiler protection, upcoming items,
sort order, and click behavior. Spoiler protection substitutes series art or
the neutral placeholder rather than fetching and blurring the episode image.
An exact saved episode is opened through the existing guarded Streams route;
if its source changes, the fallback matches the exact season and episode
only, and never chooses an ambiguous or different episode.

The release PNGs here are untouched 1024×576, 1× captures of the actual
packaged 0.1.44-beta Compose Continue Watching component with two synthetic
records. Blue artwork is a deterministic fixture, and the isolated capture
cannot access provider accounts. Comparison is limited to the shelf:
the native capture shows the normal Home route with an unrelated catalog
below it, whereas the release capture mounts only the shelf and navigation.

## Verified locally on Linux

The [six measured artwork anchors](pairs.json), two per style, have identical
pixel bounds. Within each shelf crop, 7.206% (Card), 6.261% (Wide), and 2.370%
(Poster) of pixels have a channel delta greater than 16. Typography, gradients,
subtle background and badge differences remain; this is not full pixel parity.
The native fixture also verifies the three interactive card widths.

The real 1× Vulkan/libmpv fixture passed: a pointer clicked the series card,
the normal Streams route selected S2E1 rather than S1E1, the isolated provider
received the S2E1 media request, and the player decoded a frame at the saved
position of 30 seconds. Separately, three focused tests passed for exact
episode matching, profile-bound Next Up generation and restore, and spoiler
artwork fallback.

## Reproduce locally

```sh
tool=apps/desktop-gpui/tools/reference-app
NUVIO_REFERENCE_CASES=cw-card,cw-wide,cw-poster \
  bash "$tool/capture-linux.sh" /tmp/nuvio-cw-reference
bash apps/desktop-gpui/tools/verify-desktop.sh
python3 "$tool/compare-continue-watching.py" /tmp/nuvio-cw-reference \
  /path/printed/by/verify-desktop.sh
```

Not covered: live tracker refresh/removal, discovery of new premieres,
cloud-library playback bindings, the original launch-time resume prompt,
the original hold/action overlay, or physical Windows/macOS runtime.

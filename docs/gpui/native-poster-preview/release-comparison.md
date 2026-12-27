# Home poster hover: official release visual comparison

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

Official Compose poster (`compose-anchor.png`) · Official Compose popup (`compose-popup.png`)

GPUI poster during the opening delay (`gpui-anchor-before-preview.png`) · Earlier GPUI popup (`gpui-popup-before-restyle.png`)

The official reference is the unmodified Linux x86_64 **0.1.44-beta** release package (SHA-256 `f9ae4c005643722cb7a7e78a8bfcb00f1b30f46d0f74b8c6ac05df389d2e524c`). The harness enters the packaged `HomeScreen`, supplies one generated `Featured` movie card and a flat `#5297c4` poster, disables the hero/trailer, and sets the poster preference to 126×189 dp, radius 12 dp and a 500 ms hover delay. The viewport is 1024×576 logical/pixel dimensions at 1×. It moves the pointer over the middle of visibly decoded artwork, then lets the packaged Compose hover timer, positioning provider and popup render. No popup state is injected. The anchor in the release frame was (179.5, 182); its original poster blue bounds were x=92–267 and y=52–312. All screenshots are raw. The reference ran in a separate Linux user/network namespace with no external interfaces.

The earlier GPUI [interaction proof](README.md) used the same single title, same generated poster, no hero/trailer and 500 ms setting. Its closed anchor frame is taken **after mouse entry but before the timer**; the release closed anchor is taken **just before mouse entry**. The opened frames both precede any save/watch action. The prior native test waited for local badge readiness but did not wait for the popup's own artwork variant.

## Earlier measurements

Pixel coordinates are inclusive `[left, top, right, bottom]`. Text bounds are painted ink, not layout boxes. The diagnostic reads raw pixels and does not rescale, composite, or rewrite images.

| Anchor | Official Compose | Earlier GPUI | Difference |
| --- | --- | --- | --- |
| Blue poster extent | [92, 52, 267, 312] | [92, 44, 235, 259] | Native shelf is narrower and 8 px higher; its pending-hover frame is also tinted. |
| Popup border | [16, 28, 435, 375] | [16, 20, 435, 327] | Width 420 px in both; native height 308 vs 348. Both start 24 px above their own poster. |
| Title ink | [36, 221, 202, 240] | [37, 218, 200, 236] | Native ink starts 1 px further right and 5 px lower relative to its popup. |
| Type ink | [36, 281, 76, 291] | Absent | Release displays Movie. |
| Primary action fill | [34, 318, 317, 357] | [33, 273, 142, 310] | Release uses a 284×40 bright action; native used a 110×38 graphite action. |
| Artwork at popup offset (220,36) | (81,148,192) | (24,24,24) | Earlier GPUI frame contains the dark placeholder, not a loaded blue crop. |

The live patch aligns the popup’s body spacing, type, artwork fade and action styles. It does not change shelf geometry, whose vertical displacement accounts for 8 px of global popup displacement. The updated native fixture explicitly waits for the 640-edge artwork cache entry and verifies blue pixels inside the painted popup before capture. The earlier capture above remains evidence of the original discrepancy, not evidence that the revised design passes.

## Reproduce

From the repository root, with the verified release DEB and already-cached Kotlin JARs:

```sh
unshare --user --map-root-user --net env NUVIO_REFERENCE_CASES=home-hover \
  bash apps/desktop-gpui/tools/reference-app/capture-linux.sh REFERENCE_OUT RELEASE.deb KOTLIN_CACHE
python3 apps/desktop-gpui/tools/reference-app/compare-hover.py REFERENCE_OUT/home-hover.png GPUI_POPUP.png
```

These headless captures do not verify hover timing on a physical desktop, compositor behavior, account/tracking state, trailer playback, or dynamic artwork. Typography and theme must be compared separately for other titles, profiles and monitor scales.

## First measured native restyle

Raw native restyle capture (`gpui-popup-restyle-first.png`) from the frozen build. The fixture waited for decoded popup artwork and sampled blue outside the source poster before saving this frame. The subsequent Save action created the expected single library row for profile 1 and none for profile 2. That run did **not** complete the Details assertion: the test looked up a localized button label whose capitalization changed. The fixture was corrected to target stable control IDs; the first restyle screenshot is a visual result, not a fully passing interaction run.

| Anchor | Release absolute | First native restyle absolute | Native minus release, after aligning popup origins |
| --- | --- | --- | --- |
| Popup border | [16, 28, 435, 375] | [16, 20, 435, 367] | Same 420×348 outer box; 8 px vertical shift from the shelf. |
| Title ink | [36, 221, 202, 240] | [36, 213, 206, 231] | Same start; native ink 4 px wider and 1 px shorter. |
| Type ink | [36, 281, 76, 291] | [36, 277, 75, 287] | Native starts 4 px lower relative to the popup. |
| Primary action fill | [34, 318, 317, 357] | [34, 310, 317, 349] | Identical after aligning popup origins. |

At popup-relative (220,36), (220,100), (220,180) and (220,230), the native and official RGB values differ by at most 2 per channel. This is an artwork/gradient check, not a whole-image parity score. This first native restyle still shows minor upper corner, icon and typography differences. Follow-up source changes clip the image corners and adjust the type/title and plus glyph; measure the new binary before calling those refinements verified.

## Final settled capture

Raw final native popup (`gpui-popup-final.png`). On the consolidated frozen build the native hover test passed in 5.83 s. It checked the configured delay, waited for real decoded artwork and painted blue pixels outside the source card, clicked Save and verified the row was only in profile 1, then clicked View Details and reached the corresponding Details route.

| Anchor | Release absolute | Final native absolute | Native minus release, after aligning popup origins |
| --- | --- | --- | --- |
| Popup border | [16, 28, 435, 375] | [16, 20, 435, 367] | Same 420×348 outer box. |
| Title ink | [36, 221, 202, 240] | [36, 213, 202, 231] | Start and right edge match; bottom edge −1 px. |
| Type ink | [36, 281, 76, 291] | [36, 273, 75, 283] | Vertical bounds match; right edge −1 px. |
| Primary action fill | [34, 318, 317, 357] | [34, 310, 317, 349] | Identical position and 284×40 size. |

All four artwork samples used above remained within two RGB values per channel. Absolute Y retains the −8 px shelf displacement; the shelf tile itself and the row header still differ. The measurements do not establish whole-screen or animation parity.

## M7: absolute shelf and popup

The equivalent collapsed 68-pixel rail and `Featured` section were selected with real profile settings. The native unhovered Home shelf (`gpui-shelf-m7.png`) now has the release's 176×261 decoded artwork rectangle at (92,52), not the old hardcoded 144-pixel tile. The profile's poster width and landscape preference are respected. In this 1024×576, hero-disabled fixture the complete poster fill and shelf-heading ink bounds match exactly, and poster-title ink is one pixel higher. [Unmodified source/target pixels and coordinates](shelf-m7.json).

The settled popup (`gpui-popup-m7.png`) now occupies (16,28)–(435,375) in **both** raw frames. The primary button matches all four edges. Title and type ink each differ by at most one edge pixel. The pointer opened the popup after the configured delay, Save remained restricted to profile 1, and View Details navigated to the seeded movie. [Absolute popup measurements and color samples](popup-m7.json). This replaces the earlier −8px shelf offset for this matched state only; it is not every Home viewport, catalog or animation.

Reproduce the two reports with `tools/reference-app/compare-home-shelf.py … --strict` and `tools/reference-app/compare-hover.py …` from the separate GPUI project. Use the actual release and native images; neither script rescales or rewrites them.

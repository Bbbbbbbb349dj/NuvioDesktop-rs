# Public Search results

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

The raw release image (`release-search-results.png`) renders the packaged
0.1.44-beta Linux Search screen at 1024×576, 1×. The harness types `owl` with
actual Compose input and seeds one synthetic public result at the original
SearchRepository state boundary. No production service, private profile or
credentials were used. This is a deterministic UI capture, not a release
network test. See the released [Search screen](https://github.com/NuvioMedia/NuvioDesktop/blob/0.1.44-beta/composeApp/src/commonMain/kotlin/com/nuvio/app/features/search/SearchScreen.kt)
and [HomeCatalogRowSection](https://github.com/NuvioMedia/NuvioDesktop/blob/0.1.44-beta/composeApp/src/commonMain/kotlin/com/nuvio/app/features/home/components/HomeCatalogSection.kt).

Reproduce:
```bash
ref=apps/desktop-gpui/tools/reference-app
NUVIO_REFERENCE_CASES=search-results bash "$ref/capture-linux.sh" /tmp/reference-search
python3 "$ref/compare-search-results.py" /tmp/reference-search/search-results.png NATIVE.png
```

The pinned released package SHA-256 is
`f9ae4c005643722cb7a7e78a8bfcb00f1b30f46d0f74b8c6ac05df389d2e524c`.
The original release screenshot was reproduced byte-for-byte after the
workspace reset; SHA-256
`1c207e4756ab0667755451a15966d8949e557ac68ed29ee72790c71e6903c308`.

The recovered current application passed the real offscreen fixture
`real_desktop_search_and_addon_management`: it typed `owl`, received the
result from the loopback addon, then clicked the in-field Clear control to
restore Discover and refocus Search. The fresh native frame (`native-search-results.png`)
is byte-identical to the independently captured pre-reset native frame.
The [hash-bound machine report](compare-search-results.json) records these
half-open bounds at 1024×576, 1×:

| Anchor | Release | Native |
| --- | --- | --- |
| Query field fill | [85,69,1007,123] | [85,69,1007,123] |
| Query ink | [101,90,126,102] | [102,90,127,102] |
| Clear glyph | [978,90,990,102] | [977,89,991,103] |
| Result shelf heading | [94,160,259,173] | [94,160,260,173] |
| Poster fill | [92,192,268,453] | [92,192,268,453] |
| Poster label ink | [93,462,213,473] | [93,461,213,472] |

All six anchors agree within 1 px, with field and artwork fills exact.
The Clear glyph has a 1 px larger edge on each side and the label sits 1 px
higher. 1.69625% of pixels in `[80,65,1010,483]` differ by more than 16 levels
in a channel. This measured public fixture does not establish parity for
private media results, async loading states, the whole window, or platform-
specific native window behavior.

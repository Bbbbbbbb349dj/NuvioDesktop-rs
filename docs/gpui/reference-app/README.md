# Actual 0.1.44-beta Compose reference: native application fixtures

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

These measurements used **unmodified 1× content-area captures** from the packaged
[0.1.44-beta Linux release](https://github.com/NuvioMedia/NuvioDesktop/releases/tag/0.1.44-beta)
(source commit `e0625970a7e5770780c90afb5daf435492607394`). They were rendered by
the release's JDK 25.0.5.1, Compose 1.13.0 and Skiko 0.156.1, not a reconstruction in
HTML or the release's player web controls. The capture tool verifies the official
Linux x86_64 Debian asset SHA-256
`f9ae4c005643722cb7a7e78a8bfcb00f1b30f46d0f74b8c6ac05df389d2e524c`
before extraction. Its unmodified app JAR provides all visible Composables, resources
and theme. Shell, profile and Home originals reproduced byte-for-byte across two
identical fixture runs on this Linux host.

| Scope | Release | GPUI smoke | Measured result |
| --- | --- | --- | --- |
| Collapsed Home-selected four-tab rail | `release-shell.png` | `gpui-home.png` | [Bounds](shell.json): pill, Library and Settings exact, Search off by 1 px; 5.18% of scoped pixels differ by >16 in a channel. |
| Settled two-profile picker | `release-profiles.png` | `gpui-profiles-two.png` | [Bounds](profiles.json): seven anchors pass 2 px, including avatar initials; 1.14% differ by >16. |
| Settled Home, single movie | `release-home.png` | `gpui-home.png` | [Bounds](home.json): 1.40% exceed channel delta 16. Hero title, type, CTA and immersive icon pass 2 px; Featured heading is still 5 px high. |
| Narrow Settings root | 1024×576 (`release-settings-576.png`) / 1024×860 (`release-settings-860.png`) | 1024×576 (`gpui-settings-576.png`) | Single column in both. The collapsed rail leaves 956 px, under the 960 dp split threshold. Account rows differ with local vs registered-capability state; not scored. |
| Split Settings root, default Look | 1100×860 (`release-settings-split.png`) | 1100×860 (`gpui-settings-split.png`) | [Four measured anchors](settings-split.json) within 1 px: category pane, Look heading, search field and appearance/layout card. Remaining text and session-state differences prevent a whole-screen parity claim. |
| Settings category navigation | 1100×860 Watch (`release-settings-watch.png`), 1024×576 root (`release-settings-narrow-no-switch.png`) | Watch (`native-settings-watch.png`), root (`native-settings-narrow-collapsed.png`) | [Evidence](settings-navigation.md): exact active row, icon backplate and divider; some heading ink differs by up to 5 px. |
| Details, playable fixture movie | 1024×576 (`release-details.png`) / 1024×860 (`release-details-tall.png`) | 1024×576 (`gpui-details.png`) / 1024×860 (`gpui-details-tall.png`) | All measured closed-state anchors pass the 2 px gate ([short](details.json), [tall](details-tall.json)). The complete 452×56 tall Play pill and overflow ink are exact. 1.32% and 0.74% exceed channel delta 16. |
| Details expanded actions | 1024×860 (`release-details-menu.png`) | Native activation tested, not screenshot-paired | An actual pointer event expanded the packaged release row. GPUI test exercised the real More button, Escape dismissal and Add to library with isolated SQLite persistence. |
| Streams, manual selection | 1024×576 (`release-streams.png`) | Not paired in this report | One section and selectable fixture stream, default All filter, before playback or progress. |
| Addons with one enabled provider | 1024×576 (`release-addons.png`) | `gpui-addons.png` | [Evidence](addons.json): overview, add and installed panel fill bounds are exact. Labels/actions differ; the full tested anchor set does not pass. |
| Search + Discover | 1024×576 (`release-search.png`) | `gpui-search.png` | [Evidence](search.json): search field and visible poster fill bounds are exact. Filter/title details still differ. The full tested anchor set does not pass. |
| Library | 1024×576 (`release-library.png`) | Not paired in this report | Local Saved view, Recently Added, one saved film, no cloud metadata. |

The rail comparison excludes the profile trigger and Home content, which are not
equivalent between these fixtures; the rail fixture does **not** capture Home.
The picker uses the release's own `LaunchScreen` with its real
`ProfileBackgroundBackdrop`, not a solid approximation. Both pickers have an
unhovered active first profile, two unlocked initial-based avatars, disabled remote
avatar fetches, white/default theme, and identical synthetic names and colors.
The GPUI PNGs come from the native application's isolated smoke fixtures with
a routed Guest picker and a settled Home rail. The picker uses a bounded analytic mesh
(background texture generated at runtime), not the reference PNG.
Home uses `tt0000001` “Fixture movie” in the “Featured” catalog, a solid 160×240
RGB (82,151,196) fixture poster, and no banner, logo, synopsis or extra metadata.
A present navigation callback (as in the real app) allows Compose to draw the
authentic “View Details” control. It does not navigate in this capture harness. The Home, profile and rail comparisons use 1024×576. The
rail (`shell-difference-4x.png`), profile (`profiles-difference-4x.png`) and
Home (`home-difference-4x.png`) diff images amplify the per-channel difference for
inspection only; all results use the originals. Streams and Library still have
reference PNGs only in this report. Details fixture matched an unsaved,
unwatched movie and tested these visual states before changing the isolated library.
It does not establish trailer playback, viewport behavior on a physical compositor,
expanded row animation timing, or work beyond the listed anchors.
Use `compare-settings.py RELEASE_WIDE GPUI_WIDE` for the targeted wide measurements;
the informational raw difference is 1.81% (channel threshold 16), not a parity gate.
Use optional `--case details`, `--case details-tall`, `--case streams`,
`--case addons`, `--case search` or `--case library` for fresh comparisons.
`tools/verify-desktop.sh` includes the ignored `real_desktop_details_art_escape_and_library`
fixture that writes `details-matched.png` and `details-tall-matched.png`.
Release files have a separate [checksum manifest](release-SHA256SUMS).

See [the Auth and Profile evidence](auth.md) for additional captured account states. The [alternate desktop top bar](topbar.md) has its own responsive pointer, focus and visual evidence. See [Series seasons and episode cards](series.md) for the corresponding Details fixtures. The [Discover genre popup](discover-menu.md) has a separate official opened-state reference.

## Reproduce

From the checkout root, on Linux x86_64 with C compiler, `dpkg-deb`, `curl`, GNU
coreutils and Python Pillow:

```bash
ref=apps/desktop-gpui/tools/reference-app
bash "$ref/capture-linux.sh" /tmp/nuvio-reference
bash apps/desktop-gpui/tools/verify-desktop.sh
python3 "$ref/compare.py" /tmp/nuvio-reference /path/printed/by/verify-desktop.sh --out /tmp/nuvio-pairs
```

The capture command also accepts a locally downloaded official Debian asset and
an optional Kotlin compiler cache directory. It only compiles the small test
driver; it does not rebuild or patch the app JAR. The headless Compose scene uses
a virtual frame clock and the actual release typography. It supplies disposable
synthetic profiles using the repository state flow, avoids fresh remote-avatar
fetches, drops inherited environment credentials, denies JVM HTTP proxy egress,
and isolates preference/cache directories. PNG SHA-256 values are saved in
`SHA256SUMS`; each comparison report binds both input image hashes and returns a
nonzero exit status if any tested anchor misses the 2 px gate.

This is evidence for particular component/screen fixture states, **not** whole-app
parity or native window compatibility. The selection, hover, scroll, animation timing,
keyboard focus, alternate sizes and host compositor are not established by the idle shell/profile checks. Run new
paired fixtures for those states rather than inferring them from these still images.


### Frozen native Streams and localization (2026-12-20)

The 1024×576, 1× genuine release Streams (`release-streams.png`) and native Streams (`gpui-streams.png`) both use one provider and one identically named movie source on the same artwork. The source change is published **after** the capture; the native test clicks Refresh and selects the newly offered alternative. All six measured bounds (back, title, selected All chip, provider chip, source heading, stream title) differ by at most **2 px**. Full-window fraction differing by >16 in any channel: **2.49%**, not zero. [Exact coordinates and image hashes](streams.json) · 4× difference (`streams-difference-4x.png`). The Home hero/CTA/glyph still fit the 2px target; the Home shelf heading right edge differs by 12 px and is **not** accepted. The preserved real Dutch Search screen (`gpui-search-dutch.png`) was captured after selecting the language through native Appearance settings and checking the persisted shared property. It is not proof every string/layout has been localized.

See [Trakt comments](trakt-comments.md) for the source-derived native Details rail
and spoiler-safe sheet. This does not claim paired visual or live-provider parity.

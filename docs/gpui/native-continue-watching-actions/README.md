# Continue Watching card actions

Audited the installed 0.1.44-beta Linux package's exact `ContinueWatchingActionSheetKt`: Details, Start From Beginning, Play Manually, Mark Watched, Remove and Dismiss, with conditional manual/details options. The desktop caller captures the actual card bounds and uses `MainAppContent`'s `NuvioPosterZoomActionOverlay`; `NuvioContinueWatchingActionSheet` is the fallback without an anchor.

Native right-click or hold lifts the actual card from its bounds; reduced motion skips the animation. The focused card's context-menu key/Shift+F10 opens the unanchored sheet. Escape/backdrop dismissal does not write. The explicit local Remove action closes immediately, avoids deleting files/accounts or calling a provider, and only changes the exact selected profile/episode with a stale snapshot guard. Local Next Up removal persists the original `dismissedNextUpKeys` content key without deleting the watch history. Mark watched uses the scoped local watched store plus an atomic exact progress update. Cached tracker-owned rows cannot mutate local history. Restart overrides resume for that exact playback session without rewriting the saved position before playback.

## M10 native verification and visual comparison

The corrected `real_desktop_continue_watching` fixture passed in 5.14 s. It captured the S2E1 and movie overlays separately from real right-clicks, dismissed S2E1 with Escape, reached movie Remove by Tab, verified that focus scrolled the button fully into view before Enter and checked only movie progress was deleted. It also checked exact S2E1 restart decodes near zero despite persisted resume and that choosing restart does not write the resume position before playback or touch the other item. The isolated `confirmed_continue_removal_preserves_sibling_and_other_profile` fixture covers the SQLite scope and stale/repeated selection guard.

The primary `native-cw-actions-{s2e1,movie}-zoom.png` are untouched settled 1024×576 frames from the passing corrected run. The matching installed-release zoom frames, native hashes and fresh `compare-{s2e1,movie}-zoom.json` are beside them. Run `tools/reference-app/compare-cw-actions.py zoom RELEASE.png NATIVE.png` from the GPUI workspace. The earlier baseline is summarized below; its frames are not the current pair.

| Measured at 1024×576 | Release | Earlier native baseline | Corrected native |
|---|---|---|---|
| Menu bounds, both titles | [372,327,652,576] | Exact | Exact |
| Poster bounds, both titles | [427,0,598,253] | [434,0,591,253] | [426,0,597,253] (same 171×253, 1 px left) |
| Menu fill | #1a1a1a | #222222 | #1a1a1a |
| Dividers at x=550 | y=379/432/485/538, #2a2a2a | y=376/426/476/526, #3a3a3a | Exact |
| First four labels, vertical offset | — | −2/−5/−8/−11 px | 0 px for all; horizontal edges within 2 px |
| First four trailing icon ink bounds | — | Not rendered | Exact bounding boxes, not necessarily identical silhouettes |
| S2E1 title/subtitle vertical offset | — | +1/+7 px | 0/+1 px |
| Menu pixels with max channel difference >16, S2E1 | — | 10.13% | 4.88% |
| Same metric, movie | — | 10.11% | 4.85% |

The release's last red Remove is largely clipped at this height. Native retains the 53-px cadence but makes the menu scrollable; the bottom row's full ink therefore is not a valid pixel-parity anchor against the clipped release. Matching scene blur is still absent. These are native Linux offscreen captures, not a physical platform verification.

**Watched write regression:** the native Mark as watched action now reuses the same
`continue_watching_watched_item` mapper as the fallback. The real S2E1 action was clicked
via native sheet keyboard navigation. It persisted the correct parent ID/type, season,
episode, title and video, cleared only the selected progress and left the other profile
unchanged. Separate storage regression also verifies episode artwork and sibling state.
Completing an entire series from provider metadata is still a separate behavior.

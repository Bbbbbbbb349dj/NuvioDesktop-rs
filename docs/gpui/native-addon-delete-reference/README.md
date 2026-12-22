# M16: Addons removal confirmation
Earlier captures cover typed Search, its no-results state, the Discover popup, Auth and the Addons landing page. This reference adds the installed-row Remove confirmation. The shipped 0.1.44-beta `AddonsScreen.kt` uses the destructive packaged `NuvioStatusModal`; `Dialog.kt` supplies the centered bordered surface, 10dp button gap and 48dp minimum button heights. Before this change, the native app asked inline above the installed rows. This supplement replaces that inline prompt with a centered confirmation and leaves the operation profile-scoped. Geometry and focus parity remain subject to a fresh native run.

## Regenerate shipped frames
Use the already checksum-pinned public Linux x86_64 .deb (f9ae4c005643722cb7a7e78a8bfcb00f1b30f46d0f74b8c6ac05df389d2e524c), official release e0625970a7e5770780c90afb5daf435492607394 and local pinned compiler cache.
```
NUVIO_REFERENCE_CASES=addons-delete bash apps/desktop-gpui/tools/reference-app/capture-linux.sh OUTPUT /local/release.deb /local/compiler-cache
```
At 1024×860, density 1, dark English, the fixture adds one active “Fixture catalog” 1.0.0 (fixture.nav; movie + series; featured movie catalog; catalog/meta/stream; no logo/provider traffic) via existing synthetic state. It opens the shipped row's red trash icon by pointer (966,559) and dismisses by clicking the real “No” (380,466); it never clicks Yes. Renderer output comes from the checksum-pinned package's actual Settings/Addons and Compose Dialog, not a reconstruction. All phases assert the synthetic addon list remains at one item; outgoing external proxy is refused. Earlier Escape injection in this offscreen harness did not dismiss; no release keyboard claim. A 64ms sample had still-decaying scrim; settled frame is 384ms after No.

## Native interaction and target captures
Use the real Addons route in a new disposable profile and a single literal-loopback checked manifest serving the synthetic addon above. Set window size 1024×860 at 1× and English, default white accent/dark (not AMOLED). Render the actual Addons screen and export unmodified `addons-delete-native-before.png` with that row enabled. Use its actual Delete action (GPUI identity `("remove-addon", 0)`), move pointer out of controls, let animations settle and capture `addons-delete-native-open.png`; installed profile list must be unchanged. Click its real cancel/No control, let transitions settle and capture `addons-delete-native-dismissed.png`; assert operation didn't remove the row, shift installed order or leak provider traffic. The native `real_desktop_addon_delete_dialog` fixture is intended to write these three raw frames and exercise keyboard/focus and confirmation only against disposable fixture data. This note does not record a captured native pair or a strict parity pass. Inspect the new unmodified frames rather than weakening the paired check.

```
python3 -B apps/desktop-gpui/tools/reference-app/compare-addon-delete.py docs/gpui/native-addon-delete-reference/release /path/to/fresh/native
python3 -B apps/desktop-gpui/tools/reference-app/test_addon_delete_comparison.py
```
Only five source/paint-based anchor boxes are gated (per edge ≤2px): panel fill, title/message solid ink, No and Yes fills. Also requires actual dimming and restoration at safe underlying samples; wrong size, original substitution or missing painted elements fail. Raw open-state >16 RGB fraction is diagnostic only in the modal ROI; neither typography outside those anchors nor whole-image parity is implied.

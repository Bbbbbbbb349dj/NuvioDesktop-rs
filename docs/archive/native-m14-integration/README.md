# Native M14 application evidence

The shipping Tauri application remains the fallback. All checks use isolated
local fixtures; no production login, live peer or GitHub Actions was used.

- The **Collection editor** keeps edits in a draft bound to the same database
  and selected profile. Folder Save returns the edited nested draft to its
  parent. Root Save commits once against the original stored document, refusing
  intervening changes. Root / folder Back discard their respective edits.
  Opaque metadata and unrelated rows survive. Tabs, Rows and the optional All
  tab use the saved collection settings.
- Explicitly opening a folder can resolve supported stored **TMDB** sources
  through the shipping metadata client, the selected profile’s enabled state,
  effective key and language. The cached row is revalidated around navigation.
  The automatic hero fallback does not start new TMDB activity. Trakt sources
  are not implied. The synthetic user journey covers genuine folder/card and
  Load more clicks and wrong-profile, disabled and stale cases.
- Genuine **Episode Watched** decisions update selected-profile watched and
  progress records atomically. They protect future releases, unrelated
  episodes and stale/ambiguous identities. Open the sheet on the actual
  episode card, not on the Season chip; Season-chip actions are separate.
- The **Watch Party player pill** opens the current room’s right-hand panel.
  Two local synthetic clients and decoded media verify real mouse/keyboard
  open, Escape/Close and unchanged membership/room traffic. No live room,
  profile or account is used. Physical window/OS styling remains unverified.
- **Plain-text subtitles** use the already persisted profile size, bold and
  vertical-offset settings for subsequent media open. This leaves original
  ASS styling unchanged. The production decoder produced different
  subtitles with the adjusted profile, then restored them with the default
  profile. This is not a new automatic speech-alignment policy.

Functional fixtures use real native windows rendered offscreen with software
Vulkan/libmpv. Screenshots of synthetic content are evidence for their exact
states, not whole-app parity, physical graphics support or OS launch.

## Measurements and original materials

The Collection editor’s 44 declared bounds (10 short, 12 tall per route)
and the Episode Watched sheet’s 53 bounds including panel fill (14 per
three-action state, 11 for the first episode) all passed at ±2 pixels
per edge. The eight screenshots and their five reports come from the same
74-workflow run. No smoothing, crop relocation or image substitution was
used. The comparisons explicitly report remaining text/color differences.
The two Watch Party captures are native functional evidence, not paired
original-versus-native images.

- [Four pinned Collection originals and reproduction](../../gpui/native-collections/README.md)
- [Seven pinned Episode/Season originals, exact state and reproduction](../../gpui/native-episode-watched-reference/README.md)
- [Collection geometry and RGB diagnostics](release-screen-collection-editor.json)
- Episode geometry and RGB diagnostics: [default](release-episode-watched-default.json), [previous marked](release-episode-watched-previous-marked.json), [all marked](release-episode-watched-all-marked.json), [first](release-episode-watched-first.json).
- Also retained: the four cumulative regression reports from that run, and the SHA-256 digest of every raw native image/report in [SHA256SUMS](SHA256SUMS).

To reproduce with the documented Linux native dependencies and disposable media fixtures, run `NUVIO_VERIFY_RELEASE_FRAMES=1 bash tools/verify-desktop.sh` from `apps/desktop-gpui`. Verify this archived snapshot with `sha256sum -c SHA256SUMS` from this directory. The native examples use only invented local media/profiles; no personal application data is included.

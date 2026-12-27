# M11 route and fixture coverage (pinned 0.1.44-beta)

Reference: Nuvio Desktop source commit `e0625970a7e5770780c90afb5daf435492607394`
from the packaged Linux release; [route enum](https://github.com/NuvioMedia/NuvioDesktop/blob/e0625970a7e5770780c90afb5daf435492607394/composeApp/src/commonMain/kotlin/com/nuvio/app/navigation/Routes.kt),
[Settings pages](https://github.com/NuvioMedia/NuvioDesktop/blob/e0625970a7e5770780c90afb5daf435492607394/composeApp/src/commonMain/kotlin/com/nuvio/app/features/settings/SettingsModels.kt)
and the actual launch/home caller. GPUI selectors are in `desktop.rs`, `desktop/view.rs`,
`desktop/settings.rs` and `desktop/library.rs`. This is not a re-review grade.

**Labels:** **P** = both genuine released and native raw images measured for
specific anchors/ROI only; **R** = genuine packaged capture only, no valid
same-state GPUI score; **F** = native functional fixture (often isolated Linux
offscreen/loopback, not visual or production-provider proof); **S** = native
source route/controls inspected but exact corresponding fixture not established;
**G** = absent, different route/model, host/provider-gated, or ambiguous gap.
**H-** prefixes historical published evidence not rerun here. In particular,
a live native-route name, fallback/Tauri documentation, source-derived dimensions
and a synthetic PNG alone never earn P. Historical evidence is separate from the M11 measurements and test records in this directory.

## Global shell, routes, and overlays

| Released destination/state | GPUI route/state | Evidence limited to | Remaining gap / next proof |
|---|---|---|---|
| Startup, logo/loading to launch screen | `Page::Starting`, then `Auth`, `Profiles`, or Home | P four matched post-intro loader phases, wordmark exact and arcs within 2 px; F native no-argument Home handoff and reduced-motion behavior | The separate theme/motion-gated initial composition intro and OS packaged compositor launch remain unverified; this is not a first-install flag. |
| Sign-in, email/password/signup, linking, sign-out | `Page::Auth`, account settings and `ConfirmLogout` | H-P seven named settled auth/profile controls in auth.md; F secure focus/IME, guest, device-link expiry/cancel and sign-out | No QR is claimed for the exact release Waiting state; registered production login remains unverified. No credential capture. |
| Profile picker, keyboard/focus/manage | `Page::Profiles`, selection and manage flags | H-P seven settled anchors within 2 px; fresh P mesh uses 383,044 pixels per phase, no channel >16, F hover and reduced motion | Card entrance/pointer press, different counts, long names, narrow wrap, physical accessibility not matched. |
| Profile create/edit/PIN and lockout | `EditProfile`, `Profiles` PIN state, `ConfirmDelete` | H-P named form/PIN anchors; F isolated guest and profile edits | Server-backed lockouts/member assets and deletion flow equivalence not established. |
| Sidebar / alternate topbar with current selection | `Section`, shell/topbar | H-P collapsed rail, alternate adaptive idle/hover and expanded at 720/1024; only measured anchors | Full Jelly transition/blur/drag, floating-profile overlay, compositor gestures not matched. |
| Home hero, seed shelf, asynchronous load | `Section::Home` | H-P settled one-title geometry; hardware/trailer and named shelf states F/H-F through local provider; pixel mismatch remains on shelf title | Two-provider loading/failure, custom/home collection shelves, transitions and Home scrolling still need aligned capture states. |
| Poster hover preview | Home poster overlay | H-P / F exact synthetic anchor and native hover lifecycle, not general poster parity | Trigger, animation and artwork availability vary by profile/surface. |
| Continue Watching Card/Wide/Poster | Home CW section | H-P / H-F isolated seed and exact resume; no mixed profile or Next Up styling proof | Upcoming/missing thumbnails/cached tracker states, time & language variation. |
| Continue Watching pressed poster zoom / fallback sheet | CW Home overlay | R four original frames and measurements; F exact real resume/restart/removal safeguards. Separate phase/state keys | Native zoom/fallback visual pairing pending. Original Remove nearly clipped in 576 px positioned state; native must keep Remove reachable and retain written confirmation. |
| Search blank + Discover, filter opened | `Section::Search` | H-P blank field/poster anchors (full test did not pass); H-P exact genre popup and stationary poster; F real filters | Required/no genres, active facets, different sizes, keyboard loading. |
| Successful typed public Search | `Section::Search` with public result rails | Fresh P one `owl` result, all six anchors ≤1 px and exact field/art, 1.69625% scoped; F loopback query/Clear | Mixed addon/private provider sections, pagination states and loading don't inherit this score. |
| No matching Search results | `Section::Search` empty public rows | P paired settled `nothing` frames: card, heading and supporting ink bounds exact; 3.143% scoped RGB >16. F loopback query, no misplaced Recent row, Clear and Addons flow | Text rasterization remains different; other empty/search-failure states do not inherit this score. |
| Search no addons/catalogs, offline/retry, short query/recent searches | `Section::Search` | S/F public input debounce/recents; source mismatch in distinct empty reasons | Only introduce reason-specific UI if service supplies grounded reason; no private permission changes. Capture Recents, then fake fail/recover. |
| Private media server Search → server details | private shelf inside `Section::Search`, Details | H-F exact loopback account/profile scope, no public addon ID leak | R/P absent, cross-provider models and server consent are not general Search evidence. |
| Catalog results, paging/restore | `Page::Catalog(Rail)` | H-P 1024/1440 grid areas and pitch; font discrepancy; H-F actual paging/back | Genre/title filter variants and error/empty/retry responsive behavior. |
| Movie Details / expanded menu | `Page::Details`, details menu | H-P closed two heights, H-R original overflow + F native overflow/escape/persist | No paired menu shape, long synopsis, badges, related/integration combination. |
| Series Details with S2/specials and episodes | Details + season/episode flow | H-P named two-size season/episode anchors ≤2 px; H-F paging/back and future-episode gating | Optional list style/spoiler blur/rating, Next Up/action variants not all measured. |
| Person details, credits; company/network entity browse | `Page::People`, Query person/entity | F synthetic TMDB person→credit→title and company/network/collection scope | R/P absent; live keys/providers unverified. Distinguish from profile-scoped metadata preferences. |
| Related, collection shelf, expanded collection entity | Details shelves → People collection | F local clickable collection entity | No aligned release screenshots; full mixed types/paging and navigation remain unscored. |
| Trailer preview and comment/rating overlays | Details trailer; Trakt sheet and cached personal rating | F direct eligible muted clip; H-F Trakt spoiler+loopback, scoped personal cache | No true original/native visual pair; provider login/rating writes/episode ratings not equivalent. |
| Stream selector, manual and filters | `Page::Streams` | H-P one provider/All six anchors ≤2 px; F localized provider controls, cancel/fallback | Empty/error and multi-engine rows, signed streams/plugin/debrid resolution not established. |
| Player/HUD, transport, resume, subtitles, source/floating window | player state outside Page plus focused overlays | H/F actual local libmpv frames, interaction tests and limited timed HUD captures | Do not count mirrored HTML/JS renderer as reference original. Runtime platform-native GPU/4K/HDR, title switching, error states, audio sync and keyboard dimensions separate. |
| Saved library tabs, favorites, sort, filter | `Section::Library` | H-P individual layout/filter states; F local SQLite/profile scoping | Cloud/session-dependent surface and overall Saved view, different empty/import states not scored. Verify source state dedicated, not native-only history proxy. |
| Cloud library inventory and browse | Library cloud state | H-F scoped read-only debrid inventory and filters | Remote signed playback/download/remove and tracker-list operations not equivalent; no matched original/natural account captures. |
| Collections, Editor/page, collection-folder | `LibraryExtras::{Collections,Collection,Editor,Folder}` | H-F synthetic CRUD, folder navigation and import/export | Per-editor route/page geometry, linked/smart/remote content models unscored. |
| Downloads, per-show, action/delete overlays | `LibraryExtras::{Downloads,DownloadSeries,DownloadActions,DeleteDownload}` | H-R/H-P verify specific proof by artifact; F isolated saved/download queue routes and authenticated original-file loopback | Exact OS downloads/share/open and provider responses not established; don't conflate release fallback dialog with native confirmation. |
| Calendar / episode release notifications | `Page::Calendar(bool)` and notification screen | F synthetic schedule, month/agenda and scoped in-app alerts | Calendar frames were not matched in M11. Desktop Notifications is disabled by the pinned release policy; native in-app alerts are an extension, not parity with that disabled route. |
| Watch Party route and overlay | `Page::Party` and player state | F two loopback clients, local media sync and no provider proof | Trust/auth, media change/handoff and original UI/notifications not visually paired. |
| Local History (not separately enumerated in original route file) | `Section::History` | F native local watched/progress list/removal | Extension, not an original destination to artificially score. |
| Tracking add-on consent | `TrackingConsent` | F category permission and local wire routes | No matched capability/deny/revoke geometry; native intentional confirmation can differ. |

## Settings pages (release enum → GPUI visible route or state)

| 0.1.44-beta Settings route cluster | Native counterparts | Evidence / limits |
|---|---|---|
| Root, category list: You / Look / Watch / Services / System | `Section::Settings`, category state and key focus | H-P default Look pane/search/card four anchors, H-P active Watch/outlined row and narrow shell fixture; ≠ all row copy or account-dependent controls. |
| Account | `Setting("Account")`, account and sync actions | H-P sign-out confirmation only; F scoped synthetic cloud preferences and explicit additive playback-progress download. Real GPUI confirms, cancels and refuses mismatched identity without traffic, and a matching click pulls one record from loopback into only the selected profile. No upload or live-account claim; whole connected/guest surfaces unpaired. |
| Appearance, Home/Hover/layout | `Setting("Appearance"/"Layout"/"Home Layout"/"Hover preview"/"Poster customization"/"App language")` | F theme/layout/generic locale persisted, Home custom row labels applied, poster preview toggles; exact subpage adjacency/visual evidence not established. |
| MetaScreen, ContinueWatching, Streams | `Setting("Detail Page"/"Continue Watching"/"Streams")` | H-F selected-profile episode/library changes and stream appearance; no genuine same-state settings subpage measurements. |
| Playback root | `Setting("Playback")` | P/F measured actual nine-row Playback destination at 1100×860 and verified native navigation/decoder persistence. Active Media pill, icon backplate and card bounds exact; 4.261% scoped RGB >16. Strict all-anchor score fails (shared Back glyph and text-width differences); see [measurements](PLAYBACK-MEASUREMENT.md). |
| Playback Player, Stream Selection, Up Next, Skip | `Player`, `Stream selection`, `Up Next`, `Skip segments` | F actual local decoder/next/source/IntroDB tests and options; complete other provider or protected scenarios G. |
| Playback Interface/Audio/Subtitles/Video | `Player interface`, `Audio`, `Subtitles`, `Video` | F scoped local policy, selected captions, in-player application; first visible state and subpane comparisons unpaired. |
| Playback Buffer/P2P | `Video` / `Playback` settings overlaps; `P2P streaming` | S/F option/owned-sidecar proof. The separate Buffer page is disabled on desktop by the pinned SettingsScreen.kt isEnabledByPolicy; do not expose an Android-only route as desktop parity. Full desktop P2P controls remain unverified. |
| ContentDiscovery / Catalogs / Addons / Plugins | `Content discovery`, catalog settings grouped with Home/config, `Section::Addons`, `Plugins` | H-P three Addons panel fills only; F install/reorder/remove/refresh, consent; Plugins limited to inventory and revoke; no execution. Dedicated Catalogs UI equivalence not established. |
| MediaServers/MediaServer | `Media servers` with internal editor/test state | F selected connection, native browse and guarded sources; G Plex registration and complete remote provider cases, R/P absent. |
| Integrations / TmdbEnrichment / MdbListRatings | `Integrations`, `MetadataPreferences`, tracking/cached rating surfaces | F synthetic TMDB requests/cache selected rating; G full MDBList rating settings and provider auth/credentials. |
| Debrid | Cloud/debrid inventory plus consent/cached routes, not full dedicated config | G full configure/connect/resolve/repair not established; F supported read-only scoped assets. |
| Usenet / Sorting / Diagnostics / Stats | `Setting("Usenet")`, grouped local provider/indexer controls | F local wire route only. G named individual panel equivalence and remotely backed diagnostic/stats. |
| TraktAuthentication and tracking provider states | `Tracking`, saved connection/read-only cache, explicit consent routes | H/F loopback comments and bounded opt-in native playback events. G OAuth/refresh/scrobble and provider writes unless explicitly proven separately. |
| Advanced / Notifications | `Advanced`, notification state; Gamepad as native route | F source-preserving consent, cache/activity controls and disposable local notifications; original visual unpaired. |
| About / SupportersContributors / LicensesAttributions | `About`, `Supporters & contributors`, `Licenses & attributions` | F explicit credential-free/scoped membership and legal text paths; no full visual pair; host updates/membership remain separate. |

## Executed M11 checks and open coverage

- The first eight-case focused Linux native run passed 7/8 in 36.57 s.
  Only Account failed, before any RPC, because the wide Settings test tried
  to click Account while the default Look category was still active.
- After clicking the actual You → Account controls, the focused retry passed
  4/4 in 15.25 s: Search/Addons, confirmed Account progress pull,
  Settings persistence, and native startup wait/Home handoff. These results
  are not the total for the full integrated suite.
- Open coverage includes the original Dashboard/other route states not
  represented by matched captures here, actual plugin execution, complete
  profile/access and server-backed PIN/lockout behavior, member assets,
  conditional initial composition intro, assistive technology and physical
  Linux/Windows/macOS hardware/compositor runs. Native route names, synthetic
  provider state and cross-compilation cannot close those gates.

## Automated layout regression gate

`NUVIO_VERIFY_RELEASE_FRAMES=1 apps/desktop-gpui/tools/verify-desktop.sh`
runs the existing six-state gate first, then writes `release-screen-m11.json`
to the same fresh isolated run folder. To measure a completed native run
without rebuilding, use
`python3 apps/desktop-gpui/tools/reference-app/check-m11-screen-matrix.py /path/to/fresh-run`.
Both the release SHA and full viewport and anchor identities are pinned. The
new gate checks all four startup captures and Search no-results at 2 px per
edge, and the nine-row Settings Playback view against strict layout anchors
plus narrowly signed exceptions for its documented Back glyph and ink-width
differences (see [Playback measurements](PLAYBACK-MEASUREMENT.md)). The
known differences remain in JSON even when the regression gate passes;
there is no whole-screen, text or pixel parity claim.

Native input must come from an isolated run with config/cache directories and
a prerun generated clip; archived reference directories, release-frame
substitution, missing, duplicate, linked, corrupt or pre-run native images
fail. This is a local verification contract, not provenance attestation
against somebody reconstructing a whole run directory. Unit tests:
`python3 -B apps/desktop-gpui/tools/reference-app/test_m11_screen_matrix.py`.

The gate passed its five Python tests and the fresh four-fixture retry input. Playback remains strict=false; the bounded documented exceptions let the regression gate pass without declaring strict visual parity.

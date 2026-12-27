# Native localization and accessibility

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

The GPUI build bundles selected string resources from the same
`assets/i18n` dictionaries used by the desktop release. It does
not add speculative translations. The ordinary locale loader reads the app
language, then uses the device language when selected, and falls back to the
release's English resource or the existing native English text if necessary.

| Surface | Presentation covered |
| --- | --- |
| Root Settings | Five category labels, root heading, search placeholder/results/empty state, root cards, an allowlist of descriptions and route headings, app-language and Gamepad/Controller Input entry points |
| Home | Featured Details/Trailer and catalog CTA labels, standard media types, catalog empty state, Continue Watching episode/progress/release labels |
| Library | Saved/Cloud tabs, heading, sort and type controls, standard media-type groups, empty Library title, Calendar/Collections/Downloads/Media servers actions and page arrows |
| App shell | Existing localized route names, plus localized profile fallback/switch label and selected sidebar tab semantics |

Settings route names and preference keys remain canonical and case-sensitive
where internal callers expect them. Search understands both release-localized
captions and retained English route aliases, with localized exact captions
ranked first. It does not search account, provider, or catalog records. The
translation path never looks up profile names, provider category names,
metadata titles, genres, collection names, passwords, or other user data.
Descriptions are deliberately not borrowed from the release where they would
promise operations still unavailable in the GPUI client.

Settings category and Library source controls expose selected tab states.
Settings and search-result buttons accept unmodified Enter/Space when focused;
Settings toggles expose their checked state and use released On/Off labels.
The accessible descriptions mirror the visible localized descriptions. These
are app-level accessibility semantics, not a physical screen-reader test.

## Verification

A local dictionary audit of 38 bundled Settings category/search/page/root,
Home empty, and Library sort/source keys found 38 English, 36 Dutch and
16 German entries. All missing entries in this audited set have English
resources. This is a scope count, **not** whole-app localization coverage.

The isolated `real_desktop_dutch_settings_search_routes` fixture renders native
Settings at 1100×860 and chooses Dutch in its temporary storage. It uses
real pointer and keyboard events to select `Diensten`, observe `Integraties`,
type `geavanceerd` and open canonical `Advanced`, then type `gamepad` and
select the actual English `Controller Input` fallback without enabling
hardware polling. This passed on the Linux Vulkan renderer (1/1 in 3.04s);
the canonical Settings search unit test also passed (1/1).
Raw captures: Dutch Services (`settings-dutch-services.png`) and
English fallback in the Dutch UI (`settings-dutch-english-fallback.png`).
Run under `apps/desktop-gpui/tools/verify-desktop.sh`.

Detailed settings not listed above, many error/status strings, additional
library and playback flows, and system screen-reader or RTL verification
remain outside this comparison.

# Native GPUI app beside the original, 2026-12-23

The app was used next to NuvioDesktop-rs, whose page is the reference for what is on screen, with the same
made-up account and addons, the same window (1534 x 801 at 125 %) and nobody's data. Both ran on a desktop that
nobody sees. A patched GPUI wrote down the place, size and colour of every text it drew, and a script compared
them with those of the web page. Where NuvioDesktop-rs and upstream (`7ecfd69ec`) differ, upstream counts.

Notes from the first testers are in here too.

## What was wrong, and is fixed

| Where | What |
|---|---|
| Every page | Compose trims a line of text to its letters. This app did not, so rows, headers and cards were 4 to 20 px too high. `desktop/lines.rs` |
| Page changes | A page took the place of the other at once. So it does in the original on a computer; only the results fade, for 160 ms (see [the review of 24 December](2026-12-24-cumulative-review.md)). `desktop/page_fade.rs`, and `last_frame.rs` in both renderers. Not on macOS |
| From Home to a title | There was a wait for a title that had been read before. Details are kept for 30 min, and the page before stays for up to 150 ms |
| Logos of titles | The name showed until the logo came, and logos waited behind posters |
| Series | Season chips, posters, the episode cards of both layouts and the bar under them |
| Wheel | It jumped. It glides, and goes as far as in the original |
| Player, side panels | Colours, and the larger sizes of a wide window, were those of a small one with no theme. Not all providers were listed. An episode that had not aired could not be opened |
| Player, controls | Keys and the wheel brought them up. They hid under a pointer that rested on them, and while a side panel was open. They came and went without a fade |
| Player, warnings | They were under the shades of the controls, and had other names than the official ones |
| Player, title | The tail of a `g` or a `y` was cut off: the lines are lower than the system font's letters |
| Title page | A press on the back button also reached Play. The row of a collection was not wide |
| Hover preview | Its picture had square corners |
| Settings | The track of a switch that is off, disabled switches, the corners of the first and last row of some groups, the four kinds of slider row, the preview of the subtitles, the labels of Tracking, the drawings of the episode cards, and the place of Background Mode in Home Layout |
| Hover preview | A poster of the page before could open its preview over the next page, when the pointer moved before that was drawn |
| Downloads | A long press did not open the menu of a download |
| Calendar | The list stood 10 px too low |
| Arrow keys | Down from "Season 1" went to the second episode. After the wheel, the focus could begin on a card of which only an edge was on screen |
| Page changes, again | A short press of a key changed the page without a fade; on Linux the back button did too |

A second round of notes from the testers, 2026-12-24. The movements were measured with a GPUI that writes down
where every picture and icon is in each frame it shows.

| Where | What |
|---|---|
| Settings, top bar | The page began under the bar, 112 px too low. It goes on behind the bar, as Home without the banner does too |
| Top bar | Its icons trembled by up to 3 px while it grew: the width of a tab was rounded, and then added up. `Grid` in `desktop/topbar.rs` |
| Banner, pulled or scrolled | Its picture trembled, since GPUI cuts whole pixels out of a picture. `desktop/exact.rs`, and `exact.rs` in both renderers |
| Scrolling | The wheel had a long end that the original does not have: it goes at an even pace for 100 ms at most (`MouseWheelScrollingLogic` of Compose 1.13). What rolls on moved by the clock on the wall and while the page was being drawn. `desktop/frame_clock.rs` |
| Player | A click on the shades, the texts and the ground of the controls paused (`isControlsSurfaceEvent`) |
| Shades over pictures | They showed bands. GPUI's dither went by the alpha, which does nothing over a dark picture, and the fade of the Cinematic mode was made of 32 stripes. `dithered` in both shaders |

After this the texts of the pages below are within 1 to 5 px of the original. The rest is the font, which is not
bundled, and GPUI, which rounds lengths down to whole pixels of the screen.

Compared: Home, a film, a series, the results, the player with its panels in two window sizes, search, Library, a
whole catalog, the hover preview, the calendar in both views, Downloads without a download, the menu of the
profiles, the top bar instead of the side bar, and Settings: You, Look, Media, Services and System with the pages
behind them.

## Open

- **SBS-01: no choice of the app icon** in Appearance. It writes an icon, changes the shortcuts and starts the
  app again (`app_icon.rs`). It needs Nuvio's own icons, and this app has a placeholder brand on purpose.
- SBS-02: a side panel of the player closes at once. The original slides it out in 240 ms.
- SBS-03: the cards of episodes do not grow under the pointer, and a change of season has no animation.
- SBS-04: a web page has its own scrollbar in the player's panels. This app draws the one it has everywhere.
- SBS-05: over a title's picture the original has a faint round shade at the bottom left (`bottomSpread`, 12 % at
  most). GPUI has no round shades.
- SBS-06: a card that grows under the pointer is still cut out in whole pixels, for 0.2 s.
- Not compared yet: collection folders, rows of downloads, editing a profile, comments, most dialogs, and other
  screen scales. The Linux interface tests were not run on these changes; they compile.

## Different on purpose

- The name and mark of the app, and the font.
- Discord says less than in the original, so its text in Settings is another one.
- Quirks of NuvioDesktop-rs that upstream does not have: "Show More" under a short text, one icon for three
  actions of a result.

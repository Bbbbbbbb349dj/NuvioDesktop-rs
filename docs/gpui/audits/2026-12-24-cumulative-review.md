# The cumulative review of 24 December 2026

A review from outside read `71121ae4` and `389e487d` against the official 0.1.44-beta and left 425 numbered notes.
Many are measurements, checks that passed, or faults of the original itself. The ones that a user meets, or that
touch an account, were looked up in the code as it is now (`5d6f4b4f` and later). The numbers are those of the review.
Its next edition, an hour later, adds the notes 426 to 459. It still reads `389e487d`.

## Fixed

| Part | What was wrong |
| --- | --- |
| Starting (157, 158, 64) | A kept link or a download started from Continue Watching before the place to go on from was known. A downloaded title needed its addon to answer first. "Play manually" could open the kept link |
| Automatic start (197, 198, 206, 208) | A source under a second name was tried again. When nothing else was left the loading page stayed for ever; it now says that the source did not start in time. A failed start left two tasks behind |
| Player | Holding the button or the space bar while paused now plays only while it is held (235). A small seek after a drag of the timeline went back to where it was before (184). `V` turns on an addon's subtitle when the video has none (179) |
| Player's panels (56, 294, 295) | Episodes without a season go to Specials, and trailers are no episodes. Back returns to the season that was open. Reload keeps the chosen provider |
| Subtitle style (176, 177) | Changing the plain style and the ASS one within a quarter of a second saved only the second. A font that is removed leaves both |
| Other player (341, 342, 346) | It could close another title that was started meanwhile, and looked for new subtitles. Downloads did not go there |
| Account | Renaming a profile took the primary profile's plugins away from it (308). A second click on Save before the first was through took the title out of the tracker's list again (124). Two changes of a media server or of an addon at a time could undo each other (191, 192, 385, 387). Without an account, the library did not follow what was watched (111). Steps of a sign-in and questions are told in order and at once (1, 2) |
| Home | Continue Watching stopped at 64 cards (151). An addon that did not answer was shown as no addon, without a Retry, on Home, Search and Discover (10, 139, 147, 231). Square and wide posters were cut to the usual shape (369, 376). Rows moved down as others arrived above them (30). Ratings that were switched off stayed for a while, and details could be lost (291 to 293) |
| Pictures | One that failed was never asked for again (27). Cards and banners were made for a 1920 px window at 100 %, and are now as large as the screen needs them (33, 377). A logo that fails gives way to the name (383, 405) |
| Discover (379, 411, 413, 424, 230) | It stopped at a page of which every title was hidden. It did not follow changes of an addon, nor the name the user gave it, which also kept renamed addons from being allowed for automatic sources. Its menus were 400 px tall at most |
| Wheel (68, 135, 136, 355) | The rest of one list's way went to the next list under the pointer. A row goes by its width, and Linux and macOS by their own rule. Parts of a line smaller than a pixel were lost |
| Text fields (39, 98, 409, 410) | A second press chooses the word and a third one everything, Ctrl+Z and Ctrl+Y work, Ctrl moves by words, and an emoji is one step |
| Smaller ones | The hover preview in a narrow window (382), episodes that are numbered only in part (396), a broken answer of the supporters' wall (335), comments while they are read (393), one switch in the search of Settings (41) |
| Load | The whole history was read twice a second (116). Home was read again for news that had nothing to do with it (312). The marks of saved titles, and the menu of a card, held up the window (129, 154) |
| Next episode (436, 438) | An episode that is there in two cuts led to itself. Playing on while the player asks whether somebody is still watching closed it after a minute |
| More pictures (451, 452, 453) | Logos and posters drawn as SVG were empty. Pictures of a camera lay on their side. One of more than 8192 pixels was empty |
| Local videos (433) | Adding a subtitle took away the ones in files beside the video |
| Links and keys (429, 450) | The link to Downloads could be on the way back twice. On Linux the key `;` of an English keyboard changed the speed |
| Home while it waits (426, 435) | With nothing but addons that did not answer yet, the banner has its placeholder too, which begins where the rows do in a very wide window |
| Downloads (432) | How far a title was watched is only looked up for the finished ones |
| Page changes (102, 103) | The 700 ms fade between pages was an error of ours: only the results fade, for 160 ms |

## Kept as it is

- 20: addons that were here before the first exchange stay when the account has none, and are sent to it. The
  original drops them.
- 285: a change of an addon made without a connection gives way to the account's after a restart, as in the original.
- 152: Next Up is worked out from what is stored here until the account answers. The page shows the same.
- 160: the original has code for subtitles next to a download, and does not call it on a computer.
- 319: Search does start again when the connection returns (`network_returned`).
- 442: an episode has aired when its own time has come. The original's player goes by the date alone.
- 444 to 446: in a low window the original's sign-in and profiles have controls that cannot be reached. Here the
  pages scroll.
- 455: a small picture is made larger before it is drawn, for its sake: the graphics card's own way is coarser.
- 45, 62, 128, 232: an answer that arrives right after a change of the profile. None was seen to happen.

## Open

- **16: the page of a title in a window under 1000 dp.** The original has another layout there, with the picture on
  top and everything in the middle. This app shows the wide one.
- 317: the app icon (SBS-01).
- 334: the contributors. The address is only in the official build's settings.
- 391: the results of an episode in a window under 768 dp show the series' picture, not the episode's.
- 187, 193, 203: the choice of the bar in a narrow window, and two distances on fine screens.
- 185, 238: the timeline and the volume are not controls of their own for the keyboard and a screen reader.
- 416: the caret does not blink.
- 439: on Linux and macOS the media keys and the desktop's own player controls do not know this app.
- 448: a profile does not get smaller while it is pressed.
- 449: macOS has no menu of the app, so not Command+W and Command+M either.
- 17, 174, 247, 394, 402: long lists of cast, catalogs, downloads, comments and addons are drawn as a whole.

## Checks

432 tests of the app passed, and those of the shared crates that changed. In a hidden copy on Windows with made-up
addons: the shapes of the cards, the menu, a word chosen by a second press, the name in place of a logo, the next
source after 5 s without its copy, the message when none is left, and the button held while paused. Linux was only
type checked.

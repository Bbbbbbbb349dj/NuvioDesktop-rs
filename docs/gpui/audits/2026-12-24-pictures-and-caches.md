# Pictures and caches, 24 December 2026

How the app fetches, decodes, sizes and keeps its pictures, and what else it keeps, beside the official desktop app
(`NuvioMedia/NuvioDesktop` at `7ecfd69ec`). Asked for after a tester found the banner soft and slow.

## What was wrong

| What | The official app | This app before | Now |
| --- | --- | --- | --- |
| Backdrops from TMDB | Asks for the original file (`originalTmdbImageUrl`) on Home and on a title's page | Asked for the one of 1280 x 720 and made it larger. **This is why the banner was soft** | The original file. The small one shows until it is there, and the page keeps its color |
| Size of a backdrop | As it came | As large as the window needs it, up to 3840 px | The same, without that limit |
| Pictures in fixed sizes | 2048 px, or 640 px for cards | One size for each kind: a large photograph was soft on a fine screen | At least that size, and larger where the screen needs it |
| Posters off the screen | Fetches six posters and two rows ahead | Fetched when they came into sight | About four posters and two rows ahead, a few at a time, behind what is on screen |
| Featured titles | Stay when their rows grow (`keepHeroItems`) | Were drawn again on the first way back to Home: other titles, whose pictures and details were not there | Stay |
| Decoded pictures | 256 MB | 80 MB, of which two backdrops. The banner on screen went before the ones next to it | 160 MB, of which 56 MB backdrops once they are out of sight, and the banner goes last |
| Decoding | Cores less two, 2 to 8 at a time | 4 at a time, and a slow filter | As the official app, with a filter that uses the processor's vector units |
| One picture wanted twice at once | Its image library does not join them by itself | Two requests | One |
| A picture that was cut off while it was written | Is not kept | Stayed broken for good | Is not kept, and a damaged one is fetched again |
| Pictures of several profiles | Shared | Each profile had its own folder and fetched everything again | Shared within an account |
| A title's details wanted twice at once | One request while its page loads | One each for the banner, the preview and the page | One |
| Episode ratings of IMDb | Fetched, and kept for 30 minutes | **Missing**: only an addon's own rating showed | As the official app |
| Content warnings | Kept | Asked for at each start of a video | Kept |

## Measured

A release build on Windows (24 threads) in a hidden window of 1920 px, with made-up addons, 20 rows, a server 40 ms away
and a line of 50 Mbit/s. "Before" is `b9497ebb`. The official app was compared by its code only, not measured.

| | Before | Now |
| --- | --- | --- |
| Banner after a profile is opened, nothing on disk | 0.54 s, soft | 0.52 s, and sharp at 0.75 s |
| The same with the pictures on disk | 0.43 s, soft | 0.46 s, sharp |
| Down 20 rows, nothing on disk: posters that were empty on screen | 120, for 98 ms each | 1 |
| Down quickly, pictures on disk | 120, for 32 ms each | 1 |
| Addon requests on the way back to Home from a title | 7 | 0 |
| Pictures fetched in all | 126, 7 MB | 166, 15 MB |
| Memory after that (working set / private) | 279 / 284 MB | 244 / 297 MB |

| One picture | Before | Now |
| --- | --- | --- |
| Backdrop 3840 x 2160 to 1920 px | 100 ms | 26 ms |
| Backdrop 3840 x 2160 to 2560 px | 175 ms | 31 ms |
| Poster 500 x 750 to 384 px | 4.3 ms | 1.3 ms |
| Poster 2000 x 3000 to 640 px | 50 ms | 16 ms |

In a window of 3840 px the banner is drawn from all 3840 x 2160 pixels of its file, and the app takes about 510 MB there.

## What still differs

- Details of a title are kept for 30 minutes and 80 titles; the official app keeps them until it is closed.
- Neither app keeps the rows of Home on disk, so both ask the addons again at every start.
- The first page of a catalog is asked for again when Discover opens on one that Home has too, in both apps.
- Linux was type checked only. The new way of asking for pictures was not seen on it, nor on a real account.

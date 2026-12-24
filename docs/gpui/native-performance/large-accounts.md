# Home with a large account

A tester reported on 2026-12-23 that the app was very slow and used 1.5 GB. Their account has dozens
of rows on Home and collections with hundreds of folders. The cause: each card of a folder copied its
whole collection twice in every frame.

Measured in a release build on Windows (Radeon 890M, 1918 x 1001, 60 Hz) with a made-up account:
24 addons with 129 catalogs, 58 rows on Home, 25 collections with 865 folders and 4,800 sources, 60
titles in progress, 300 in the library. Pictures of the usual sizes came from a server on the same
computer. "Answers" is how long the window takes to answer a message, which waits for the frame.

| | Before | After |
| --- | --- | --- |
| Answers, usually | 5,191 ms | under 1 ms |
| Answers, at worst | 5,883 ms | 7 ms |
| Processor time in the first minute | 115 s | 6 s |
| Memory at rest (private) | 8,046 MB | 220 MB |
| Memory after scrolling through Home | 7,136 MB | 308 MB |
| Scrolling Home | 179 % of a core, one frame in 5 s | 33 % of a core, every frame |

On the tester's own account, answers while scrolling went from 481 ms to under 1 ms, and memory from
1.2-2.0 GB to 250-375 MB.

A search that 129 catalogs answer: from 85 ms to under 1 ms while scrolling, 8 ms at worst, and from 461
to 303 MB.

## What keeps it so

- What a card needs for its actions is shared, never copied per frame: `Arc<Vec<Collection>>`,
  `Arc<Rail>`, one `Rc<MetaPreview>` per card. A `clone()` of the account's data in a `render` path is
  a defect.
- `desktop/near.rs`: Home, Search and Library draw the rows within 750 px of the window and each row its
  cards within 750 px; room of the size they had stands for the rest. The release does the same with lazy lists
  (`LazyLayoutCacheWindow`, 360 dp ahead). The arrows need the next row, so it is not less.
- `desktop/art.rs`: 80 MB of decoded pictures, never dropping one that is on screen. Of the pictures as
  wide as the window only two stay when they are out of sight: each takes 8 MB, and as much again in
  the driver of an integrated graphics card.
- `ImageCache` no longer writes a picture again when it is read, and looks through its folder once a
  hundredth of its budget was added.

## A reading of the code, checked by measuring

A review of `f74dea8a` listed further places that copy or draw too much. What each took, on the same computer:

| Place | Before | After |
| --- | --- | --- |
| Vertical list with 1,200 episodes in a season, answers while scrolling | 49 ms, 84 at worst | under 1 ms, 8 at worst |
| The same, processor and memory | 106 % of a core, 423 MB | 16 % of a core, 320 MB |
| Asking the player for its state, with 50 tracks, four times a second | 1.5 ms | 0.4 ms |
| Copying 5,000 results on the interface's thread, with every answer | 6 ms | under 0.1 ms |

Without a room the state of the player is not copied for one, and featured titles from collections are
known again by the six sources they come from, not by all collections written out.

Measured and left as it is:

- What is read when results open (progress, settings, downloads): 0.3 ms with 60 titles in progress, 1.3 ms
  with 500, 10 ms with 3,000, once. Where to resume has to be known before anything can start to play.
- A picture smaller than its place is made larger when it is decoded: a backdrop of 1280 x 720 takes
  7.9 MiB instead of 3.5. Leaving that to the graphics card saved 11 MB on a title's page and looked the
  same in a made-up picture. A tester asked to leave the banner and the cards as they are.
- Rows whose height is not known are all drawn once. Opening Home with 58 rows answers after 61 ms at worst,
  once; rows come one by one as their catalogs answer.
- With 5,200 results the window answered after 4-14 ms at worst while they arrived, before and after.

## Tried and not kept

- `mimalloc` instead of the allocator of Windows: 5 % less processor time, 100 MB more memory.
- `lto = "thin"` with one codegen unit, as the release is built: 11 % less time per frame and an
  executable 8 % smaller, for a build of 10 minutes instead of 4. It is the profile `dist`
  (`cargo build --profile dist --locked`), for builds that are given to others.
- The app itself in several pieces, which took one core 8 of those 10 minutes: 3.5 minutes in four
  pieces and 5 in sixteen on a busier computer. Main thread for 10 s of scrolling, eight times each:
  2,252 ms in one piece, 2,211 in four, 2,338 in sixteen. **Four are kept.** The crates it depends on take
  3 of the 10 minutes, so a cache of them saves less than that.

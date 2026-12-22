# The trailers of a title

The section lists the trailers of one kind, each with its own picture, and has a menu of the kinds with
how many there are. A trailer opens in a sheet over the page (`desktop/detail_trailer/sheet.rs`) with
sound, a play button, a bar to seek with, full screen and close.

The controls leave after 3 seconds and come back with a click. Space plays and pauses, the left and right
arrows seek 10 seconds, F, F11 and a double click fill the screen, and Escape goes one step back. A
trailer that does not play says so and has `Retry`. The videos come from the same place as those
[behind Home](../native-home-trailer/README.md), and no trailer opens the browser.

## Checks

On 2026-12-22 the Windows app was used with a made-up video site: the menu, playing, pausing, seeking by
click, drag and keys, playing again after the end, a video that does not play, and filling the window.
Real full screen was not tried.

`real_desktop_details_direct_trailer` (`tools/verify-desktop.sh`, Linux) opens a card, waits for the
picture, and checks that Escape and Streams remove the file. It was adapted to this version and not run
yet.

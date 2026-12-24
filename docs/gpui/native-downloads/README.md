# Downloads

The page follows `DownloadsView.svelte`. The rules are in `src/services/downloads.rs`, the screens in
`src/desktop/library/downloads.rs` and `downloads_view.rs`.

- Every download starts at once, beside the others. One for a title or an episode that was downloaded before
  takes the place of that one.
- The database keeps the list of each profile, in the format of the release and with the link and the headers
  of the source, as the release does. After a restart a download is paused where it was and goes on from there.
- Closing the app or the profile pauses what runs. It goes on when the user says so.
- A failed download is tried three times, and says why it failed.
- Deleting ends the transfer first, on every system, and then deletes the video and its partial file. Only a
  regular file of the downloads folder is deleted. When something else uses it, the download stays in the list.
- Files of a media server have no stored link: their address is good for one run of the app. Going on after a
  restart asks the server for the file again. See [originals of media servers](../native-server-download/README.md).

A download that an earlier build left behind has no link. It can be deleted, or replaced by downloading the
title again.

- An episode or a film that was downloaded plays from its file: from its page, from Continue Watching, from the
  episodes in the player and as the next episode. Nothing is looked for before that. `Play manually` shows the
  sources.

- A result of a debrid account is downloaded from its link there. A torrent is read from the engine, which
  playback and the downloads share: two engines would race for the same cache. Files of one torrent are
  downloaded one after the other, and a torrent that plays waits until it is closed. The row says who it comes
  from. With P2P off, nothing of a torrent is opened.

Subtitles are not kept beside the video, as in the release on a computer.

## Checks

`cargo test downloads` uses a provider on this computer: breaking off and going on after a restart, two at
once, pausing and resuming all, replacing, deleting, two profiles, and links that are refused. On 2026-12-23
the Windows app was used the same way, and closed in the middle of a download. It also played a downloaded
episode from the page of its series and after the one before it. Torrents were tried in the tests and, in the
app, with a simulated engine: the real one would have joined the public network.

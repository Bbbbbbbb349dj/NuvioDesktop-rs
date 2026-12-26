# Nuvio-rs — Milestone 2 tester checklist

> Historical notes for the retired desktop client. See the [GPUI build guide](../../apps/desktop-gpui/README.md) for the current app.

Build under test: **9c08fd1f**, 2026-12-19. Read [TESTERS_RELEASE_NOTES.md](TESTERS_RELEASE_NOTES.md)
first: it lists the highlights, the data warnings and what to test first.

## Before you start

- [ ] **Use a test account first, never your real account.** Cloud sync writes to the
      same Nuvio backend as the TV, Mobile and Desktop apps. Sign in with a disposable test
      account, check the sync sections below, and only then try your real account.
- [ ] Use disposable or test accounts for Trakt, Simkl and MDBList too where you can. Several
      tests below add, remove, rate and mark titles as watched on those services.
- [ ] Nuvio-rs keeps its own data in `%APPDATA%\Nuvio-rs` and `%LOCALAPPDATA%\Nuvio-rs`. It
      must never touch `%APPDATA%\Nuvio` (the official desktop app). Report it if it does.
- [ ] For every failure, note: steps, what you expected, what happened, and attach a
      screenshot or screen recording. Mention the stream type (MKV/MP4, local/HTTP) for
      player issues.

## 1. Account, server and profiles

- [ ] Email sign-in and sign-up (with and without email confirmation).
- [ ] **Sign In with Link**: the code appears, approving it signs you in, Cancel stops it.
- [ ] **Continue Without Account** survives an app restart without network.
- [ ] **Server options**: a custom server needs an explicit trust step. **Use official
      server** returns to the official service. Sign out before switching servers.
- [ ] Restart the app while signed in: the session is restored. With the network down at
      startup, **Retry** works once the network is back.
- [ ] Sign Out clears account data on this device only, even if the network is down.
- [ ] Profiles: create, edit and delete a profile; switch profiles; a PIN-locked profile
      unlocks online and then offline.
- [ ] Cloud sync with the **test account**: addons, library, Continue Watching, watched
      state and settings created on another Nuvio app appear here and the other way round.
      Nothing is duplicated, lost or overwritten.

## 2. Tracking services

### Trakt
- [ ] Connect Trakt (device code) and confirm "Connected".
- [ ] Progress source Trakt: Home → Continue Watching shows Trakt progress and next up.
      Removing an item deletes the playback on Trakt.
- [ ] Mark and unmark an episode as watched in Details: it changes the Trakt history, and
      the watched badges come from Trakt.
- [ ] A series whose Trakt numbering differs from the addon's (for example an anime) shows
      the correct next episode in Continue Watching.
- [ ] Library source Trakt: Library shows Watchlist and your lists. Save/Remove changes the
      Trakt watchlist.
- [ ] Settings → Tracking choices persist after a restart.

### Simkl
- [ ] Connect Simkl: PIN code → Open Simkl PIN → approve → "Connected as".
- [ ] **Sync now**: the button shows Syncing… and comes back without an error.
- [ ] Progress source Simkl: Continue Watching shows Simkl progress and next up. Marking an
      episode watched shows on Simkl. Removing from Continue Watching deletes the playback on
      Simkl. Watching an episode to the end marks it watched.
- [ ] Library source Simkl: Library shows the Watching / Plan to Watch / On Hold / Completed
      / Dropped sections. Saving a title puts it in Plan to Watch.
- [ ] Removing a watched or rated title from the Simkl library shows "Remove from Simkl?",
      and **Remove anyway** removes it.
- [ ] Long-press (or right-click) the Save button in Details: the list picker opens and
      moves the title to the chosen Simkl list.
- [ ] Without a Nuvio account and with Simkl as the source, opening the app refreshes
      Continue Watching. Turning the network off and on refreshes it again.

### MDBList
- [ ] Connect MDBList: page opens, code, approval, "Connected as".
- [ ] **Sync now** shows "Last synced …".
- [ ] Progress source MDBList: Continue Watching shows MDBList progress and next up. Marking
      an episode watched shows on MDBList. Removing from Continue Watching clears the
      playback on MDBList.
- [ ] Library source MDBList: Library shows your visible lists. Save/Remove changes the
      watchlist.
- [ ] Settings → Tracking → MDBList features → Library lists: hiding or showing a list
      changes the Library ("x of y shown").
- [ ] Library → Create List, edit and delete a list (Saved tab, MDBList source).
- [ ] Library list order follows the MDBList order (added / release date). A failed order
      load shows a toast and falls back to the provider order.
- [ ] Library vertical view: the **Select List** chip switches between lists.
- [ ] MDBList Ratings (Settings → Integrations): with an API key or a connected account, a
      movie with an IMDb id shows the ratings row in Details. With **Use Ratings on Hero**
      on, the Home hero shows it below type/genre/runtime.

### Shared tracking behaviour
- [ ] Switching the progress source (Nuvio ↔ Trakt / Simkl / MDBList) never shows Continue
      Watching cards from the previous source.
- [ ] Personal ratings: pick Simkl or MDBList in Settings → Tracking → Ratings, rate a movie
      8/10 in Details, confirm it on the service, then remove the rating.
- [ ] More Like This in Details follows the chosen source (TMDB / Trakt / Simkl) for a movie
      and a series.
- [ ] Scrobbling while playing on Trakt, Simkl and MDBList: start, pause, seek (the service
      shows the new position) and finish (marked watched past about 80%).

## 3. Player

- [ ] **PiP**: a 2.39:1 movie opens a wide PiP window without black bars, and a 4:3 video
      opens a 4:3 window. Corner resizing keeps the aspect ratio. Leaving PiP restores your
      resize mode.
- [ ] **Resize mode** (Fit / Fill / Zoom / Stretch) is remembered after closing the player
      and after a restart.
- [ ] **Chapters**: a file with chapters shows the chapters panel and the chapter title.
      Selecting a chapter seeks there.
- [ ] **Skip segments**: a series episode with IntroDB data shows Skip Intro. An anime with a
      `mal:` / `kitsu:` id shows AniSkip segments. Anime-Skip works with a client id.
- [ ] **Submit Timestamps**: Settings → Skip segments → Enable Intro Submission + a valid
      IntroDB API key. On a series episode with an IMDb id, Submit Intro appears. Capture
      start and end, then Submit closes the panel.
- [ ] **Sources** panel during playback: switch source and Reload.
- [ ] **Episodes** panel during a series: pick another episode and source.
- [ ] **Up next / auto-play**:
  - [ ] With "Auto-play first source", a regex and Reuse Last Link, opening a movie and an
        episode shows "Finding stream source…", then opens the player. Reuse Last Link
        applies on the second open.
  - [ ] Auto-play Next Episode counts down 3 s and keeps the same source / binge group.
        Without a binge group and with fallback off, it opens the Episodes panel instead.
  - [ ] "Fallback to next matching source on failure": a broken first link moves to the
        next source. With no more sources it shows "The stream link has expired or been
        removed…".
  - [ ] "Are you still watching?" appears after several auto-played episodes.
- [ ] **Settings → Playback Interface**: loading overlay, loading status, pause overlay,
      parental guide, hold to speed (1.25–3x), show chapters / chapter title all take effect.
- [ ] **Settings → Playback Video**: decoder priority changes take effect on the next
      playback. On an NVIDIA GPU, the RTX Video options appear.

## 4. Subtitles and AutoSync

- [ ] Addon subtitles appear in the subtitle menu as "Language (Addon)" and load when picked.
      A late download never overrides a newer choice.
- [ ] A subtitle served as a ZIP (single file or a season pack) loads the playing episode's
      file.
- [ ] Subtitle styles (text/background/outline colours, opacity, size, bottom offset, bold,
      shadow) apply live. Imported fonts work. ASS subtitles keep their own style unless
      "Customize ASS" is on.
- [ ] Subtitle delay and Reset work.
- [ ] **AutoSync, MKV**: on an MKV with embedded text subtitles, a delayed addon subtitle
      reaches "Synced" (not "Failed").
- [ ] **AutoSync, MP4**: a delayed SRT over an MP4 with a `tx3g` track reaches "Synced".
- [ ] AutoSync on a file without embedded subtitles shows "no usable reference" (not
      "Failed").
- [ ] AutoSync over HTTP works on servers that do not send a total size.

## Built-in Usenet

Needs your own Newznab indexer and NNTP provider. Never put their credentials in a report.

- [ ] Settings → Integrations → Built-in Usenet: add an indexer and a provider. "Test
      connection" passes over TLS (563) and plain (119); a wrong password gives the sign-in
      message. "Test indexer" passes with a good key and fails with a wrong one.
- [ ] Usenet indexers and providers added with build 97739ac4 or earlier are still there after
      the first start of this build.
- [ ] A movie and an episode list Built-in Usenet results among the addons in Streams. Play
      opens the release ("Opening…", then the player); subtitles in the release appear.
- [ ] In the player's Sources panel, a built-in Usenet release opens and plays while another
      source is playing.
- [ ] With "Automatic Usenet fallback" on, a release with missing articles moves on to the next
      release; with it off, the error shows and the release is listed UNAVAILABLE next time.
- [ ] With Reuse Last Link on, opening the same title again plays the same release directly.
- [ ] "Tune connections" on a saved provider (**uses more than 1 GB of data per run**): limit,
      readings, recommendation and data used appear; Stop says "Stopped. Nothing was changed.";
      Apply keeps the values after an app restart.
- [ ] No console window appears while Usenet plays, and Task Manager shows no
      `nuvio-usenet.exe` after quitting the app (also after a crash).

## Not in this build

The macOS and Linux builds are not in this build. Media servers (Plex, Jellyfin/Emby, Silo),
P2P, Debrid, Watch Party, downloads, plugins, gamepad, translations and built-in Usenet are in,
but most were checked against mocks or loopback servers only: try them with test accounts and
report anything that breaks.

# Nuvio-rs — tester release notes

> Historical notes for the retired desktop client. See the [GPUI build guide](../../apps/desktop-gpui/README.md) for the current app.

Build under test: **9c08fd1f**, 2026-12-19 (Windows x64, NSIS installer
`Nuvio-rs_0.1.0_9c08fd1f_x64-setup.exe`). Previous build: 97739ac4, 2026-12-18.

Nuvio-rs is a port of the Nuvio desktop app. It installs for the current user, keeps its own data
in `%APPDATA%\Nuvio-rs` and `%LOCALAPPDATA%\Nuvio-rs`, and never reads or writes the official
app's `%APPDATA%\Nuvio`. Both apps can be installed side by side. Install this build over the
previous one: your data is kept.

## Before you start

- **Use a test account first, never your real account.** Cloud sync writes to the same Nuvio
  backend as the TV, Mobile and Desktop apps. Check the sync sections of
  [TESTERS_CHECKLIST.md](TESTERS_CHECKLIST.md) with a disposable account, and only then try your
  real one. Use disposable Trakt, Simkl and MDBList accounts too where you can.
- The installer contains the app's built-in service keys. Do not repost it publicly.
- This build is for **Windows only**. Linux is not part of this release yet: it needs a real
  Linux build and test first.

## New since build 97739ac4

- **Startup crash fixed**: build 975d3076 closed about one second after every start; this
  build fixes it, and also a crash when a download starts or resumes.
- **Built-in Usenet**: Newznab indexers and NNTP providers in Settings → Integrations, with
  "Test connection" and "Test indexer", the provider connection tuner ("Tune connections"),
  custom sorting, automatic fallback to the next release, prefetch of the first release,
  "Reuse Last Link", and built-in Usenet releases in the Streams screen and in the player's
  Sources panel. The engine (`nuvio-usenet.exe`) ships in the installer and runs in the
  background only while Usenet is in use.
- **Fixes from the first tester round (TST-01..07)**: the top bar pill (size, position and
  animation), no dark flash of the hero when the slide changes, no text selection when dragging
  the hero or a row, the series name as the player title for episodes, F11 toggles fullscreen in
  the main window, the stream menu can choose the external player ("Open in external player" /
  "Open in internal player", including a "Custom" executable), and progress watched in VLC now
  reaches Continue Watching on the active profile.
- **Downloads screen and Settings (UIX-01..08)**: the Downloads screen now matches the official
  app (active rows, layout and action sheet); Audio settings gain "Remember Audio Delay per
  Device" and the Downmix section; About ends with the settings footer; the link-code sign-in and
  server switch use the official texts and errors.
- **Addon custom names**: the names you give addons now show in the stream list and in Home
  catalog titles.
- **Home row spacing**: consecutive Home rows are spaced like the official app.
- **Security hardening**: service tokens and Usenet credentials are encrypted at rest; image
  loads to devices on your local network are limited (see below); plugin signatures work with
  OpenSSL keys again (ECDSA P-521 and small RSA keys).

## Data warnings

- **On the first start, stored service tokens and Usenet credentials are moved to encrypted
  storage.** This happens once and needs nothing from you. If Trakt, Simkl, MDBList, a Debrid
  service or a media server shows as signed out afterwards, sign in again and report it. If
  Usenet indexers or providers you added earlier are missing, report it too.
- **Posters from your local network**: an addon that loads posters from another device on your
  local network (`192.168.x.x`, `10.x.x.x`, `*.local` and similar), when that device is neither
  the addon itself nor a configured media server, now gets the placeholder instead of the image.
  Posters from your Plex, Jellyfin or Emby server and from a local addon still load.
- **Signing out, deleting the account or losing the session deletes downloaded videos and
  device preferences on this device**, like the official app. The confirmation dialog warns you
  when there are downloads.
- **Custom servers**: after signing in on a custom server, restarting the app against a different
  server is treated as a lost session (sign-out, with the same device clean-up).
- **Collections, sync and Continue Watching had many fixes.** Report anything odd across devices:
  items that disappear, come back, are duplicated or differ between this app and the TV, Mobile or
  official desktop app.

## What to test first

1. **Staying signed in after the update.** Install over build 97739ac4 without signing out.
   Start the app: your Nuvio account, Trakt, Simkl, MDBList, Debrid and media server sign-ins
   must still be there. Cloud sync of personal API keys still pushes and pulls. After signing out,
   the account and providers are gone.
2. **Usenet playback** (needs your own indexer and provider): add them, run "Test connection"
   (TLS on 563 and plain on 119) and "Test indexer". Play a movie and an episode from the Streams
   screen and from the player's Sources panel. Try a release with missing articles with
   "Automatic Usenet fallback" on and off, and "Reuse Last Link". After quitting the app, Task
   Manager must show no `nuvio-usenet.exe` left, and no console window must appear while it runs.
3. **Usenet provider tuner**: "Tune connections" on a saved provider. **One run uses more than
   1 GB of data.** Check the limit, readings, recommendation and data used; Stop in the middle
   ("Stopped. Nothing was changed."); Apply, then restart the app and check the values are kept.
   A wrong password must give the sign-in message.
4. **Tester round 1 fixes (TST-01..07)**: the top bar pill with all three accent colours; hero
   slide changes in Dominant Color mode; dragging the hero and rows; the player title of an
   episode (series name over "S1 E1 • <episode>") on a pick, an in-player episode switch, a
   download and next-episode auto-play; F11 in the main window and in the player; the stream
   right-click external player options and "Custom" picker; Continue Watching after watching in
   VLC.
5. **Images**: posters and backdrops from a Plex, Jellyfin or Emby server on your LAN and from a
   local addon still load, and the Home backdrop colour still follows the artwork. The Supporters
   page still loads.
6. **Downloads and Settings**: start and resume a download (the app must stay open); the
   Downloads screen with an active and a finished download; Audio
   settings ("Remember Audio Delay per Device", Downmix); About; sign-in with a link code.
7. **Home and Details visuals**: compare with the official desktop app on the same title, window
   size and Windows scale: Details tint, Home hero crop and sharpness, row spacing, Continue
   Watching position.
8. **Player in the app**: in fullscreen, switch source, pick another episode and let auto-play run
   — the window must stay fullscreen (also with PiP open). Play to the end with the controls
   hidden.

The full list is in [TESTERS_CHECKLIST.md](TESTERS_CHECKLIST.md).

## How to report

For every problem, send:

- **Steps**: what you did, from app start, one step per line.
- **Expected**: what should have happened (how the official app behaves, if you know).
- **Actual**: what happened instead.
- **Screenshots or a screen recording**, plus the Windows version and scaling (100 %, 125 %,
  150 %). For player issues, say the stream type (MKV/MP4, local file, HTTP, torrent, Usenet) and
  the source (addon, Debrid, media server, built-in Usenet).
- Never send passwords, API keys or indexer and provider credentials in a report or screenshot.

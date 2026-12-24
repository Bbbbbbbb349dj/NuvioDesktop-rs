# Trailers behind Home and the page of a title

One small player (`desktop/trailer.rs`) serves both places, the preview of a card under the pointer, and the
sheet of a title's [trailers](../native-details-trailer/README.md). It never writes to the watch history, and the film's
own player closes it.

- **Home:** with **Home Layout → Hero trailers** on, the trailer of the featured title starts 800 ms
  after the banner rests. The banner waits for its end. Scrolling 35 % of the banner away, turning it or
  leaving Home stops it.
- **Page of a title:** with **Hero Trailer Playback** on, it plays over the picture and waits while the
  page is scrolled past it. The shades fall to 30 % meanwhile, as in the release.

- **Preview of a card:** it plays there from the second that is chosen, and the trailer behind the page stops
  meanwhile. The release has a player for each and lets both go on.

The two behind a page start without sound. The choice of sound is kept for each of the two places until the app closes.

`services/trailer.rs` finds the video. An MP4 on the host of the addon that names it is fetched whole, up
to 24 MB, without anything that tells who asked. Any other trailer goes through the release's
`TrailerPlaybackResolver`, as one address with picture and sound, because the player takes no second
address for the sound. Addresses are kept for 30 minutes.

## Checks

On 2026-12-22 the Windows app was used with a made-up video site: start, sound button, end, the next
title, scrolling away and coming back. No real site was used, so what YouTube answers today is not
covered here; `crates/nuvio-metadata/src/trailer/tests.rs` covers the resolver.

`real_desktop_home_hero_direct_trailer` (`tools/verify-desktop.sh`, Linux) plays a generated MP4 of an
addon behind Home, and checks turning the banner, leaving, coming back and opening a film. It was
adapted to this version and not run yet.

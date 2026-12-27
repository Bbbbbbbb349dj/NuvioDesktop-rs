# Native poster preview – measured interaction

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

The unchanged GPUI output (`gpui-preview.png`) depicts generated single-color artwork in a one-title fixture, not user media. Both native Home and Catalog poster components use provider metadata already delivered for the current page; hover itself never changes watched state, sends tracking, opens an external site, or requests a title details endpoint. The card loads its badges from the selected profile off the UI thread. Taking a title out asks first only when more than the saved title would go, as in the release.

Run `tools/verify-desktop.sh` from the separate native package. `real_desktop_poster_hover_save_and_details` parks a real pointer on exposed artwork, asserts the card remains closed below the 500 ms preference, advances past the threshold, clicks the actual Save control and checks the SQLite library for profiles 1 and 2, then clicks Details and verifies the fixture provider title. Earlier testing clicked the hidden middle of a poster beneath an expanded sidebar; the corrected test measures the visibly decoded pixels and cannot click through the rail. The raw screenshot is taken before the save action.

This validates native interaction and scoped data, not a measured visual score against the release. Motion at each display scale and native OS-specific pointer behavior are separate visual/interaction gates.

With **Hover Preview → Preview Trailers** on, the trailer is looked up a second after the pointer rests on the card and starts with the preview, without sound unless that is on too ([the player](../native-home-trailer/README.md)).

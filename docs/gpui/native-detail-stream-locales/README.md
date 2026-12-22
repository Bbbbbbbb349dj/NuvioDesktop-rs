# Native Details and Streams localization

Use the release language catalogs for the Details Play/Resume/Unavailable
actions, overflow/close, watched/library actions, synopsis accessibility and
common sections. Series labels use the original season/specials and visible
section translations. Streams reuse the release refresh, no-results and unnamed
stream resources, including accessibility labels. Provider names, titles,
synopses, catalog/network metadata values, raw results, route identities,
spatial IDs and playback dispatch remain unchanged.

Native regression
real_desktop_dutch_details_menu_and_streams_provider_filter uses a disposable
Dutch locale, clicks the actual “Meer acties” Details control, and uses the
unchanged provider name to click a Streams filter. It checks "Streams
vernieuwen", the stable selected provider and English fallback for the
fullscreen action missing in the Dutch dictionary. No real providers/accounts
or playback are involved.

Static audit: all 34 selected keys exist in the released English catalog; 33
are present in Dutch. The missing Dutch key is action_exit_fullscreen, whose
English value is “Exit fullscreen”. The native fixture passed in the full M10 Linux window suite; screenshot parity is not claimed. Other locales, RTL, and full app localization remain outside this check.

Season, episode-code and stream episode-title captions also use typed
positional substitution of the release templates. Reordered arguments are
allowed; malformed or incomplete translated templates fall back to the
matching English template. Provider-supplied values are appended as literal
text, including percent signs, rather than interpreted as format strings.
Two isolated direct Rust tests passed for formatting and English fallback
(a stub supplies the malformed translation); the native suite separately checked the bundled dictionaries and visible controls.

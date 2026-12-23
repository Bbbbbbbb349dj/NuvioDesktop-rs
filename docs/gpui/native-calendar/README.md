# Calendar and release notices

The page follows `CalendarScreen.svelte`: a month beside the chosen day on a wide window, a month over a day
on a tall one, and an agenda. The dates come from the release's own code (`calendar.rs` of the fallback app,
compiled in the `tracking` crate).

- Opening the calendar, following another series and news from the account read the dates in the background.
  Home reads the saved series that have not begun yet, for Next Up.
- Names of days and months follow the language of the app. `tools/calendar-dates.mjs` writes them into
  `src/calendar_dates.json` from the `Intl` data of Node, and `cargo test locale_dates` reads them.
- The blur and the thumbnails follow the Continue Watching settings.
- The Notifications page (Settings → System) exists in this app only. Notices are shown while the app is open;
  the setting for notices of the system is left as it is.

- The dates another device already read come from the account, and those read here go to it
  ([account sync](../native-account-sync/README.md)).

The month stays open on a narrow window.

On 2026-12-22 the Windows app was used with loopback addons: month, day and agenda in the wide and the
compact layout, the empty and the loading state, and Portuguese. The tall layout was not seen.

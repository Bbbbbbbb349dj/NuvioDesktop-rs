# Supporter membership

What the account's membership includes is read once the profile opens and every 15 minutes while the app is
open, and kept for the next start. Signing out removes it with the rest of the account's data. An answer that
does not come changes nothing. Guests ask nothing.

| Part | Where |
| --- | --- |
| Reading and keeping it, and the supporters wall | `services/membership.rs` |
| The badge beside the name, in the profile picker and under the settings | `desktop/member_badge.rs` |
| Gold, Rose Gold and gradients of the user's own | `desktop/settings/look.rs` |
| Settings → About → Supporters & contributors | `desktop/settings/supporters.rs` |

- **Themes:** a member without a chosen theme gets Gold, as in the release. When the membership ends the
  theme falls back without changing what is stored.
- **The page:** the membership with what it includes, the people on the wall and the details of each. The
  buttons open the release's own addresses in the browser; nothing is bought inside the app.
- **Contributors:** the release has no address for the list, so both apps say that it did not load.

## Checks

`cargo test membership` covers what is kept, what a guest does not ask, how the wall is read, and the themes of a
membership that ended. On 2026-12-23 the Windows app was used with a made-up account: the badge, the themes with a
gradient of its own, the page, the wall and the details. No real membership was looked at.

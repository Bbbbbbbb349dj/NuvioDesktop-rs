# Profiles

| File | What it does |
| --- | --- |
| `src/desktop/profile_picker.rs` | choosing a profile, and which one to edit |
| `src/desktop/profile_editor.rs` | name, avatar, background, addons and PIN of a profile; the PIN dialog |
| `src/services/profiles.rs` | the avatars and backgrounds the account can choose from |

- **Manage Profiles** opens the editor of a profile without opening the profile, as in the release. A locked one can
  be edited too; taking its PIN away needs that PIN.
- The avatars of the catalog are public. The ones for members and the backgrounds are read with the account and kept
  as files in the cache folder (`membership/`). They are offered only while the server says that the membership has
  them, which is asked again after 15 minutes.
- The background of the last profile is behind the picker. The tall version of a background is not used.
- Without an account service there is one profile, with a name and a colour.

The account and its services run on the code of the release (`crates/nuvio-sync`).

On 2026-12-23 the Windows app was used with a made-up account server on this computer: choosing an avatar and a
background, making and deleting a profile, setting a PIN, a wrong and a right one, and taking it away. No real account
was used.

The picker and the quick switcher share the same localized label for a blank name. A supplied picture wins over initials and the fallback person icon. [Isolated UI verification](../native-responsive-shell.md).

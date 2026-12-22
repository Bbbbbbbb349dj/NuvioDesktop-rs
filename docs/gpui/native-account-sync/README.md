# Account and profile preference restore

The existing Account page shows the current identity and Sign out. The
packaged release sign-out state is documented in [reference captures](../reference-app/auth.md).
The fallback's shipping feature policy disables account deletion; the native
page does not expose it. The fallback automatically pulls the desktop settings
blob through `sync_pull_profile_settings_blob` during profile sync; previously
the native Account page exposed library sync but not preference restore.

The native Account page now offers **Download playback preferences** for a
registered account with an unlocked profile. It explains scope and requires a
separate **Download and apply** action. It reads the same desktop blob, decodes
the nine supported language/CC/chapter/intro keys using the shared upstream
codec, and merges valid present values into that profile in one SQLite
transaction. Missing and malformed individual preferences keep their existing
values. Missing snapshots and failures leave storage untouched.

This is a manual, intentionally narrower workflow than the fallback's
automatic full-profile synchronization. No upload, background contacts,
credential changes, device state, provider options, private server bindings
or notification mutations. It is not a new account-deletion flow or an
original screenshot parity claim.

## Offline verification

- `explicit_preferences_pull_uses_only_bound_identity_and_desktop_profile`
  (nuvio-sync): fake loopback account, exact desktop/profile RPC, mismatch
  before network requests, malformed/empty responses.
- `cloud_playback_merge_updates_only_supported_present_keys_and_rejects_retired_profile`
  (nuvio-gpui): real SQLite, profile isolation, preserving missing and invalid
  values, no provider secret or device-preference import, and revocation when
  the account changes.

Tests are queued for the coordinated native link. No live account is required.

# Why native playback preferences remain download-only

The shipping client calls `sync_push_profile_settings_blob` with
`p_profile_id`, `p_platform`, the complete `p_settings_json`, and
`p_origin_client_id`. The client contract offers neither a server-side
per-key merge nor a revision/conditional-write argument. The fallback's
`push_settings` merges locally into the previously pulled blob, skips an
unchanged result, then submits the entire document. The origin identifier
is not a revision. The explicit native profile-bound pull also gives no
atomic write token.

Re-reading before preview or immediately before submitting would only narrow
the race. If the account changes preferences from another device after that
read, a whole-blob write based on stale data can overwrite unknown sections
or other changes. The native UI therefore does not offer upload against this
contract. An atomic, identity-bound merge of approved fields or conditional
whole-blob write with backend conflict reporting would enable a safe preview
and confirmation flow. No live RPC or account was contacted during this audit.

# Collection archives and explicit cloud sync

Open **Library → Library menu → Collections → Manage collections** (or Settings → Collections).
The editor uses the operating system file chooser for **Import JSON** and **Export JSON**.

- Exports use the upstream bare array of collection objects, not a profile or account backup.
  The chosen file must end in `.json` and have a new name. Exports are written through a
  temporary regular file and do not overwrite existing files.
- Import displays a count before replacing local collections. Cancel leaves the SQLite profile
  unchanged. Import does not initiate a network request or upload. Typed collection validation
  rejects invalid IDs and ambiguous duplicate IDs. Opaque fields on valid records survive.
- Archive reads are capped at 2 MiB, and the parser validates depth and node counts. Account,
  profile, and credential-shaped fields, local file references, credential-bearing URLs, and
  HTTP(S) URL query strings/fragments are intentionally refused. This is a conservative input
  policy, not general-purpose secret detection or sanitization. If an existing archive embeds a
  private image token, replace that source with a public uncredentialed URL before using it here.
- Registered accounts may explicitly **Download cloud collections** or **Upload collections**.
  Each displays its replacement direction and requires confirmation. Guest sessions cannot sync.
  The request is tied to the initiating registered identity and selected profile, the server
  response is bounded before decoding, and a local edit made while downloading prevents a stale
  pull from overwriting it. A missing cloud snapshot leaves the local collections unchanged.

Verification:

- Three focused GPUI tests passed: import/export through the wired picker callbacks;
  semantic unknown-field round-trip across a database reopen; and rejection of unsafe
  or oversized archives. The picker test simulates OS dialog responses through GPUI's
  test platform and exercises preview, confirm, SQLite replacement and export. The
  application uses the actual native open/save APIs; physical dialogs were not tested.
- The scoped RPC is exercised against an ephemeral loopback server and a synthetic
  authenticated session, including account binding, profile payload and response
  size. No real account, production endpoint or live provider was used.

Cloud sync here is explicit on-demand replacement, not background merge/realtime updates.
Native TMDB/Trakt-backed collection browsing, desktop notification lifecycle, original provider
Library tabs and cross-OS dialog verification remain separate work.

## Physical file picker checklist (macOS and Windows)

Use a fresh disposable local profile and a temporary directory, not an existing personal
installation or cloud account. On Windows, launch the supported Windows build in a desktop
session; on macOS, launch the signed/locally trusted app bundle from Finder. An automated
test that directly opens the JSON file is not a substitute for these steps.

1. In the temporary directory, save `input.json` containing
   `[{"id":"picker-check","title":"Picker check","folders":[],"opaque":{"preserve":true}}]`.
2. From **Settings → Collections** (or **Library → Library menu → Collections → Manage
   collections**), open **Import JSON…**. Check that the open dialog belongs to the app
   window, accepts only one file, and returns focus to the app on Cancel or Escape.
   Cancel once and verify existing collections did not change.
3. Choose `input.json`. Check that the preview says one collection. Cancel once; then
   repeat and confirm. Close and reopen the same local profile and verify **Picker check**
   is present. Use the same native dialog to verify malformed JSON gives a readable error.
4. Choose **Export JSON…**. Check the suggested filename is `nuvio-collections.json` and
   the save dialog lets you choose the temp directory. Cancel once; verify no file was
   created. Repeat and save a new name. Reopen the output as plain text and verify
   the `opaque` property survived.
5. Attempt to export to the same filename. Regardless of any OS overwrite prompt, the
   application must leave the prior export intact. Repeat with a name containing a space
   and a non-ASCII character; the new archive should round-trip.
6. Record OS version, app commit/build, scale, open/save cancellation and focus behavior.
   Do not capture usernames, paths outside the test folder, or numbered profiles tied to
   real accounts. Neither platform has completed this physical checklist on the Linux host.

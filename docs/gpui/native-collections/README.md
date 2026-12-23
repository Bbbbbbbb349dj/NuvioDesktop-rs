# Collections

Open them in **Settings → Collections**. Their folders are on Home.

| File | What it does |
| --- | --- |
| `src/desktop/library/editor/pages.rs` | the list, and the pages of a collection, of a folder and of its catalogs |
| `src/desktop/library/editor/picker.rs` | TMDB sources: ready-made ones, lists, studios, networks, collections, people and filters |
| `src/desktop/library/editor/trakt.rs` | public Trakt lists: search, trending, popular, by number or address |
| `src/desktop/library/folder.rs` | a folder: a tab or a row for each source, and all the titles of a row |
| `src/services/library/editor.rs` | reading and writing one collection without touching the others |
| `src/services/library/sources.rs` | the TMDB and Trakt lists, through the release's own code |

- A collection is changed on a copy. It is written when it is saved, and only if the account did not bring
  another version of it in between. Leaving the editor drops the copy.
- Moving and deleting a collection count at once, and so does an import. Whatever is written goes to the
  account of a signed-in profile.
- Whether the moving cover of a folder plays is a setting of the device (`collection_mobile_settings`).
- TMDB sources need a TMDB key, also while the details of titles come from elsewhere. Trakt lists need no
  sign-in. Home does not ask either of them for its banner.
- A source of a missing addon says so in its tab. Choosing a tab again asks for a failed source once more.

On 2026-12-22 the Windows app was used with made-up answers in place of TMDB and Trakt: every page of the
editor, search, adding a source of each kind, choosing a genre, moving a collection by dragging, saving,
deleting, and folders with tabs and with rows. No real service was used.

## Archives

**Import JSON** and **Export JSON** use the file dialogs of the system.

- Exports use the upstream bare array of collection objects, not a profile or account backup.
  The chosen file must end in `.json` and have a new name. Exports are written through a
  temporary regular file and do not overwrite existing files.
- Import displays a count before replacing local collections. Cancel leaves the SQLite profile
  unchanged. An imported list is an edit like any other, so a signed-in profile sends it to the
  account. Typed collection validation
  rejects invalid IDs and ambiguous duplicate IDs. Opaque fields on valid records survive.
- Archive reads are capped at 2 MiB, and the parser validates depth and node counts. Account,
  profile, and credential-shaped fields, local file references, credential-bearing URLs, and
  HTTP(S) URL query strings/fragments are intentionally refused. This is a conservative input
  policy, not general-purpose secret detection or sanitization. If an existing archive embeds a
  private image token, replace that source with a public uncredentialed URL before using it here.
- A signed-in profile keeps its collections in step by itself. See [account sync](../native-account-sync/README.md).

Verification:

- Three focused GPUI tests passed: import/export through the wired picker callbacks;
  semantic unknown-field round-trip across a database reopen; and rejection of unsafe
  or oversized archives. The picker test simulates OS dialog responses through GPUI's
  test platform and exercises preview, confirm, SQLite replacement and export. The
  application uses the actual native open/save APIs; physical dialogs were not tested.

## Physical file picker checklist (macOS and Windows)

Use a fresh disposable local profile and a temporary directory, not an existing personal
installation or cloud account. On Windows, launch the supported Windows build in a desktop
session; on macOS, launch the signed/locally trusted app bundle from Finder. An automated
test that directly opens the JSON file is not a substitute for these steps.

1. In the temporary directory, save `input.json` containing
   `[{"id":"picker-check","title":"Picker check","folders":[],"opaque":{"preserve":true}}]`.
2. From **Settings → Collections**, open **Import JSON…**. Check that the open dialog belongs to the app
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

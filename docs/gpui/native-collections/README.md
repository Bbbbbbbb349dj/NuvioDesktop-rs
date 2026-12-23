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

## Copying them

The two buttons in the header copy all the collections as text and take a text in their place, in the format of
the release (`desktop/library/exchange.rs`). Pasting replaces what is there, and a signed-in profile sends it to
the account like any other change. What other apps wrote in the text is kept. A text that cannot be read says
why and changes nothing.

An earlier build used files for this, with rules of its own about what they could hold.

`cargo test archive` copies collections from one profile to another. The dialog was used on Windows on
2026-12-23; copying to the clipboard there was not tried.

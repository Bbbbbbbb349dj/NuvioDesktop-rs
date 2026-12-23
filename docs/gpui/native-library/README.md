# Library

The page follows `LibraryView.svelte`. Its code is `src/desktop/library/`.

| File | What it does |
| --- | --- |
| `saved.rs` | the header, the tabs Saved, Cloud and Servers, the shelves and the grid |
| `arrange.rs` | sorting and filtering, for both layouts |
| `servers.rs` | a shelf for each library of the connected media servers |
| `cloud.rs` | the files of the connected cloud accounts, see [Cloud Library](../native-cloud-library/README.md) |
| `manage.rs` | making, renaming and deleting MDBList lists |
| `downloads_button.rs` | the way to the [downloads](../native-downloads/README.md), with their progress |

## What it does

- The titles come from the library source of the profile, and the header names it. Each status or list of
  a service is a shelf of its own.
- The horizontal layout has shelves of 18 titles with View all, the vertical one a grid that draws the rows
  near the window. Type, list and sort count in both. Genre, year and watched count in the grid only, and
  last while the profile is open.
- A title's menu is the one of every other poster. Opened from a list, it takes the title out of that list.
- Loading, empty and failed states have the release's skeletons and cards.

A title that is removed from a service leaves the grid without the burning effect.

## Checks

`cargo test arrange` covers sorting and filtering. On 2026-12-22 the Windows app was used with made-up
titles in place of a service: both layouts, the sort menu, View all, removing a title, the servers of a
made-up media server, and the states without titles. Writing to MDBList and removing from a real service
were not tried.

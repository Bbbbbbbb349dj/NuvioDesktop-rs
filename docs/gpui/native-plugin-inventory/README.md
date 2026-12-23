# Plugins

Settings → Media → Plugins installs repositories, refreshes, enables, tests and sets up their providers. The
release's `plugins.rs` does it, compiled as it is ([how](../native-tracking/README.md)); the page is
`desktop/settings/plugins.rs`, and `services/plugins.rs` runs the enabled providers as stream sources.

- A profile that uses the plugins of the main profile sees them and cannot change them.
- The settings of a provider come from the provider itself: texts, switches and choices, read again after
  they were saved.
- **Account:** the repositories follow the account (`services/sync/plugins.rs`). Only the ones added or
  removed here are sent, over the newest list. What a repository is called after a refresh by hand is not.
- Code, settings and which providers are on stay on this computer.

## Checks

`cargo test plugin` covers a repository from its address to its removal, the fields of the settings, and the
exchange with the account against a made-up server. On 2026-12-23 the Windows
app was used with made-up repositories: an address that is wrong, installing two, testing a provider, its
settings, refreshing and removing one.

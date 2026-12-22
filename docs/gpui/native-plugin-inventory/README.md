# Installed plugin inventory and fallback consent

The pinned 0.1.44-beta JVM archive contains
`PluginsSettingsScreenKt` and `PluginsSettingsPage_desktopKt`. The
existing desktop port shows repository/source metadata, global and individual
preferences, installation, refresh, Test, and runtime-generated Configure
dialogs. The native page lives at Settings → Integrations → Plugins, and is
also searchable as Plugins.

It lists existing installed metadata from the same account/profile
`plugins_state_<profile>` records and follows the original primary
inheritance rule. An inherited inventory is strictly read-only; select its
owning primary profile to revoke saved fallback permissions. The owning
profile can revoke the saved global or individual permission after a separate
confirmation. Revocation is an atomic boolean-only update that preserves
unknown fields, repositories, plugin code and settings. Reopening the
existing fallback client may be necessary if it has cached the old settings.
The page never offers an enable switch or claims GPUI can execute plugins.

Plugin code keys, arbitrary repository URLs/artwork, remote refresh,
runtime Test and configuration code are not opened or fetched in GPUI.
Legacy embedded text in an already installed record stays inert. The
fallback executes QuickJS modules and calls `onSettings` to build dynamic
configuration. A native execution integration still needs a reviewed
isolated execution boundary, restricted host/network capabilities, explicit
per-plugin consent and validation of returned media. This slice is inventory
and revocation only, not a way to invoke that runtime.

Checks: `installed_metadata_is_profile_and_account_scoped_and_inheritance_is_read_only`
covers owner isolation, inherited read-only state and stored boolean
revocation. `real_desktop_plugins_inventory_and_fallback_revoke` drives
the actual native Settings controls in a disposable profile, verifies
Cancel, individual and global confirmation, preserves unknown metadata,
and asserts zero requests to the synthetic repository.

Both checks passed against the coordinated Linux M8 executable. The native
Settings interaction completed in 5.19 seconds and made no repository
connection. Captures show the stored inventory and revoked-permissions
states. No executable plugin was loaded; Windows/macOS runtime and full
visual parity were not verified.

**Frozen Linux native fixture captures:** [plugins-inventory.png](plugins-inventory.png), [plugins-permissions-revoked.png](plugins-permissions-revoked.png). These are isolated fixtures, not production account or device evidence.

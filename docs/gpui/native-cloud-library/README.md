# Native Cloud Library

The release's Library → Cloud switches to the TorBox/Premiumize file inventory.
This is not the local Saved list, a Trakt/Simkl/MDBList Saved source, or
Nuvio account library sync. The shipping desktop fallback loads it through
`cloud_library_refresh` and the existing shared authenticated listing
contract. Native retains the existing separate Saved facet/sorting behavior.

Cloud checks only the selected profile's setting and sealed credential
availability when entered. The explicit **Load cloud files** or **Refresh
cloud files** action contacts the connected provider's fixed API origin.
Nothing is fetched on app startup or solely by opening the Cloud tab.
Disabled, locked, disconnected, failed-provider, empty and loaded states are
distinct. Inventory has provider/type filters, bounded paging and per-item
file-name details. Credential changes during a response invalidate the
result, and navigating away discards the private in-memory snapshot. Tokens,
response errors, signed links, internal IDs and private URL paths never enter
the native view or get persisted by the inventory path.

The release also has a per-file playback action through
`cloud_library_resolve_playback`. GPUI intentionally does not offer that
action yet: the shared resolver may return a signed cross-origin CDN link.
A native handoff still needs a provider-verified CDN origin policy and a
profile-owned, revocable transfer path with protected/unsupported files
refused. No remote deletion or provider account configuration is added.

Verification entry point:
`real_desktop_cloud_library_authenticated_inventory` uses installed-profile
SQLite secrets and both authenticated provider contracts on a disposable
literal-loopback server. It checks opt-in loading, profile isolation, redaction,
provider errors and the disabled state, and renders the native inventory.
No live accounts, external provider requests, Windows/macOS runtime or
pixel-level visual parity are claimed by this slice.

The coordinated M7 Linux executable passed the rendered inventory contract
fixture in 3.90 seconds. It made exactly the expected authenticated
loopback list requests and correctly separated a valid empty result from a
failed provider.

**Frozen Linux native fixture:** [cloud-library-inventory.png](cloud-library-inventory.png). The screenshots are from isolated providers, not a live account.

# Supporter membership (read-only)

The installed 0.1.44-beta package includes the original Settings classes
SupportersContributorsPageKt and SupporterMembershipCardKt, and the companion
MemberAccessRemoteDataSource, MembershipOverviewRemoteDataSource, and
ProfileBackgroundRepository. The Tauri fallback opens Supporters & Contributors
from Settings → About and shows a membership status card and Refresh. Its other
supporter/contributor listings and billing actions are separate features.

Native Settings → About → Supporters & Contributors opens a read-only membership
card. An explicit Refresh uses the existing authenticated member-access and
overview RPCs, pinned to the same registered identity, through the existing
nuvio-sync transport and response decoders. Before and after the operation,
the client verifies the selected profile and that its local session is valid.
Guest and unconfigured installs do not make a membership request. Returned access
must agree with the active overview; expired, missing, inconsistent, or failed
responses have no cosmetic indicators. An already displayed time-limited status
is checked against the clock when rendered. State is cleared when leaving the
page or changing profile; there is no entitlement cache.

The cosmetic list is descriptive only. No account grants, profile mutation, theme
unlock, avatar/background download, publisher/billing link, or purchase or
subscription flow is added. No data from a real account was used, and this work
does not certify paid membership billing, original full-page visual parity, or
membership background/avatar playback. The integrated synthetic regression
targets scoped_membership_reads_only_the_confirmed_registered_account (real
loopback GET-free authenticated RPCs) and
membership_presentation_never_lists_cosmetics_for_missing_expired_or_mismatched_response.

**M8 local verification:** the shared confirmed-account RPC fixture and GPUI presentation test both passed. These establish the disposable transport and presentation contracts separately, not a registered-user GUI sign-in or a real supporter account.

## Native About regression

The two offline fixtures click About's native **Supporters & contributors**
row. A disposable standalone local profile offers no Refresh. An anonymous
Cloud-shell profile created through the normal local SQLite Guest path
clicks Refresh, renders the registered-account requirement, and makes no
connection even to its literal-loopback endpoint. The fixture has no
production fallback; no OS credential is accessed or written. Registered
GUI coverage remains separate from the scoped transport and parser tests;
no entitlement or billing action is exercised.

Raw frames: `membership-local-no-refresh-native.png`,
`membership-guest-passive-native.png`, and
`membership-guest-refresh-sign-in-native.png`.

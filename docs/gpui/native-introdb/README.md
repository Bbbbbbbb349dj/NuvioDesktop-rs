# Native IntroDB skip timing

The packaged 0.1.44-beta IntroDbConfig pins https://api.introdb.app/. GPUI uses its unauthenticated read-only segment lookup and retains the shared chapter merge and post-credits rules.

Playback → Skip segments → Use IntroDB is off by default, scoped to the unlocked profile and separate from local chapter skipping. The bounded request sends only IMDb ID and, for series, season and episode. No credentials, source URLs, redirects or submissions. Source replacement invalidates pending results.

The loopback-only real_desktop_introdb_catalog_skip fixture checks the movie and episode native skip clicks against actual libmpv positions (101.300 s and 15.400 s). This fixture passed in the complete M10 Linux window run. Actual external ID mapping, remote provider behavior and OS-specific playback remain open.

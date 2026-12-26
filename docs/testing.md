# Native desktop test checklist

Record the commit, OS, architecture, display scale and whether the build uses a
local profile or supports sign-in. Use disposable data and simulated services.
Keep credentials, personal media paths and signed URLs out of reports.

## Local checks

From the repository root, enter `apps/desktop-gpui` and run the relevant checks.

```sh
cargo test --locked --bin nuvio-gpui
cargo test --locked --bin nuvio-gpui services::sync
```

The second command selects the account sync tests for a focused rerun.
See [Linux verification](linux.md#verify-a-build) for generated media and
offscreen tests. For other platforms, use the [native build guide](../apps/desktop-gpui/README.md).

## Manual test suites

[Run Tests](../.github/workflows/run-tests.yml) runs the selected jobs on separate
Ubuntu runners. Choose the smallest suite that covers the change.

| Suite | Coverage |
| --- | --- |
| `unit` | Desktop and shared Rust tests, packaging tools, client configuration, package policy and architecture checks |
| `quality` | Desktop formatting and Clippy with warnings treated as errors |
| `journeys` | Offscreen GPUI interactions against isolated synthetic services |
| `login` | A disposable client and a simulated password grant with only loopback networking. The binary stays on the runner. |
| `visual` | Search comparison against the pinned reference and native startup checks. Only numeric results are uploaded. |
| `all` | All five jobs |

Use `main` for `login` and `all`. To check a packaged app or native playback,
select `verify` in the matching [platform build](../README.md#manual-github-actions).

## Installed application

- [ ] Launch without arguments. Verify the expected profile or sign-in page,
      then close and reopen the app.
- [ ] Use keyboard and pointer navigation in narrow and wide windows. Check
      that sign-in, profile selection and Settings show the expected wordmark.
- [ ] With a simulated account, switch between inherited and independent add-on
      lists. Check names, order and enabled states. Check for unwanted writes
      using the [sync fixtures](gpui/native-account-sync/README.md#checks).
- [ ] Open a title from Home, select a stream, play it, seek, switch subtitles
      and audio tracks, enter and exit fullscreen, then return to Home.
- [ ] Play a local file, enter and leave picture-in-picture, then close the
      app and check that playback stops. Confirm resume behavior after restart.
- [ ] Verify the [package](installer-review.md) on a clean host. Record skipped
      steps and distinguish results from offscreen fixtures and installed builds.

The [archived checklist](archive/TESTERS_CHECKLIST.md) and
[release notes](archive/TESTERS_RELEASE_NOTES.md) describe the retired desktop client.

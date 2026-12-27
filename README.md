# Nuvio GPUI

Nuvio uses Rust and GPUI for its only desktop application. Launch it without arguments for the normal startup flow. The root Cargo workspace contains the shared Rust services.

## Build and run

The native workspace is `apps/desktop-gpui`, with its own pinned Rust toolchain and lockfile. See the [native prerequisites and player notes](apps/desktop-gpui/README.md).

```sh
cd apps/desktop-gpui
cargo build --locked
cargo run --locked
```

Local playback requires the supported libmpv runtime for your platform.

## Testing and distribution

- [Linux setup and local tests](docs/linux.md)
- [Native desktop test checklist](docs/testing.md)
- [Installer builds and verification](docs/installer-review.md)
- [Release discovery](docs/updater.md)

### Manual GitHub Actions

Open **Actions**, choose a workflow and select **Run workflow**. Pushes and pull
requests run nothing automatically. Downloads stay on the run for seven days.
These workflows do not publish releases.

| Workflow | Choices | Default |
| --- | --- | --- |
| [Build Windows](.github/workflows/windows-installer.yml) | x64 installer, standalone EXE or both | Installer on `main` |
| [Build Linux](.github/workflows/linux-native.yml) | amd64 Debian package, executable archive or both | Debian package on `main` |
| [Build macOS](.github/workflows/build-macos.yml) | Apple Silicon app ZIP, DMG or both | App ZIP on `main` |
| [Run Tests](.github/workflows/run-tests.yml) | [Select a Linux test suite](docs/testing.md#manual-test-suites) or run all five | Unit tests |

All three builds default to `profile=dist` with sign-in enabled on `main`.
Choose `release` for a faster optimized build. Turn off `account` to use only
a local profile. Linux also supports local builds on other branches.

The build workflows check the selected files. The extra `verify` option runs
window and playback checks on the fresh build. It defaults on for Linux and
macOS and off for Windows. Check the run result even if a download is available.

## Migration status

The import starts from verified upstream milestone M17, commit `ce51e1eda94bf6b13a13f87cba831d9e9dbceb82`. It is a working native application, **not a completed or independently accepted release**. Linux fixture results do not prove a Windows or macOS app launches, decodes video, or integrates correctly with a physical display. New host results must identify exactly what ran.

- [Current native status, last runnable artifacts and remaining release gates](docs/gpui/CURRENT.md)
- [GPUI migration checklist, milestone evidence and outstanding acceptance gates](GPUI_PLAN.md)
- [Feature-by-feature parity ledger](PARITY_LEDGER.md)
- [Original 0.1.44-beta visual reference](https://github.com/NuvioMedia/NuvioDesktop/releases/tag/0.1.44-beta)
- [Import scope and repository boundaries](docs/archive/MIGRATION_BASELINE.md)

See the [GPL-3.0-only license](LICENSE) and [component notices](licenses/).

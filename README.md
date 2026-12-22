# Nuvio GPUI

The native Rust + GPUI desktop migration of NuvioDesktop. The application opens its normal startup flow when launched with no arguments. The existing Tauri application is retained as a fallback and a comparison target; it is not embedded in the GPUI frontend.

## Build and run

The native workspace is `apps/desktop-gpui`, with its own pinned Rust toolchain and lockfile. Start with the [native prerequisites and player notes](apps/desktop-gpui/README.md), then:

```sh
cd apps/desktop-gpui
cargo build --locked
cargo run --locked
```

Local playback requires the supported libmpv runtime for your platform. Building the root Cargo workspace is not a substitute for building the GPUI workspace.

## Migration status

The import starts from verified upstream milestone M17, commit `ce51e1eda94bf6b13a13f87cba831d9e9dbceb82`. It is a working native application, **not a completed or independently accepted release**. Linux fixture results do not prove a Windows or macOS app launches, decodes video, or integrates correctly with a physical display. New host results must identify exactly what ran.

- [Current native status, last runnable artifacts and remaining release gates](docs/gpui/CURRENT.md)
- [GPUI migration checklist, milestone evidence and outstanding acceptance gates](GPUI_PLAN.md)
- [Feature-by-feature parity ledger](PARITY_LEDGER.md)
- [Original 0.1.44-beta visual reference](https://github.com/NuvioMedia/NuvioDesktop/releases/tag/0.1.44-beta)
- [Fallback architecture and root workspace plan](PLAN.md)
- [Import scope and repository boundaries](MIGRATION_BASELINE.md)

GPL-3.0-only; see [LICENSE](LICENSE) and the component notices included with the project.

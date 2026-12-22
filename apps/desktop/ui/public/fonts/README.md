# Optional typography

No JetBrains Sans font files are included or downloaded. If the family is lawfully installed by the user, the GPUI frontend resolves it through the system font service and the fallback can resolve it via CSS local faces. Otherwise the native GPUI frontend prefers an already installed exact Inter family, then uses the system UI font. The Tauri fallback retains its CSS/OS font selection. Inter is not downloaded or bundled. Different metrics and rasterization are expected; remeasure all affected states. JetBrains Mono is not a substitute for the reference design.

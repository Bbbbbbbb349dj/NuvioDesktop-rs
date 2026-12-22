import { appIconState, type AppIconState } from "./api";

/**
 * `AppIconRepository.state` + `AppTheme.wordmarkResource`: the selected app icon drives the
 * wordmark unless the current theme is one of the brand themes.
 */
export const branding = $state<{
  theme: string;
  selectedIcon: string;
  supported: boolean;
  loaded: boolean;
}>({
  theme: "WHITE",
  selectedIcon: "original",
  supported: false,
  loaded: false,
});

const THEME_WORDMARKS: Record<string, string> = {
  GOLD: "gold",
  JADE: "emerald",
  ROSE_GOLD: "rose_gold",
  ARCTIC_BLUE: "arctic_blue",
  GRAPHITE: "graphite",
};

let loading: Promise<void> | null = null;

export function setBrandingTheme(theme: string): void {
  branding.theme = theme;
}

export function applyAppIconState(state: AppIconState): void {
  branding.selectedIcon = state.selected;
  branding.supported = state.supported;
  branding.loaded = true;
}

export function ensureAppIconLoaded(): void {
  if (branding.loaded || loading) return;
  loading = appIconState()
    .then((state) => applyAppIconState(state))
    .catch(() => undefined)
    .finally(() => {
      loading = null;
    });
}

export function wordmarkIconKey(): string {
  return THEME_WORDMARKS[branding.theme] ?? branding.selectedIcon ?? "original";
}

export function wordmarkSrc(): string {
  // Until the reference wordmarks are cleared, use the same local default for every theme.
  return "/images/default-app-mark.png";
}

import { listen } from "@tauri-apps/api/event";

import { APP_FEATURE_POLICY } from "../appFeaturePolicy";

import {
  EVENT_USENET_STATE,
  usenetSaveEngineSettings,
  usenetSaveSources,
  usenetState,
  type UsenetConfiguration,
  type UsenetSourceConfiguration,
  type UsenetUiState,
} from "./usenetApi";

/**
 * `UsenetRepository.uiState` for the screens: the active profile's sources and the device's engine
 * settings, as the backend last stored them. Every change goes through the backend, which
 * validates and stores it; the screens never keep their own copy.
 */
let current = $state<UsenetUiState | null>(null);
let listening = false;

export const usenet = {
  get state(): UsenetUiState | null {
    return current;
  },
};

/**
 * `UsenetRepository.isSupported`: the desktop policy and the backend's answer, which also needs an
 * engine file in this build (review RUS-02). `false` until the state is loaded, so call
 * [ensureUsenetLoaded] where it is used.
 */
export function usenetSupported(): boolean {
  return APP_FEATURE_POLICY.usenetEnabled && current?.supported === true;
}

/** `UsenetRepository.ensureLoaded`: reads the state once and follows the backend's changes. */
export async function ensureUsenetLoaded(): Promise<void> {
  if (!listening) {
    listening = true;
    void listen<UsenetUiState>(EVENT_USENET_STATE, (event) => {
      current = event.payload;
    });
  }
  try {
    current = await usenetState();
  } catch (failure) {
    console.warn("usenet state failed", failure);
  }
}

/**
 * `UsenetRepository.updateSources`: applies `change` to the stored sources and saves the result.
 * Resolves to `null` when saved, else to the validation message (it names no credential).
 */
export async function updateUsenetSources(
  change: (sources: UsenetSourceConfiguration) => UsenetSourceConfiguration,
): Promise<string | null> {
  const state = current;
  if (!state || !state.loaded) return "Usenet sources are not loaded";
  try {
    current = await usenetSaveSources(change($state.snapshot(state.sources)));
    return null;
  } catch (failure) {
    return typeof failure === "string" ? failure : String(failure);
  }
}

/** `UsenetRepository.updateEngineSettings`. */
export async function updateUsenetEngine(change: (engine: UsenetConfiguration) => UsenetConfiguration): Promise<void> {
  const state = current;
  if (!state) return;
  try {
    current = await usenetSaveEngineSettings(change({ ...$state.snapshot(state.engine) }));
  } catch (failure) {
    console.warn("usenet engine settings not saved", failure);
  }
}

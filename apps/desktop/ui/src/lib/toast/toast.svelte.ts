import { localizeMessage, t } from "../i18n.svelte";

/** `NuvioToastController`: one toast at a time, replaced by the next, dismissed after its duration. */
export const toastState = $state<{ current: { id: number; message: string; durationMillis: number } | null }>({
  current: null,
});

let nextId = 0;

export function showToast(message: string, durationMillis = 2500) {
  nextId += 1;
  // Shell errors may carry `ui_text` markers (string resources the shell could not localize).
  toastState.current = { id: nextId, message: localizeMessage(message), durationMillis };
}

export function dismissToast(id?: number) {
  if (toastState.current && (id === undefined || toastState.current.id === id)) toastState.current = null;
}

/** `showAlreadyActiveProfileToast`. */
export function showAlreadyActiveProfileToast(name: string) {
  showToast(t("profile_already_active", name));
}

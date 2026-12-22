import { addonInspect, addonInstall, type AddonManifest } from "./api";
import { notifyLocalAddonsChange } from "./cloud.svelte";
import { t } from "./i18n.svelte";
import { showToast } from "./toast/toast.svelte";

/** `AppDeepLink` payload emitted by the shell (`nuvio_core::deep_link`). */
export type AppDeepLink =
  | { kind: "meta"; type: string; id: string }
  | { kind: "addonInstall"; manifestUrl: string }
  | { kind: "downloads" }
  | { kind: "party"; code: string };

/**
 * `AddonRepository.pendingTrackingConsent`: a tracking addon waiting for consent. The Addons page
 * shows the consent dialog for it, wherever the install started.
 */
export const pendingTrackingConsent = $state<{ manifest: AddonManifest | null }>({ manifest: null });

/** Errors the shell sends as i18n keys (`addon_already_installed`, `profile_primary_addons_required`). */
const KEYED_ADDON_ERRORS = new Set(["addon_already_installed", "profile_primary_addons_required"]);

/** `AddAddonResult.Error.message`, translated when the shell sent a key. */
export function addonErrorText(failure: unknown): string {
  const message = String(failure);
  return KEYED_ADDON_ERRORS.has(message) ? t(message) : message;
}

/**
 * `MainAppContent.kt:800-822`: a deep-linked install runs while Settings → Addons opens, with
 * toasts ("Checking addon", then the success message or the error) instead of the page's modal.
 * A tracking addon asks for consent on the page.
 */
export async function installAddonFromDeepLink(url: string) {
  showToast(t("addons_modal_checking_title"));
  try {
    const inspection = await addonInspect(url);
    if (inspection.tracking) {
      pendingTrackingConsent.manifest = inspection.manifest;
      return;
    }
    const installed = await addonInstall(url, true);
    notifyLocalAddonsChange();
    showToast(t("addons_modal_success_message", installed.manifest?.name ?? t("generic_addon")));
  } catch (failure) {
    showToast(addonErrorText(failure));
  }
}

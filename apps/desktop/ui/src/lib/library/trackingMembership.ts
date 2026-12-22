import { t } from "../i18n.svelte";
import { showToast } from "../toast/toast.svelte";

/**
 * The i18n keys of the library list titles that upstream builds from string resources:
 * the Nuvio library statuses (`localLibraryStatusTabs`, upstream PR #3021), the Trakt watchlist
 * (`TraktLibraryRepository.kt:447-450`, `trakt_watchlist`) and the Simkl statuses
 * (`SimklLibraryStatusDefinition.localizedTitle`, `SimklLibraryProjection.kt:41-83`). Other
 * lists carry their own names.
 */
const TRACKING_TAB_TITLE_KEYS: Readonly<Record<string, string>> = {
  "local:status:watching": "library_status_watching",
  "local:status:plantowatch": "library_status_plan_to_watch",
  "local:status:hold": "library_status_on_hold",
  "local:status:completed": "library_status_completed",
  "local:status:dropped": "library_status_dropped",
  "trakt:watchlist": "trakt_watchlist",
  "simkl:status:watching": "library_status_watching",
  "simkl:status:plantowatch": "library_status_plan_to_watch",
  "simkl:status:hold": "library_status_on_hold",
  "simkl:status:completed": "library_status_completed",
  "simkl:status:dropped": "library_status_dropped",
};

/** The i18n key of a list's title, or `null` when the list carries its own name. */
export function trackingTabTitleKey(listKey: string): string | null {
  return TRACKING_TAB_TITLE_KEYS[listKey] ?? null;
}

/** A list's displayed title: the localized resource when upstream uses one, else its name. */
export function trackingTabTitle(tab: { key: string; title: string }): string {
  const key = trackingTabTitleKey(tab.key);
  return key ? t(key) : tab.title;
}

/** `TrackingProviderId.displayName` by storage id. */
const PROVIDER_NAMES: Readonly<Record<string, string>> = {
  trakt: "Trakt",
  simkl: "Simkl",
  mdblist: "MDBList",
};

/** `TrackingMembershipResolution` that `wasRewritten` (`library_membership.rs`). */
export type MembershipResolution = {
  providerId: string;
  requestedListKey: string;
  resolvedListKey: string;
};

/** `statusTitle`: the list's title, else the last segment of its key. */
function statusTitle(listKey: string): string {
  const key = trackingTabTitleKey(listKey);
  return key ? t(key) : listKey.slice(listKey.lastIndexOf(":") + 1);
}

/**
 * `showTrackingMembershipRewriteFeedback` (`TrackingMembershipFeedback.kt:11-28`): a toast for
 * the first rewritten list, "<provider> placed this title in <resolved> instead of <requested>".
 */
export function showTrackingMembershipRewriteFeedback(rewrites: readonly MembershipResolution[] | null | undefined) {
  const rewrite = rewrites?.[0];
  if (!rewrite) return;
  const providerName =
    PROVIDER_NAMES[rewrite.providerId] ?? rewrite.providerId.charAt(0).toUpperCase() + rewrite.providerId.slice(1);
  showToast(
    t(
      "tracking_list_status_rewritten",
      providerName,
      statusTitle(rewrite.resolvedListKey),
      statusTitle(rewrite.requestedListKey),
    ),
  );
}

/** `TrackingMembershipApplyResult` of a save (`library_add`). */
export type LibraryAddResult = { rewrites: MembershipResolution[]; addedStatus: string | null };

/**
 * `showLibraryToggleFeedback` (`TrackingMembershipFeedback.kt`, upstream PR #3021): after the
 * save or removal of a title, the status it was added with, else added or removed. A rewrite
 * toast, shown by the save itself, replaces it.
 */
export function showLibraryToggleFeedback(result: LibraryAddResult | null, wasSaved: boolean) {
  if (result?.rewrites.length) return;
  if (result?.addedStatus) {
    showToast(t("library_added_to_status", statusTitle(`local:status:${result.addedStatus}`)));
    return;
  }
  showToast(t(wasSaved ? "library_removed_toast" : "library_added_toast"));
}

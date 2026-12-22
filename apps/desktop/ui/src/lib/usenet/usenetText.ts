import { localizeMessage, t } from "../i18n.svelte";
import {
  USENET_BADGE_AVAILABLE,
  USENET_BADGE_SEASON_PACK,
  USENET_BADGE_UNAVAILABLE,
  type UsenetFallbackFailure,
  type UsenetFallbackReason,
  type UsenetProviderTestResult,
} from "./usenetApi";

const SIBLING_BADGE = /^E(\d+) (FAILED|PLAYED)$/;

/**
 * `usenetBadgeText`: the text a label badge is shown with. Built-in Usenet badges keep their
 * English names, which tell them apart, and are shown translated; any other badge by its name.
 */
export function usenetBadgeText(name: string): string {
  switch (name) {
    case USENET_BADGE_UNAVAILABLE:
      return t("usenet_badge_unavailable");
    case USENET_BADGE_AVAILABLE:
      return t("usenet_badge_available");
    case USENET_BADGE_SEASON_PACK:
      return t("usenet_badge_season_pack");
  }
  const sibling = SIBLING_BADGE.exec(name);
  if (!sibling) return name;
  return t(sibling[2] === "FAILED" ? "usenet_badge_episode_failed" : "usenet_badge_episode_played", sibling[1]);
}

/**
 * A stream's text as shown: built-in Usenet results carry their translated wording (whole-season
 * sizes, indexer failures) as `ui_text` markers; any other text is shown as it is.
 */
export function shownStreamText(text: string): string {
  return text.includes("\u0002") ? localizeMessage(text) : text;
}

/** `failureExplanation`: plain advice for an engine failure kind; `null` for other failures. */
function failureExplanation(kind: string | null | undefined): string | null {
  switch (kind) {
    case "missing-article":
    case "hole-limit":
      return "usenet_error_missing_parts";
    case "invalid-article":
      return "usenet_error_damaged_parts";
    case "provider-authentication":
      return "usenet_error_provider_login";
    case "provider-quota":
      return "usenet_error_provider_quota";
    case "blank-content":
      return "usenet_error_empty_release";
    default:
      return null;
  }
}

/** `UsenetPlayback.failureMessage`: what to tell the user about a failed open. */
export function usenetFailureMessage(error: unknown): string {
  const failure = typeof error === "object" && error !== null ? (error as { failure?: string | null }).failure : null;
  const explanation = failureExplanation(failure);
  if (explanation) return t(explanation);
  if (typeof error === "object" && error !== null && (error as { exhausted?: boolean }).exhausted) {
    return usenetExhaustedMessage(error as UsenetFallbackFailure);
  }
  const message =
    typeof error === "object" && error !== null && "message" in error
      ? String((error as { message: unknown }).message)
      : String(error);
  // The shell's own wording (time budget, timeout) arrives as `ui_text` markers.
  return t("usenet_failed", shownStreamText(message));
}

/**
 * `UsenetPlayback.exhaustedMessage`: no release of the fallback opened; says so, with why the last
 * one failed.
 */
export function usenetExhaustedMessage(failure: UsenetFallbackFailure): string {
  const last = failure.lastFailure
    ? usenetFailureMessage(failure.lastFailure)
    : failure.budgetExhausted
      ? t("usenet_preparation_budget_exhausted")
      : null;
  return [t("usenet_fallback_exhausted"), last].filter((part): part is string => part !== null).join("\n");
}

/** `UsenetPlayback.nextReleaseMessage`: "Articles missing. Trying next release (attempt 2)…". */
export function usenetNextReleaseMessage(attempt: number, reason: UsenetFallbackReason | null): string {
  const text = reason?.key ? t(reason.key) : reason?.text ? shownStreamText(reason.text) : "";
  return text.trim()
    ? t("usenet_trying_next_reason", text.replace(/[. ]+$/, ""), String(attempt))
    : t("usenet_trying_next", String(attempt));
}

/** `providerTestMessage`: what a provider test, or a tuning run that could not connect, found. */
export function providerTestMessage(result: UsenetProviderTestResult, anonymous: boolean): string {
  switch (result) {
    case "SUCCESS":
      return t(anonymous ? "usenet_provider_test_connected" : "usenet_provider_test_success");
    case "UNREACHABLE":
      return t("usenet_provider_test_unreachable");
    case "TLS":
      return t("usenet_provider_test_tls");
    case "AUTH":
      return t("usenet_provider_test_auth");
    case "REFUSED":
      return t("usenet_provider_test_refused");
    case "PRIVATE_NETWORK":
      return t("usenet_provider_test_private");
    case "INVALID":
      return t("usenet_provider_invalid");
  }
}

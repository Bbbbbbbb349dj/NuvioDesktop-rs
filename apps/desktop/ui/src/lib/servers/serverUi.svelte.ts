import {
  serversList,
  type ServerConnectionView,
  type ServerFailure,
  type ServerProviderInfo,
} from "../api";
import { t } from "../i18n.svelte";

// `MediaServerSelection` (`MediaServerSettingsPage.kt`) plus the slice of `ServerRepository.uiState`
// the settings pages read.
export const serverUi = $state<{
  connectionId: string | null;
  providers: ServerProviderInfo[];
  connections: ServerConnectionView[];
  failures: Record<string, ServerFailure>;
  loaded: boolean;
}>({ connectionId: null, providers: [], connections: [], failures: {}, loaded: false });

export async function loadServers(): Promise<void> {
  try {
    const res = await serversList();
    serverUi.providers = res.providers;
    serverUi.connections = res.connections;
    serverUi.failures = res.failures ?? {};
  } catch (failure) {
    console.warn("servers list failed", failure);
  } finally {
    serverUi.loaded = true;
  }
}

export function replaceConnection(
  updated: ServerConnectionView,
  clearFailure = false,
): void {
  const index = serverUi.connections.findIndex((c) => c.id === updated.id);
  if (index >= 0) serverUi.connections[index] = updated;
  else serverUi.connections = [...serverUi.connections, updated];
  if (clearFailure && serverUi.failures[updated.id]) {
    const failures = { ...serverUi.failures };
    delete failures[updated.id];
    serverUi.failures = failures;
  }
}

/** `ServerConnection.identity()`: `servers_signed_in_as`. */
export function identity(connection: ServerConnectionView): string {
  return t(
    "servers_signed_in_as",
    connection.providerName || connection.providerId,
    connection.userName,
  );
}

/** `ServerConnection.status(failure)` (`MediaServerSettingsPage.kt:295-303`). */
export function status(
  connection: ServerConnectionView,
  failure?: ServerFailure | null,
): { text: string; colorVar: string } | null {
  if (!connection.enabled) return { text: t("servers_status_disabled"), colorVar: "--nuvio-text-muted" };
  if (failure === "AUTH_REQUIRED") {
    return { text: t("servers_status_auth"), colorVar: "--nuvio-danger" };
  }
  if (failure === "UNREACHABLE") {
    return { text: t("servers_status_unreachable"), colorVar: "--nuvio-warning" };
  }
  return null;
}

/** `ServerProvider.logo()`. */
export function providerLogo(providerId: string): string | null {
  switch (providerId) {
    case "jellyfin":
      return "/images/jellyfin_logo.png";
    case "emby":
      return "/images/emby_logo.svg";
    case "plex":
      return "/images/plex_logo.svg";
    case "silo":
      return "/images/silo_logo.svg";
    default:
      return null;
  }
}

/** `ServerProvider.addDescription()`. */
export function addDescription(provider: ServerProviderInfo): string {
  switch (provider.id) {
    case "plex":
      return t("plex_add_description");
    case "silo":
      return t("silo_add_description");
    default:
      return t("servers_add_description", provider.displayName);
  }
}

const SERVER_FAILURE_CODES: ServerFailure[] = [
  "AUTH_REQUIRED",
  "UNREACHABLE",
  "NOT_FOUND",
  "INCOMPLETE",
  "FORBIDDEN",
  "UNSUPPORTED",
  "REMOTE_PLAYBACK_BLOCKED",
  "FAILED",
];

function failureFromError(error: unknown): ServerFailure | null {
  const text = String(error);
  const exact = SERVER_FAILURE_CODES.find((code) => code === text);
  if (exact) return exact;
  const normalized = text.toLowerCase();
  if (
    normalized.includes("authrequired") ||
    normalized.startsWith("authentication failed") ||
    normalized.startsWith("http 401")
  ) {
    return "AUTH_REQUIRED";
  }
  if (
    normalized.includes("notfound") ||
    normalized.startsWith("invalid server address") ||
    normalized.startsWith("http 404")
  ) {
    return "NOT_FOUND";
  }
  if (
    normalized.includes("unreachable") ||
    normalized.startsWith("network error") ||
    /^http 5\d\d/.test(normalized)
  ) {
    return "UNREACHABLE";
  }
  if (normalized.includes("unsupported")) return "UNSUPPORTED";
  if (normalized.includes("forbidden") || normalized.startsWith("http 403")) return "FORBIDDEN";
  if (
    normalized.includes("remoteplaybackblocked") ||
    normalized.includes("remote_playback_blocked")
  ) {
    return "REMOTE_PLAYBACK_BLOCKED";
  }
  if (normalized.includes("incomplete")) return "INCOMPLETE";
  return null;
}

/** `ServerFailure.signInMessage(provider)` (`ServerSignInSheet.kt:271-280`). */
export function signInMessage(error: unknown, provider: ServerProviderInfo): string {
  switch (failureFromError(error)) {
    case "AUTH_REQUIRED":
      return t("servers_error_auth");
    case "NOT_FOUND":
      return t("servers_error_address");
    case "UNREACHABLE":
      return t("servers_error_unreachable");
    case "UNSUPPORTED":
      return t(
        "servers_error_unsupported",
        provider.displayName,
        provider.minimumVersion,
      );
    case "FORBIDDEN":
      return t("servers_error_forbidden");
    case "REMOTE_PLAYBACK_BLOCKED":
      return t("servers_failure_remote_playback");
    default:
      return t("servers_error_failed");
  }
}

/** `ServerFailure.message()` (`ServerMessages.kt`). */
export function failureMessage(failure: ServerFailure | null | undefined): string {
  switch (failure) {
    case "AUTH_REQUIRED":
      return t("servers_failure_auth");
    case "UNREACHABLE":
      return t("servers_failure_unreachable");
    case "NOT_FOUND":
      return t("servers_failure_not_found");
    case "INCOMPLETE":
      return t("servers_failure_incomplete");
    case "FORBIDDEN":
      return t("servers_error_forbidden");
    case "UNSUPPORTED":
      return t("servers_failure_unsupported");
    case "REMOTE_PLAYBACK_BLOCKED":
      return t("servers_failure_remote_playback");
    default:
      return t("servers_error_failed");
  }
}

/** A rejected command's `ServerFailure`, or `FAILED` (`Throwable.serverFailure()`). */
export function asFailure(error: unknown): ServerFailure {
  return SERVER_FAILURE_CODES.find((f) => f === error) ?? "FAILED";
}

export function isCancelledFailure(error: unknown): boolean {
  return String(error) === "CANCELLED";
}

function knownFailure(error: unknown): ServerFailure | null {
  const text = String(error);
  return SERVER_FAILURE_CODES.find((failure) => failure === text) ?? null;
}

/** `Throwable.serverMessage()`: null for a non-server error or cancellation. */
export function serverFailureText(error: unknown): string | null {
  if (isCancelledFailure(error)) return null;
  const failure = knownFailure(error);
  return failure ? failureMessage(failure) : null;
}

/** `Throwable.serverDownloadMessage()`: failure message; cancellation is silent. */
export function serverDownloadFailureText(error: unknown): string | null {
  if (isCancelledFailure(error)) return null;
  return failureMessage(asFailure(error));
}

/** `Throwable.serverPlaybackMessage()`: FAILED uses the playback-specific message. */
export function serverPlaybackFailureText(error: unknown): string | null {
  if (isCancelledFailure(error)) return null;
  const failure = knownFailure(error);
  if (!failure) return null;
  return failure === "FAILED" ? t("servers_playback_failed") : failureMessage(failure);
}

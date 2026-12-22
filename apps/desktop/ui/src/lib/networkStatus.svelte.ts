import { invoke } from "@tauri-apps/api/core";
import { t } from "./i18n.svelte";

/**
 * `NetworkStatusRepository` / `NetworkCondition` (`NetworkStatusRepository.kt`). This port has no
 * Nuvio account servers, so a probe only tells `Online` from `NoInternet`; `ServersUnreachable`
 * is kept for the copy but never produced.
 */
export type NetworkCondition = "Unknown" | "Checking" | "Online" | "NoInternet" | "ServersUnreachable";

const FOREGROUND_REFRESH_DELAY_MS = 6_000;
const FOREGROUND_FAILURE_CONFIRM_DELAY_MS = 2_000;

const status = $state<{ condition: NetworkCondition }>({ condition: "Unknown" });

let started = false;
let probeInFlight = false;
let pendingProbeAfterCurrent = false;
let pendingProbeConfirmFailures = false;
let foregroundRefreshTimer: ReturnType<typeof setTimeout> | null = null;

export const networkStatus = {
  get condition(): NetworkCondition {
    return status.condition;
  },
  get isOfflineLike(): boolean {
    return isOfflineLike(status.condition);
  },
};

function isOfflineLike(condition: NetworkCondition): boolean {
  return condition === "NoInternet" || condition === "ServersUnreachable";
}

export function ensureNetworkStatusStarted() {
  if (started) return;
  started = true;
  requestNetworkRefresh(true);
}

/** Called when the window comes back to the foreground. */
export function requestForegroundNetworkRefresh() {
  ensureNetworkStatusStarted();
  if (foregroundRefreshTimer !== null) clearTimeout(foregroundRefreshTimer);
  foregroundRefreshTimer = setTimeout(() => {
    foregroundRefreshTimer = null;
    requestNetworkRefresh(true, true);
  }, FOREGROUND_REFRESH_DELAY_MS);
}

export function requestNetworkRefresh(force = false, confirmFailures = false) {
  started = true;
  if (probeInFlight) {
    if (force) {
      pendingProbeAfterCurrent = true;
      pendingProbeConfirmFailures = pendingProbeConfirmFailures || confirmFailures;
    }
    return;
  }
  void (async () => {
    let nextConfirmFailures = confirmFailures;
    do {
      const runConfirmFailures = nextConfirmFailures || pendingProbeConfirmFailures;
      nextConfirmFailures = false;
      pendingProbeAfterCurrent = false;
      pendingProbeConfirmFailures = false;
      probeInFlight = true;
      await runProbe(runConfirmFailures);
      probeInFlight = false;
    } while (pendingProbeAfterCurrent);
  })();
}

async function runProbe(confirmFailures: boolean) {
  if (status.condition === "Unknown") status.condition = "Checking";
  const previousCondition = status.condition;
  let nextCondition = await probeCondition();
  if (confirmFailures && previousCondition === "Online" && isOfflineLike(nextCondition)) {
    await new Promise((resolve) => setTimeout(resolve, FOREGROUND_FAILURE_CONFIRM_DELAY_MS));
    nextCondition = await probeCondition();
  }
  status.condition = nextCondition;
}

async function probeCondition(): Promise<NetworkCondition> {
  try {
    return await invoke<NetworkCondition>("network_probe");
  } catch {
    return "NoInternet";
  }
}

/** `NetworkCondition.titleForEmptyState`. */
export function titleForEmptyState(condition: NetworkCondition): string {
  if (condition === "ServersUnreachable") return t("network_cannot_reach_servers");
  if (condition === "NoInternet") return t("network_no_internet_connection");
  return t("network_connection_issue");
}

/** `NetworkCondition.messageForEmptyState`. */
export function messageForEmptyState(condition: NetworkCondition): string {
  if (condition === "ServersUnreachable") {
    return t("details_servers_unreachable");
  }
  if (condition === "NoInternet") return t("details_check_connection");
  return t("network_please_check_connection");
}

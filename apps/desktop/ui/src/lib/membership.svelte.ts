import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  EVENT_MEMBERSHIP_ACCESS,
  EVENT_MEMBERSHIP_ACCESS_VERIFIED,
  EVENT_MEMBERSHIP_OVERVIEW,
  membershipAccessGet,
  membershipAccessRefresh,
  membershipOverviewGet,
  membershipOverviewRefresh,
  type CosmeticEntitlement,
  type MemberAccess,
  type MembershipOverviewState,
} from "./api";

const EMPTY_ACCESS: MemberAccess = { tier: null, entitlements: [] };

const INITIAL_OVERVIEW_STATE: MembershipOverviewState = {
  overview: null,
  isLoading: true,
  isRefreshing: false,
  errorMessage: null,
};

export const membership = $state<{
  access: MemberAccess;
  verifiedAccess: MemberAccess | null;
  overviewState: MembershipOverviewState;
  loaded: boolean;
}>({
  access: EMPTY_ACCESS,
  verifiedAccess: null,
  overviewState: INITIAL_OVERVIEW_STATE,
  loaded: false,
});

let started = false;
let unlistenAccess: UnlistenFn | null = null;
let unlistenVerifiedAccess: UnlistenFn | null = null;
let unlistenOverview: UnlistenFn | null = null;

export function hasEntitlement(entitlement: CosmeticEntitlement): boolean {
  return membership.access.entitlements.includes(entitlement);
}

export function ensureMembershipStarted(): void {
  if (started) return;
  started = true;
  void listen<MemberAccess>(EVENT_MEMBERSHIP_ACCESS, (event) => {
    membership.access = event.payload ?? EMPTY_ACCESS;
  }).then((fn) => {
    unlistenAccess = fn;
  });
  void listen<MemberAccess>(EVENT_MEMBERSHIP_ACCESS_VERIFIED, (event) => {
    membership.verifiedAccess = event.payload ?? EMPTY_ACCESS;
  }).then((fn) => {
    unlistenVerifiedAccess = fn;
  });
  void listen<MembershipOverviewState>(EVENT_MEMBERSHIP_OVERVIEW, (event) => {
    if (event.payload) {
      membership.overviewState = event.payload;
    }
  }).then((fn) => {
    unlistenOverview = fn;
  });
  void loadMembershipAccess();
}

export async function loadMembershipAccess(): Promise<MemberAccess> {
  try {
    const access = await membershipAccessGet();
    membership.access = access;
    membership.loaded = true;
    return access;
  } catch {
    return membership.access;
  }
}

export async function refreshMembershipAccess(): Promise<MemberAccess> {
  try {
    const access = await membershipAccessRefresh();
    membership.access = access;
    membership.loaded = true;
    return access;
  } catch {
    return membership.access;
  }
}

export async function loadMembershipOverview(): Promise<void> {
  const prev = membership.overviewState.overview;
  membership.overviewState = {
    overview: prev,
    isLoading: prev == null,
    isRefreshing: prev != null,
    errorMessage: null,
  };
  try {
    membership.overviewState = await membershipOverviewGet();
  } catch (err) {
    membership.overviewState = {
      overview: prev,
      isLoading: false,
      isRefreshing: false,
      errorMessage: err instanceof Error ? err.message : String(err),
    };
  }
}

export async function refreshMembershipOverview(): Promise<void> {
  const prev = membership.overviewState.overview;
  membership.overviewState = {
    overview: prev,
    isLoading: false,
    isRefreshing: true,
    errorMessage: null,
  };
  try {
    membership.overviewState = await membershipOverviewRefresh();
  } catch (err) {
    membership.overviewState = {
      overview: prev,
      isLoading: false,
      isRefreshing: false,
      errorMessage: err instanceof Error ? err.message : String(err),
    };
  }
}

export function stopMembershipListeners(): void {
  unlistenAccess?.();
  unlistenVerifiedAccess?.();
  unlistenOverview?.();
  unlistenAccess = null;
  unlistenVerifiedAccess = null;
  unlistenOverview = null;
  started = false;
}

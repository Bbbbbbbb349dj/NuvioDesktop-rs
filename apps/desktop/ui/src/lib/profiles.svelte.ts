import { invoke } from "@tauri-apps/api/core";
import { session } from "./session.svelte";
import { localizeMessage, t } from "./i18n.svelte";

/** Mirrors `nuvio_sync::NuvioProfile` (`ProfileModels.kt`). */
export interface NuvioProfile {
  id: string;
  user_id: string;
  profile_index: number;
  name: string;
  avatar_color_hex: string;
  avatar_id: string | null;
  avatar_url: string | null;
  profile_background_id: string | null;
  profile_background_url: string | null;
  uses_primary_addons: boolean;
  uses_primary_plugins: boolean;
  pin_enabled: boolean;
  pin_locked_until: string | null;
  created_at: string;
  updated_at: string;
}

/** Mirrors `nuvio_sync::ProfileState`. */
export interface ProfileState {
  profiles: NuvioProfile[];
  activeProfile: NuvioProfile | null;
  isLoaded: boolean;
  hasEverSelectedProfile: boolean;
  rememberLastProfileEnabled: boolean;
  activeProfileIndex: number;
}

/** Mirrors `nuvio_sync::Avatar`: a catalog avatar with its image URL resolved. */
export interface Avatar {
  id: string;
  displayName: string;
  category: string;
  bgColor: string | null;
  imageUrl: string | null;
}

export interface PinVerifyResult {
  unlocked: boolean;
  retry_after_seconds: number;
  message: string | null;
}

export interface ProfileDraft {
  profileIndex: number | null;
  name: string;
  avatarColorHex: string;
  avatarId: string | null;
  avatarUrl: string | null;
  profileBackgroundId: string | null;
  profileBackgroundUrl: string | null;
  usesPrimaryAddons: boolean;
}

export const MAX_PROFILES = 6;

/** `PROFILE_COLORS`. */
export const PROFILE_COLORS = [
  "#1E88E5", "#E53935", "#43A047", "#FB8C00",
  "#8E24AA", "#00ACC1", "#F4511E", "#3949AB",
  "#C0CA33", "#D81B60", "#00897B", "#5E35B1",
  "#7CB342", "#039BE5", "#FFB300", "#6D4C41",
];

export const profileStore = $state<{
  state: ProfileState | null;
  avatars: Avatar[];
  /** Bumped by "Switch Profile" (`AppGateController.requestProfileSelection`). */
  selectionRequests: number;
  /** A profile picked in the sidebar stack or the floating switcher (`onProfileSelected`). */
  switchRequest: { id: number; profile: NuvioProfile } | null;
}>({ state: null, avatars: [], selectionRequests: 0, switchRequest: null });

export function requestProfileSelection() {
  profileStore.selectionRequests += 1;
}

/** `MainAppContent.onProfileSelected`: switch straight to `profile` behind the launch screen. */
export function requestProfileSwitch(profile: NuvioProfile) {
  profileStore.switchRequest = { id: (profileStore.switchRequest?.id ?? 0) + 1, profile };
}

/** `parseHexColor`: `#RRGGBB` / `#AARRGGBB` as a CSS colour, `#1E88E5` otherwise. */
export function parseHexColor(hex: string | null | undefined): string {
  const cleaned = (hex ?? "").replace(/^#/, "");
  if (/^[0-9a-fA-F]{6}$/.test(cleaned)) return `#${cleaned}`;
  if (/^[0-9a-fA-F]{8}$/.test(cleaned)) return `#${cleaned.slice(2)}${cleaned.slice(0, 2)}`;
  return "#1E88E5";
}

/** A CSS colour at `alpha` (`Color.copy(alpha = …)`). */
export function withAlpha(color: string, alpha: number): string {
  return `color-mix(in srgb, ${color} ${Math.round(alpha * 1000) / 10}%, transparent)`;
}

/** `normalizedAvatarUrl` / `isValidAvatarUrl`. */
export function normalizedAvatarUrl(url: string | null | undefined): string | null {
  const value = (url ?? "").trim();
  return value.length <= 2048 && !/\s/.test(value) && /^https?:\/\//.test(value) ? value : null;
}

export function avatarFor(profile: NuvioProfile, avatars: Avatar[]): Avatar | null {
  return profile.avatar_id ? (avatars.find((avatar) => avatar.id === profile.avatar_id) ?? null) : null;
}

/** `profileAvatarImageUrl`. */
export function profileAvatarImageUrl(profile: NuvioProfile, avatar: Avatar | null): string | null {
  return normalizedAvatarUrl(profile.avatar_url) ?? avatar?.imageUrl ?? null;
}

/** `profile_label_number`. */
export function profileLabel(profile: NuvioProfile): string {
  return profile.name.trim()
    ? profile.name
    : t("profile_label_number", profile.profile_index);
}

function apply(state: ProfileState): ProfileState {
  profileStore.state = state;
  return state;
}

export const loadProfiles = async () => apply(await invoke<ProfileState>("profiles_state"));
export const pullProfiles = async () => apply(await invoke<ProfileState>("profiles_pull"));
export const switchProfile = async (index: number) =>
  apply(await invoke<ProfileState>("profiles_switch", { index }));
export const saveProfile = async (draft: ProfileDraft) =>
  apply(await invoke<ProfileState>("profiles_save", { draft }));
export type ProfileCreationResult = "Created" | "Failed" | "LimitReached" | "SignInRequired";
export const createProfile = async (draft: ProfileDraft): Promise<ProfileCreationResult> => {
  const response = await invoke<{ result: ProfileCreationResult; state: ProfileState | null }>(
    "profiles_create",
    { draft },
  );
  if (response.state) apply(response.state);
  return response.result;
};
export const deleteProfile = async (index: number) => {
  const state = apply(await invoke<ProfileState>("profiles_delete", { index }));
  if (session.profile === index) session.profile = state.activeProfileIndex;
  return state;
};
export const setRememberLastProfile = async (enabled: boolean) =>
  apply(await invoke<ProfileState>("profiles_remember_last", { enabled }));

/** The shell's PIN messages are `ui_text` markers of the `pin_*` / `profile_pin_*` resources. */
const localizedPinResult = (result: PinVerifyResult): PinVerifyResult =>
  result.message ? { ...result, message: localizeMessage(result.message) } : result;

export const verifyPin = async (index: number, pin: string) =>
  localizedPinResult(await invoke<PinVerifyResult>("profiles_verify_pin", { index, pin }));
export const setPin = async (index: number, pin: string, current: string | null) => {
  const result = localizedPinResult(await invoke<PinVerifyResult>("profiles_set_pin", { index, pin, current }));
  if (result.unlocked) await loadProfiles();
  return result;
};
export const clearPin = async (index: number, current: string | null) => {
  const result = localizedPinResult(await invoke<PinVerifyResult>("profiles_clear_pin", { index, current }));
  if (result.unlocked) await loadProfiles();
  return result;
};

/** `AvatarRepository.refreshAvatars`. Failures keep the cached catalog. */
export async function refreshAvatars(force = false) {
  try {
    profileStore.avatars = await invoke<Avatar[]>("profiles_avatars", { force });
  } catch {
    /* keep the current catalog */
  }
}

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { t } from "./i18n.svelte";
import { showToast } from "./toast/toast.svelte";

/** Mirror of `nuvio_party::PartyMedia` (wire field names; server contract). */
export interface PartyMedia {
  type: string;
  meta_id: string;
  meta_type: string;
  video_id?: string | null;
  season?: number | null;
  episode?: number | null;
  title: string;
  episode_title?: string | null;
  description?: string | null;
  poster?: string | null;
  background?: string | null;
  logo?: string | null;
  source?: unknown;
}

export interface PartyMemberView {
  id: string;
  displayName: string;
  avatarUrl: string | null;
  avatarColor: string | null;
}

export interface PartyPresenceView {
  memberId: string;
  status: string;
  mediaKey: string | null;
  behindMs: number | null;
}

export interface PartyPartyView {
  id: string;
  code: string;
  memberId: string;
  hostMemberId: string | null;
  members: PartyMemberView[];
  presence: Record<string, PartyPresenceView>;
  media: PartyMedia;
  mediaKey: string;
  maxMembers: number;
  connected: boolean;
  hostOnly: boolean;
  sharing: boolean;
  isHost: boolean;
  canControl: boolean;
}

export interface PartyChatMessageView {
  key: string;
  id: number | null;
  memberId: string;
  name: string;
  avatarUrl: string | null;
  avatarColor: string | null;
  body: string;
  sentAt: number;
  mine: boolean;
  clientId: string | null;
  status: "sent" | "sending" | "failed";
  startsGroup: boolean;
  endsGroup: boolean;
  showTime: boolean;
}

export interface PartyChatView {
  ready: boolean;
  unread: number;
  draft: string;
  messages: PartyChatMessageView[];
}

export interface PartyCompanionLinkView {
  partyId: string;
  memberId: string;
  members: PartyMemberView[];
  media: PartyMedia;
  connected: boolean;
  reconnecting: boolean;
}

export interface PartyCompanionView {
  link: PartyCompanionLinkView | null;
  error: "seat_left" | "ended" | null;
}

export interface PartyProfileView {
  profileIndex: number | null;
  displayName: string;
  avatarUrl: string | null;
  avatarId: string | null;
  avatarColor: string | null;
}

export interface PartyStateView {
  configured: boolean;
  serverSupported: boolean;
  enabled: boolean | null;
  available: boolean;
  canUse: boolean;
  signedInNonAnonymous: boolean;
  customServer: boolean;
  busy: boolean;
  party: PartyPartyView | null;
  playback: Record<string, unknown> | null;
  sharedStream: Record<string, unknown> | null;
  chat: PartyChatView;
  chatOpen: boolean;
  companion: PartyCompanionView;
  profile: PartyProfileView | null;
}

export interface PartyCommandResponse {
  error: string | null;
  state: PartyStateView;
}

export interface PartyPreviewView {
  media: PartyMedia | null;
  host: PartyMemberView | null;
  members: number;
  maxMembers: number;
  error: string | null;
}

export interface PartyEventView {
  kind: string;
  memberName: string | null;
  hostOnly: boolean | null;
  mediaTitle: string | null;
}

export interface PartyNoticeView {
  name: string;
  action: "paused" | "resumed" | "seeked" | "speed";
  positionMs: number;
  rate: number;
}

export const partyStore = $state<{ state: PartyStateView | null; started: boolean }>({
  state: null,
  started: false,
});

/** Bumped when the player overlay asks the main UI to open the party media screen. */
export const partyWatchRequest = $state({ token: 0 });

/** Labels injected into the player overlay party panel (`PlayerControlPartyState.labels`). */
export function partyControlLabels(): Record<string, string> {
  return {
    title: t("party_title"),
    close: t("action_close"),
    cancel: t("action_cancel"),
    startTitle: t("party_start_title"),
    startDescription: t("party_start_description"),
    startAction: t("party_start_action"),
    experimental: t("party_experimental"),
    codeLabel: t("party_code_label"),
    copyInvite: t("party_copy_invite"),
    reconnecting: t("party_reconnecting"),
    host: t("party_host"),
    openSeat: t("party_open_seat"),
    remove: t("action_remove"),
    removeMessage: t("party_remove_message"),
    hostOnlyTitle: t("party_host_only_title"),
    hostOnlyDescription: t("party_host_only_description"),
    hostOnlyNote: t("party_host_only_note"),
    shareTitle: t("party_share_title"),
    shareDescription: t("party_share_description"),
    watchWithParty: t("party_watch_with_party"),
    switchTitle: t("party_switch_title"),
    switchConfirm: t("party_switch_confirm"),
    catchUp: t("party_catch_up"),
    leave: t("party_leave"),
    end: t("party_end"),
    endTitle: t("party_end_title"),
    endMessage: t("party_end_message"),
    tabParty: t("party_tab_party"),
    tabChat: t("party_tab_chat"),
    chatEmptyTitle: t("party_chat_empty_title"),
    chatEmptyMessage: t("party_chat_empty_message"),
    chatPlaceholder: t("party_chat_placeholder"),
    chatSend: t("party_chat_send"),
    chatNotSent: t("party_chat_not_sent"),
    chatNewMessages: t("party_chat_new_messages"),
    unavailable: t("party_unavailable"),
    signInRequired: t("party_sign_in_required"),
    errorNotFound: t("party_error_not_found"),
    errorFull: t("party_error_full"),
    errorRemoved: t("party_error_removed"),
    errorEnded: t("party_error_ended"),
    errorRateLimited: t("party_error_rate_limited"),
    errorNetwork: t("party_error_network"),
    memberJoined: t("party_member_joined"),
    memberLeft: t("party_member_left"),
    removed: t("party_removed"),
    ended: t("party_ended"),
    mediaChanged: t("party_media_changed"),
    controlHostOnly: t("party_control_host_only"),
    controlEveryone: t("party_control_everyone"),
    caughtUp: t("party_caught_up"),
    actionPaused: t("party_action_paused"),
    actionResumed: t("party_action_resumed"),
    actionSeeked: t("party_action_seeked"),
    actionSpeed: t("party_action_speed"),
    statusReady: t("party_status_ready"),
    statusBuffering: t("party_status_buffering"),
    statusLoading: t("party_status_loading"),
    statusChoosing: t("party_status_choosing"),
    statusElsewhere: t("party_status_elsewhere"),
    statusOffline: t("party_status_offline"),
    behind: t("party_behind"),
    behindTitle: t("party_behind_title"),
    waiting: t("party_waiting"),
    waitingFor: t("party_waiting_for"),
    pausedForYou: t("party_paused_for_you"),
    nowWatching: t("party_now_watching"),
    switch: t("party_switch"),
    switchMessage: t("party_switch_message"),
    shareUnavailable: t("party_share_unavailable"),
    seats: t("party_seats"),
    removeTitle: t("party_remove_title"),
    episodeFormat: t("party_episode_format"),
    you: t("party_you"),
    hostedBy: t("party_hosted_by"),
    sharedBy: t("party_shared_by"),
    source: t("party_source"),
  };
}

export async function syncPartyControlsLabels(): Promise<void> {
  try {
    const state = await invoke<PartyStateView>("party_set_controls_labels", {
      labels: partyControlLabels(),
    });
    applyState(state);
  } catch (failure) {
    console.warn("party labels sync failed", failure);
  }
}

/** The host-shared stream, when its media key matches the active party media. */
export function partySharedStream(): { stream: Record<string, unknown>; label: string } | null {
  const view = partyStore.state;
  const shared = view?.sharedStream;
  if (!view?.party || !shared) return null;
  if (shared.media_key !== view.party.mediaKey) return null;
  const host = view.party.members.find((member) => member.id === view.party?.hostMemberId);
  const label = host
    ? t("party_shared_by", host.displayName)
    : t("party_source");
  const headers =
    shared.headers && typeof shared.headers === "object"
      ? (shared.headers as Record<string, string>)
      : {};
  const stream: Record<string, unknown> = {
    name: shared.name ?? shared.filename ?? t("party_source"),
    title: null,
    description: shared.description ?? null,
    url: shared.url ?? null,
    infoHash: shared.info_hash ?? null,
    fileIdx: shared.file_idx ?? null,
    externalUrl: null,
    ytId: null,
    sources: [],
    sourceName: null,
    addonName: shared.addon_name ?? "",
    addonId: shared.addon_id ?? "",
    addonLogo: shared.addon_logo ?? null,
    streamType: shared.stream_type ?? null,
    behaviorHints: {
      bingeGroup: shared.binge_group ?? null,
      notWebReady: false,
      videoHash: null,
      videoSize: shared.video_size ?? null,
      filename: shared.filename ?? null,
      proxyHeaders: { request: headers },
      clearKeys: shared.clear_keys ?? null,
    },
    externalSubtitles: [],
    badges: Array.isArray(shared.badges) ? shared.badges : [],
    nzbUrl: null,
    debridResolved: false,
    serverTarget: null,
  };
  return { stream, label };
}

let listeners: UnlistenFn[] = [];
let startPromise: Promise<void> | null = null;

function applyState(state: PartyStateView) {
  partyStore.state = state;
}

/** `formatPlaybackTime`: `mm:ss` or `h:mm:ss`. */
export function formatPlaybackTime(positionMs: number): string {
  const totalSeconds = Math.max(0, Math.trunc(positionMs / 1000));
  const seconds = totalSeconds % 60;
  const minutes = Math.trunc(totalSeconds / 60) % 60;
  const hours = Math.trunc(totalSeconds / 3600);
  const pad = (value: number) => String(value).padStart(2, "0");
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${pad(minutes)}:${pad(seconds)}`;
}

export function formatLocalTime(epochMs: number): string {
  return new Date(epochMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

export function partyErrorMessage(code: string | null | undefined): string | null {
  switch (code) {
    case "party_not_found":
      return t("party_error_not_found");
    case "party_full":
      return t("party_error_full");
    case "removed":
    case "not_member":
      return t("party_error_removed");
    case "party_ended":
      return t("party_error_ended");
    case "rate_limited":
      return t("party_error_rate_limited");
    case "sign_in_required":
      return t("party_sign_in_required");
    case "unavailable":
      return t("party_unavailable");
    case "network":
      return t("party_error_network");
    case "profile_required":
      return t("party_sign_in_required");
    case "party_active":
      return t("party_unavailable");
    default:
      return code ? t("party_error_network") : null;
  }
}

export function partyMediaEpisodeLabel(media: PartyMedia): string | null {
  if (media.season == null || media.episode == null) return null;
  const label = t("party_episode_format", media.season, media.episode);
  const episodeTitle = media.episode_title?.trim();
  return episodeTitle ? `${label} · ${episodeTitle}` : label;
}

export function partyMediaDisplayTitle(media: PartyMedia): string {
  if (media.season == null || media.episode == null) return media.title;
  const label = t("party_episode_format", media.season, media.episode);
  return media.title.trim() ? `${media.title} · ${label}` : label;
}

export function partyInitial(name: string): string {
  return name.trim().slice(0, 1).toUpperCase();
}

export function partyMediaKey(media: PartyMedia): string {
  return [
    (media.meta_type ?? "").toLowerCase(),
    media.meta_id ?? "",
    media.season == null ? "" : String(media.season),
    media.episode == null ? "" : String(media.episode),
  ].join("|");
}

/** Where the party is in `media` now, by the party's clock; null before it has a position. */
export function partyExpectedPosition(media: PartyMedia): Promise<number | null> {
  return invoke<number | null>("party_expected_position", { mediaKey: partyMediaKey(media) });
}

export function isPartyCode(code: string): boolean {
  return /^[A-Za-z0-9]{6}$/.test(code.trim());
}

export function normalizePartyCode(value: string): string {
  return value.replace(/[^A-Za-z0-9]/g, "").toUpperCase().slice(0, 6);
}

export function partyErrorToast(event: PartyEventView) {
  switch (event.kind) {
    case "member_joined":
      showToast(t("party_member_joined", event.memberName ?? ""));
      break;
    case "member_left":
      showToast(t("party_member_left", event.memberName ?? ""));
      break;
    case "removed":
      showToast(t("party_removed"));
      break;
    case "ended":
      showToast(t("party_ended"));
      break;
    case "media_changed":
      showToast(t("party_media_changed", event.mediaTitle ?? ""));
      break;
    case "control_changed":
      showToast(t(event.hostOnly ? "party_control_host_only" : "party_control_everyone"));
      break;
  }
}

export function partyNoticeToast(notice: PartyNoticeView) {
  const name = notice.name;
  switch (notice.action) {
    case "paused":
      showToast(t("party_action_paused", name));
      break;
    case "resumed":
      showToast(t("party_action_resumed", name));
      break;
    case "seeked":
      showToast(t("party_action_seeked", name, formatPlaybackTime(notice.positionMs)));
      break;
    case "speed":
      showToast(t("party_action_speed", name, `${notice.rate}x`));
      break;
  }
}

export function installPartyEvents(): Promise<void> {
  if (startPromise) return startPromise;
  startPromise = (async () => {
    const stops: UnlistenFn[] = [];
    stops.push(
      await listen<PartyStateView>("party-state", ({ payload }) => applyState(payload)),
    );
    stops.push(
      await listen<PartyEventView>("party-event", ({ payload }) => partyErrorToast(payload)),
    );
    stops.push(
      await listen<PartyNoticeView>("party-notice", ({ payload }) => partyNoticeToast(payload)),
    );
    stops.push(
      await listen<{ event: string; value: number; inviteLink?: string | null }>(
        "party-overlay-event",
        ({ payload }) => {
          if (payload.event === "partyCopyInvite" && payload.inviteLink) {
            const code = partyStore.state?.party?.code ?? "";
            const formatted = code.length === 6 ? `${code.slice(0, 3)}-${code.slice(3)}` : code;
            const text = code
              ? t("party_invite_message", formatted, payload.inviteLink)
              : payload.inviteLink;
            void Promise.resolve(navigator.clipboard?.writeText(text))
              .catch(() => undefined)
              .then(() => {
                showToast(t("party_invite_copied"));
              });
          }
          if (payload.event === "partyWatch") {
            partyWatchRequest.token += 1;
          }
        },
      ),
    );
    listeners = stops;
  })();
  return startPromise;
}

export async function refreshPartyEnabled(): Promise<PartyStateView | null> {
  try {
    const state = await invoke<PartyStateView>("party_refresh_enabled");
    applyState(state);
    return state;
  } catch (failure) {
    console.warn("party refresh failed", failure);
    return null;
  }
}

/** Called once from App startup: installs listeners, loads state and refreshes `enabled`. */
export async function startParty() {
  if (partyStore.started) return;
  partyStore.started = true;
  try {
    await installPartyEvents();
  } catch (failure) {
    console.warn("party listeners failed", failure);
  }
  await syncPartyControlsLabels();
  await refreshPartyEnabled();
}

/** `AppForegroundMonitor` foreground refresh (same trigger as network status, no polling). */
export function refreshPartyOnForeground() {
  if (!partyStore.started) return;
  void refreshPartyEnabled();
}

export function stopPartyListeners() {
  for (const stop of listeners) stop();
  listeners = [];
}

export async function refreshPartyState(): Promise<PartyStateView> {
  const state = await invoke<PartyStateView>("party_state");
  applyState(state);
  return state;
}

export async function previewParty(code: string): Promise<PartyPreviewView> {
  return invoke<PartyPreviewView>("party_preview", { code });
}

export async function createParty(media: PartyMedia): Promise<string | null> {
  const response = await invoke<PartyCommandResponse>("party_create", { media });
  applyState(response.state);
  return response.error;
}

export async function joinParty(code: string): Promise<string | null> {
  const response = await invoke<PartyCommandResponse>("party_join", { code });
  applyState(response.state);
  return response.error;
}

export async function leaveParty() {
  applyState(await invoke<PartyStateView>("party_leave"));
}

export async function endParty() {
  applyState(await invoke<PartyStateView>("party_end"));
}

export async function removePartyMember(memberId: string) {
  applyState(await invoke<PartyStateView>("party_remove_member", { memberId }));
}

export async function setPartyHostOnly(enabled: boolean) {
  applyState(await invoke<PartyStateView>("party_set_host_only", { enabled }));
}

export async function setPartySharing(enabled: boolean) {
  applyState(await invoke<PartyStateView>("party_set_sharing", { enabled }));
}

export async function partyChatSend(text: string) {
  applyState(await invoke<PartyStateView>("party_chat_send", { text }));
}

export async function partyChatRetry(key: string) {
  applyState(await invoke<PartyStateView>("party_chat_retry", { key }));
}

export async function partyChatSetOpen(open: boolean) {
  applyState(await invoke<PartyStateView>("party_chat_set_open", { open }));
}

export async function partyChatSetDraft(draft: string) {
  applyState(await invoke<PartyStateView>("party_chat_set_draft", { draft }));
}

export async function companionStart(): Promise<string | null> {
  const response = await invoke<PartyCommandResponse>("party_companion_start");
  applyState(response.state);
  return response.error;
}

export async function companionLeave() {
  applyState(await invoke<PartyStateView>("party_companion_leave"));
}

export async function partyInviteLink(code: string): Promise<string> {
  return invoke<string>("party_invite_link", { code });
}

export async function copyPartyInvite(code: string) {
  const link = await partyInviteLink(code);
  const formatted = `${code.slice(0, 3)}-${code.slice(3)}`;
  const text = t("party_invite_message", formatted, link);
  try {
    await navigator.clipboard?.writeText(text);
  } catch {
    // The clipboard can be unavailable; the code stays visible.
  }
  showToast(t("party_invite_copied"));
}

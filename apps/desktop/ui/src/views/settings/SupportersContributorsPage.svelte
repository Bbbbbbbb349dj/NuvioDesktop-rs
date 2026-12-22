<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { APP_FEATURE_POLICY } from "../../lib/appFeaturePolicy";

  import { onMount } from "svelte";
  import NuvioLoadingIndicator from "../../lib/NuvioLoadingIndicator.svelte";
  import Icon from "../../lib/Icon.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import {
    communityHttpGet,
    openExternalUrl,
    type MemberTier,
  } from "../../lib/api";
  import {
    ensureMembershipStarted,
    loadMembershipOverview,
    membership,
    refreshMembershipOverview,
  } from "../../lib/membership.svelte";
  // Port of `SupportersContributorsPage.kt` and `SupporterMembershipCard.kt`.
  const PATREON_MEMBERSHIP_URL = "https://www.patreon.com/settings/memberships";
  // `CommunityConfig` defaults (`composeApp/build.gradle.kts`).
  const CONTRIBUTIONS_URL = "";
  const SUPPORTERS_WALL_URL = "https://nuvio.tv/api/supporters/wall";
  const DONATIONS_BASE_URL = "";
  const DONATIONS_DONATE_URL = "https://nuvio.tv/support";
  const DONATION_ACTIONS_ENABLED = APP_FEATURE_POLICY.donationActionsEnabled;
  const DONATION_PROGRESS_ENABLED = APP_FEATURE_POLICY.donationProgressEnabled;

  interface CommunityContributor {
    login: string;
    avatarUrl: string | null;
    profileUrl: string | null;
    totalContributions: number;
  }

  interface CommunitySupporter {
    key: string;
    name: string;
    avatarUrl: string | null;
    membershipLevel: string;
    supporterSince: string | null;
  }

  const donateUrl = DONATIONS_DONATE_URL.trim().replace(/\/$/, "");
  const donationsConfigured = DONATIONS_BASE_URL.trim().length > 0;

  let selectedTab = $state<"contributors" | "supporters">("contributors");
  let contributors = $state<CommunityContributor[]>([]);
  let contributorsLoading = $state(false);
  let contributorsLoaded = $state(false);
  let contributorsError = $state<string | null>(null);
  let supporters = $state<CommunitySupporter[]>([]);
  let supportersLoading = $state(false);
  let supportersLoaded = $state(false);
  let supportersError = $state<string | null>(null);
  let selectedContributor = $state<CommunityContributor | null>(null);
  let selectedSupporter = $state<CommunitySupporter | null>(null);

  onMount(() => {
    ensureMembershipStarted();
    void loadMembershipOverview();
    void loadContributors(false);
    void loadSupporters(false);
  });

  async function httpJson(url: string): Promise<{ status: number; body: unknown }> {
    const response = await communityHttpGet(url);
    let body: unknown = null;
    try {
      body = response.body.trim() ? JSON.parse(response.body) : null;
    } catch {
      body = null;
    }
    return { status: response.status, body };
  }

  function normalizeContributor(raw: unknown): CommunityContributor | null {
    if (!raw || typeof raw !== "object") return null;
    const dto = raw as Record<string, unknown>;
    const login = typeof dto.name === "string" ? dto.name.trim() : "";
    const total = typeof dto.total === "number" ? dto.total : 0;
    if (!login || total <= 0) return null;
    const avatarUrl = typeof dto.avatar === "string" ? dto.avatar.trim() : "";
    const profileUrl = typeof dto.profile === "string" ? dto.profile.trim() : "";
    return {
      login,
      avatarUrl: avatarUrl || null,
      profileUrl: profileUrl || null,
      totalContributions: total,
    };
  }

  async function loadContributors(force: boolean) {
    if (contributorsLoading) return;
    if (!force && contributorsLoaded) return;
    contributorsLoading = true;
    contributorsError = null;
    try {
      const url = CONTRIBUTIONS_URL.trim();
      if (!url) throw new Error(t("community_error_unable_load_contributors"));
      const response = await httpJson(url);
      if (response.status < 200 || response.status > 299) {
        throw new Error(t("community_error_contributors_request_failed"));
      }
      const list =
        response.body && typeof response.body === "object"
          ? ((response.body as Record<string, unknown>).contributors as unknown[]) ?? []
          : [];
      contributors = list
        .map(normalizeContributor)
        .filter((item): item is CommunityContributor => item !== null)
        .sort(
          (left, right) =>
            right.totalContributions - left.totalContributions ||
            left.login.toLowerCase().localeCompare(right.login.toLowerCase()),
        );
      contributorsLoaded = true;
    } catch (failure) {
      contributors = [];
      contributorsLoaded = false;
      contributorsError =
        failure instanceof Error && failure.message
          ? failure.message
          : t("community_error_unable_load_contributors");
    } finally {
      contributorsLoading = false;
    }
  }

  function toDonationProgressPercent(value: unknown): number | null {
    if (typeof value !== "number" || Number.isNaN(value)) return null;
    if (value >= 100) return 100;
    if (value <= 0) return 0;
    return Math.min(99, Math.max(0, Math.round(value)));
  }

  async function loadSupporters(force: boolean) {
    if (supportersLoading) return;
    if (!force && supportersLoaded) return;
    supportersLoading = true;
    supportersError = null;
    try {
      const url = SUPPORTERS_WALL_URL.trim();
      if (!url) throw new Error(t("community_supporters_not_configured"));
      const response = await httpJson(url);
      if (response.status < 200 || response.status > 299) {
        throw new Error(t("community_error_supporters_request_failed"));
      }
      const root = response.body as Record<string, unknown> | null;
      const top = (root?.top as Record<string, unknown> | undefined) ?? {};
      const members = Array.isArray(top.members) ? (top.members as unknown[]) : [];
      supporters = members
        .map((raw) => {
          if (!raw || typeof raw !== "object") return null;
          const member = raw as Record<string, unknown>;
          const name = typeof member.displayName === "string" ? member.displayName.trim() : "";
          if (!name) return null;
          const avatarUrl = typeof member.avatarUrl === "string" ? member.avatarUrl.trim() : "";
          const level = typeof member.membershipLevel === "string" ? member.membershipLevel.trim() : "";
          const since = typeof member.supporterSince === "string" ? member.supporterSince.trim() : "";
          return {
            key: `${name.toLowerCase()}-${since}`,
            name,
            avatarUrl: avatarUrl || null,
            membershipLevel: level || "SUPPORTER",
            supporterSince: since || null,
          };
        })
        .filter((item): item is Omit<CommunitySupporter, "key"> & { key: string } => item !== null)
        .map((item, index) => ({ ...item, key: `${item.key}#${index}` }));
      if (DONATION_PROGRESS_ENABLED && donationsConfigured) {
        try {
          const base = DONATIONS_BASE_URL.trim().replace(/\/$/, "");
          const goal = await httpJson(`${base}/api/donations?view=recent`);
          const monthly = (goal.body as Record<string, unknown> | null)?.monthlyGoal as
            | Record<string, unknown>
            | undefined;
          toDonationProgressPercent(monthly?.progressPercent);
        } catch {
          // Donation progress is independent from the supporters wall.
        }
      }
      supportersLoaded = true;
    } catch (failure) {
      supporters = [];
      supportersLoaded = false;
      supportersError =
        failure instanceof Error && failure.message
          ? failure.message
          : t("community_error_unable_load_supporters");
    } finally {
      supportersLoading = false;
    }
  }

  function selectTab(tab: "contributors" | "supporters") {
    selectedTab = tab;
    if (tab === "supporters") void loadSupporters(false);
  }

  function tierDisplayName(tier: MemberTier): string {
    return t(
      tier === "SUPPORTER_PLUS"
        ? "community_membership_tier_supporter_plus"
        : "community_membership_tier_supporter",
    );
  }

  function formatMembershipLevel(rawLevel: string): string {
    return rawLevel
      .split("_")
      .filter((word) => word.trim().length > 0)
      .map((word) => word.toLowerCase().replace(/^./, (first) => first.toUpperCase()))
      .join(" ");
  }

  const MONTH_KEYS = [
    "community_month_jan",
    "community_month_feb",
    "community_month_mar",
    "community_month_apr",
    "community_month_may",
    "community_month_jun",
    "community_month_jul",
    "community_month_aug",
    "community_month_sep",
    "community_month_oct",
    "community_month_nov",
    "community_month_dec",
  ];

  function formatDonationDate(rawDate: string): string {
    const datePart = rawDate.split("T")[0];
    const parts = datePart.split("-");
    if (parts.length !== 3) return rawDate;
    const year = parts[0];
    const monthIndex = Number.parseInt(parts[1], 10);
    const month = Number.isFinite(monthIndex) ? t(MONTH_KEYS[monthIndex - 1] ?? "") : undefined;
    const day = String(Number.parseInt(parts[2], 10));
    if (!month || !Number.isFinite(Number(parts[2]))) return rawDate;
    return `${month} ${day}, ${year}`;
  }

  function contributorSupportLink(login: string): string | null {
    switch (login.toLowerCase()) {
      case "skoruppa":
        return "https://ko-fi.com/skoruppa";
      case "whitegiso":
        return "https://ko-fi.com/whitegiso";
      case "edoedac0":
        return "https://ko-fi.com/edoedac";
      case "crisszollo":
      case "xrissozollo":
        return "https://ko-fi.com/crisszollo";
      default:
        return null;
    }
  }

  const overviewState = $derived(membership.overviewState);
  const overview = $derived(overviewState.overview);
  const actionEnabled = $derived(overview?.subscriptionActive === true || donateUrl.length > 0);

  function handlePrimaryAction() {
    const url = overview?.subscriptionActive === true ? PATREON_MEMBERSHIP_URL : donateUrl;
    if (url) void openExternalUrl(url);
  }

  function supporterSinceText(): string | null {
    const since = overview?.supporterSince;
    return since ? formatDonationDate(since) : null;
  }

  const activeTier = $derived(
    overview?.membershipLevel ?? overview?.tier ?? "SUPPORTER",
  );
  const grantTier = $derived(
    overview?.grantTier ?? overview?.tier ?? "SUPPORTER",
  );
</script>

<div class="supporters-page">
  <section class="membership-card" aria-label={t("community_membership_title")}>
    {#if overviewState.isLoading}
      <div class="card-main loading-box"><NuvioLoadingIndicator size={28} /></div>
    {:else if !overview}
      <div class="card-main">
        <h3 class="card-title">{t("community_membership_title")}</h3>
        <p class="card-body">{t("community_membership_unable_load")}</p>
        <div class="card-actions">
          <button type="button" class="btn-text" disabled={overviewState.isRefreshing} onclick={() => void refreshMembershipOverview()}>
            {overviewState.isRefreshing ? t("community_membership_refreshing") : t("community_membership_refresh")}
          </button>
        </div>
      </div>
    {:else if overview.subscriptionActive}
      <div class="card-main">
        <div class="tier-headline">
          <span>{t("community_membership_you_are")}</span>
          <span class="tier-gradient" class:supporter-plus={activeTier === "SUPPORTER_PLUS"}>
            {tierDisplayName(activeTier)}
          </span><span class="tier-dot">.</span>
          <span>{t("community_membership_thank_you")}</span>
        </div>
        {#if supporterSinceText()}
          <p class="card-subtitle">{t("community_membership_supporter_since", supporterSinceText() ?? "")}</p>
        {/if}
        {#if overviewState.errorMessage}
          <p class="card-error">{t("community_membership_unable_load")}</p>
        {/if}
      </div>
      <div class="card-divider"></div>
      <div class="card-footer">
        <button type="button" class="btn-text" disabled={overviewState.isRefreshing} onclick={() => void refreshMembershipOverview()}>
          {overviewState.isRefreshing ? t("community_membership_refreshing") : t("community_membership_refresh")}
        </button>
        {#if DONATION_ACTIONS_ENABLED}
          <button type="button" class="btn-primary" disabled={!actionEnabled} onclick={handlePrimaryAction}>
            {t("community_membership_manage")}
          </button>
        {/if}
      </div>
    {:else if overview.providerConnected && !overview.hasActiveGrant}
      <div class="card-main">
        <h3 class="card-title">{t("community_membership_connected_title")}</h3>
        <p class="card-body">
          {t("community_membership_connected_description")}
        </p>
        {#if overviewState.errorMessage}
          <p class="card-error">{t("community_membership_unable_load")}</p>
        {/if}
        <div class="card-actions">
          <button type="button" class="btn-text" disabled={overviewState.isRefreshing} onclick={() => void refreshMembershipOverview()}>
            {overviewState.isRefreshing ? t("community_membership_refreshing") : t("community_membership_refresh")}
          </button>
          {#if DONATION_ACTIONS_ENABLED}
            <button type="button" class="btn-primary" disabled={!actionEnabled} onclick={handlePrimaryAction}>
              {t("community_view_supporter_membership")}
            </button>
          {/if}
        </div>
      </div>
    {:else if overview.hasActiveGrant || overview.active}
      <div class="card-main">
        <div class="tier-headline">
          <span>{t("community_membership_you_are")}</span>
          <span class="tier-gradient" class:supporter-plus={grantTier === "SUPPORTER_PLUS"}>
            {tierDisplayName(grantTier)}
          </span><span class="tier-dot">.</span>
          <span>{t("community_membership_thank_you")}</span>
        </div>
        {#if supporterSinceText()}
          <p class="card-subtitle">{t("community_membership_supporter_since", supporterSinceText() ?? "")}</p>
        {/if}
        {#if overviewState.errorMessage}
          <p class="card-error">{t("community_membership_unable_load")}</p>
        {/if}
      </div>
      <div class="card-divider"></div>
      <div class="card-footer">
        <button type="button" class="btn-text" disabled={overviewState.isRefreshing} onclick={() => void refreshMembershipOverview()}>
          {overviewState.isRefreshing ? t("community_membership_refreshing") : t("community_membership_refresh")}
        </button>
        {#if DONATION_ACTIONS_ENABLED}
          <button type="button" class="btn-primary" disabled={!actionEnabled} onclick={handlePrimaryAction}>
            {t("community_view_supporter_membership")}
          </button>
        {/if}
      </div>
    {:else}
      <div class="card-main">
        <h3 class="card-title">{t("community_membership_title")}</h3>
        <p class="card-body">
          {t("community_membership_description")}
        </p>
        {#if overviewState.errorMessage}
          <p class="card-error">{t("community_membership_unable_load")}</p>
        {/if}
        {#if DONATION_ACTIONS_ENABLED}
          <div class="card-actions">
            <button type="button" class="btn-primary" disabled={!actionEnabled} onclick={handlePrimaryAction}>
              {t("community_view_supporter_membership")}
            </button>
          </div>
        {/if}
        {#if overviewState.errorMessage}
          <div class="card-actions">
            <button type="button" class="btn-text" disabled={overviewState.isRefreshing} onclick={() => void refreshMembershipOverview()}>
              {overviewState.isRefreshing ? t("community_membership_refreshing") : t("community_membership_refresh")}
            </button>
          </div>
        {/if}
      </div>
    {/if}
  </section>

  <div class="community-card tab-card">
    <button type="button" class="community-tab" class:selected={selectedTab === "contributors"} onclick={() => selectTab("contributors")}>
      {t("community_tab_contributors")}
    </button>
    <button type="button" class="community-tab" class:selected={selectedTab === "supporters"} onclick={() => selectTab("supporters")}>
      {t("community_tab_supporters")}
    </button>
  </div>

  <div class="community-card list-card">
    {#if selectedTab === "contributors"}
      {#if contributorsLoading}
        <div class="state-box"><NuvioLoadingIndicator size={26} /><span>{t("community_loading_contributors")}</span></div>
      {:else if contributorsError}
        <div class="state-box error">
          <strong>{t("community_load_contributors_failed")}</strong>
          <span>{contributorsError}</span>
          <button type="button" class="btn-primary" onclick={() => void loadContributors(true)}>{t("action_retry")}</button>
        </div>
      {:else if contributors.length === 0}
        <div class="state-box"><span>{t("community_empty_contributors")}</span></div>
      {:else}
        <div class="community-list">
          {#each contributors as contributor (`${contributor.login.toLowerCase()}-${contributor.profileUrl ?? ""}`)}
            <button type="button" class="community-row" onclick={() => (selectedContributor = contributor)}>
              <span class="community-avatar">
                {#if contributor.avatarUrl}
                  <img src={contributor.avatarUrl} alt={contributor.login} loading="lazy" />
                {:else}
                  {contributor.login.slice(0, 1).toUpperCase()}
                {/if}
              </span>
              <span class="community-row-text">
                <strong>{contributor.login}</strong>
              </span>
              <span class="open-icon"><Icon name="link" size={22} /></span>
            </button>
          {/each}
        </div>
      {/if}
    {:else}
      {#if supportersLoading}
        <div class="state-box"><NuvioLoadingIndicator size={26} /><span>{t("community_loading_supporters")}</span></div>
      {:else if supportersError}
        <div class="state-box error">
          <strong>{t("community_load_supporters_failed")}</strong>
          <span>{supportersError}</span>
          <button type="button" class="btn-primary" onclick={() => void loadSupporters(true)}>{t("action_retry")}</button>
        </div>
      {:else if supporters.length === 0}
        <div class="state-box"><span>{t("community_empty_supporters")}</span></div>
      {:else}
        <div class="community-list">
          {#each supporters as supporter (supporter.key)}
            <button type="button" class="community-row" onclick={() => (selectedSupporter = supporter)}>
              <span class="community-avatar">
                {#if supporter.avatarUrl}
                  <img src={supporter.avatarUrl} alt={supporter.name} loading="lazy" />
                {:else}
                  {supporter.name.slice(0, 1).toUpperCase()}
                {/if}
              </span>
              <span class="community-row-text">
                <strong>{supporter.name}</strong>
                <span>{formatMembershipLevel(supporter.membershipLevel)}</span>
                {#if supporter.supporterSince}
                  <span>{formatDonationDate(supporter.supporterSince)}</span>
                {/if}
              </span>
              <span class="open-icon"><Icon name="link" size={22} /></span>
            </button>
          {/each}
        </div>
      {/if}
    {/if}
  </div>
</div>

{#if selectedContributor}
  {@const contributor = selectedContributor}
  {@const supportUrl = contributorSupportLink(contributor.login)}
  <!-- `CommunityDetailsDialog` (`SupportersContributorsPage.kt:443-488,899-938`). -->
  <DialogSurface title={contributor.login} onDismissRequest={() => (selectedContributor = null)}>
    <div class="dialog-content">
      <span class="dialog-avatar">
        {#if contributor.avatarUrl}
          <img src={contributor.avatarUrl} alt={contributor.login} />
        {:else}
          {contributor.login.slice(0, 1).toUpperCase()}
        {/if}
      </span>
      <span class="dialog-text">{contributor.profileUrl ?? t("community_github_profile_unavailable")}</span>
    </div>
    {#if (DONATION_ACTIONS_ENABLED && supportUrl) || contributor.profileUrl}
      <DialogButtons>
        {#if DONATION_ACTIONS_ENABLED && supportUrl}
          <DialogButton text={t("action_donate")} onclick={() => void openExternalUrl(supportUrl)} />
        {/if}
        {#if contributor.profileUrl}
          <DialogButton
            text={t("community_open_github")}
            onclick={() => void openExternalUrl(contributor.profileUrl!)}
            style="primary"
          />
        {/if}
      </DialogButtons>
    {/if}
  </DialogSurface>
{/if}

{#if selectedSupporter}
  {@const supporter = selectedSupporter}
  <!-- `CommunityDetailsDialog` (`SupportersContributorsPage.kt:489-523,899-938`). -->
  <DialogSurface
    title={supporter.name}
    message={supporter.supporterSince ? formatDonationDate(supporter.supporterSince) : undefined}
    onDismissRequest={() => (selectedSupporter = null)}
  >
    <div class="dialog-content">
      <span class="dialog-avatar">
        {#if supporter.avatarUrl}
          <img src={supporter.avatarUrl} alt={supporter.name} />
        {:else}
          {supporter.name.slice(0, 1).toUpperCase()}
        {/if}
      </span>
      <span class="dialog-text">{formatMembershipLevel(supporter.membershipLevel)}</span>
    </div>
  </DialogSurface>
{/if}

<style>
  .supporters-page {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .membership-card {
    background: #07080b;
    border: 0.5px solid var(--nuvio-border-subtle);
    border-radius: 16px;
    overflow: hidden;
  }

  .card-main {
    padding: 32px 28px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .loading-box {
    min-height: 190px;
    align-items: center;
    justify-content: center;
  }

  .card-title {
    margin: 0;
    color: #f6f7f9;
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(28px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .tier-headline {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 7px;
    color: #f6f7f9;
    font-size: calc(24px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .tier-dot {
    margin-left: -7px;
  }

  .tier-gradient {
    background-image: linear-gradient(100deg, #d4843d 0%, #ffde90 50%, #d4843d 100%);
    background-size: 240% 100%;
    background-clip: text;
    -webkit-background-clip: text;
    color: transparent;
    -webkit-text-fill-color: transparent;
    animation: tier-sweep 2.75s cubic-bezier(0.42, 0, 0.58, 1) infinite alternate;
  }

  .tier-gradient.supporter-plus {
    background-image: linear-gradient(100deg, #91a8ff 0%, #f08bd8 52%, #ff9b8e 78%, #91a8ff 100%);
  }

  @keyframes tier-sweep {
    from {
      background-position: 0% 50%;
    }
    to {
      background-position: 100% 50%;
    }
  }

  .card-subtitle {
    margin: 0;
    color: rgb(255 255 255 / 52%);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .card-body {
    margin: 0;
    color: rgb(255 255 255 / 65%);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(21px * var(--nuvio-font-scale));
    max-width: 620px;
  }

  .card-error {
    margin: 4px 0 0;
    color: #ff9e9e;
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
  }

  .card-divider {
    height: 1px;
    background: rgb(255 255 255 / 8%);
  }

  .card-footer,
  .card-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }

  .card-actions {
    margin-top: 12px;
  }

  .card-footer {
    padding: 20px 28px;
  }

  .btn-text {
    border: 0;
    border-radius: 999px;
    padding: 10px 16px;
    background: transparent;
    color: rgb(255 255 255 / 65%);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .btn-text:hover:not(:disabled) {
    background: rgb(255 255 255 / 6%);
    color: #f6f7f9;
  }

  .btn-text:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .btn-primary {
    border: 0;
    border-radius: 999px;
    padding: 12px 22px;
    background: #f6f7f9;
    color: #07080b;
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .btn-primary:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .community-card {
    border-radius: 16px;
    background: color-mix(in srgb, var(--nuvio-surface-card) 85%, transparent);
    border: 0.5px solid var(--nuvio-border-subtle);
  }

  .tab-card {
    display: flex;
    gap: 10px;
    padding: 10px;
  }

  .community-tab {
    flex: 1 1 0;
    padding: 12px 16px;
    border: 0;
    border-radius: 999px;
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
    color: var(--nuvio-text-secondary);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .community-tab.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 14%, transparent);
    color: var(--nuvio-accent);
    font-weight: 600;
  }

  .list-card {
    padding: 6px 10px;
  }

  .community-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .community-row {
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    padding: 8px 6px;
    border: 0;
    border-radius: 18px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .community-row:hover {
    background: rgb(255 255 255 / 5%);
  }

  .community-avatar,
  .dialog-avatar {
    display: grid;
    place-items: center;
    flex: none;
    overflow: hidden;
    border-radius: 50%;
    background: color-mix(in srgb, var(--nuvio-text) 12%, transparent);
    color: var(--nuvio-text);
    font-weight: 600;
  }

  .community-avatar {
    width: 54px;
    height: 54px;
    font-size: calc(18px * var(--nuvio-font-scale));
  }

  .community-avatar img,
  .dialog-avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .community-row-text {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .community-row-text strong {
    overflow: hidden;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .community-row-text span {
    overflow: hidden;
    color: var(--nuvio-text-secondary);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .open-icon {
    display: flex;
    flex: none;
    color: var(--nuvio-text-secondary);
  }

  .state-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 24px 16px;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    text-align: center;
  }

  .state-box strong {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .state-box.error .btn-primary {
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
  }

  .dialog-content {
    display: flex;
    align-items: center;
    gap: 16px;
  }

  .dialog-avatar {
    width: 72px;
    height: 72px;
    font-size: calc(24px * var(--nuvio-font-scale));
  }

  .dialog-text {
    color: var(--nuvio-text-secondary);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    word-break: break-word;
  }
</style>

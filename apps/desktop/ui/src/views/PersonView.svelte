<script lang="ts" module>
  /** `PersonDetailRoute`. */
  export interface PersonRoute {
    personId: number;
    personName: string;
    personPhoto: string | null;
    preferCrew: boolean;
  }
</script>

<script lang="ts">
  import { localizedShortMonthName, t } from "../lib/i18n.svelte";

  import { onMount } from "svelte";
  import {
    imageUrl,
    tmdbPersonDetail,
    tmdbSettingsGet,
    type MetaPreview,
    type PersonDetail,
    type TmdbSettings,
  } from "../lib/api";
  import DetailPosterRailSection from "../lib/details/DetailPosterRailSection.svelte";
  import { customPosterMetas } from "../lib/customPosterSettings.svelte";
  import ExpandableDescription from "../lib/details/ExpandableDescription.svelte";
  import NuvioDesktopVerticalScrollbar from "../lib/NuvioDesktopVerticalScrollbar.svelte";
  import type { PosterCardStyle } from "../lib/theme";

  // `PersonDetailScreen`: the wide layout (identity sidebar + credit rails, from 900 dp) or the
  // narrow one (collapsing hero + rails), with their skeletons and the error state.
  let {
    route,
    posterStyle = null,
    onBack,
    onOpenMeta,
  }: {
    route: PersonRoute;
    posterStyle?: PosterCardStyle | null;
    onBack: () => void;
    onOpenMeta: (item: MetaPreview) => void;
  } = $props();

  const WIDE_LAYOUT_MIN_WIDTH = 900;
  const HERO_COLLAPSE_SCROLL_RANGE = 220;
  // `colorScheme.outline`.
  const OUTLINE = "37 42 42";

  type UiState = { kind: "loading" } | { kind: "success"; person: PersonDetail } | { kind: "error"; message: string };
  let uiState = $state<UiState>({ kind: "loading" });
  let tmdbSettings = $state<TmdbSettings | null>(null);
  let width = $state(window.innerWidth);
  let scrollY = $state(0);
  let sidebarScroller = $state<HTMLElement | null>(null);
  let contentScroller = $state<HTMLElement | null>(null);

  const wide = $derived(width >= WIDE_LAYOUT_MIN_WIDTH);
  // `desktopPageHorizontalPaddingForWidth`.
  const pagePadding = $derived(width >= 1440 ? 32 : width >= 1024 ? 28 : width >= 768 ? 24 : 16);
  const collapse = $derived(Math.min(Math.max(scrollY / HERO_COLLAPSE_SCROLL_RANGE, 0), 1));

  async function load() {
    uiState = { kind: "loading" };
    try {
      const person = await tmdbPersonDetail(route.personId, route.preferCrew);
      uiState = person
        ? { kind: "success", person }
        : { kind: "error", message: t("person_load_failed", route.personName) };
    } catch {
      uiState = { kind: "error", message: t("person_load_failed", route.personName) };
    }
  }

  onMount(() => {
    void load();
    void tmdbSettingsGet()
      .then((settings) => (tmdbSettings = settings))
      .catch(() => undefined);
    const update = () => (scrollY = window.scrollY);
    window.addEventListener("scroll", update, { passive: true });
    return () => window.removeEventListener("scroll", update);
  });

  // `CurrentDateProvider.todayIsoDate()`.
  function todayIsoDate(): string {
    const now = new Date();
    const pad = (value: number) => String(value).padStart(2, "0");
    return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
  }

  // Popular by popularity, Latest (released) newest first, Upcoming soonest first, over the movie
  // and TV credits without repeated ids.
  const rails = $derived.by(() => {
    if (uiState.kind !== "success") return { all: [], popular: [], latest: [], upcoming: [] };
    const seen = new Set<string>();
    const all = customPosterMetas(
      [...uiState.person.movieCredits, ...uiState.person.tvCredits],
      "details",
    ).filter((item) => {
      if (seen.has(item.id)) return false;
      seen.add(item.id);
      return true;
    });
    const today = todayIsoDate();
    const byDesc = (a: string, b: string) => (a < b ? 1 : a > b ? -1 : 0);
    return {
      all,
      popular: [...all].sort((a, b) => (b.popularity ?? 0) - (a.popularity ?? 0)),
      latest: all
        .filter((item) => item.rawReleaseDate !== null && item.rawReleaseDate <= today)
        .sort((a, b) => byDesc(a.rawReleaseDate ?? "", b.rawReleaseDate ?? "")),
      upcoming: all
        .filter((item) => item.rawReleaseDate !== null && item.rawReleaseDate > today)
        .sort((a, b) => -byDesc(a.rawReleaseDate ?? "", b.rawReleaseDate ?? "")),
    };
  });

  // `String.initials()`: the first letters of the first two words.
  function initials(name: string): string {
    const parts = name.trim().split(" ").filter((part) => part.trim());
    const letters = parts
      .slice(0, 2)
      .map((part) => part[0]?.toUpperCase() ?? "")
      .join("");
    return letters.trim() || name[0]?.toUpperCase() || "?";
  }

  const dateParts = (date: string) =>
    date
      .split("-")
      .map((part) => (/^-?\d+$/.test(part) ? Number(part) : null))
      .filter((part): part is number => part !== null);

  // `formatDateForDisplay`: "Jul 9, 1956".
  function formatDate(date: string): string | null {
    const parts = dateParts(date);
    if (parts.length < 3) return null;
    const [year, month, day] = parts;
    return month >= 1 && month <= 12 ? `${localizedShortMonthName(month)} ${day}, ${year}` : null;
  }

  // `calculateAge`: to the death date, else to the upstream's fixed approximation (2026-04-03).
  function calculateAge(birthday: string, deathday: string | null): number | null {
    const birth = dateParts(birthday);
    if (birth.length < 3) return null;
    const end = deathday ? dateParts(deathday) : [];
    const [endYear, endMonth, endDay] = end.length >= 3 ? end : [2026, 4, 3];
    let age = endYear - birth[0];
    if (endMonth < birth[1] || (endMonth === birth[1] && endDay < birth[2])) age--;
    return age >= 0 ? age : null;
  }

  // `personBirthLine` (wide sidebar).
  function birthLine(birthday: string, deathday: string | null): string {
    let line = formatDate(birthday) ?? birthday;
    const death = deathday ? (formatDate(deathday) ?? deathday) : null;
    if (death) line += ` · died ${death}`;
    const age = calculateAge(birthday, deathday);
    if (age !== null) line += ` · ${age} years`;
    return line;
  }

  // `buildCreditSummary`: "12 titles · since 1994".
  function creditSummary(credits: MetaPreview[]): string {
    if (credits.length === 0) return "";
    const years = credits
      .map((item) => Number.parseInt(item.rawReleaseDate?.slice(0, 4) ?? "", 10))
      .filter((year) => Number.isFinite(year));
    let summary = `${credits.length}${credits.length === 1 ? " title" : " titles"}`;
    if (years.length > 0) summary += ` · since ${Math.min(...years)}`;
    return summary;
  }

  // The narrow hero's info lines (`person_born`, `person_died`, `person_age`, `person_known_for`).
  function heroInfo(person: PersonDetail): string[] {
    const lines: string[] = [];
    if (person.birthday) {
      const age = calculateAge(person.birthday, person.deathday);
      const ageText = age !== null ? t("person_age", age) : "";
      const birthday = formatDate(person.birthday) ?? person.birthday;
      const death = person.deathday ? (formatDate(person.deathday) ?? person.deathday) : null;
      lines.push(
        death
          ? `${t("person_born", birthday, "")} — ${t("person_died", death)}${ageText}`
          : t("person_born", birthday, ageText),
      );
    }
    if (person.placeOfBirth) lines.push(person.placeOfBirth);
    if (person.knownFor) lines.push(t("person_known_for", person.knownFor));
    return lines;
  }

  // Skeleton posters: the style width (landscape: × 180 / 110, height ÷ 1.77), labels for portrait.
  const skeleton = $derived.by(() => {
    const landscape = posterStyle?.catalogLandscapeModeEnabled ?? false;
    const styleWidth = posterStyle?.widthDp ?? 126;
    const styleHeight = posterStyle?.heightDp ?? Math.floor((styleWidth * 3) / 2);
    const posterWidth = landscape ? (styleWidth * 180) / 110 : styleWidth;
    return {
      width: posterWidth,
      height: landscape ? posterWidth / 1.77 : styleHeight,
      radius: posterStyle?.cornerRadiusDp ?? 12,
      labels: !landscape && !(posterStyle?.hideLabelsEnabled ?? false),
    };
  });

  const avatarUrl = $derived(
    uiState.kind === "success" ? (uiState.person.profilePhoto ?? route.personPhoto) : route.personPhoto,
  );
</script>

{#snippet skeletonRow(padding: number)}
  <div class="skeleton-posters" style:padding="0 {padding}px">
    {#each Array(12) as _, index (index)}
      <div class="skeleton-poster" style:width="{skeleton.width}px">
        <span
          class="skeleton"
          style:height="{skeleton.height}px"
          style:border-radius="{skeleton.radius}px"
        ></span>
        {#if skeleton.labels}
          <span class="skeleton label"></span>
          <span class="skeleton detail"></span>
        {/if}
      </div>
    {/each}
  </div>
{/snippet}

{#snippet skeletonLine(fraction: number, height: number)}
  <span class="skeleton line" style:width="{fraction * 100}%" style:height="{height}px"></span>
{/snippet}

{#snippet rail(title: string, items: MetaPreview[], headerPadding: number)}
  {#if items.length > 0}
    <DetailPosterRailSection
      {title}
      {items}
      {posterStyle}
      pagePadding={0}
      {headerPadding}
      {tmdbSettings}
      onOpen={onOpenMeta}
    />
  {/if}
{/snippet}

<div class="person" data-compose-route bind:clientWidth={width} style:--outline={OUTLINE}>
  <div class="accent-gradient"></div>

  {#if uiState.kind === "error"}
    <!-- `PersonDetailError` -->
    <div class="error">
      <span class="error-title">{t("person_something_wrong")}</span>
      <span class="error-message">{uiState.message}</span>
      <button type="button" class="retry" onclick={() => void load()}>{t("action_retry")}</button>
    </div>
  {:else if wide}
    <!-- `WidePersonDetailContent` / `WidePersonDetailSkeleton` -->
    <div class="wide">
      <aside class="sidebar-wrap">
        <div class="sidebar" bind:this={sidebarScroller}>
          <div class="avatar-ring">
            <span class="avatar">
              {#if avatarUrl}
                <img src={imageUrl(avatarUrl, "personAvatar")} alt={route.personName} />
              {:else if uiState.kind === "success"}
                <span class="initials display-small">{initials(uiState.person.name)}</span>
              {:else}
                <span class="initials display-medium">{initials(route.personName)}</span>
              {/if}
            </span>
          </div>
          {#if uiState.kind === "success"}
            {@const person = uiState.person}
            {@const summary = creditSummary(rails.all)}
            <span class="wide-name">{person.name}</span>
            {#if person.birthday || person.placeOfBirth || summary}
              <div class="facts">
                {#if person.birthday}
                  <div class="fact">
                    <span class="sidebar-label">{t("person_detail_born")}</span>
                    <span class="fact-value">{birthLine(person.birthday, person.deathday)}</span>
                  </div>
                {/if}
                {#if person.placeOfBirth?.trim()}
                  <div class="fact">
                    <span class="sidebar-label">{t("person_detail_place_of_birth")}</span>
                    <span class="fact-value">{person.placeOfBirth}</span>
                  </div>
                {/if}
                {#if summary}
                  <div class="fact">
                    <span class="sidebar-label">{t("person_detail_credits")}</span>
                    <span class="fact-value">{summary}</span>
                  </div>
                {/if}
              </div>
            {/if}
            {#if person.biography?.trim()}
              <span class="rule"></span>
              <div class="biography">
                <span class="sidebar-label">{t("person_detail_biography")}</span>
                <ExpandableDescription
                  text={person.biography}
                  collapsedMaxLines={12}
                  lineHeight={22}
                  color="var(--nuvio-text-muted)"
                />
              </div>
            {/if}
          {:else}
            <span class="wide-name">{route.personName}</span>
            <div class="facts">
              {#each [0, 1, 2] as index (index)}
                <div class="fact">
                  {@render skeletonLine(0.34, 10)}
                  {@render skeletonLine(index === 1 ? 0.88 : 0.58, 14)}
                </div>
              {/each}
            </div>
            <span class="rule"></span>
            <div class="skeleton-bio">
              {@render skeletonLine(0.32, 10)}
              {#each [0.96, 1, 0.92, 0.98, 0.84, 0.9] as fraction, index (index)}
                {@render skeletonLine(fraction, 16)}
              {/each}
            </div>
          {/if}
        </div>
        <NuvioDesktopVerticalScrollbar target={sidebarScroller} />
      </aside>
      <span class="vertical-rule"></span>
      <div class="content-wrap">
        <div class="content" bind:this={contentScroller}>
          {#if uiState.kind === "success"}
            {@render rail(t("person_popular"), rails.popular, 0)}
            {@render rail(t("person_latest"), rails.latest, 0)}
            {@render rail(t("person_upcoming"), rails.upcoming, 0)}
          {:else}
            {#each [0, 1, 2] as index (index)}
              <div class="skeleton-rail">
                <span class="skeleton rail-title-block"></span>
                {@render skeletonRow(0)}
              </div>
            {/each}
          {/if}
        </div>
        <NuvioDesktopVerticalScrollbar target={contentScroller} />
      </div>
    </div>
  {:else}
    <!-- `PersonDetailContent` (narrow) / `PersonDetailSkeleton` -->
    <div class="narrow">
      {#if uiState.kind === "success"}
        {@const person = uiState.person}
        {@const avatarSize = 140 + (72 - 140) * collapse}
        <div
          class="hero"
          style:transform="translateY({-(collapse * 40)}px) scale({1 - collapse * 0.12})"
          style:opacity={1 - collapse * 0.35}
        >
          <span class="hero-avatar" style:width="{avatarSize}px" style:height="{avatarSize}px">
            {#if avatarUrl}
              <img src={imageUrl(avatarUrl, "personAvatar")} alt={person.name} />
            {:else}
              <span class="initials display-medium">{person.name[0]?.toUpperCase() ?? "?"}</span>
            {/if}
          </span>
          <span class="narrow-name">{person.name}</span>
          {#each heroInfo(person) as info, index (index)}
            <span class="hero-info">{info}</span>
          {/each}
          {#if person.biography}
            <div class="hero-bio">
              <ExpandableDescription
                text={person.biography}
                collapsedMaxLines={8}
                lineHeight={20}
                color="var(--nuvio-text-muted)"
              />
            </div>
          {/if}
        </div>
        {#each [[t("person_popular"), rails.popular], [t("person_latest"), rails.latest], [t("person_upcoming"), rails.upcoming]] as [title, items] (title)}
          {#if (items as MetaPreview[]).length > 0}
            <div class="narrow-rail">{@render rail(title as string, items as MetaPreview[], 20)}</div>
          {/if}
        {/each}
      {:else}
        <div class="hero">
          <span class="hero-avatar skeleton" style:width="140px" style:height="140px">
            {#if route.personPhoto}
              <img src={imageUrl(route.personPhoto, "castAvatar")} alt={route.personName} />
            {:else}
              <span class="initials display-medium">{route.personName[0]?.toUpperCase() ?? "?"}</span>
            {/if}
          </span>
          <span class="narrow-name one-line">{route.personName}</span>
          <div class="narrow-skeleton-lines">
            {@render skeletonLine(0.58, 14)}
            {@render skeletonLine(0.42, 14)}
            {@render skeletonLine(0.34, 14)}
          </div>
          <div class="narrow-skeleton-bio">
            {#each [1, 0.96, 0.92, 0.98, 0.88, 0.94, 0.82, 0.74] as fraction, index (index)}
              {@render skeletonLine(fraction, 16)}
            {/each}
          </div>
        </div>
        <div class="narrow-skeleton-rail">
          <span class="skeleton rail-title-block"></span>
          {@render skeletonRow(20)}
        </div>
      {/if}
      <div class="narrow-end"></div>
    </div>
  {/if}

  <!-- `NuvioBackButton` (desktop): transparent, onSurface, 48 dp, page padding from the left, 32 dp from the top. -->
  <button type="button" class="back" aria-label={t("action_back")} style:--page-pad="{pagePadding}px" onclick={onBack}>
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path
        d="M19 11H7.83l4.88-4.88c.39-.39.39-1.03 0-1.42a.996.996 0 0 0-1.41 0l-6.59 6.59a.996.996 0 0 0 0 1.41l6.59 6.59a.996.996 0 1 0 1.41-1.41L7.83 13H19c.55 0 1-.45 1-1s-.45-1-1-1z"
      />
    </svg>
  </button>
</div>

{#if !wide || uiState.kind === "error"}
  <NuvioDesktopVerticalScrollbar />
{/if}

<style>
  .person {
    position: relative;
    min-height: 100vh;
    overflow-x: hidden;
    background: var(--nuvio-bg);
  }

  /* `accentGradient`: primary at 18 % → 10 % (15 %) → 4 % (30 %) → transparent (50 %). */
  .accent-gradient {
    position: absolute;
    inset: 0;
    min-height: 100vh;
    pointer-events: none;
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--nuvio-accent) 18%, transparent) 0%,
      color-mix(in srgb, var(--nuvio-accent) 10%, transparent) 15%,
      color-mix(in srgb, var(--nuvio-accent) 4%, transparent) 30%,
      transparent 50%
    );
  }

  .back {
    position: fixed;
    top: 32px;
    left: calc(var(--content-start, 0px) + var(--page-pad));
    z-index: 30;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  .back svg {
    width: 24px;
    height: 24px;
    fill: currentColor;
  }

  .back:focus-visible,
  .retry:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  /* Wide: a row 34 dp from the top, 392 dp sidebar, 1 dp rule, the rails. */
  .wide {
    position: relative;
    display: flex;
    height: 100vh;
    padding-top: 34px;
    box-sizing: border-box;
  }

  .sidebar-wrap {
    position: relative;
    flex: 0 0 392px;
    height: 100%;
  }

  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 22px;
    height: 100%;
    overflow-y: auto;
    box-sizing: border-box;
    padding: 72px 36px 42px 40px;
    scrollbar-width: none;
  }

  /* The columns scroll: their children keep their size instead of shrinking to fit. */
  .sidebar > :global(*),
  .content > :global(*) {
    flex-shrink: 0;
  }

  .vertical-rule {
    flex: 0 0 1px;
    background: rgb(var(--outline) / 30%);
  }

  .content-wrap {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 100%;
  }

  .content {
    display: flex;
    flex-direction: column;
    gap: 34px;
    height: 100%;
    overflow-x: hidden;
    overflow-y: auto;
    box-sizing: border-box;
    padding: 0 0 40px 40px;
    scrollbar-width: none;
  }

  /* 162 dp ring (primary 14 %) around a 148 dp avatar with a 1 dp outline at 40 %. */
  .avatar-ring {
    display: grid;
    place-items: center;
    flex: none;
    width: 162px;
    height: 162px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--nuvio-accent) 14%, transparent);
  }

  .avatar,
  .hero-avatar {
    position: relative;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: 50%;
    background: var(--nuvio-surface-card);
  }

  .avatar {
    width: 148px;
    height: 148px;
    box-sizing: border-box;
    border: 1px solid rgb(var(--outline) / 40%);
  }

  .avatar img,
  .hero-avatar img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .initials {
    color: var(--nuvio-text-muted);
  }

  /* `displaySmall` Bold / `displayMedium`. */
  .display-small {
    font-size: calc(36px * var(--nuvio-font-scale));
    line-height: calc(44px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  .display-medium {
    font-size: calc(45px * var(--nuvio-font-scale));
    line-height: calc(52px * var(--nuvio-font-scale));
  }

  /* `headlineMedium` ExtraBold, -0.5 sp, 34 sp lines, three lines. */
  .wide-name {
    font-family: system-ui, sans-serif;
    color: var(--nuvio-text);
    font-size: calc(28px * var(--nuvio-font-scale));
    line-height: calc(34px * var(--nuvio-font-scale));
    font-weight: 800;
    letter-spacing: calc(-0.5px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .facts {
    display: flex;
    flex-direction: column;
    gap: 15px;
  }

  .fact {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  /* `SidebarLabel`: uppercase `labelSmall` Bold, 1 sp tracking, onSurfaceVariant at 70 %. */
  .sidebar-label {
    font-family: system-ui, sans-serif;
    color: color-mix(in srgb, var(--nuvio-text-muted) 70%, transparent);
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(1px * var(--nuvio-font-scale));
    text-transform: uppercase;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fact-value {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .rule {
    flex: none;
    height: 1px;
    background: rgb(var(--outline) / 30%);
  }

  .biography {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .skeleton-bio {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .skeleton.line {
    display: block;
    border-radius: 4px;
  }

  .skeleton-rail {
    display: flex;
    flex-direction: column;
    gap: 15px;
  }

  .rail-title-block {
    display: block;
    width: 120px;
    height: 18px;
    border-radius: 4px;
  }

  .skeleton-posters {
    display: flex;
    gap: 10px;
    overflow: hidden;
  }

  .skeleton-poster {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .skeleton-poster > .skeleton:first-child {
    display: block;
  }

  .skeleton.label {
    display: block;
    width: 82%;
    height: 16px;
    border-radius: 6px;
  }

  .skeleton.detail {
    display: block;
    width: 46%;
    height: 12px;
    border-radius: 6px;
  }

  /* Narrow: 48 dp from the top, the hero then the rails 24 dp apart. */
  .narrow {
    position: relative;
    display: flex;
    flex-direction: column;
    padding-top: 48px;
  }

  .hero {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 0 20px;
    transform-origin: center;
  }

  .hero-avatar {
    flex: none;
  }

  /* `headlineSmall` Bold, -0.5 sp, two lines (one in the skeleton). */
  .narrow-name {
    font-family: system-ui, sans-serif;
    margin-top: 16px;
    margin-bottom: 8px;
    color: var(--nuvio-text);
    font-size: calc(24px * var(--nuvio-font-scale));
    line-height: calc(32px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(-0.5px * var(--nuvio-font-scale));
    text-align: center;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .narrow-name.one-line {
    margin-bottom: 12px;
    -webkit-line-clamp: 1;
    line-clamp: 1;
    letter-spacing: 0;
  }

  .hero-info {
    margin-bottom: 2px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    text-align: center;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .hero-bio {
    width: 100%;
    margin-top: 12px;
  }

  .narrow-skeleton-lines {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    width: 100%;
  }

  .narrow-skeleton-bio {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
    margin-top: 12px;
  }

  .narrow-rail {
    margin-top: 24px;
  }

  .narrow-skeleton-rail {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 24px;
  }

  .narrow-skeleton-rail .rail-title-block {
    margin-left: 20px;
  }

  .narrow-end {
    height: 32px;
  }

  /* `PersonDetailError`: centred titleLarge, bodyMedium message, Retry button 24 dp below. */
  .error {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 100vh;
    text-align: center;
  }

  .error-title {
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .error-message {
    margin-top: 8px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .retry {
    margin-top: 24px;
    min-height: 40px;
    padding: 10px 24px;
    border: 0;
    border-radius: 20px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }
</style>

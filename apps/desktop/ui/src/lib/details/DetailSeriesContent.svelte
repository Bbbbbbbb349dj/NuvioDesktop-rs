<script lang="ts">
  import { isEpisodicType } from "./episodicType";
  import { t } from "../i18n.svelte";
  import { APP_FEATURE_POLICY } from "../appFeaturePolicy";

  import { fade } from "svelte/transition";
  import { untrack } from "svelte";
  import { fastOutSlowInEasing } from "../motion";
  import ShelfRow from "../ShelfRow.svelte";
  import Icon from "../Icon.svelte";
  import { ratingLogo } from "./ratingDisplay";
  import { storageKey } from "../session.svelte";
  import {
    imageUrl,
    type EpisodeRatingsVisibility,
    type EpisodeWatchState,
    type MetaDetails,
    type MetaEpisodeCardStyle,
    type MetaVideo,
  } from "../api";
  import { formatCompactReleaseDate, formatReleaseDateForDisplay, parseReleaseEpochMs } from "../release";
  import type { PosterZoomAnchor } from "../NuvioPosterZoomActionOverlay.svelte";
  import { cardDepthCss, isCardDepthEnabledFor } from "../cardDepth.svelte";

  // Port of `DetailSeriesContent` with `SeriesSeasonSelector`, `SeasonPosterScrollRow`,
  // `SeasonTextChipScrollRow`, `EpisodeHorizontalCard` and, for the List card style
  // (`DetailSeriesListHeader` / `DetailSeriesListEpisode`), `EpisodeListCard`.
  let {
    meta,
    width,
    pagePadding,
    cornerRadius,
    watchStates = [],
    episodeCardStyle = "Horizontal",
    episodeRatingsVisibility = "SHOW_ALL",
    blurUnwatchedEpisodes = false,
    focusedEpisode = null,
    preferredSeasonNumber = null,
    preferredEpisodeNumber = null,
    onBackdrop = true,
    onEpisodeClick,
    onEpisodeLongPress,
    onSeasonLongPress,
  }: {
    meta: MetaDetails;
    /** Section width (`BoxWithConstraints.maxWidth`). */
    width: number;
    /** `horizontalScrollPadding`: rows bleed to the page edge with this inner padding. */
    pagePadding: number;
    /** `PosterCardStyle.cornerRadiusDp`. */
    cornerRadius: number;
    /** Watched badge and progress bar per episode, aligned with `meta.videos`. */
    watchStates?: EpisodeWatchState[];
    /** `MetaScreenSettingsUiState.episodeCardStyle`. */
    episodeCardStyle?: MetaEpisodeCardStyle;
    episodeRatingsVisibility?: EpisodeRatingsVisibility;
    /** Unwatched episodes' artwork blurred 18 dp. */
    blurUnwatchedEpisodes?: boolean;
    focusedEpisode?: MetaVideo | null;
    /** `preferredEpisodeSeasonNumber` / `preferredEpisodeNumber`: the series action's episode. */
    preferredSeasonNumber?: number | null;
    preferredEpisodeNumber?: number | null;
    /** `LocalOnBackdrop`, for the selected chip's `backdropControlColor`. */
    onBackdrop?: boolean;
    onEpisodeClick: (video: MetaVideo) => void;
    /** `onEpisodeLongPress` / secondary click, with the episode card as the zoom anchor. */
    onEpisodeLongPress: (video: MetaVideo, anchor: PosterZoomAnchor) => void;
    /** `onSeasonLongPress` / secondary click on a season poster or chip. */
    onSeasonLongPress: (season: number) => void;
  } = $props();

  const watchStateOf = (video: MetaVideo): EpisodeWatchState | undefined =>
    watchStates[meta.videos.indexOf(video)];

  // `combinedClickable(onLongClick)` + `secondaryClick`: a 500 ms press or a right click opens the
  // sheet, and the click that ends a long press is swallowed.
  const LONG_PRESS_MS = 500;
  let pressTimer: ReturnType<typeof setTimeout> | undefined;
  let longPressed = false;

  /** The card the current press started on (the episode zoom anchor). */
  let pressElement: HTMLElement | null = null;

  function episodeAnchor(): PosterZoomAnchor | null {
    const element = pressElement;
    if (!element) return null;
    return { element, cornerRadius, imageUrl: element.querySelector("img")?.src ?? null };
  }

  function longPressEpisode(video: MetaVideo) {
    const anchor = episodeAnchor();
    if (anchor) onEpisodeLongPress(video, anchor);
  }

  let pressOrigin: { x: number; y: number } | null = null;

  function onPointerDown(event: PointerEvent, action: () => void) {
    if (event.button !== 0) return;
    pressElement = event.currentTarget as HTMLElement;
    longPressed = false;
    pressOrigin = { x: event.clientX, y: event.clientY };
    clearTimeout(pressTimer);
    pressTimer = setTimeout(() => {
      longPressed = true;
      pressOrigin = null;
      action();
    }, LONG_PRESS_MS);
  }

  // A press that moves past the 8 dp slop is a drag (the row's or, TST-10, the page's), which
  // consumes the pointer in Compose and cancels the long press, as on the poster and Continue
  // Watching cards.
  function onPressPointerMove(event: PointerEvent) {
    if (!pressOrigin) return;
    if (Math.hypot(event.clientX - pressOrigin.x, event.clientY - pressOrigin.y) > 8) cancelPress();
  }

  function cancelPress() {
    clearTimeout(pressTimer);
    pressOrigin = null;
  }

  function onPressClick(action: () => void) {
    cancelPress();
    if (longPressed) {
      longPressed = false;
      return;
    }
    action();
  }

  function onContextMenu(event: MouseEvent, action: () => void) {
    event.preventDefault();
    pressElement = event.currentTarget as HTMLElement;
    cancelPress();
    action();
  }

  type SeasonViewMode = "Posters" | "Text";
  const VIEW_MODE_KEY = storageKey("nuvio.seasonViewMode");

  // `seasonSortKey`: specials (<= 0) last.
  const seasonKey = (season: number) => (season <= 0 ? Number.MAX_SAFE_INTEGER : season);
  const grouped = $derived.by(() => {
    const map = new Map<number, MetaVideo[]>();
    for (const video of meta.videos) {
      if (video.season === null && video.episode === null) continue;
      const season = video.season ?? 0;
      const list = map.get(season) ?? [];
      list.push(video);
      map.set(season, list);
    }
    for (const list of map.values()) list.sort((a, b) => (a.episode ?? 0) - (b.episode ?? 0));
    return map;
  });
  const seasons = $derived([...grouped.keys()].sort((a, b) => seasonKey(a) - seasonKey(b)));
  let selectedOverride = $state<number | null>(null);
  let episodeRowElement = $state<HTMLDivElement | null>(null);
  const focusedSeason = $derived(focusedEpisode ? (focusedEpisode.season ?? 0) : null);
  // `defaultSeason = (focusedSeason ?: preferredSeasonNumber)?.takeIf { it in groupedEpisodes }
  // ?: seasons.first()` (`DetailSeriesContent.kt:176-183`).
  const defaultSeason = $derived.by(() => {
    const preferred = focusedSeason ?? preferredSeasonNumber;
    return preferred !== null && grouped.has(preferred) ? preferred : (seasons[0] ?? 0);
  });
  const currentSeason = $derived(
    selectedOverride !== null && grouped.has(selectedOverride) ? selectedOverride : defaultSeason,
  );

  // `AnimatedContent` direction: +1 towards a later season, -1 towards an earlier one.
  let seasonDirection = 1;
  let shownSeason: number | null = null;
  $effect.pre(() => {
    const season = currentSeason;
    untrack(() => {
      if (shownSeason !== null && shownSeason !== season) {
        seasonDirection = seasons.indexOf(season) >= seasons.indexOf(shownSeason) ? 1 : -1;
      }
      shownSeason = season;
    });
  });
  // `fadeIn(tween(220)) + slideInHorizontally(tween(220)) { dir * it / 5 }`.
  function seasonIn(_node: Element) {
    const direction = seasonDirection;
    return {
      duration: 220,
      easing: fastOutSlowInEasing,
      css: (t: number) => `opacity:${t};transform:translateX(${(1 - t) * direction * 20}%)`,
    };
  }
  // `fadeOut(tween(170)) + slideOutHorizontally(tween(170)) { -dir * it / 5 }`.
  function seasonOut(_node: Element) {
    const direction = seasonDirection;
    return {
      duration: 170,
      easing: fastOutSlowInEasing,
      css: (t: number) => `opacity:${t};transform:translateX(${(1 - t) * -direction * 20}%)`,
    };
  }

  // `EpisodeHorizontalRow`: without a focused episode, the row starts at the series action's
  // episode (`preferredEpisodeNumberForSeason`, `scrollToItem`), `DetailSeriesContent.kt:745-759`.
  $effect(() => {
    const container = episodeRowElement;
    const season = currentSeason;
    if (!container || focusedEpisode || preferredEpisodeNumber === null || season !== preferredSeasonNumber) return;
    const target = (grouped.get(season) ?? []).find((video) => video.episode === preferredEpisodeNumber);
    if (!target) return;
    requestAnimationFrame(() => {
      const button = Array.from(container.querySelectorAll<HTMLElement>("[data-episode-id]")).find(
        (element) => element.dataset.episodeId === target.id,
      );
      if (!button) return;
      const padding = Number.parseFloat(getComputedStyle(container).paddingLeft) || 0;
      const offset = button.getBoundingClientRect().left - container.getBoundingClientRect().left;
      container.scrollLeft = container.scrollLeft + offset - padding;
    });
  });

  $effect(() => {
    const target = focusedEpisode;
    const container = episodeRowElement;
    if (!target || !container) return;
    if ((target.season ?? 0) !== currentSeason) return;
    requestAnimationFrame(() => {
      const button = Array.from(container.querySelectorAll<HTMLElement>("[data-episode-id]")).find(
        (element) => element.dataset.episodeId === target.id,
      );
      if (!button) return;
      button.scrollIntoView({ block: "nearest", inline: "center", behavior: "smooth" });
      button.focus({ preventScroll: true });
    });
  });
  let viewMode = $state<SeasonViewMode>(
    (localStorage.getItem(VIEW_MODE_KEY) as SeasonViewMode | null) ?? "Posters",
  );

  const seasonLabel = (season: number) => (season <= 0 ? t("episodes_specials") : t("episodes_season", season));
  // `resolveSeasonPoster`: an episode's season poster, then `seasonPosters`.
  function seasonPoster(season: number): string | null {
    const fromEpisode = grouped.get(season)?.find((video) => video.seasonPoster?.trim())?.seasonPoster;
    if (fromEpisode) return fromEpisode;
    const keyed = meta.seasonPosters.find(([number]) => number === season)?.[1];
    return keyed?.trim() ? keyed : null;
  }
  const hasSeasonPosters = $derived(seasons.some((season) => seasonPoster(season) !== null));

  // `seriesContentSizing` (season selector values).
  const sizing = $derived(
    width >= 1440
      ? { header: 28, toggle: 16, gap: 20, chipRadius: 16, chipPadX: 20, chipPadY: 16, chipText: 16, posterW: 140, posterH: 210, posterRadius: 16 }
      : width >= 1024
        ? { header: 26, toggle: 15, gap: 18, chipRadius: 14, chipPadX: 18, chipPadY: 14, chipText: 15, posterW: 130, posterH: 195, posterRadius: 14 }
        : width >= 768
          ? { header: 24, toggle: 14, gap: 16, chipRadius: 12, chipPadX: 16, chipPadY: 12, chipText: 17, posterW: 120, posterH: 180, posterRadius: 12 }
          : { header: 18, toggle: 12, gap: 16, chipRadius: 12, chipPadX: 16, chipPadY: 12, chipText: 15, posterW: 100, posterH: 150, posterRadius: 8 },
  );
  const isEpisodic = $derived(isEpisodicType(meta.type));
  // `seriesContentSizing` (the List card values).
  const list = $derived(
    width >= 1440
      ? { h: 200, imageW: 200, padX: 20, padY: 18, spacing: 8, title: 18, titleLh: 24, titleLines: 3, body: 15, bodyLh: 22, lines: 4, meta: 13, badge: 13, badgeR: 6, badgeX: 8, badgeY: 4 }
      : width >= 1024
        ? { h: 180, imageW: 180, padX: 18, padY: 16, spacing: 8, title: 17, titleLh: 22, titleLines: 3, body: 14, bodyLh: 20, lines: 4, meta: 12, badge: 12, badgeR: 5, badgeX: 7, badgeY: 3 }
        : width >= 768
          ? { h: 160, imageW: 160, padX: 16, padY: 14, spacing: 6, title: 16, titleLh: 20, titleLines: 3, body: 14, bodyLh: 20, lines: 3, meta: 12, badge: 11, badgeR: 4, badgeX: 6, badgeY: 2 }
          : { h: 120, imageW: 120, padX: 12, padY: 12, spacing: 4, title: 15, titleLh: 18, titleLines: 2, body: 13, bodyLh: 18, lines: 2, meta: 12, badge: 11, badgeR: 4, badgeX: 6, badgeY: 2 },
  );
  // `rememberEpisodeHorizontalCardMetrics`.
  const card = $derived(
    width >= 1300
      ? { gap: 18, w: 420, h: 256, pad: 16, padBottom: 18, title: 18, titleLh: 24, body: 14, bodyLh: 20, lines: 3, meta: 12, badge: 11, badgeR: 8, badgeX: 10, badgeY: 5, logoW: 28, logoH: 14 }
      : width >= 1000
        ? { gap: 16, w: 384, h: 236, pad: 14, padBottom: 16, title: 17, titleLh: 22, body: 13, bodyLh: 18, lines: 3, meta: 12, badge: 10, badgeR: 7, badgeX: 9, badgeY: 4, logoW: 26, logoH: 13 }
        : width >= 760
          ? { gap: 14, w: 340, h: 212, pad: 12, padBottom: 14, title: 16, titleLh: 21, body: 12, bodyLh: 17, lines: 2, meta: 11, badge: 10, badgeR: 6, badgeX: 8, badgeY: 4, logoW: 24, logoH: 12 }
          : { gap: 12, w: 296, h: 184, pad: 10, padBottom: 12, title: 14, titleLh: 19, body: 11, bodyLh: 15, lines: 2, meta: 10, badge: 9, badgeR: 5, badgeX: 7, badgeY: 3, logoW: 22, logoH: 11 },
  );

  // `EpisodeAvailabilityBadge`: shown unless the episode is available and has not a future
  // release (`isEpisodeReleaseAired(released) != false`).
  function isUnavailable(video: MetaVideo): boolean {
    if (!video.available) return true;
    const releaseMs = parseReleaseEpochMs(video.released);
    return releaseMs !== null && releaseMs > Date.now();
  }
  const unavailableLabel = $derived(t("episodes_unavailable").toLocaleUpperCase());

  function toggleViewMode() {
    viewMode = viewMode === "Posters" ? "Text" : "Posters";
    localStorage.setItem(VIEW_MODE_KEY, viewMode);
  }

  // `localizedEpisodeTitle` (`LocalizedUiText.kt:76-83`): a generic "Episode N" title becomes
  // "<streams_episode_fallback_title> N" in the app language.
  function episodeTitle(video: MetaVideo): string {
    const title = video.title.trim();
    if (!title) return video.title;
    const generic = /^episode\s+(\d+)$/i.exec(title);
    if (!generic) return title;
    const number = Number.parseInt(generic[1], 10);
    return `${t("streams_episode_fallback_title")} ${Number.isNaN(number) ? (video.episode ?? generic[1]) : number}`;
  }
  // `MetaVideo.episodeBadge` → `localizedSeasonEpisodeCode` (`LocalizedUiText.kt:85-96`).
  function episodeBadge(video: MetaVideo): string {
    if (video.season !== null && video.episode !== null) {
      return t("compose_player_episode_code_full", video.season, video.episode);
    }
    if (video.episode !== null) return t("compose_player_episode_code_episode_only", video.episode);
    return video.season !== null ? "" : t("details_episode_badge_file");
  }
  // `formatRuntimeFromMinutes`.
  function runtime(minutes: number | null): string | null {
    if (!minutes || minutes <= 0) return null;
    const h = Math.floor(minutes / 60);
    const m = minutes % 60;
    return h > 0 && m > 0 ? `${h}h ${m}m` : h > 0 ? `${h}h` : `${m}m`;
  }
  // `formatCompactReleaseDate`: abbreviated month with the year.
  function compactDate(raw: string | null): string | null {
    if (!raw) return null;
    return formatCompactReleaseDate(raw);
  }
  // `formatEpisodeRating`: one decimal, shown as `EpisodeRatingsVisibility.showRating(isWatched)`.
  function rating(value: number | null, watched: boolean): string | null {
    const visible =
      episodeRatingsVisibility === "SHOW_ALL" ||
      (episodeRatingsVisibility === "HIDE_UNWATCHED_EPISODES" && watched);
    return visible && value !== null && value > 0 ? (Math.round(value * 10) / 10).toFixed(1) : null;
  }
</script>

<svelte:window onpointermove={onPressPointerMove} />

<div class="series" class:on-backdrop={onBackdrop} style={`--page-pad:${pagePadding}px`}>
  {#if seasons.length > 1}
    <!-- `SeriesSeasonSelector` -->
    <div class="selector">
      <div class="selector-head">
        <h2 class="seasons-title" style={`font-size:calc(${sizing.header}px * var(--nuvio-font-scale))`}>{t("details_seasons")}</h2>
        {#if hasSeasonPosters}
          <button type="button" class="view-toggle" style={`font-size:calc(${sizing.toggle}px * var(--nuvio-font-scale))`} onclick={toggleViewMode}>
            {viewMode === "Posters" ? t("details_season_view_posters") : t("details_season_view_text")}
          </button>
        {/if}
      </div>
      <ShelfRow rowClass="scroll-row" rowStyle={`gap:${sizing.gap}px`}>
        {#if hasSeasonPosters && viewMode === "Posters"}
          {#each seasons as season (season)}
            {@const poster = seasonPoster(season) ?? meta.poster ?? meta.background}
            <button
              type="button"
              class="season-poster"
              class:selected={season === currentSeason}
              style={`width:${sizing.posterW}px`}
              onclick={() => onPressClick(() => (selectedOverride = season))}
              onpointerdown={(event) => onPointerDown(event, () => onSeasonLongPress(season))}
              onpointerup={cancelPress}
              onpointerleave={cancelPress}
              oncontextmenu={(event) => onContextMenu(event, () => onSeasonLongPress(season))}
            >
              <span
                class="season-poster-art"
                style={`height:${sizing.posterH}px;border-radius:${sizing.posterRadius}px`}
              >
                {#if poster}
                  <img src={imageUrl(poster, "posterGrid")} alt={seasonLabel(season)} loading="lazy" />
                {:else}
                  <span class="season-poster-fallback">{seasonLabel(season)}</span>
                {/if}
              </span>
              <span class="season-poster-label" style={`font-size:calc(${sizing.chipText}px * var(--nuvio-font-scale))`}>{seasonLabel(season)}</span>
            </button>
          {/each}
        {:else}
          {#each seasons as season (season)}
            <button
              type="button"
              class="season-chip"
              class:selected={season === currentSeason}
              style={`border-radius:${sizing.chipRadius}px;padding:${sizing.chipPadY}px ${sizing.chipPadX}px;font-size:calc(${sizing.chipText}px * var(--nuvio-font-scale))`}
              onclick={() => onPressClick(() => (selectedOverride = season))}
              onpointerdown={(event) => onPointerDown(event, () => onSeasonLongPress(season))}
              onpointerup={cancelPress}
              onpointerleave={cancelPress}
              oncontextmenu={(event) => onContextMenu(event, () => onSeasonLongPress(season))}
            >
              {seasonLabel(season)}
            </button>
          {/each}
        {/if}
      </ShelfRow>
    </div>
  {/if}

  <!-- `AnimatedContent(currentSeason)`: the new season fades and slides in (220 ms) from the side
       of the newer season while the old one leaves the other way (170 ms), overlapping. -->
  <div class="season-stack">
  {#key currentSeason}
  <div class="season-content" in:seasonIn out:seasonOut>
    {#if seasons.length <= 1}
      <!-- `DetailSectionTitle` -->
      <h2 class="section-title">{meta.type !== "series" && currentSeason <= 0 ? t("details_videos") : seasonLabel(currentSeason)}</h2>
    {/if}
    {#if episodeCardStyle === "List"}
      <!-- `DetailSeriesListEpisode` items: 12 dp apart. -->
      <div class="episode-list">
        {#each grouped.get(currentSeason) ?? [] as video, index (`${video.season}:${video.episode}:${video.id}#${index}`)}
          {@const art = video.thumbnail ?? meta.background ?? meta.poster}
          {@const watchState = watchStateOf(video)}
          {@const watched = watchState?.watched ?? false}
          {@const ratingLabel = rating(video.rating, watched)}
          {@const dateLabel = video.released ? formatReleaseDateForDisplay(video.released) : null}
          {@const progress = watchState?.progressFraction ?? null}
          <!-- `EpisodeListCard` -->
          <button
            type="button"
            class="list-card"
            style={`height:${list.h}px;border-radius:${cornerRadius}px`}
            onclick={() => onPressClick(() => onEpisodeClick(video))}
            onpointerdown={(event) => onPointerDown(event, () => longPressEpisode(video))}
            onpointerup={cancelPress}
            onpointerleave={cancelPress}
            oncontextmenu={(event) => onContextMenu(event, () => longPressEpisode(video))}
          >
            <span
              class="list-image"
              style={`width:${list.imageW}px;border-radius:${cornerRadius}px 0 0 ${cornerRadius}px`}
            >
              {#if art}
                <img
                  class="episode-art"
                  class:blurred={isEpisodic && blurUnwatchedEpisodes && !watched}
                  src={imageUrl(art, "posterGrid")}
                  alt={video.title}
                  loading="lazy"
                />
              {/if}
              {#if isEpisodic}
                <span
                  class="code-badge list-badge"
                  style={`font-size:calc(${list.badge}px * var(--nuvio-font-scale));border-radius:${list.badgeR}px;padding:${list.badgeY}px ${list.badgeX}px`}
                  >{episodeBadge(video)}</span
                >
              {/if}
              {#if watched}
                <span class="watched-badge" transition:fade style="top:8px;right:8px" aria-label={t("episodes_cd_watched")}>
                  <Icon name="check" size={12} />
                </span>
              {/if}
              {#if watched && watchState?.rewatched}
                <!-- `NuvioRewatchBadge`: 4 dp before the watched badge. -->
                <span class="watched-badge" transition:fade style="top:8px;right:32px" aria-label={t("episode_cd_rewatched")}>
                  <Icon name="refresh" size={14} />
                </span>
              {/if}
              {#if isUnavailable(video)}
                <!-- `EpisodeAvailabilityBadge`: bottom start, 8 dp in (24 dp above a progress bar). -->
                <span class="availability-badge" style={`left:8px;bottom:${progress !== null ? 24 : 8}px;max-width:calc(100% - 16px)`}
                  >{unavailableLabel}</span
                >
              {/if}
            </span>
            <span
              class="list-body"
              style={`padding:${list.padY}px ${list.padX}px;gap:${list.spacing}px`}
            >
              <span
                class="list-title"
                style={`font-size:calc(${list.title}px * var(--nuvio-font-scale));line-height:calc(${list.titleLh}px * var(--nuvio-font-scale));-webkit-line-clamp:${list.titleLines};line-clamp:${list.titleLines}`}
                >{episodeTitle(video)}</span
              >
              {#if dateLabel || ratingLabel}
                <span class="list-meta" style={`font-size:calc(${list.meta}px * var(--nuvio-font-scale))`}>
                  {#if dateLabel}<span class="list-date">{dateLabel}</span>{/if}
                  {#if ratingLabel}
                    <span class="episode-rating">
                      {#if APP_FEATURE_POLICY.imdbRatingLogoEnabled}<img {...ratingLogo("rating_imdb")} alt={t("source_imdb")} style="width:24px;height:12px" />{/if}{ratingLabel}
                    </span>
                  {/if}
                </span>
              {/if}
              {#if video.overview?.trim()}
                <span
                  class="list-overview"
                  style={`font-size:calc(${list.body}px * var(--nuvio-font-scale));line-height:calc(${list.bodyLh}px * var(--nuvio-font-scale));-webkit-line-clamp:${list.lines};line-clamp:${list.lines}`}
                  >{video.overview}</span
                >
              {/if}
            </span>
            {#if progress !== null}
              <!-- `NuvioProgressBar`: 5 dp, under the image, onBackground 0.14 track. -->
              <span class="list-progress" style={`width:${list.imageW - 24}px`}>
                <span class="episode-progress-fill" style={`width:${Math.min(Math.max(progress, 0), 1) * 100}%`}></span>
              </span>
            {/if}
          </button>
        {/each}
      </div>
    {:else}
    <!-- `EpisodeHorizontalRow` -->
    <ShelfRow rowClass="scroll-row episodes" showScrollbar bind:rowElement={episodeRowElement} rowStyle={`gap:${card.gap}px`}>
      {#each grouped.get(currentSeason) ?? [] as video, index (`${video.season}:${video.episode}:${video.id}#${index}`)}
        {@const art = video.thumbnail ?? meta.background ?? meta.poster}
        {@const runtimeLabel = runtime(video.runtime)}
        {@const watchState = watchStateOf(video)}
        {@const ratingLabel = rating(video.rating, watchState?.watched ?? false)}
        {@const dateLabel = compactDate(video.released)}
        {@const progress = watchState?.progressFraction ?? null}
        <button
          type="button"
          class="episode"
          data-episode-id={video.id}
          class:card-depth={isCardDepthEnabledFor("episode_cards")}
          class:card-depth-fallback={!isCardDepthEnabledFor("episode_cards")}
          style={`width:${card.w}px;height:${card.h}px;border-radius:${cornerRadius}px;${cardDepthCss("episode_cards")}`}
          onclick={() => onPressClick(() => onEpisodeClick(video))}
          onpointerdown={(event) => onPointerDown(event, () => longPressEpisode(video))}
          onpointerup={cancelPress}
          onpointerleave={cancelPress}
          oncontextmenu={(event) => onContextMenu(event, () => longPressEpisode(video))}
        >
          {#if art}
            <img
              class="episode-art"
              class:blurred={isEpisodic && blurUnwatchedEpisodes && !watchState?.watched}
              src={imageUrl(art, "posterGrid")}
              alt={video.title}
              loading="lazy"
            />
          {/if}
          <span class="episode-scrim"></span>
          {#if watchState?.watched}
            <!-- `NuvioAnimatedWatchedBadge` (top end, inset by the content padding), faded in. -->
            <span class="watched-badge" transition:fade style={`top:${card.pad}px;right:${card.pad}px`} aria-label={t("episodes_cd_watched")}>
              <Icon name="check" size={12} />
            </span>
          {/if}
          {#if watchState?.watched && watchState.rewatched}
            <!-- `NuvioRewatchBadge`: 4 dp before the watched badge. -->
            <span class="watched-badge" transition:fade style={`top:${card.pad}px;right:${card.pad + 24}px`} aria-label={t("episode_cd_rewatched")}>
              <Icon name="refresh" size={14} />
            </span>
          {/if}
          {#if isUnavailable(video)}
            <!-- `EpisodeAvailabilityBadge`: top end, or top start when the watched badge is there. -->
            <span
              class="availability-badge"
              style={`top:${card.pad}px;${watchState?.watched ? "left" : "right"}:${card.pad}px;max-width:calc(100% - ${card.pad * 2}px)`}
              >{unavailableLabel}</span
            >
          {/if}
          <span
            class="episode-body"
            style={`padding:${card.pad}px ${card.pad}px ${progress !== null ? 18 : card.padBottom}px`}
          >
            {#if isEpisodic}
              <span
                class="code-badge"
                style={`font-size:calc(${card.badge}px * var(--nuvio-font-scale));border-radius:${card.badgeR}px;padding:${card.badgeY}px ${card.badgeX}px`}
                >{episodeBadge(video)}</span
              >
            {/if}
            <span class="episode-title" style={`font-size:calc(${card.title}px * var(--nuvio-font-scale));line-height:calc(${card.titleLh}px * var(--nuvio-font-scale))`}
              >{episodeTitle(video)}</span
            >
            {#if video.overview?.trim()}
              <span
                class="episode-overview"
                style={`font-size:calc(${card.body}px * var(--nuvio-font-scale));line-height:calc(${card.bodyLh}px * var(--nuvio-font-scale));-webkit-line-clamp:${card.lines};line-clamp:${card.lines}`}
                >{video.overview}</span
              >
            {/if}
            {#if runtimeLabel || ratingLabel || dateLabel}
              <span class="episode-meta" style={`font-size:calc(${card.meta}px * var(--nuvio-font-scale))`}>
                {#if runtimeLabel}<span class="meta-muted">{runtimeLabel}</span>{/if}
                {#if ratingLabel}
                  <span class="episode-rating">
                    {#if APP_FEATURE_POLICY.imdbRatingLogoEnabled}
                      <img
                        {...ratingLogo("rating_imdb")}
                        alt={t("source_imdb")}
                        style={`width:${card.logoW}px;height:${card.logoH}px`}
                      />
                    {/if}{ratingLabel}
                  </span>
                {/if}
                <span class="spacer"></span>
                {#if dateLabel}<span class="meta-muted">{dateLabel}</span>{/if}
              </span>
            {/if}
          </span>
          {#if progress !== null}
            <!-- Episode progress: 4 dp pill, 8 dp from the bottom, inset by the content padding. -->
            <span class="episode-progress" style={`left:${card.pad}px;right:${card.pad}px`}>
              <span class="episode-progress-fill" style={`width:${Math.min(Math.max(progress, 0), 1) * 100}%`}></span>
            </span>
          {/if}
        </button>
      {/each}
    </ShelfRow>
    {/if}
  </div>
  {/key}
  </div>
</div>

<style>
  /* Column spaced 12 dp on desktop. */
  .series {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .selector {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .selector-head {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  /* `titleLarge` at seasonHeaderSize, SemiBold, onBackground. */
  .seasons-title {
    margin: 0;
    color: var(--nuvio-text);
    line-height: 1.2;
    font-weight: 600;
  }

  /* `SeasonViewModeToggle`: radius 8, surfaceVariant 0.35, white 0.2 border, 6 × 10 dp, labelLarge
     SemiBold, onSurfaceVariant. */
  .view-toggle {
    border: 1px solid rgb(255 255 255 / 20%);
    border-radius: 8px;
    padding: 6px 10px;
    background: color-mix(in srgb, var(--nuvio-surface-card) 35%, transparent);
    color: var(--nuvio-text-muted);
    font: inherit;
    font-weight: 600;
    line-height: calc(18px * var(--nuvio-font-scale));
    cursor: pointer;
  }

  /* Rows bleed to the page edge with the page padding inside (`nuvioHorizontalScrollBleed`). */
  :global(.scroll-row) {
    display: flex;
    overflow-x: auto;
    margin: 0 calc(-1 * var(--page-pad));
    padding: 0 var(--page-pad) 4px;
    scrollbar-width: none;
  }

  :global(.scroll-row.episodes) {
    padding-bottom: 0;
  }

  .season-poster {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  /* surfaceVariant 0.5, 1 dp white 0.1 border, 2 dp primary when selected. */
  .season-poster-art {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    overflow: hidden;
    box-sizing: border-box;
    background: color-mix(in srgb, var(--nuvio-surface-card) 50%, transparent);
    border: 1px solid rgb(255 255 255 / 10%);
  }

  .season-poster.selected .season-poster-art {
    border: 2px solid var(--nuvio-accent);
  }

  .season-poster-art img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .season-poster-fallback {
    padding: 0 12px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    text-align: center;
  }

  .season-poster-label {
    color: var(--nuvio-text-muted);
    font-weight: 600;
    line-height: calc(20px * var(--nuvio-font-scale));
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .season-poster.selected .season-poster-label,
  .season-chip.selected {
    color: var(--nuvio-text);
    font-weight: 700;
  }

  /* Text chips: surfaceVariant 0.6 behind the selected one. */
  .season-chip {
    flex: none;
    border: 0;
    background: transparent;
    color: var(--nuvio-text-muted);
    font: inherit;
    font-weight: 600;
    line-height: calc(22px * var(--nuvio-font-scale));
    white-space: nowrap;
    cursor: pointer;
  }

  /* `backdropControlColor(surfaceVariant.copy(alpha = 0.6f))`: textPrimary at the hover opacity
     (8%) on the Dominant and Cinematic backgrounds, surfaceVariant at 0.6 on Normal. */
  .season-chip.selected {
    background: color-mix(in srgb, var(--nuvio-surface-card) 60%, transparent);
  }

  .series.on-backdrop .season-chip.selected {
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
  }

  /* The sliding panes stay inside the page: clipped at the page edges (the rows bleed there). */
  .season-stack {
    display: grid;
    min-width: 0;
    margin: 0 calc(-1 * var(--page-pad));
    padding: 0 var(--page-pad);
    overflow-x: clip;
  }

  .season-stack > .season-content {
    grid-area: 1 / 1;
    min-width: 0;
  }

  .season-content {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  /* `DetailSectionTitle`: titleLarge at 22 sp (>= 720 dp), SemiBold. */
  .section-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* `EpisodeHorizontalCard`: surfaceVariant 0.45, artwork cropped, bottom scrim. */
  .episode {
    position: relative;
    flex: none;
    overflow: hidden;
    padding: 0;
    border: 0;
    background: color-mix(in srgb, var(--nuvio-surface-card) 45%, transparent);
    color: #fff;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .episode:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .episode-art {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* `blurUnwatchedEpisodes`: `Modifier.blur(18.dp)` on unwatched artwork. */
  .episode-art.blurred {
    filter: blur(18px);
  }

  .episode-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  /* `EpisodeListCard`: surfaceVariant 0.45, 1 dp white 0.1 border, image then text. */
  .list-card {
    position: relative;
    display: flex;
    width: 100%;
    overflow: hidden;
    padding: 0;
    border: 1px solid rgb(255 255 255 / 10%);
    background: color-mix(in srgb, var(--nuvio-surface-card) 45%, transparent);
    color: var(--nuvio-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .list-card:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .list-image {
    position: relative;
    flex: none;
    height: 100%;
    overflow: hidden;
    background: var(--nuvio-surface);
  }

  /* Black 0.85, 8 dp from the top start. */
  .list-badge {
    position: absolute;
    top: 8px;
    left: 8px;
    background: rgb(0 0 0 / 85%);
  }

  .list-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  /* titleMedium Bold, onSurface. */
  .list-title {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    font-weight: 700;
  }

  .list-meta {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  /* labelMedium Medium, onSurfaceVariant 0.8. */
  .list-date {
    overflow: hidden;
    color: color-mix(in srgb, var(--nuvio-text-muted) 80%, transparent);
    font-weight: 500;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  /* bodyMedium, onSurfaceVariant. */
  .list-overview {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    color: var(--nuvio-text-muted);
  }

  .list-progress {
    position: absolute;
    bottom: 10px;
    left: 12px;
    height: 5px;
    overflow: hidden;
    border-radius: 999px;
    background: color-mix(in srgb, var(--nuvio-text) 14%, transparent);
  }

  .episode-scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      180deg,
      transparent 0%,
      transparent 42%,
      rgb(0 0 0 / 20%) 56%,
      rgb(0 0 0 / 45%) 70%,
      rgb(0 0 0 / 68%) 84%,
      rgb(0 0 0 / 92%) 100%
    );
  }

  .episode-body {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
  }

  /* `NuvioAnimatedWatchedBadge`: 20 dp circle in the accent brush, 12 dp check in onSecondary. */
  .watched-badge {
    position: absolute;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--nuvio-accent-gradient, var(--nuvio-accent));
    color: var(--nuvio-on-accent);
  }

  /* White 0.22 track, primary fill. */
  .episode-progress {
    position: absolute;
    bottom: 8px;
    height: 4px;
    overflow: hidden;
    border-radius: 999px;
    background: rgb(255 255 255 / 22%);
  }

  .episode-progress-fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--nuvio-accent);
  }

  /* `EpisodeCodeBadge`: black 0.42, labelMedium SemiBold, white 0.9. */
  /* `EpisodeAvailabilityBadge`: 0xCC5D4037, 4 dp corners, 6 × 3 dp, labelSmall SemiBold white,
     one line. */
  .availability-badge {
    font-family: system-ui, sans-serif;
    position: absolute;
    z-index: 1;
    padding: 3px 6px;
    border-radius: 4px;
    background: rgb(93 64 55 / 80%);
    color: #fff;
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    box-sizing: border-box;
  }

  .code-badge {
    background: rgb(0 0 0 / 42%);
    color: rgb(255 255 255 / 90%);
    font-weight: 600;
    line-height: 1.3;
  }

  /* titleMedium ExtraBold, white, two lines. */
  .episode-title {
    font-weight: 800;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* bodySmall, white 0.86. */
  .episode-overview {
    font-family: system-ui, sans-serif;
    color: rgb(255 255 255 / 86%);
    display: -webkit-box;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .episode-meta {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    font-family: system-ui, sans-serif;
    font-weight: 500;
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .meta-muted {
    color: rgb(255 255 255 / 78%);
    white-space: nowrap;
  }

  .episode-rating {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: #f5c518;
    font-weight: 600;
  }

  .episode-rating img {
    object-fit: contain;
  }

  .spacer {
    flex: 1;
  }

  /* `nuvioCardDepth(..., fallbackBorderAlpha = 0.12f)`: a 1 dp white border above the content. */
  .episode.card-depth-fallback::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.12);
    pointer-events: none;
    z-index: 2;
  }
</style>

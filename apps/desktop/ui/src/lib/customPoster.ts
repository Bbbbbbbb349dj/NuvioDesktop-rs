import type { ContinueWatchingItem, LibraryItem, MetaDetails, MetaPreview } from "./api";
import { t } from "./i18n.svelte";

// Port of `CustomPosterUrlResolver.kt`, `CustomPosterScreen.kt` and `CustomPosterOverlay.kt`.

export type CustomPosterScreen =
  | "home"
  | "continue_watching"
  | "collections"
  | "library"
  | "search"
  | "details";

export const CUSTOM_POSTER_SCREENS: { key: CustomPosterScreen; label: string }[] = [
  {
    key: "home",
    get label() {
      return t("settings_custom_poster_screen_home");
    },
  },
  {
    key: "continue_watching",
    get label() {
      return t("settings_custom_poster_screen_continue_watching");
    },
  },
  {
    key: "collections",
    get label() {
      return t("settings_custom_poster_screen_collections");
    },
  },
  {
    key: "library",
    get label() {
      return t("settings_custom_poster_screen_library");
    },
  },
  {
    key: "search",
    get label() {
      return t("settings_custom_poster_screen_search");
    },
  },
  {
    key: "details",
    get label() {
      return t("settings_custom_poster_screen_details");
    },
  },
];

export const ALL_CUSTOM_POSTER_SCREENS: CustomPosterScreen[] = CUSTOM_POSTER_SCREENS.map(
  (screen) => screen.key,
);

export interface ContentIds {
  id: string;
  imdbId: string | null;
  tmdbId: string | null;
  tvdbId: string | null;
  kitsuId: string | null;
  anilistId: string | null;
  malId: string | null;
  anidbId: string | null;
}

interface Token {
  start: number;
  end: number;
  optional: boolean;
  keys: string[];
}

interface Prepared {
  decoded: string;
  tokens: Token[];
  rpdb: boolean;
}

const RPDB_DOMAINS = [
  "ratingposterdb.com",
  "aioratings.com",
  "top-posters.com",
  "btttr.cc",
];

const preparedCache = new Map<string, Prepared>();

export function extractIds(metaId: string, explicitImdbId?: string | null): ContentIds {
  let imdbId: string | null = null;
  let tmdbId: string | null = null;
  let tvdbId: string | null = null;
  let kitsuId: string | null = null;
  let anilistId: string | null = null;
  let malId: string | null = null;
  let anidbId: string | null = null;
  if (metaId.startsWith("tt")) imdbId = metaId;
  else if (metaId.startsWith("tmdb:")) tmdbId = metaId.slice("tmdb:".length);
  else if (metaId.startsWith("tvdb:")) tvdbId = metaId.slice("tvdb:".length);
  else if (metaId.startsWith("kitsu:")) kitsuId = metaId.slice("kitsu:".length);
  else if (metaId.startsWith("anilist:")) anilistId = metaId.slice("anilist:".length);
  else if (metaId.startsWith("mal:")) malId = metaId.slice("mal:".length);
  else if (metaId.startsWith("anidb:")) anidbId = metaId.slice("anidb:".length);
  if (explicitImdbId?.trim()) imdbId = explicitImdbId;
  return { id: metaId, imdbId, tmdbId, tvdbId, kitsuId, anilistId, malId, anidbId };
}

function decodePatternPlaceholders(pattern: string): string {
  if (!pattern.includes("%")) return pattern;
  return pattern
    .replace(/%7B/gi, "{")
    .replace(/%7D/gi, "}")
    .replace(/%7C/gi, "|");
}

function isPlaceholderChar(char: string): boolean {
  return (char >= "a" && char <= "z") || char === "_";
}

function parseToken(decoded: string, open: number, close: number): Token | null {
  const bodyEnd = close;
  if (bodyEnd <= open + 1) return null;
  const optional = decoded[bodyEnd - 1] === "?";
  const nameEnd = optional ? bodyEnd - 1 : bodyEnd;
  if (nameEnd <= open + 1) return null;
  const keys: string[] = [];
  let partStart = open + 1;
  for (let cursor = partStart; cursor <= nameEnd; cursor += 1) {
    const atEnd = cursor === nameEnd;
    const pipe = !atEnd && decoded[cursor] === "|";
    if (!atEnd && !pipe && !isPlaceholderChar(decoded[cursor])) return null;
    if (atEnd || pipe) {
      if (cursor === partStart) return null;
      keys.push(decoded.slice(partStart, cursor));
      partStart = cursor + 1;
    }
  }
  if (keys.length === 0) return null;
  return { start: open, end: close + 1, optional, keys };
}

function scanTokens(decoded: string): Token[] {
  if (!decoded.includes("{")) return [];
  const tokens: Token[] = [];
  let index = 0;
  while (index < decoded.length) {
    const open = decoded.indexOf("{", index);
    if (open < 0) break;
    const close = decoded.indexOf("}", open + 1);
    if (close < 0) break;
    const token = parseToken(decoded, open, close);
    if (token) {
      tokens.push(token);
      index = close + 1;
    } else {
      index = open + 1;
    }
  }
  return tokens;
}

function preparedFor(pattern: string): Prepared {
  const cached = preparedCache.get(pattern);
  if (cached) return cached;
  const decoded = decodePatternPlaceholders(pattern);
  const prepared: Prepared = {
    decoded,
    tokens: scanTokens(decoded),
    rpdb: RPDB_DOMAINS.some((domain) => decoded.includes(domain)),
  };
  if (preparedCache.size > 32) preparedCache.clear();
  preparedCache.set(pattern, prepared);
  return prepared;
}

function extractRawIdAndType(ids: ContentIds): [string, string] {
  const metaId = ids.id;
  if (metaId.startsWith("tt")) return [metaId, "imdb"];
  const colon = metaId.indexOf(":");
  if (colon >= 0) return [metaId.slice(colon + 1), metaId.slice(0, colon)];
  return [metaId, "unknown"];
}

function formatTypedId(rawId: string, idType: string, contentType: string): string {
  if (idType === "imdb") return rawId;
  if (idType === "tmdb" || idType === "tvdb") {
    return `${contentType === "movie" ? "movie" : "series"}-${rawId}`;
  }
  return rawId;
}

function lookup(
  key: string,
  ids: ContentIds,
  rawIdType: string,
  typedId: string,
  type: string,
  shape: string,
): string | null {
  switch (key) {
    case "id":
      return ids.id;
    case "id_type":
      return rawIdType;
    case "typed_id":
      return typedId;
    case "type":
      return type;
    case "shape":
      return shape;
    case "imdb_id":
      return ids.imdbId ?? "";
    case "tmdb_id":
      return ids.tmdbId ?? "";
    case "tvdb_id":
      return ids.tvdbId ?? "";
    case "kitsu_id":
      return ids.kitsuId ?? "";
    case "anilist_id":
      return ids.anilistId ?? "";
    case "mal_id":
      return ids.malId ?? "";
    case "anidb_id":
      return ids.anidbId ?? "";
    default:
      return null;
  }
}

function appendToken(
  url: string[],
  decoded: string,
  token: Token,
  ids: ContentIds,
  rawIdType: string,
  typedId: string,
  type: string,
  shape: string,
): boolean {
  if (token.keys.length > 1) {
    for (const key of token.keys) {
      const value = lookup(key, ids, rawIdType, typedId, type, shape);
      if (value === null) continue;
      if (value.length > 0) {
        url.push(value);
        return true;
      }
    }
    return false;
  }
  const value = lookup(token.keys[0], ids, rawIdType, typedId, type, shape);
  if (value === null) {
    url.push(decoded.slice(token.start, token.end));
    return true;
  }
  if (value.length === 0 && !token.optional) return false;
  url.push(value);
  return true;
}

function fill(
  decoded: string,
  tokens: Token[],
  ids: ContentIds,
  type: string,
  shape: string,
): string | null {
  if (tokens.length === 0) return decoded;
  const [rawId, rawIdType] = extractRawIdAndType(ids);
  const typedId = formatTypedId(rawId, rawIdType, type);
  const url: string[] = [];
  let cursor = 0;
  for (const token of tokens) {
    url.push(decoded.slice(cursor, token.start));
    if (!appendToken(url, decoded, token, ids, rawIdType, typedId, type, shape)) {
      return null;
    }
    cursor = token.end;
  }
  url.push(decoded.slice(cursor));
  return url.join("");
}

function resolveRpdbWithFallback(
  pattern: string,
  tokens: Token[],
  ids: ContentIds,
  type: string,
  shape: string,
): string | null {
  const direct = fill(pattern, tokens, ids, type, shape);
  if (direct !== null) return direct;
  const typePrefix = type === "movie" ? "movie" : "series";
  const fallbacks: string[] = [];
  if (pattern.includes("{imdb_id}")) {
    if (ids.tmdbId?.trim()) {
      fallbacks.push(
        pattern
          .replaceAll("/imdb/", "/tmdb/")
          .replaceAll("{imdb_id}", `${typePrefix}-${ids.tmdbId}`),
      );
    }
    if (ids.tvdbId?.trim()) {
      fallbacks.push(
        pattern
          .replaceAll("/imdb/", "/tvdb/")
          .replaceAll("{imdb_id}", `${typePrefix}-${ids.tvdbId}`),
      );
    }
  } else if (pattern.includes("{tmdb_id}") || pattern.includes("{type}-{tmdb_id}")) {
    if (ids.imdbId?.trim()) {
      fallbacks.push(
        pattern
          .replaceAll("/tmdb/", "/imdb/")
          .replaceAll(`${typePrefix}-{tmdb_id}`, ids.imdbId)
          .replaceAll("{tmdb_id}", ids.imdbId),
      );
    }
    if (ids.tvdbId?.trim()) {
      fallbacks.push(
        pattern.replaceAll("/tmdb/", "/tvdb/").replaceAll("{tmdb_id}", ids.tvdbId),
      );
    }
  } else if (pattern.includes("{tvdb_id}") || pattern.includes("{type}-{tvdb_id}")) {
    if (ids.imdbId?.trim()) {
      fallbacks.push(
        pattern
          .replaceAll("/tvdb/", "/imdb/")
          .replaceAll(`${typePrefix}-{tvdb_id}`, ids.imdbId)
          .replaceAll("{tvdb_id}", ids.imdbId),
      );
    }
    if (ids.tmdbId?.trim()) {
      fallbacks.push(
        pattern.replaceAll("/tvdb/", "/tmdb/").replaceAll("{tvdb_id}", ids.tmdbId),
      );
    }
  }
  for (const fallback of fallbacks) {
    const resolved = fill(fallback, scanTokens(fallback), ids, type, shape);
    if (resolved !== null) return resolved;
  }
  return null;
}

export function resolveCustomPoster(
  pattern: string,
  ids: ContentIds,
  type: string,
  shape = "poster",
): string | null {
  if (!pattern.trim() || ids.id.startsWith("srv1:")) return null;
  const prepared = preparedFor(pattern);
  if (prepared.tokens.length === 0) return prepared.decoded;
  return prepared.rpdb
    ? resolveRpdbWithFallback(prepared.decoded, prepared.tokens, ids, type, shape)
    : fill(prepared.decoded, prepared.tokens, ids, type, shape);
}

function contentType(type: string, movieCheck: "movie" | "tv-or-series" = "movie"): string {
  const lower = type.trim().toLowerCase();
  if (movieCheck === "movie") return lower === "movie" ? "movie" : "series";
  return lower === "tv" || lower === "series" ? "series" : lower || "series";
}

export function withCustomPosterUrl(item: MetaPreview, pattern: string): MetaPreview {
  const base: MetaPreview =
    item.rawPosterUrl != null
      ? {
          ...item,
          poster: item.rawPosterUrl,
          landscapePoster: item.rawLandscapePosterUrl ?? null,
        }
      : item;
  if (!pattern.trim()) return base;
  const ids = extractIds(item.id);
  const type = contentType(item.type);
  const supportsShape = pattern.includes("{shape}");
  if (!supportsShape && base.posterShape !== "poster") return base;
  const shape = supportsShape ? (base.posterShape === "landscape" ? "landscape" : base.posterShape === "square" ? "square" : "poster") : "poster";
  const poster = resolveCustomPoster(pattern, ids, type, shape);
  const landscape = supportsShape ? resolveCustomPoster(pattern, ids, type, "landscape") : null;
  if (poster === null && landscape === null) return base;
  return {
    ...base,
    poster: poster ?? base.poster,
    rawPosterUrl: base.rawPosterUrl ?? base.poster,
    landscapePoster: landscape ?? base.landscapePoster,
    rawLandscapePosterUrl:
      base.rawPosterUrl == null ? base.landscapePoster : base.rawLandscapePosterUrl,
  };
}

export function withCustomPosterUrls(items: MetaPreview[], pattern: string): MetaPreview[] {
  if (!pattern.trim()) return items;
  return items.map((item) => withCustomPosterUrl(item, pattern));
}

export function withCustomPosterLibraryItem(item: LibraryItem, pattern: string): LibraryItem {
  const base: LibraryItem =
    item.rawPosterUrl != null ? { ...item, poster: item.rawPosterUrl } : item;
  if (!pattern.trim()) return base;
  const ids = extractIds(item.id, item.imdbId);
  const lowerType = item.type.trim().toLowerCase();
  const type = lowerType === "tv" || lowerType === "series" ? "series" : item.type;
  const supportsShape = pattern.includes("{shape}");
  const poster = resolveCustomPoster(pattern, ids, type, "poster");
  const landscape = supportsShape ? resolveCustomPoster(pattern, ids, type, "landscape") : null;
  if (poster === null && landscape === null) return base;
  return {
    ...base,
    poster: poster ?? base.poster,
    rawPosterUrl: base.rawPosterUrl ?? base.poster,
    landscapePoster: landscape ?? base.landscapePoster,
  };
}

export function withCustomPosterContinueWatching(
  item: ContinueWatchingItem,
  pattern: string,
): ContinueWatchingItem {
  const base: ContinueWatchingItem =
    item.rawPosterUrl != null
      ? {
          ...item,
          poster: item.rawPosterUrl,
          background: item.rawBackgroundUrl || item.background,
          imageUrl: item.imageUrl === item.poster ? item.rawPosterUrl : item.imageUrl,
        }
      : item;
  if (!pattern.trim()) return base;
  const ids = extractIds(item.parentMetaId);
  const type = contentType(item.parentMetaType);
  const supportsShape = pattern.includes("{shape}");
  const poster = resolveCustomPoster(pattern, ids, type, "poster");
  const landscape = supportsShape ? resolveCustomPoster(pattern, ids, type, "landscape") : null;
  if (poster === null && landscape === null) return base;
  const originalPoster = base.poster;
  const originalBackground = base.background;
  return {
    ...base,
    poster: poster ?? base.poster,
    background: landscape ?? base.background,
    imageUrl: base.imageUrl === originalPoster && poster !== null ? poster : base.imageUrl,
    rawPosterUrl: base.rawPosterUrl ?? originalPoster,
    rawBackgroundUrl:
      landscape !== null
        ? (base.rawBackgroundUrl ?? originalBackground ?? "")
        : base.rawBackgroundUrl,
  };
}

export function withCustomPosterDetails(details: MetaDetails, pattern: string): MetaDetails {
  if (!pattern.trim()) return details;
  const moreLikeThis = withCustomPosterUrls(details.moreLikeThis, pattern);
  const collectionItems = withCustomPosterUrls(details.collectionItems, pattern);
  if (moreLikeThis === details.moreLikeThis && collectionItems === details.collectionItems) {
    return details;
  }
  return { ...details, moreLikeThis, collectionItems };
}

export interface StreamBadgeMatchPayload {
  kind: string;
  id: string;
  season: number | null;
  episode: number | null;
  addonId?: string | null;
  matched: Record<string, { name: string; imageURL?: string }[]>;
}

/**
 * The search a `stream-badges-matched` event belongs to: the kind and the id the search was sent
 * with (an episode's video id since STR-11, not the series id), with its season and episode. The
 * backend names its badge handle by the same four values (`stream_badges_key`).
 */
export interface StreamBadgeSearchKey {
  kind: string;
  id: string;
  season: number | null;
  episode: number | null;
}

/** Whether a badge event is for the search on screen (`null`: no search started yet). */
export function streamBadgeEventMatches(
  payload: Pick<StreamBadgeMatchPayload, "kind" | "id" | "season" | "episode">,
  search: StreamBadgeSearchKey | null,
): boolean {
  return (
    search !== null &&
    payload.kind === search.kind &&
    payload.id === search.id &&
    payload.season === search.season &&
    payload.episode === search.episode
  );
}

export function streamBadgeMatchKey(stream: {
  behaviorHints?: { filename?: string | null };
  name?: string | null;
  title?: string | null;
  description?: string | null;
  addonName?: string | null;
}): string {
  return [
    stream.behaviorHints?.filename ?? "",
    stream.name ?? "",
    stream.title ?? "",
    stream.description ?? "",
    stream.addonName ?? "",
  ].join("\u0001");
}

export function mergeStreamBadgeMatches<T extends { addonId: string; streams: any[] }>(
  groups: T[],
  addonId: string | null,
  matched: Record<string, { name: string; imageURL?: string }[]>,
): T[] {
  if (Object.keys(matched).length === 0) return groups;
  let anyChanged = false;
  const merged = groups.map((group) => {
    if (addonId !== null && group.addonId !== addonId) return group;
    let changed = false;
    const streams = group.streams.map((stream) => {
      const badges = matched[streamBadgeMatchKey(stream)];
      if (!badges || badges.length === 0) return stream;
      const existing = stream.badges ?? [];
      const seen = new Set(existing.map((badge: any) => badge.name + "\u0000" + (badge.imageURL ?? "")));
      const additions = badges.filter((badge) => !seen.has(badge.name + "\u0000" + (badge.imageURL ?? "")));
      if (additions.length === 0) return stream;
      changed = true;
      return { ...stream, badges: [...existing, ...additions] };
    });
    if (!changed) return group;
    anyChanged = true;
    return { ...group, streams };
  });
  return anyChanged ? merged : groups;
}

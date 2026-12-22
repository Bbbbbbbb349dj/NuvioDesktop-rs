// Port of f3d46f86f/core/media/EpisodicType.kt (+ c8db0e844).
const EPISODIC_TYPES = new Set(["series", "show", "tv", "tvshow"]);

export function isEpisodicType(type: string | null | undefined, includeAnime = true): boolean {
  const normalized = (type ?? "").trim().toLowerCase();
  if (!normalized) return false;
  return EPISODIC_TYPES.has(normalized) || (includeAnime && normalized === "anime");
}

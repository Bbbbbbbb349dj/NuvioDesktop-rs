// The text of a failed TMDB / Trakt collection source request (`error.message` upstream).
import { localizeMessage, t } from "../i18n.svelte";

/**
 * `CollectionSourceError` → its string resource (`collections_trakt_error_with_code` takes the
 * fallback text and the HTTP code), a transport failure's own message, a shell message (with its
 * string-resource markers resolved), or `fallbackKey` for anything else.
 */
export function collectionSourceErrorText(failure: unknown, fallbackKey: string): string {
  if (failure && typeof failure === "object" && "key" in failure) {
    const error = failure as { key: string; fallbackKey?: string; code?: number; message?: string };
    if (error.message) return error.message;
    if (error.fallbackKey && error.code !== undefined) {
      return t(error.key, t(error.fallbackKey), error.code);
    }
    if (error.key) return t(error.key);
  }
  if (failure instanceof Error && failure.message) return localizeMessage(failure.message);
  if (typeof failure === "string" && failure.trim()) return localizeMessage(failure);
  return t(fallbackKey);
}

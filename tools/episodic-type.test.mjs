import test from "node:test";
import assert from "node:assert/strict";
import { isEpisodicType } from "../apps/desktop/ui/src/lib/details/episodicType.ts";

test("seriesLikeTypesAreEpisodicWhateverTheirCaseOrSpacing", () => {
  for (const value of ["series", "SERIES", " tv ", "Show", "tvshow", "anime"]) {
    assert.equal(isEpisodicType(value), true, value);
  }
});

test("otherTypesAreNotEpisodic", () => {
  for (const value of ["movie", "film", "people", "collections", "", "other"]) {
    assert.equal(isEpisodicType(value), false, value);
  }
  assert.equal(isEpisodicType(null), false);
});

test("animeCanBeLeftOutForLookupsByTmdbOrImdbId", () => {
  assert.equal(isEpisodicType("anime", false), false);
  assert.equal(isEpisodicType(" Anime ", false), false);
  for (const value of ["series", "tv", "show", "tvshow"]) {
    assert.equal(isEpisodicType(value, false), true, value);
  }
});

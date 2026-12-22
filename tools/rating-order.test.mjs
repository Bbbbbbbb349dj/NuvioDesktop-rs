import test from "node:test";
import assert from "node:assert/strict";
import { orderRatingsForDisplay, ratingLogo } from "../apps/desktop/ui/src/lib/details/ratingDisplay.ts";

// Upstream PR #3007 (`MdbListRatingOrderTest.kt`) and `fe8a16033`.
const rating = (source, value) => ({ source, value, isCertified: false });
const ratings = [rating("imdb", 8.1), rating("tomatoes", 92), rating("metacritic", 75), rating("audience", 89)];
const sources = (list) => list.map((entry) => entry.source);

test("ratings follow the user's provider order, up to the limit", () => {
  const order = ["audience", "imdb", "metacritic", "tomatoes"];
  assert.deepEqual(sources(orderRatingsForDisplay(ratings, order, 3)), ["audience", "imdb", "metacritic"]);
  assert.deepEqual(sources(orderRatingsForDisplay(ratings, order)), order);
});

test("providers missing from the order come last, and no order keeps the given one", () => {
  assert.deepEqual(sources(orderRatingsForDisplay(ratings, ["audience", "tmdb", "audience"])), [
    "audience",
    "imdb",
    "tomatoes",
    "metacritic",
  ]);
  assert.deepEqual(sources(orderRatingsForDisplay(ratings)), sources(ratings));
  assert.deepEqual(orderRatingsForDisplay(ratings, ["imdb"], 0), []);
});

// The density files are not bundled in this repository (IMPORT_ASSETS.tsv), only their naming is checked.
test("a rating logo names a file for each density", () => {
  const files = ratingLogo("rating_imdb").srcset.split(", ").map((entry) => entry.split(" "));
  assert.deepEqual(files.map(([, density]) => density), ["1x", "1.5x", "2x", "3x", "4x"]);
  assert.equal(files[0][0], "/images/rating_imdb.png");
});

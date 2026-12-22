import test from "node:test";
import assert from "node:assert/strict";
import {
  HOME_HERO_ITEM_LIMIT,
  KotlinRandom,
  catalogHeroItems,
  collectionHeroItems,
  kotlinAbs,
  kotlinShuffled,
  kotlinStringHashCode,
  roundRobinCollectionHeroItems,
} from "../apps/desktop/ui/src/lib/home/homeHeroItems.ts";

// Vectors printed by the Kotlin 2.4 stdlib (`kotlin.random.Random(seed)`, `shuffled(random)`) on
// the JVM for `seed = |key.hashCode()| + 1` and the list 0..19.
const VECTORS = [
  ["", 0, [15, 3, 14, 0, 12, 16, 11, 18, 1, 19, 10, 8, 9, 7, 2, 13, 17, 4, 6, 5], 600123930, 0],
  ["a", 97, [12, 15, 17, 8, 2, 13, 16, 4, 19, 11, 10, 1, 7, 9, 3, 18, 5, 14, 0, 6], 585255132, 3],
  [
    "a:movie:c0|deadbeef|a:series:c1|cafe",
    1569026185,
    [6, 14, 3, 13, 0, 12, 16, 1, 2, 15, 10, 9, 4, 7, 17, 8, 18, 11, 5, 19],
    916254319,
    2,
  ],
  [
    "Nuvio hero seed with a longer request key to overflow the hash",
    -1260200518,
    [7, 5, 16, 4, 18, 3, 1, 10, 17, 0, 11, 9, 13, 8, 15, 14, 12, 6, 19, 2],
    -1550865132,
    1,
  ],
];

test("HOME-11: Kotlin's String.hashCode, Random(seed) and shuffled match the JVM", () => {
  const list = Array.from({ length: 20 }, (_, index) => index);
  for (const [key, hash, shuffled, firstInt, nextIntUntil7] of VECTORS) {
    assert.equal(kotlinStringHashCode(key), hash);
    const seed = kotlinAbs(hash) + 1;
    assert.deepEqual(kotlinShuffled(list, new KotlinRandom(seed)), shuffled, key);
    const random = new KotlinRandom(seed);
    assert.equal(random.nextInt(), firstInt);
    assert.equal(random.nextIntUntil(7), nextIntUntil7);
  }
  // `Int.MIN_VALUE.absoluteValue + 1` stays negative on the JVM.
  assert.equal(kotlinAbs(-2147483648), -2147483648);
  assert.deepEqual(kotlinShuffled([0, 1, 2, 3, 4], new KotlinRandom((kotlinAbs(-2147483648) + 1) | 0)), [1, 3, 4, 0, 2]);
});

const item = (id, type = "movie") => ({ id, type });

test("HOME-04/HOME-11: eight distinct catalog hero items in the seeded order, no art filter", () => {
  const sections = [
    Array.from({ length: 10 }, (_, index) => item(`a${index}`)),
    [item("a0"), item("b0", "series")],
  ];
  const key = "a:movie:c0|deadbeef|a:series:c1|cafe";
  const hero = catalogHeroItems(sections, key);
  assert.equal(hero.length, HOME_HERO_ITEM_LIMIT);
  // Same seed as the vector above, on the 11 distinct items.
  const distinct = [...sections[0], sections[1][1]];
  const expected = kotlinShuffled(distinct, new KotlinRandom(1569026186)).slice(0, 8);
  assert.deepEqual(hero, expected);
  // The same request key gives the same banner (a reload does not reshuffle).
  assert.deepEqual(catalogHeroItems(sections, key), hero);
});

test("HOME-04: the collection fallback merges sources round-robin, at most 6 × 8", () => {
  const results = [[item("1"), item("2"), item("3")], [], [item("4")], [item("5"), item("6")]];
  assert.deepEqual(
    roundRobinCollectionHeroItems(results).map((entry) => entry.id),
    ["1", "4", "5", "2", "6", "3"],
  );
  const many = Array.from({ length: 7 }, (_, source) =>
    Array.from({ length: 10 }, (_, index) => item(`${source}-${index}`)),
  );
  // Whole rounds: 7 sources reach 48 after the seventh round (49 items).
  assert.equal(roundRobinCollectionHeroItems(many).length, 49);
  const hero = collectionHeroItems(results, "k");
  assert.equal(hero.length, 6);
  assert.deepEqual(new Set(hero.map((entry) => entry.id)), new Set(["1", "2", "3", "4", "5", "6"]));
});

// Port tests for `StreamRankingEditing.kt`'s list edits (`lib/usenet/rankingEditing.ts`).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { stripTypeScriptTypes } from "node:module";

const source = readFileSync(new URL("../apps/desktop/ui/src/lib/usenet/rankingEditing.ts", import.meta.url), "utf8");
const editing = await import(`data:text/javascript;base64,${Buffer.from(stripTypeScriptTypes(source)).toString("base64")}`);

const profile = (overrides = {}) => ({
  version: 1,
  name: "My profile",
  tiers: [],
  sort: [{ key: "RESOLUTION", descending: true }],
  preferredLanguages: [],
  preferredMovieSizeGb: 0,
  preferredEpisodeSizeGb: 0,
  topPerBucket: 3,
  rules: [],
  ...overrides,
});

test("adding a tier puts Quality tier first among the priorities", () => {
  const next = editing.addTier(profile(), "Tier name");
  assert.deepEqual(
    next.sort.map((sort) => sort.key),
    ["TIER", "RESOLUTION"],
  );
  assert.deepEqual(next.tiers, [{ name: "Tier name", resolutions: [], qualities: [] }]);
  const full = profile({ tiers: Array.from({ length: editing.MAX_TIERS }, () => ({ name: "t", resolutions: [], qualities: [] })) });
  assert.equal(editing.addTier(full, "x"), full);
});

test("adding a rule adds Rule score second and a group condition", () => {
  const next = editing.addRule(profile(), "Rule name");
  assert.deepEqual(
    next.sort.map((sort) => sort.key),
    ["RESOLUTION", "SCORE"],
  );
  assert.deepEqual(next.rules[0].conditions, [{ field: "GROUP", operator: "IS", value: "" }]);
  assert.equal(next.rules[0].score, 100);
  const empty = editing.addRule(profile({ sort: [] }), "r");
  assert.deepEqual(
    empty.sort.map((sort) => sort.key),
    ["SCORE"],
  );
});

test("a boost action brings Rule score back; filters do not", () => {
  const ruled = editing.addRule(profile(), "r");
  const withoutScore = { ...ruled, sort: ruled.sort.filter((sort) => sort.key !== "SCORE") };
  assert.deepEqual(
    editing.setRuleAction(withoutScore, 0, "EXCLUDE").sort.map((sort) => sort.key),
    ["RESOLUTION"],
  );
  assert.deepEqual(
    editing.setRuleAction(withoutScore, 0, "BOOST").sort.map((sort) => sort.key),
    ["RESOLUTION", "SCORE"],
  );
  assert.equal(editing.setRuleAction(withoutScore, 3, "BOOST"), withoutScore);
});

test("a new field keeps no operator or value that would not fit it", () => {
  const text = { field: "TITLE", operator: "CONTAINS", value: "x" };
  assert.deepEqual(editing.withField(text, "SIZE_GB"), { field: "SIZE_GB", operator: "AT_LEAST", value: "0" });
  assert.deepEqual(editing.withField(text, "GROUP"), { field: "GROUP", operator: "IS", value: "" });
  assert.equal(editing.withField(text, "TITLE"), text);
  assert.deepEqual(editing.operatorsFor("AGE_DAYS"), ["IS", "IS_NOT", "AT_LEAST", "AT_MOST"]);
  assert.deepEqual(editing.operatorsFor("CODEC"), ["IS", "IS_NOT", "CONTAINS", "MATCHES"]);
});

test("list moves stay within the list and conditions are capped", () => {
  assert.deepEqual(editing.moved([1, 2, 3], 0, 1), [2, 1, 3]);
  const same = [1, 2];
  assert.equal(editing.moved(same, 1, 1), same);
  assert.deepEqual(editing.without([1, 2, 3], 1), [1, 3]);
  assert.deepEqual(editing.toggled([1, 2], 2), [1]);
  assert.deepEqual(editing.toggled([1], 2), [1, 2]);
  let rule = { conditions: [] };
  for (let i = 0; i < 10; i++) rule = editing.addCondition(rule);
  assert.equal(rule.conditions.length, editing.MAX_CONDITIONS);
  assert.deepEqual(editing.unusedKeys(profile({ sort: editing.RANKING_KEYS.slice(1).map((key) => ({ key, descending: true })) })), ["TIER"]);
});

test("typed numbers and languages parse as upstream's fields do", () => {
  assert.deepEqual(editing.parseLanguages(" EN, ja ,, "), ["en", "ja"]);
  assert.equal(editing.parseNumber(""), 0);
  assert.equal(editing.parseNumber("1,5"), 1.5);
  assert.equal(editing.parseNumber("1."), 1);
  assert.equal(editing.parseNumber("-1"), null);
  assert.equal(editing.parseNumber("abc"), null);
  assert.equal(editing.parseWhole(" ", true), 0);
  assert.equal(editing.parseWhole("-5", false), -5);
  assert.equal(editing.parseWhole("-5", true), null);
  assert.equal(editing.parseWhole("1.5", false), null);
  assert.equal(editing.formatNumber(30), "30");
  assert.equal(editing.formatNumber(2.5), "2.5");
});

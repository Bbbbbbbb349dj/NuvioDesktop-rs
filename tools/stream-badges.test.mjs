import test from "node:test";
import assert from "node:assert/strict";
import { streamBadgeMatchKey, mergeStreamBadgeMatches } from "../apps/desktop/ui/src/lib/streamBadges.ts";

const stream = (name, url = "https://example.test/a.mp4", badges = []) => ({
  name,
  url,
  addonId: "a",
  addonName: "Direct",
  behaviorHints: { filename: null },
  badges,
});

test("match key ignores url and merge adds badges by key without touching others", () => {
  const matched = stream("Matched", "https://example.test/a.mp4", [{ name: "EXISTING", imageURL: "x" }]);
  const other = stream("Other", "https://example.test/b.mp4");
  const group = { addonId: "a", streams: [matched, other] };
  const untouched = { addonId: "b", streams: [stream("Other")] };
  const key = streamBadgeMatchKey(matched);
  assert.equal(streamBadgeMatchKey({ ...matched, url: "https://example.test/c.mp4" }), key);
  const merged = mergeStreamBadgeMatches([group, untouched], "a", { [key]: [{ name: "EXISTING", imageURL: "x" }, { name: "WEB", imageURL: "web" }], unknown: [{ name: "NOPE", imageURL: "n" }] });
  assert.deepEqual(merged[0].streams[0].badges.map((b) => b.name), ["EXISTING", "WEB"]);
  assert.equal(merged[0].streams[1], other);
  assert.equal(merged[1], untouched);
  const groups = [group, untouched];
  assert.equal(mergeStreamBadgeMatches(groups, "a", { unknown: [{ name: "NOPE" }] }), groups);
});

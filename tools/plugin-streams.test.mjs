import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import {
  pluginResultToStreamItem,
  sortStreamsForGroupedDisplay,
} from "../apps/desktop/ui/src/lib/pluginStreams.ts";

const vector = JSON.parse(
  fs.readFileSync(new URL("./plugin-stream-vector.json", import.meta.url), "utf8"),
);

test("plugin stream conversion matches shared upstream vector", () => {
  const { scraper, result, group, expected } = vector;
  const stream = pluginResultToStreamItem(result, scraper, group.addonName, group.addonId);
  assert.equal(stream.name, expected.name);
  assert.equal(stream.title, expected.title);
  assert.equal(stream.description, expected.description);
  assert.equal(stream.url, expected.url);
  assert.equal(stream.infoHash, expected.infoHash);
  assert.equal(stream.sourceName, expected.sourceName);
  assert.equal(stream.addonName, expected.addonName);
  assert.equal(stream.addonId, expected.addonId);
  assert.equal(stream.addonLogo, expected.addonLogo);
  assert.equal(stream.streamType, expected.streamType);
  assert.equal(stream.behaviorHints.notWebReady, expected.notWebReady);
  assert.deepEqual(stream.behaviorHints.proxyHeaders?.request, expected.proxyRequest);
  assert.equal(stream.behaviorHints.clearKeys, expected.clearKeys);
  assert.deepEqual(stream.externalSubtitles, expected.externalSubtitles);

  const withScraperName = pluginResultToStreamItem(
    result, scraper, group.addonName, group.addonId, true,
  );
  assert.equal(withScraperName.description, expected.descriptionWithScraperName);
});

test("plugin stream conversion without headers keeps only clearKeys", () => {
  const { scraper, noHeadersResult, group, expectedNoHeaders } = vector;
  const stream = pluginResultToStreamItem(noHeadersResult, scraper, group.addonName, group.addonId);
  assert.equal(stream.name, expectedNoHeaders.name);
  assert.equal(stream.title, expectedNoHeaders.title);
  assert.equal(stream.description, expectedNoHeaders.description);
  assert.equal(stream.addonLogo, expectedNoHeaders.addonLogo);
  assert.equal(stream.streamType, expectedNoHeaders.streamType);
  assert.equal(stream.behaviorHints.notWebReady, expectedNoHeaders.notWebReady);
  assert.equal(stream.behaviorHints.proxyHeaders, expectedNoHeaders.proxyHeaders);
  assert.equal(stream.behaviorHints.clearKeys, expectedNoHeaders.clearKeys);
});

test("plugin grouped display sort matches shared upstream vector", () => {
  const streams = vector.sortInput.map((entry) => ({
    name: entry.name,
    description: entry.description,
    sourceName: entry.sourceName,
    url: entry.url,
  }));
  const sorted = sortStreamsForGroupedDisplay(streams);
  assert.deepEqual(sorted.map((entry) => entry.url), vector.sortExpected);
});

import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import {
  librarySectionTitleKey,
  localLibraryStatusSections,
  LOCAL_LIBRARY_ALL_KEY,
} from "../apps/desktop/ui/src/lib/library/libraryScreen.ts";

// Upstream PR #3021: `LibraryStatusTabs.kt` and the status sections of the Library screen.
const item = (id, status) => ({ id, type: "movie", status });

test("the Nuvio library is one section per status that has titles, in the status order", () => {
  const sections = localLibraryStatusSections([
    item("a", "DROPPED"),
    item("b"),
    item("c", "WATCHING"),
    item("d", "PLAN_TO_WATCH"),
    item("e", null),
  ]);
  assert.deepEqual(
    sections.map((section) => [section.type, section.titleKey, section.items.map((entry) => entry.id)]),
    [
      ["local:status:watching", "library_status_watching", ["c"]],
      ["local:status:plantowatch", "library_status_plan_to_watch", ["b", "d", "e"]],
      ["local:status:dropped", "library_status_dropped", ["a"]],
    ],
  );
  assert.deepEqual(localLibraryStatusSections([]), []);
});

test("status and All sections take the upstream titles", () => {
  assert.equal(librarySectionTitleKey(LOCAL_LIBRARY_ALL_KEY), "library_type_all");
  assert.equal(librarySectionTitleKey("local:status:hold"), "library_status_on_hold");
});

test("the save toast names the status the title was added with", () => {
  const helper = fs.readFileSync(
    new URL("../apps/desktop/ui/src/lib/library/trackingMembership.ts", import.meta.url),
    "utf8",
  );
  assert.match(helper, /t\("library_added_to_status", statusTitle\(`local:status:\$\{result\.addedStatus\}`\)\)/);
  assert.match(helper, /t\(wasSaved \? "library_removed_toast" : "library_added_toast"\)/);
  const en = JSON.parse(
    fs.readFileSync(new URL("../apps/desktop/ui/public/i18n/en.json", import.meta.url), "utf8"),
  );
  for (const key of ["library_added_toast", "library_added_to_status", "library_removed_toast"]) {
    assert.ok(en[key], key);
  }
});

test("a poster offers Manage Lists, and saving it toggles with a toast for every source", () => {
  const host = fs.readFileSync(
    new URL("../apps/desktop/ui/src/lib/PosterActionsHost.svelte", import.meta.url),
    "utf8",
  );
  assert.match(host, /icon: "playlistAdd",\s*label: t\("library_manage_lists"\)/);
  assert.match(host, /const removesFromLibrary = isSaved;/);
  assert.match(host, /if \(!target\.libraryItem\) showLibraryToggleFeedback\(result, isSaved\);/);
});

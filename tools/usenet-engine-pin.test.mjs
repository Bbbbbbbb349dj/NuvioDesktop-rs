// The Windows release bundle and the Linux .deb package the Usenet engine release the build downloads
// (`tools/usenet-engine-pin.json`, mirroring `usenetEngineRelease` of upstream's build.gradle.kts).
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const pin = JSON.parse(readFileSync(new URL("./usenet-engine-pin.json", import.meta.url), "utf8"));
const release = JSON.parse(
  readFileSync(new URL("../apps/desktop/src-tauri/tauri.release.conf.json", import.meta.url), "utf8"),
);
const linux = JSON.parse(
  readFileSync(new URL("../apps/desktop/src-tauri/tauri.linux.conf.json", import.meta.url), "utf8"),
);
const base = JSON.parse(readFileSync(new URL("../apps/desktop/src-tauri/tauri.conf.json", import.meta.url), "utf8"));

test("the pin names one release, its download base and a checksum per engine target", () => {
  assert.match(pin.release, /^usenet-desktop-[0-9a-f]{16}$/);
  assert.equal(
    pin.downloadBaseUrl,
    `https://github.com/NuvioMedia/nuvio-usenet-engine/releases/download/${pin.release}`,
  );
  assert.deepEqual(Object.keys(pin.sha256).sort(), ["linux-x64", "macos-arm64", "macos-x64", "windows-x64"]);
  for (const digest of Object.values(pin.sha256)) assert.match(digest, /^[0-9a-f]{64}$/);
});

test("the Windows bundle ships the pinned engine next to the other natives", () => {
  const resources = release.bundle.resources;
  const source = `../../../target/usenet-engine/${pin.release}/windows-x64/nuvio-usenet.exe`;
  assert.equal(resources[source], "binaries/nuvio-usenet.exe");
  const engines = Object.keys(resources).filter((key) => key.includes("usenet-engine/"));
  assert.deepEqual(engines, [source]);
  // The engine's licence and its dependencies' notices ship with the other licences.
  assert.equal(resources["resources/licenses/"], "licenses/");
  readFileSync(new URL("../apps/desktop/src-tauri/resources/licenses/usenet-engine/Usenet-engine-GPL-3.0.txt", import.meta.url));
});

test("the Linux .deb ships the pinned engine in the bundle's binaries folder (RUS-02)", () => {
  // Tauri merges `tauri.linux.conf.json` into `tauri.conf.json` (JSON merge patch), so the base
  // resources, the licences included, stay.
  const resources = linux.bundle.resources;
  const source = `../../../target/usenet-engine/${pin.release}/linux-x64/nuvio-usenet`;
  assert.deepEqual(resources, { [source]: "binaries/nuvio-usenet" });
  assert.equal(base.bundle.resources["resources/licenses/"], "licenses/");
  // The flatpak test bundle copies the engine from the .deb and needs it executable.
  const flatpak = readFileSync(new URL("./linux-flatpak/build.sh", import.meta.url), "utf8");
  assert.match(flatpak, /\[\[ -x \$src\/binaries\/nuvio-usenet && ! -L \$src\/binaries\/nuvio-usenet \]\]/);
  assert.match(flatpak, /install -Dm755 "\$src\/binaries\/nuvio-usenet" "\$dst\/binaries\/nuvio-usenet"/);
});

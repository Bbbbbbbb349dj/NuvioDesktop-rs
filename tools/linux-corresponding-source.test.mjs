// RLX-06: whatever the Linux packaging hands out carries its GPL corresponding source.
// Static guards on the workflow and the Flatpak recipe (they cannot run on Windows).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const read = (path) => readFileSync(`${root}${path}`, 'utf8');

test('the package job ships the vendored Rust crates next to the source archive', () => {
  const workflow = read('.github/workflows/linux.yml');
  const source = workflow.indexOf('package/nuvio-desktop-src.tar.gz');
  const vendor = workflow.indexOf('cargo vendor --locked --versioned-dirs');
  const tarball = workflow.indexOf('package/nuvio-desktop-vendor.tar.gz');
  const sums = workflow.indexOf('sha256sum *.deb *.tar.gz > SHA256SUMS');
  assert.ok(source > 0, 'source archive');
  assert.ok(vendor > source, 'cargo vendor after the source archive');
  assert.ok(tarball > vendor, 'vendor tarball written to package/');
  assert.ok(sums > tarball, 'SHA256SUMS covers the vendor tarball');
  // The config cargo prints must point at the relative `vendor/` folder of the archive.
  assert.match(workflow, /grep -Fx 'directory = "vendor"'/);
  assert.match(workflow, /grep -F nuvio-desktop-vendor\.tar\.gz package\/SHA256SUMS/);
  // Reproducible archive: fixed order, owner and time, no gzip timestamp.
  assert.match(workflow, /tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0/);
  assert.match(workflow, /-cf - nuvio-desktop \| gzip -n > package\/nuvio-desktop-vendor\.tar\.gz/);
});

test('the Flatpak build bundles the sources of what it compiles', () => {
  const build = read('tools/linux-flatpak/build.sh');
  assert.match(build, /flatpak-builder [^\n]*--bundle-sources/);
  assert.match(build, /flatpak build-bundle --arch=x86_64 --runtime repo "\$sources" "\$id\.Sources" test/);
  assert.match(build, /sha256sum "\$output" "\$sources"/);
  // The sources bundle never overwrites an existing file, like the app bundle.
  assert.match(build, /sources=\$\{output%\.flatpak\}\.Sources\.flatpak/);
  assert.match(build, /\[\[ ! -e \$sources \]\]/);
  // `--check` (the CI path) still builds nothing.
  const check = build.indexOf('if $check; then');
  assert.ok(check > 0 && check < build.indexOf('--bundle-sources'));
});

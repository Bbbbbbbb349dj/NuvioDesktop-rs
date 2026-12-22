# Released Saved collection/editor comparison

## Genuine offline originals

The original frames under `release/` come directly from the actual
`CollectionEditorScreen` in the checksum-pinned Linux x86_64 NuvioDesktop
0.1.44-beta .deb
`f9ae4c005643722cb7a7e78a8bfcb00f1b30f46d0f74b8c6ac05df389d2e524c`
(tag source commit `e0625970a7e5770780c90afb5daf435492607394`).
The fixture stores one in-memory collection “drama” and one folder “Festival”
with no cover, URLs, external catalog or user data in the packaged repository.
It calls actual `CollectionEditorRepository.initialize` and
`editFolder` to enter released root/folder states, mounts the real screen
offscreen, and does not submit Save, contact an account/provider or mutate the
user’s original app. Public traffic disabled by the pinned runner’s deny proxy.
Screens are untouched Compose captures, en-US at 1×, dark White theme.

- 1024×576 root: Edit Collection shell, name/backdrop fields, pin card/View Mode,
  sticky footer (folders below fold).
- 1024×860 root: same plus visible folder row and edit/delete affordances.
- 1024×576 folder: Edit Folder shell, help panel, Basics and Cover, sticky footer.
- 1024×860 folder: same plus tile shape, GIF/title region and Catalog Sources heading.

Release readout examples (exclusive): header root ink [75,18,343,49], wide
root name field [17,75,1007,129], pin [16,210,1008,294],
root tall folder card [16,585,1008,702], folder basics [16,164,1008,256],
folder cover [16,291,1008,470], short footer [16,512,1008,564] and tall footer
[16,796,1008,848]. `REFERENCE-MEASUREMENTS.json` retains all regions and full
SHA.

## Reproduce

From `apps/desktop-gpui`, with the pinned release package and compiler jars already present:

```sh
NUVIO_REFERENCE_CASES=collection-edit-folder-tall,collection-edit-folder,collection-edit-root-tall,collection-edit-root \
  bash tools/reference-app/capture-linux.sh OUT RELEASE.deb COMPILER_CACHE
(cd OUT && sha256sum -c /path/to/this/release/SHA256SUMS)
```

The combined original harness was rerun offline for all eleven Collection, Episode and Season states. All eleven raw PNGs reproduced their checked-in SHA-256 digests byte-for-byte. The originals are not modified by the native comparison. The four native states are real GPUI root/folder routes at both matching viewports. The strict comparison checks their images and the selected mode. This is not a claim that every control, font, scroll state or animation matches. See [the verified native output](../native-m14-integration/README.md) and `tools/reference-app/compare-collection-editor.py`.

# Native Library and Downloads evidence

## Matched Library state

The official 0.1.44-beta Library reference is a raw packaged Compose capture from
the [local reference harness](../reference-app/). The GPUI capture is the app's real
offscreen-rendered Library, with the same 1024×576 viewport and scale 1.0, collapsed
adaptive navigation, Saved/Recently Added, and one real local saved fixture title.
Its poster is independently served by a registered fixture addon over HTTP, using
the same single-color source image. Neither capture was cropped, resized, or retouched.

| Actual packaged reference | GPUI offscreen |
| --- | --- |
| [Reference](reference-library-1024.png) | [GPUI](gpui-library-1024.png) |

[Measured anchor definitions](compare-library.json), [machine-readable results](measurements/metrics.json),
and [amplified pixel differences](measurements/difference-4x.png). The pixel threshold is
16 per channel and the geometric budget is 2 px per edge. An unsuccessful overall
geometry gate is meaningful; passing the measured composition is not full Library parity.
In this recorded viewport 0.67% of pixels differ by more than 16 in at least one channel;
all six declared anchors meet the 2 px edge budget. The sort container, poster and
selected rail indicator have identical measured bounds.
The separate native actions menu is intentionally accessible from the Library header even
when the reference displays a dedicated Calendar control. It contains Calendar,
Collections, Downloads, history, and filters. The direct header Downloads button remains.

## Real route and filesystem checks

The offscreen `real_desktop_library_sort_and_paging` test uses a disposable app and
profile, clicks Library, captures the single-title fixture, loads 80 saved titles,
clicks the sort control and verifies the updated sort option in SQLite, and selects
the next bounded shelf batch. Opening Downloads from the header shows a real managed
completed fixture. Cancelling via Escape leaves its file untouched; executing the
confirmed action removes the same file and record. A composed [Downloads native frame](gpui-managed-download-1024.png)
is supplied as functional evidence only; it is not an official paired reference.

Linux filesystem tests independently reject foreign profile records, ambiguous ownership,
hardlinks, symlinks in path components and final filenames, and records pointing outside
the configured downloads root. Completed-file deletion uses a verified owner-only
directory file descriptor and a rollback-safe rename; the stored URI is verified but is
never used as the system deletion target. macOS uses the same descriptor-relative path
with fail-closed platform checks, but was not run. Windows does not yet expose deletion.

Run `bash apps/desktop-gpui/tools/verify-desktop.sh` with headless GPUI renderer/fonts and
the local media runtime. Run `cargo test --locked services::library::delete::tests`
from the GPUI workspace for the isolated on-disk regressions. Re-measure captured pairs:

```bash
python3 apps/desktop-gpui/tools/visual_pair.py \
  docs/gpui/native-library/compare-library.json --out /tmp/nuvio-library-diff
```

Open limits include official paired Downloads imagery, cloud/provider-backed Library
tabs, a full original vertical Library control layout, and exhaustive artwork/genres,
hover/focus/scrolling, typography and native display parity. Local saved-sort, media
type, layout and favorite flags are stored per profile in SQLite; this does not import
browser LocalStorage preferences from Tauri. The native Downloads queue is progressive
HTTP(S) only, does not persist restart credentials, and does not implement offline
torrent/Usenet or subtitle fetching.

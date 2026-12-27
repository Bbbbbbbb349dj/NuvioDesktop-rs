# Local embedded-timeline subtitle alignment

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

While playing a local, unprotected MP4 or MKV, open **CC → Align local SRT…**
and select a UTF-8 SubRip file. The native frontend passes the selected file's
bounded text and the video's local path to the same Rust AutoSync algorithm
used by the fallback. The algorithm compares the embedded subtitle timeline
with the selected external SRT. It does not analyse speech. A match produces
a private staged copy; when no correction is needed, the private copy keeps
the original timing. GPUI reports success only after libmpv actually selects
the staged track. The original files and saved preferences are unchanged;
the existing manual delay remains a separate adjustment on the session.

A missing embedded reference, invalid or oversized SRT, unavailable match or
player refusal does not intentionally replace the current track. Switching
media or changing manual subtitle timing/selection while a picker or analysis
runs invalidates that result. Analysis runs off the UI thread; a stale local
worker can finish in the background but cannot attach its result. At most two
analyses run at a time. This does not auto-run on startup, fetch any media,
process protected/network inputs, consult add-on alternatives or perform
AudioSync. The picker expects a regular local path, not a URL or UNC share.

The new isolated `real_desktop_local_cc_auto_sync` fixture generates a real
MP4 with a mov_text reference, a UTF-8 SRT with a known +2,000 ms offset and a
malformed SRT control. It asserts each recovered start/end within 20 ms,
unchanged dialogue and source files, actual libmpv track selection and retained
manual/profile state. The file selection is injected after the real CC button
click because the offscreen harness has no OS picker.

The exact frozen M8 Linux fixture passed in **6.27 s**. All 60 dialogue
start/end pairs matched the embedded timings within 20 ms after the
2,000 ms correction, with the selected dialogue unchanged. Actual libmpv
confirmed selection of the aligned external track; the subsequent malformed
SRT left that track and the live +100 ms manual adjustment intact, and the
profile's saved sentinel setting remained unchanged. Run with
`tools/verify-desktop.sh`. Physical/native picker behavior and generated MKV
coverage for this new GPUI route remain unverified.

**Frozen Linux native fixture captures:** `local-cc-aligned.png`. These are isolated fixtures, not production account or device evidence.

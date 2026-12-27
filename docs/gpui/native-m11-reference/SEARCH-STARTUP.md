# M11 Search no results and startup waiting

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

This directory contains the [hash manifest](SHA256SUMS) for the original
Compose frames. [Pre-tuning measurements](pre-tune/) record results from
the first linked M11 candidate (Linux GPUI offscreen). Both matching runtime fixtures passed
before measurement; the same focused run's separate Account fixture did not.

| State | Measured initial M11 result |
| --- | --- |
| Public Search, typed `nothing` | Field, no-results card and heading fill/ink exact. Typed query and Clear glyph ≤1 px. Supporting text ends 4 px too early (same left, top and bottom). The native capture kept a white input focus stroke unlike the released frame, so 4.008% >16 scoped RGB is not a clean same-focus-state parity number. |
| Startup wait, 128 ms | Wordmark translates 1 px left/up; arc ink within 1 px. |
| Startup wait, 832 ms | Wordmark translates 1 px left/up; arc ink within 2 px. |
| Startup wait, 1616 ms (1024 and 720 widths) | Wordmark translates 1 px left/up; arc ink within 2 px. |

The initial startup difference above threshold 16 was 2.50–2.64% in the
small wordmark/indicator region; whole-window and first-launch Lottie
parity are not claimed. The final candidate shifts the bitmap 1 px down/right without altering the
independent arc. In the fresh paired captures (`native/`) the wordmark is
exact in all four phases and arc bounds remain within 2 px; scoped RGB >16
is 0.129–0.266% ([startup JSON](startup-m11.json)). Search aligns supporting
ink bounds exactly and captures the actual unfocused input, without removing
the production keyboard focus border; scoped RGB >16 is 3.143% ([Search
JSON](search-no-results-m11.json)). Both runtime fixtures also passed in the
focused 4/4 retry. This does not establish first-install animation or
whole-screen pixel parity.

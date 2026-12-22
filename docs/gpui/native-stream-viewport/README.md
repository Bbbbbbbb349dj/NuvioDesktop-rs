# Large native Streams lists

Results are grouped once per response in first-provider appearance order,
with stable source row order inside each group. The optional provider filter
reuses that index. Refresh, route transitions and built-in Usenet result
replacement discard the previous viewport and indexes.

At up to 40 visible-filter results the view keeps the existing rendered
layout. Larger responses use GPUI's variable-height list and 120px overdraw.
Only materialized rows construct badge layouts, provider logo elements,
options actions and spatial targets. Group headings are list items; an
expanded menu lives with its result, so the viewport remeasures that item
rather than changing row identity. Window sizing remeasures current content.
Download, original-file actions and party actions share the normal row
implementation.

When a native stream row has focus, Up/Down, Page Up/Page Down, Home and End
can reveal and focus a row that was not previously materialized. Arrow
commands do not change the provider filter; the existing menu and editing
focus guards remain in effect. Native Tab continues navigating available
controls; physical-controller hardware is not part of this verification.

Regression stream_grouping_preserves_first_provider_and_source_order asserts
group order, filter and cache invalidation. The native Vulkan fixture
real_desktop_large_stream_results_materialize_visible_rows_and_reach_tail
uses 640 locally generated rows and checks overscan and native focus across
an interactive jump to a far row. These tests are queued for the coordinated
link. No real URLs, provider logins or outbound requests are required.

**Frozen M7 Linux execution:** a real pointer/keyboard GPUI viewport initially materialized 5 of 640 stream entries; the End jump visited 12 entries for measurement/paint and reached item 639. Its previous-page navigation reached item 631. The integrated fixture passed with the original Download/Play/Watch Party contributions retained. Counts are for this viewport and fixture, not a general time bound.

# Native Calendar and in-app release notices

These are unmodified native screenshots from the Linux GPUI headless Vulkan renderer at
1024×760, 1×. They are **not** release screenshot comparisons. The fixture saved a series in a
disposable SQLite profile and served an upcoming episode from an isolated loopback addon.

- [Calendar month view](calendar-native-month.png)
- [Calendar agenda](calendar-native-agenda.png)
- [Notifications with in-app release alerts enabled](notifications-native.png)

Run `bash apps/desktop-gpui/tools/verify-desktop.sh` for the native renderer fixture
`real_desktop_calendar_and_notifications`. The assertions require provider metadata to reach
the shared calendar snapshot, verify that the persisted agenda mode is used, and prove that
enabling in-app notices leaves the desktop device-delivery flag untouched. The separate
`scoped_calendar_follows_saved_series_and_preserves_device_alert_settings` service fixture uses
two local profiles and verifies scoped preferences and preservation of unfamiliar cache fields.

**Behavior and limits.** Open Calendar from Library, or open Notifications under Settings →
System. Calendar renders cached schedules first. “Refresh schedules” explicitly asks enabled
addons for metadata for followed series derived from saved items and local watch history.
Refreshes are bounded and retain cached schedules if providers fail. There is no background
provider polling, cloud calendar exchange, device permission request, external notification
delivery, or claim of verified native Windows/macOS behavior. The in-app opt-in is separate
from the older shared system-alert preference; Calendar uses the shared snapshot and view
mode formats without overwriting fields owned by newer clients.

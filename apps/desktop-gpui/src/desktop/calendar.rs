use super::{
    view::{button, col, heading, muted, row},
    *,
};
use crate::services::calendar::CalendarData;
use gpui::{ClickEvent, Div, ElementId, FontWeight, Role, SharedString, Stateful, div, img, px, rgb};
use nuvio_trackers::calendar::{self as core, CalendarDay, CalendarMonth, CalendarViewMode};

#[derive(Default)]
pub(super) struct Screen {
    data: Option<CalendarData>,
    month: Option<CalendarMonth>,
    day: Option<i64>,
    agenda_limit: usize,
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    fixture_sunday: bool,
}
impl Player {
    pub(super) fn open_calendar(&mut self, cx: &mut Context<Self>) {
        self.open_calendar_screen(false, cx)
    }
    /// Not reachable: the desktop release has no page of notifications.
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(super) fn open_notifications(&mut self, cx: &mut Context<Self>) {
        self.open_calendar_screen(true, cx)
    }
    fn open_calendar_screen(&mut self, alerts: bool, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        a.calendar = Screen::default();
        a.navigate(Page::Calendar(alerts), true);
        self.job(async move { d.native_calendar() }, cx, |v, data, _| {
            v.show_calendar(data)
        })
    }
    fn show_calendar(&mut self, data: CalendarData) {
        let a = &mut self.app().calendar;
        a.month = Some(
            a.month
                .unwrap_or_else(|| CalendarMonth::of(data.state.today))
                .clamp(data.state.first_month, data.state.last_month),
        );
        a.data = Some(data)
    }
    fn refresh_calendar(&mut self, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(d) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move { d.refresh_native_calendar().await },
            cx,
            |v, data, _| v.show_calendar(data),
        )
    }
    fn set_calendar_mode(&mut self, mode: CalendarViewMode, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(d) = self.app().data.clone() else {
            return;
        };
        self.job(async move { d.set_calendar_mode(mode) }, cx, move |v, _, _| {
            if let Some(data) = v.app().calendar.data.as_mut() {
                data.mode = mode;
            }
        })
    }
    fn set_in_app_alerts(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(d) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move { d.set_in_app_alerts(enabled) },
            cx,
            |v, enabled, _| {
                if let Some(data) = v.app().calendar.data.as_mut() {
                    data.in_app_alerts = enabled;
                }
            },
        )
    }
}

fn days<'a>(
    rows: impl Iterator<Item = &'a CalendarDay>,
    data: &CalendarData,
    a: &Desktop,
    cx: &Context<Player>,
    limit: usize,
) -> Div {
    let mut list = col();
    for day in rows.take(limit) {
        let mut block = col()
            .p_3()
            .rounded(px(18.))
            .bg(rgb(super::shell::colors(a).background_elevated.to_rgb_u32()))
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(core::iso_date_from_epoch_day(day.epoch_day)),
            );
        for (i, e) in day.entries.iter().enumerate() {
            let key = format!("cal-{}-{i}", day.epoch_day);
            let name = e.name.clone();
            let title = e.episode.title.as_deref().unwrap_or_default();
            let watched = data.state.watched_keys.contains(&e.key);
            let status = if watched {
                " · Watched"
            } else if e.released_at > nuvio_core::release_date::now_epoch_ms() {
                " · Upcoming"
            } else {
                " · Released"
            };
            let kind = e.content_type.clone();
            let id = e.content_id.clone();
            block = block.child(button(
                key,
                format!(
                    "{name} · S{} E{} {title}{status}",
                    e.episode.season, e.episode.episode
                ),
                cx,
                move |v, cx| v.open_details(kind.clone(), id.clone(), cx),
            ));
        }
        list = list.child(block);
    }
    list
}
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEK: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const WEEK_LONG: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

fn day_number(day: i64) -> String {
    core::iso_date_from_epoch_day(day)[8..]
        .trim_start_matches('0')
        .to_owned()
}

fn starts_sunday(a: &Desktop) -> bool {
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    if a.calendar.fixture_sunday {
        return true;
    }
    let _ = a;
    sys_locale::get_locale().is_some_and(|locale| {
        let locale = locale.replace('_', "-").to_ascii_uppercase();
        locale
            .split('-')
            .any(|region| matches!(region, "US" | "CA" | "JP" | "PH" | "TW" | "MX"))
    })
}

fn select(v: &mut Player, day: i64, cx: &mut Context<Player>) {
    let c = &mut v.app().calendar;
    c.day = Some(day);
    c.month = Some(CalendarMonth::of(day));
    cx.notify();
}

fn bare_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .focus_visible(|s| s.border_2().border_color(rgb(0xf5f5f5)))
        .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| action(v, cx)))
}

fn calendar_icon(
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    bare_button(id, label, cx, action)
        .flex_none()
        .size(px(48.))
        .rounded(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .hover(|s| s.bg(rgb(0x282828)))
        .when(matches!(icon, "nav-back" | "nav-refresh"), |el| {
            el.child(
                gpui::svg()
                    .path(icon)
                    .size(px(24.))
                    .text_color(rgb(if icon == "nav-back" { 0xf5f7f8 } else { 0x9ca0a6 })),
            )
        })
        .when(!matches!(icon, "nav-back" | "nav-refresh"), |el| {
            el.child(img(icon).size(px(24.)))
        })
}

fn month_grid(m: CalendarMonth, data: &CalendarData, a: &Desktop, cx: &Context<Player>) -> Div {
    let first = if starts_sunday(a) { 7 } else { 1 };
    let cells = core::build_month_grid(m, first, data.state.today, &data.state.days_by_date);
    let mut grid = col().gap(px(4.)).size_full().min_w_0();
    let mut title = row().gap(px(4.)).h(px(15.)).flex_none();
    for offset in 0..7 {
        let label = WEEK[((first - 1 + offset) % 7) as usize];
        title = title.child(
            div()
                .flex_1()
                .min_w_0()
                .text_center()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0x9ca0a6))
                .child(label),
        );
    }
    grid = grid.child(title);
    let colors = super::shell::colors(a);
    for week in cells.chunks(7).filter(|week| week.iter().any(|c| c.in_month)) {
        let mut line = row().gap(px(4.)).flex_1().min_h_0().items_stretch();
        for cell in week {
            let day = cell.epoch_day;
            let info = data.state.days_by_date.get(&day);
            let selected = a.calendar.day.unwrap_or(data.state.today) == day;
            let count = info.map_or(0, |row| row.entries.len());
            let day_ink = if cell.is_today {
                0x151515
            } else if cell.in_month {
                0xf5f5f5
            } else {
                0x9ca0a6
            };
            let number = div()
                .absolute()
                .left(px(if cell.is_today { 4. } else { 6. }))
                .top(px(4.))
                .text_size(px(13.))
                .line_height(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(day_ink))
                .when(cell.is_today, |v| {
                    v.rounded(px(9.))
                        .px(px(5.))
                        .bg(rgb(colors.secondary.to_rgb_u32()))
                })
                .child(cell.day_of_month.to_string());
            line = line.child(
                bare_button(
                    ("calendar-day", day as usize),
                    format!("{}: {count} releases", core::iso_date_from_epoch_day(day)),
                    cx,
                    move |v, cx| select(v, day, cx),
                )
                .flex_1()
                .min_w_0()
                .relative()
                .overflow_hidden()
                .rounded(px(10.))
                .when(cell.in_month, |v| v.bg(rgb(colors.background_card.to_rgb_u32())))
                .when(selected, |v| {
                    v.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(10.))
                            .border_2()
                            .border_color(rgb(colors.secondary.to_rgb_u32())),
                    )
                })
                .child(number)
                .when(count > 1, |v| {
                    v.child(
                        div()
                            .absolute()
                            .bottom(px(3.))
                            .right(px(4.))
                            .text_size(px(13.))
                            .child(format!("+{}", count - 1)),
                    )
                }),
            );
        }
        grid = grid.child(line);
    }
    grid
}

fn month_nav(m: CalendarMonth, data: &CalendarData, a: &Desktop, compact: bool, cx: &Context<Player>) -> Div {
    let today = data.state.today;
    let mut nav = row().gap(px(4.)).h(px(48.)).flex_1().min_w_0().child(
        div()
            .flex_1()
            .relative()
            .left(px(-1.))
            .top(px(1.))
            .text_size(px(19.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(format!("{} {}", MONTHS[(m.month - 1) as usize], m.year)),
    );
    if a.calendar.day.unwrap_or(today) != today {
        nav = nav.child(button("calendar-today", "Today", cx, move |v, cx| {
            select(v, today, cx)
        }));
    }
    if compact {
        nav = nav.child(calendar_icon(
            "calendar-refresh",
            "Refresh schedules",
            "nav-refresh",
            cx,
            Player::refresh_calendar,
        ));
    }
    for (enabled, id, label, icon, delta) in [
        (
            m > data.state.first_month,
            "calendar-previous",
            "Previous month",
            "calendar-left",
            -1,
        ),
        (
            m < data.state.last_month,
            "calendar-next",
            "Next month",
            "calendar-right",
            1,
        ),
    ] {
        if enabled {
            nav = nav.child(calendar_icon(id, label, icon, cx, move |v, cx| {
                let target = m.plus(delta);
                select(
                    v,
                    if target == CalendarMonth::of(today) {
                        today
                    } else {
                        target.first_day()
                    },
                    cx,
                );
            }));
        } else {
            nav = nav.child(
                div()
                    .size(px(48.))
                    .flex_none()
                    .opacity(0.35)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(img(icon).size(px(24.))),
            );
        }
    }
    nav
}

fn air_label(day: i64, today: i64) -> &'static str {
    match day - today {
        0 => "Airs today",
        1 => "Airs tomorrow",
        -1 => "Aired yesterday",
        n if n > 1 => "Upcoming",
        _ => "Released",
    }
}

fn episode_entry(
    e: &core::CalendarEntry,
    day: i64,
    today: i64,
    large: bool,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let kind = e.content_type.clone();
    let id = e.content_id.clone();
    let air = air_label(day, today);
    let code = format!("S{} E{}", e.episode.season, e.episode.episode);
    let title = e.episode.title.clone().unwrap_or_default();
    let tint = super::shell::colors(a).background_card.to_rgb_u32();
    let card = bare_button(
        format!("calendar-entry-{}", e.key),
        format!("{} · {code} · {title}", e.name),
        cx,
        move |v, cx| v.open_details(kind.clone(), id.clone(), cx),
    );
    if large {
        card.w(px(247.))
            .h(px(140.))
            .flex_none()
            .relative()
            .rounded(px(12.))
            .overflow_hidden()
            .bg(gpui::linear_gradient(
                180.,
                gpui::linear_color_stop(rgb(tint), 0.46),
                gpui::linear_color_stop(rgb(0x101010), 1.),
            ))
            .child(
                div()
                    .absolute()
                    .top(px(7.))
                    .right(px(12.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(air),
            )
            .child(
                col()
                    .absolute()
                    .bottom(px(7.))
                    .left(px(10.))
                    .right(px(10.))
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(code),
                    )
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::BOLD)
                            .truncate()
                            .child(e.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(0x9ca0a6))
                            .truncate()
                            .child(title),
                    ),
            )
    } else {
        card.flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .min_w_0()
            .flex_none()
            .child(
                div()
                    .w(px(104.))
                    .h(px(59.))
                    .flex_none()
                    .rounded(px(12.))
                    .bg(rgb(tint)),
            )
            .child(
                col()
                    .gap(px(2.))
                    .min_w_0()
                    .items_start()
                    .child(
                        div()
                            .line_height(px(19.))
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(e.name.clone()),
                    )
                    .child(
                        div()
                            .line_height(px(17.))
                            .text_size(px(14.))
                            .text_color(rgb(0xb9bec5))
                            .truncate()
                            .child(if title.is_empty() {
                                code
                            } else {
                                format!("{code} · {title}")
                            }),
                    )
                    .child(
                        div()
                            .h(px(20.))
                            .px(px(6.))
                            .rounded(px(7.))
                            .bg(rgb(tint))
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(air),
                    ),
            )
    }
}

fn agenda_screen(data: &CalendarData, a: &Desktop, wide: bool, limit: usize, cx: &Context<Player>) -> Div {
    let mut list = col().gap(px(20.)).pt(px(if wide { 0. } else { 14. }));
    for day in data
        .state
        .days
        .iter()
        .take(limit.max(data.state.focus_day_index + 1))
    {
        let epoch = day.epoch_day;
        let badge = col()
            .gap_0()
            .items_center()
            .justify_center()
            .w(px(if wide { 64. } else { 52. }))
            .flex_none()
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(17.))
                    .text_color(rgb(0x9ca0a6))
                    .child(WEEK[(core::iso_day_of_week(epoch) - 1) as usize].to_ascii_uppercase()),
            )
            .child(
                div()
                    .text_size(px(28.))
                    .line_height(px(30.))
                    .font_weight(FontWeight::BOLD)
                    .child(day_number(epoch)),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(17.))
                    .text_color(rgb(0x9ca0a6))
                    .child(MONTHS[(CalendarMonth::of(epoch).month - 1) as usize][..3].to_ascii_uppercase()),
            );
        let mut episodes = if wide {
            row().gap(px(12.))
        } else {
            col().gap(px(12.))
        };
        for entry in &day.entries {
            episodes = episodes.child(episode_entry(entry, epoch, data.state.today, wide, a, cx));
        }
        let count = row().gap(px(12.)).child(badge).child(
            div()
                .id(("calendar-agenda-day", epoch as usize))
                .min_w_0()
                .flex_1()
                .when(wide, |d| d.overflow_x_scroll())
                .child(episodes),
        );
        list = list.child(count);
    }
    list
}

fn day_panel(data: &CalendarData, a: &Desktop, wide: bool, cx: &Context<Player>) -> Div {
    let today = data.state.today;
    let day = a.calendar.day.unwrap_or(today);
    let title = format!(
        "{}, {} {}",
        WEEK_LONG[(core::iso_day_of_week(day) - 1) as usize],
        MONTHS[(CalendarMonth::of(day).month - 1) as usize],
        day_number(day)
    );
    let selected = data.state.days_by_date.get(&day);
    let status = match selected.map(|d| d.entries.len()) {
        Some(1) => "1 episode".to_owned(),
        Some(n) => format!("{n} episodes"),
        None => "Nothing airing".to_owned(),
    };
    let hint = if day == today {
        format!("Today · {status}")
    } else if day == today + 1 {
        format!("Tomorrow · {status}")
    } else {
        status
    };
    let mut body = col()
        .gap(px(0.))
        .min_h_0()
        .min_w_0()
        .h_full()
        .when(wide, |e| {
            e.w(px(320.))
                .flex_none()
                .rounded(px(16.))
                .bg(rgb(super::shell::colors(a).background_elevated.to_rgb_u32()))
                .p(px(16.))
        })
        .when(!wide, |e| e.flex_1())
        .child(
            div()
                .text_size(px(17.25))
                .line_height(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(hint),
        );
    if let Some(day) = selected {
        body = body.child(
            div()
                .id("calendar-day-items")
                .overflow_y_scroll()
                .min_h_0()
                .mt(px(29.))
                .child(
                    col().gap(px(12.)).children(
                        day.entries
                            .iter()
                            .map(|e| episode_entry(e, day.epoch_day, today, false, a, cx)),
                    ),
                ),
        );
    } else if let Some(next) = data
        .state
        .days
        .iter()
        .find(|row| row.epoch_day > day)
        .map(|row| row.epoch_day)
    {
        let text = format!(
            "Next: {}, {} {}",
            WEEK[(core::iso_day_of_week(next) - 1) as usize],
            &MONTHS[(CalendarMonth::of(next).month - 1) as usize][..3],
            day_number(next)
        );
        body = body.child(
            div().mt(px(26.)).flex().items_start().child(
                bare_button("calendar-next-release", text.clone(), cx, move |v, cx| {
                    select(v, next, cx)
                })
                .h(px(34.))
                .px(px(11.))
                .rounded(px(8.))
                .border_1()
                .border_color(rgb(0x3c4041))
                .flex()
                .items_center()
                .text_size(px(15.))
                .text_color(rgb(0x9ca0a6))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text),
            ),
        );
    }
    body
}

pub(super) fn render(alerts: bool, a: &Desktop, width: f32, height: f32, cx: &Context<Player>) -> Div {
    if !alerts {
        return calendar_screen(a, width, height, cx);
    }
    let mut p = col().child(heading("Notifications")).child(button(
        "calendar-refresh",
        "Refresh schedules",
        cx,
        Player::refresh_calendar,
    ));
    let Some(data) = a.calendar.data.as_ref() else {
        return p;
    };
    if data.failures > 0 {
        p = p.child(muted(format!(
            "Could not refresh {} shows. Available cached schedules remain visible.",
            data.failures
        )));
    }
    let enabled = data.in_app_alerts;
    p=p.child(button("in-app-alerts",if enabled{"Release alerts in this app: On"}else{"Release alerts in this app: Off"},cx,
              move|v,cx|v.set_in_app_alerts(!enabled,cx)))
            .child(muted("Release alerts are shown here only. Device notification delivery is not available in the native client."));
    if data.saved_device_alerts {
        p = p.child(muted("Your saved device-alert preference has not been changed."));
    }
    if !enabled {
        return p.child(muted("In-app release alerts are off."));
    }
    let selected = data
        .state
        .days
        .iter()
        .filter(|d| d.epoch_day >= data.state.today - 1 && d.epoch_day <= data.state.today + 7);
    if selected.clone().next().is_none() {
        return p.child(muted("No releases in the next 7 days from your followed shows."));
    }
    p.child(days(selected, data, a, cx, 9))
}

fn calendar_screen(a: &Desktop, width: f32, height: f32, cx: &Context<Player>) -> Div {
    let data = a.calendar.data.as_ref();
    let mode = data.map_or(CalendarViewMode::Month, |d| d.mode);
    let wide = width > height && width.min(height) >= 600.;
    let compact = width > height && !wide;
    let month = data.map(|d| {
        a.calendar
            .month
            .unwrap_or_else(|| CalendarMonth::of(d.state.today))
    });
    let populated = data.is_some_and(|d| !d.state.days_by_date.is_empty());
    let mut header = row().gap(px(4.)).h(px(56.)).flex_none().child(calendar_icon(
        "calendar-back",
        "Back",
        "nav-back",
        cx,
        Player::back_screen,
    ));
    if compact && mode == CalendarViewMode::Month && populated {
        header = header.child(month_nav(month.unwrap(), data.unwrap(), a, true, cx));
    } else {
        header = header.child(
            div()
                .flex_1()
                .min_w_0()
                .when(!compact, |el| el.relative().left(px(4.)).top(px(-1.)))
                .text_size(px(if compact { 19.25 } else { 39.25 }))
                .line_height(px(46.))
                .font_weight(FontWeight::BOLD)
                .child("Calendar"),
        );
    }
    // GPUI performs explicit refresh only; keep it reachable beside original actions.
    if !(compact && mode == CalendarViewMode::Month && populated) {
        header = header.child(calendar_icon(
            "calendar-refresh",
            "Refresh schedules",
            "nav-refresh",
            cx,
            Player::refresh_calendar,
        ));
    }
    let (label, icon, target) = if mode == CalendarViewMode::Month {
        ("Agenda", "calendar-agenda-icon", CalendarViewMode::Agenda)
    } else {
        ("Month", "calendar-month-icon", CalendarViewMode::Month)
    };
    header = header.child(calendar_icon("calendar-mode", label, icon, cx, move |v, cx| {
        v.set_calendar_mode(target, cx)
    }));
    let panel = col()
        .size_full()
        .min_h_0()
        .gap(px(if compact { 4. } else { 12. }))
        .px(px(16.))
        .pt(px(6.))
        .pb(px(18.))
        .child(header);
    let Some(data) = data else { return panel };
    let mut panel = panel;
    if data.failures > 0 {
        panel = panel.child(muted(format!(
            "Could not refresh {} shows. Available cached schedules remain visible.",
            data.failures
        )));
    }
    if !populated {
        let message = if !data.checked && data.targets > 0 {
            "Refresh schedules to retrieve dates from the enabled addons."
        } else {
            "Save a series to your library or watch an episode to see its schedule."
        };
        return panel.child(
            col()
                .gap(px(4.))
                .rounded(px(16.))
                .bg(rgb(super::shell::colors(a).background_elevated.to_rgb_u32()))
                .p(px(20.))
                .min_h(px(86.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(px(20.))
                        .child("No upcoming episodes"),
                )
                .child(muted(message).line_height(px(18.))),
        );
    }
    if mode == CalendarViewMode::Agenda {
        let limit = a.calendar.agenda_limit.max(14);
        return panel.child(
            div()
                .id("calendar-agenda-scroll")
                .overflow_y_scroll()
                .flex_1()
                .min_h_0()
                .child(agenda_screen(data, a, wide, limit, cx))
                .when(data.state.days.len() > limit, |el| {
                    el.child(button("calendar-more-days", "More dates", cx, move |v, cx| {
                        v.app().calendar.agenda_limit = limit.saturating_add(14);
                        cx.notify();
                    }))
                }),
        );
    }
    let m = month.unwrap();
    let month_col = col()
        .gap(px(20.))
        .flex_1()
        .min_w_0()
        .min_h_0()
        .h_full()
        .when(!compact, |el| {
            el.child(
                row()
                    .h(px(48.))
                    .flex_none()
                    .child(month_nav(m, data, a, false, cx)),
            )
        })
        .child(div().flex_1().min_h_0().child(month_grid(m, data, a, cx)));
    if width > height {
        panel.child(
            row()
                .gap(px(if wide { 20. } else { 16. }))
                .items_stretch()
                .flex_1()
                .min_h_0()
                .child(month_col)
                .child(day_panel(data, a, wide, cx)),
        )
    } else {
        panel
            .child(month_col.min_h(px(240.)))
            .child(day_panel(data, a, false, cx))
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod fixture {
    use super::*;
    use gpui::{HeadlessAppContext, WindowHandle, point, size};
    fn action<R>(
        app: &mut HeadlessAppContext,
        w: WindowHandle<Player>,
        call: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
    ) -> R {
        app.update_window(w.into(), |root, _, cx| {
            root.downcast::<Player>().ok().unwrap().update(cx, call)
        })
        .unwrap()
    }
    fn wait(app: &mut HeadlessAppContext, w: WindowHandle<Player>, expect: impl Fn(&mut Desktop) -> bool) {
        let start = Instant::now();
        loop {
            app.run_until_parked();
            if action(app, w, |v, _| expect(v.app())) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(12),
                "Native Calendar operation timed out"
            );
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_calendar_and_notifications() {
        let scratch =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("calendar-fixture");
        std::fs::create_dir_all(&root).unwrap();
        let data = rt()
            .block_on(Host::configured(&root, "", "").unwrap().select(1, ""))
            .unwrap();
        crate::services::calendar::fixture::seed(&data).unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(760.)), |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(point(px(990.), px(738.)), cx)
        })
        .unwrap();
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        // Keep Home startup strictly offline. Install a loopback metadata provider afterward.
        let provider = crate::services::calendar::fixture::provider(&data);
        action(&mut app, win, |v, cx| {
            v.section(Section::Library, cx);
            v.open_calendar(cx);
        });
        wait(&mut app, win, |a| {
            a.calendar
                .data
                .as_ref()
                .is_some_and(|p| p.targets == 1 && !p.checked)
        });
        action(&mut app, win, |v, cx| v.refresh_calendar(cx));
        wait(&mut app, win, |a| {
            a.calendar.data.as_ref().is_some_and(|p| !p.state.days.is_empty())
        });
        provider.join().unwrap();
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("calendar-native-month.png"))
            .unwrap();
        action(&mut app, win, |v, cx| {
            v.set_calendar_mode(CalendarViewMode::Agenda, cx)
        });
        wait(&mut app, win, |a| {
            a.calendar
                .data
                .as_ref()
                .is_some_and(|p| p.mode == CalendarViewMode::Agenda)
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("calendar-native-agenda.png"))
            .unwrap();
        action(&mut app, win, |v, cx| v.open_notifications(cx));
        wait(&mut app, win, |a| {
            matches!(a.page, Page::Calendar(true)) && a.calendar.data.is_some() && !a.loading
        });
        action(&mut app, win, |v, cx| v.set_in_app_alerts(true, cx));
        wait(&mut app, win, |a| {
            a.calendar.data.as_ref().is_some_and(|p| p.in_app_alerts)
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("notifications-native.png"))
            .unwrap();
        let saved = data.native_calendar().unwrap();
        assert!(saved.in_app_alerts && !saved.saved_device_alerts);
    }
    #[test]
    #[ignore = "requires isolated Linux GPUI offscreen setup"]
    fn real_desktop_calendar_reference_states() {
        let scratch =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("isolated path"));
        assert_eq!(
            std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from),
            Some(scratch.join("config"))
        );
        assert_eq!(
            std::env::var_os("XDG_CACHE_HOME").map(std::path::PathBuf::from),
            Some(scratch.join("cache"))
        );
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let click = |app: &mut HeadlessAppContext, win: WindowHandle<Player>, x: f32, y: f32| {
            app.update_window(win.into(), |_, w, cx| {
                let position = point(px(x), px(y));
                w.simulate_mouse_move(position, cx);
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                        button: gpui::MouseButton::Left,
                        position,
                        modifiers: Default::default(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                w.dispatch_event(
                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                        button: gpui::MouseButton::Left,
                        position,
                        modifiers: Default::default(),
                        click_count: 1,
                    }),
                    cx,
                );
                w.simulate_mouse_move(point(px(1010.), px(545.)), cx);
            })
            .unwrap();
        };
        let capture = |app: &mut HeadlessAppContext, win: WindowHandle<Player>, name: &str, height| {
            app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            let shot = app.capture_screenshot(win.into()).unwrap();
            assert_eq!(shot.dimensions(), (1024, height));
            assert_eq!(shot.get_pixel(6, 6).0[..3], [13, 13, 13]);
            shot.save(scratch.join(format!("native-{name}.png"))).unwrap();
        };
        for (height, is_compact) in [(760, false), (576, true)] {
            let root = scratch.join(format!("calendar-reference-{height}"));
            std::fs::create_dir_all(&root).unwrap();
            let data = rt()
                .block_on(Host::configured(&root, "", "").unwrap().select(1, ""))
                .unwrap();
            crate::services::calendar::fixture::seed(&data).unwrap();
            let win = app
                .open_window(size(px(1024.), px(height as f32)), move |w, cx| {
                    cx.new(|cx| {
                        let mut player = Player::new(w, cx);
                        player.start_host(move || Host::configured(&root, "", ""), cx);
                        player
                    })
                })
                .unwrap();
            app.simulate_window_scale_factor_change(win.into(), 1.);
            wait(&mut app, win, |a| !a.loading && a.data.is_some());
            action(&mut app, win, |v, cx| {
                v.section(Section::Library, cx);
                v.open_calendar(cx);
            });
            wait(&mut app, win, |a| {
                matches!(a.page, Page::Calendar(false)) && !a.loading && a.calendar.data.is_some()
            });
            action(&mut app, win, |v, cx| {
                let fixture = crate::services::calendar::fixture::reference(&data, false).unwrap();
                assert_eq!(fixture.state.days.len(), 1);
                v.app().calendar = Screen::default();
                v.app().calendar.fixture_sunday = true;
                v.show_calendar(fixture);
                cx.notify();
            });
            capture(
                &mut app,
                win,
                if is_compact {
                    "calendar-compact-month"
                } else {
                    "calendar-month"
                },
                height,
            );
            if !is_compact {
                click(&mut app, win, 148., 550.);
                wait(&mut app, win, |a| {
                    a.calendar.day == a.calendar.data.as_ref().map(|d| d.state.today + 1)
                });
                capture(&mut app, win, "calendar-month-selected", height);
            }
            click(&mut app, win, 984., 34.);
            wait(&mut app, win, |a| {
                a.calendar
                    .data
                    .as_ref()
                    .is_some_and(|d| d.mode == CalendarViewMode::Agenda)
            });
            capture(
                &mut app,
                win,
                if is_compact {
                    "calendar-compact-agenda"
                } else {
                    "calendar-agenda"
                },
                height,
            );
            if !is_compact {
                action(&mut app, win, |v, cx| {
                    let mut fixture = crate::services::calendar::fixture::reference(&data, true).unwrap();
                    fixture.mode = CalendarViewMode::Month;
                    v.show_calendar(fixture);
                    cx.notify();
                });
                capture(&mut app, win, "calendar-empty", height);
            }
            click(&mut app, win, 40., 34.);
            wait(&mut app, win, |a| {
                matches!(a.page, Page::Section(Section::Library))
            });
        }
    }
}

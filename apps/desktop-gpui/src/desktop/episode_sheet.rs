//! Native counterpart of the unanchored release EpisodeWatchedActionSheet.
use super::*;

pub(super) fn action_row(
    key: &'static str,
    caption: String,
    icon: &'static str,
    cx: &Context<Player>,
    run: impl Fn(&mut Player, &mut gpui::Window, &mut Context<Player>) + Clone + 'static,
) -> gpui::Stateful<Div> {
    let press = run.clone();
    let control = row()
        .id(key)
        .role(Role::Button)
        .aria_label(caption.clone())
        .tab_index(0)
        .cursor_pointer()
        .w_full()
        .h(px(56.))
        .flex_none()
        .items_center()
        .px(px(8.))
        .gap(px(14.))
        .rounded(px(8.))
        .hover(|s| s.bg(rgba(0xffffff12)))
        .focus_visible(|s| s.border_1().border_color(rgb(0xf5f7f8)))
        .on_click(cx.listener(move |v, _, window, cx| press(v, window, cx)))
        .on_key_down(cx.listener(move |v, e: &KeyDownEvent, window, cx| {
            if !e.is_held
                && !e.keystroke.modifiers.modified()
                && matches!(e.keystroke.key.as_str(), "enter" | "space")
            {
                cx.stop_propagation();
                run(v, window, cx);
            }
        }))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(36.))
                .rounded(px(8.))
                .bg(rgb(0x3b3b3b))
                .child(gpui::svg().path(icon).size(px(20.)).text_color(rgb(0xf5f5f5))),
        )
        .child(
            div()
                .min_w_0()
                .text_size(px(16.18))
                .line_height(px(24.))
                .text_color(rgb(0xf5f7f8))
                .truncate()
                .child(caption),
        );
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let control = control
        .relative()
        .child(episode_action_fixture::marker(key.to_owned()));
    control
}

pub(super) fn sheet(
    title: String,
    subtitle: String,
    rows: Div,
    focus: &gpui::FocusHandle,
    cx: &Context<Player>,
) -> Div {
    let panel = col()
        .id("episode-watched-sheet")
        .role(Role::Dialog)
        .aria_label(title.clone())
        .tab_group()
        .tab_stop(false)
        .track_focus(focus)
        .w_full()
        .max_w(px(620.))
        .max_h(gpui::relative(1.))
        .overflow_y_scroll()
        .rounded(px(28.))
        .border_1()
        .border_color(rgb(0x3f3f3f))
        .bg(rgb(0x1a1a1a))
        .gap_0()
        .pt(px(9.))
        .pb(px(15.))
        .occlude()
        .child(
            div()
                .mx_auto()
                .flex_none()
                .w(px(34.))
                .h(px(4.))
                .rounded_full()
                .bg(rgb(0x3a4040)),
        )
        .child(
            col()
                .flex_none()
                .px(px(15.))
                .pt(px(14.))
                .pb(px(11.))
                .gap(px(4.))
                .child(
                    div()
                        .relative()
                        .top(px(1.))
                        .text_size(px(19.5))
                        .line_height(px(28.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xf5f7f8))
                        .line_clamp(2)
                        .child(title),
                )
                .child(
                    div()
                        .relative()
                        .top(px(-2.))
                        .text_size(px(15.1))
                        .line_height(px(20.))
                        .text_color(rgb(0x969ca3))
                        .truncate()
                        .child(subtitle),
                ),
        )
        .child(div().mx(px(15.)).h(px(1.)).flex_none().bg(rgb(0x1d1f1f)))
        .child(rows);
    div()
        .absolute()
        .inset_0()
        .occlude()
        .child(
            div()
                .id("episode-watched-sheet-scrim")
                .absolute()
                .inset_0()
                .bg(rgba(0x0000008f))
                .on_click(cx.listener(|v, _, window, cx| {
                    v.dismiss_episode_menu(window, cx);
                })),
        )
        .child(
            div()
                .absolute()
                .top(px(10.))
                .left(px(10.))
                .right(px(10.))
                .bottom(px(10.))
                .flex()
                .justify_center()
                .items_end()
                .child(panel),
        )
}

//! Release-style horizontal review cards and modal bottom sheet for Trakt comments.
use super::{
    Desktop, Page, Player,
    view::{col, muted, row},
};
use crate::services;
use gpui::{
    Context, Div, FocusHandle, FontWeight, KeyDownEvent, Role, Window, div, prelude::*, px, rgb, rgba,
};
use nuvio_core::meta::MetaDetails;
use nuvio_trackers::trakt::{TraktCommentReview, TraktCommentsPage};

#[derive(Default)]
pub(super) struct Comments {
    rows: Vec<TraktCommentReview>,
    page: u32,
    total: u32,
    attempted: bool,
    loading: bool,
    error: Option<String>,
    selected: Option<Sheet>,
}

struct Sheet {
    index: usize,
    revealed: bool,
    focus: FocusHandle,
    previous: Option<FocusHandle>,
}

impl Comments {
    pub(super) fn modal_open(&self) -> bool {
        self.selected.is_some()
    }

    fn set_page(&mut self, result: Result<TraktCommentsPage, String>) {
        self.loading = false;
        match result {
            Ok(p) => {
                self.page = p.current_page;
                self.total = p.page_count;
                for mut item in p.items {
                    if self.rows.len() < 500 && !self.rows.iter().any(|old| old.id == item.id) {
                        item.comment = bounded(&item.comment, 16_000);
                        item.author_display_name = bounded(&item.author_display_name, 120);
                        item.author_username = item.author_username.map(|name| bounded(&name, 120));
                        self.rows.push(item);
                    }
                }
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn next_page(&self) -> bool {
        self.page > 0 && self.page < self.total && self.rows.len() < 500 && self.page < 5
    }
}

impl Player {
    fn load_comments(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Page::Details(title) = a.page.clone() else {
            return;
        };
        let Some(data) = a.data.clone() else { return };
        if a.loading || a.comments.loading {
            return;
        }
        let c = &mut a.comments;
        let page = if c.next_page() { c.page + 1 } else { 1 };
        c.attempted = true;
        c.loading = true;
        c.error = None;
        self.job(
            async move { Ok(data.trakt_comments(&title.kind, &title.id, page).await) },
            cx,
            |v, result, _| v.app().comments.set_page(result),
        );
    }

    fn open_comment(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let a = self.app();
        if !matches!(a.page, Page::Details(_)) || a.comments.rows.get(index).is_none() {
            return;
        }
        let focus = cx.focus_handle();
        let previous = window.focused(cx);
        focus.focus(window, cx);
        a.preview.clear();
        a.comments.selected = Some(Sheet {
            index,
            revealed: false,
            focus,
            previous,
        });
        cx.notify();
    }

    pub(super) fn dismiss_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(sheet) = self.app().comments.selected.take() else {
            return false;
        };
        sheet
            .previous
            .unwrap_or_else(|| self.focus.clone())
            .focus(window, cx);
        cx.notify();
        true
    }

    fn comment_step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let c = &mut self.app().comments;
        let Some(sheet) = c.selected.as_mut() else { return };
        if let Some(i) = sheet
            .index
            .checked_add_signed(delta)
            .filter(|i| *i < c.rows.len())
        {
            sheet.index = i;
            sheet.revealed = false;
            sheet.focus.focus(window, cx);
            cx.notify();
        }
    }

    fn comment_keys(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        match key {
            "escape" => {
                self.dismiss_comment(window, cx);
            }
            "left" => self.comment_step(-1, window, cx),
            "right" => self.comment_step(1, window, cx),
            "tab" if !event.keystroke.modifiers.control && !event.keystroke.modifiers.platform => {
                let Some(focus) = self.app().comments.selected.as_ref().map(|s| s.focus.clone()) else {
                    return;
                };
                if event.keystroke.modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                if !focus.contains_focused(window, cx) {
                    focus.focus(window, cx);
                }
            }
            _ => return,
        };
        cx.stop_propagation();
    }
}

fn caption(c: &TraktCommentReview) -> String {
    let likes = format!("{} likes", c.likes.max(0));
    match c.rating {
        Some(n) if (1..=10).contains(&n) => format!("{n}/10   ·   {likes}"),
        _ => likes,
    }
}

fn bounded(value: &str, max: usize) -> String {
    let mut chars = value.chars();
    let mut text: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        text.push('…');
    }
    text
}

fn comment_body(c: &TraktCommentReview, revealed: bool) -> String {
    if c.has_spoiler_content && !revealed {
        "Spoiler hidden".to_owned()
    } else {
        bounded(&c.comment, 16_000)
    }
}

fn card(review: &TraktCommentReview, index: usize, wide: bool, cx: &Context<Player>) -> impl IntoElement {
    let body = comment_body(review, false);
    let name = bounded(&review.author_display_name, 120);
    col()
        .id(("trakt-comment", index))
        .role(Role::Button)
        .aria_label(name.clone())
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .w(px(if wide { 340. } else { 280. }))
        .h(px(if wide { 210. } else { 190. }))
        .rounded(px(16.))
        .p(px(16.))
        .gap(px(8.))
        .bg(rgb(0x191919))
        .hover(|e| e.bg(rgb(0x242424)))
        .focus(|e| e.border_1().border_color(rgb(0xffffff)))
        .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(name))
        .when(review.review, |e| e.child(muted("Review").text_size(px(13.))))
        .child(
            div()
                .flex_1()
                .text_size(px(15.))
                .line_height(px(20.))
                .line_clamp(if review.review { 4 } else { 5 })
                .child(body),
        )
        .child(muted(caption(review)))
        .on_click(cx.listener(move |v, _, w, cx| v.open_comment(index, w, cx)))
}

pub(super) fn section(
    m: &MetaDetails,
    a: &Desktop,
    width: f32,
    pad: f32,
    cx: &Context<Player>,
) -> Option<Div> {
    let data = a.data.as_ref()?;
    if services::comments::target(&m.id).is_none()
        || !["movie", "series", "show", "tv"].contains(&m.kind.as_str())
        || !data.comments_enabled().ok()?
    {
        return None;
    }
    let comments = &a.comments;
    // Without a saved connection, leave the same Details surface as release. The service also
    // enforces this gate independently rather than trusting the renderer.
    if !data.saved_tracking_status().ok()?.trakt && !comments.attempted {
        return None;
    }
    let mut panel = col().px(px(pad)).gap_3().child(
        div()
            .text_size(px(24.))
            .font_weight(FontWeight::BOLD)
            .child("Comments"),
    );
    if !comments.rows.is_empty() {
        panel = panel.child(
            row()
                .id("trakt-comments-rail")
                .overflow_x_scroll()
                .restrict_scroll_to_axis()
                .gap(px(12.))
                .children(
                    comments
                        .rows
                        .iter()
                        .enumerate()
                        .map(|(i, item)| card(item, i, width >= 720., cx)),
                ),
        );
    }
    if comments.loading {
        panel = panel.child(muted("Loading Trakt comments…"));
    } else if let Some(error) = &comments.error {
        panel = panel.child(muted(error.clone()));
    } else if comments.attempted && comments.rows.is_empty() {
        panel = panel.child(muted("No Trakt comments yet."));
    }
    if !comments.loading && (!comments.attempted || comments.error.is_some() || comments.next_page()) {
        let label = if comments.error.is_some() {
            "Retry"
        } else if comments.attempted {
            "Load more"
        } else {
            "Load Trakt comments"
        };
        panel = panel.child(action("trakt-load", label, cx, |v, _, cx| v.load_comments(cx)));
    }
    Some(panel)
}

fn action(
    id: &'static str,
    text: &'static str,
    cx: &Context<Player>,
    on_click: impl Fn(&mut Player, &mut Window, &mut Context<Player>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(text)
        .tab_index(0)
        .cursor_pointer()
        .rounded(px(18.))
        .px_3()
        .py_2()
        .bg(rgb(0x242424))
        .focus(|e| e.border_1().border_color(rgb(0xffffff)))
        .hover(|e| e.bg(rgb(0x303030)))
        .child(text)
        .on_click(cx.listener(move |v, _, w, cx| on_click(v, w, cx)))
}

pub(super) fn overlay(a: &Desktop, cx: &Context<Player>) -> Option<gpui::Stateful<Div>> {
    if !matches!(a.page, Page::Details(_)) {
        return None;
    }
    let c = &a.comments;
    let s = c.selected.as_ref()?;
    let item = c.rows.get(s.index)?;
    let header = row()
        .justify_between()
        .gap_3()
        .child(
            col()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::BOLD)
                        .child(bounded(&item.author_display_name, 120)),
                )
                .when_some(item.author_username.as_deref(), |e, n| {
                    e.child(muted(format!("@{}", bounded(n, 120))).truncate())
                }),
        )
        .child(
            row()
                .flex_none()
                .items_center()
                .when(s.index > 0, |r| {
                    r.child(action("trakt-prev", "Previous", cx, |v, w, cx| {
                        v.comment_step(-1, w, cx)
                    }))
                })
                .child(muted(format!("{} / {}", s.index + 1, c.rows.len())))
                .when(s.index + 1 < c.rows.len(), |r| {
                    r.child(action("trakt-next", "Next", cx, |v, w, cx| {
                        v.comment_step(1, w, cx)
                    }))
                }),
        );
    let body = col()
        .id(("trakt-comment-body", s.index))
        .overflow_y_scroll()
        .min_h_0()
        .gap_3()
        .child(
            div()
                .text_size(px(16.))
                .line_height(px(23.))
                .child(comment_body(item, s.revealed)),
        )
        .when(item.has_spoiler_content && !s.revealed, |e| {
            e.child(action("trakt-reveal", "Reveal spoiler", cx, |v, w, cx| {
                if let Some(sheet) = v.app().comments.selected.as_mut() {
                    sheet.revealed = true;
                    sheet.focus.focus(w, cx);
                    cx.notify();
                }
            }))
        });
    Some(
        div()
            .id("trakt-modal")
            .absolute()
            .inset_0()
            .occlude()
            .child(
                div()
                    .id("trakt-scrim")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x0000008f))
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.dismiss_comment(w, cx);
                    })),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .px_2()
                    .flex()
                    .justify_center()
                    .child(
                        col()
                            .id("trakt-sheet")
                            .role(Role::Dialog)
                            .aria_label("Trakt comment")
                            .track_focus(&s.focus)
                            .tab_group()
                            .tab_stop(false)
                            .on_key_down(cx.listener(SelfKeys::handle))
                            .occlude()
                            .w_full()
                            .max_w(px(640.))
                            .max_h(px(400.))
                            .rounded_t(px(28.))
                            .bg(rgb(0x191919))
                            .px(px(20.))
                            .pt_3()
                            .pb(px(32.))
                            .gap_4()
                            .child(
                                div()
                                    .mx_auto()
                                    .w(px(32.))
                                    .h(px(4.))
                                    .rounded_full()
                                    .bg(rgb(0x595959)),
                            )
                            .child(header)
                            .when(item.review, |e| e.child(muted("Review")))
                            .child(body)
                            .child(
                                row()
                                    .justify_between()
                                    .items_center()
                                    .child(muted(caption(item)))
                                    .child(action("trakt-close", "Close", cx, |v, w, cx| {
                                        v.dismiss_comment(w, cx);
                                    })),
                            ),
                    ),
            ),
    )
}

struct SelfKeys;
impl SelfKeys {
    fn handle(v: &mut Player, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Player>) {
        v.comment_keys(event, w, cx);
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
impl Player {
    pub(super) fn fixture_comments(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let item = |id, has_spoiler_content, comment: &str| TraktCommentReview {
            id,
            author_display_name: "Fixture reader".into(),
            author_username: Some("fixture-reader".into()),
            comment: comment.into(),
            spoiler: false,
            contains_inline_spoilers: has_spoiler_content,
            has_spoiler_content,
            review: true,
            likes: 3,
            rating: Some(8),
            created_at: None,
            updated_at: None,
        };
        self.app().comments.set_page(Ok(TraktCommentsPage {
            items: vec![
                item(1, true, "Synthetic spoiler"),
                item(2, false, "Ordinary fixture"),
            ],
            current_page: 1,
            page_count: 1,
            item_count: 2,
        }));
        self.open_comment(0, w, cx);
    }

    pub(super) fn fixture_comment_state(&mut self) -> Option<(usize, bool)> {
        self.app()
            .comments
            .selected
            .as_ref()
            .map(|s| (s.index, s.revealed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neither_inline_nor_full_spoiler_text_can_enter_a_card_before_reveal() {
        for inline in [false, true] {
            let item = TraktCommentReview {
                id: 1,
                author_display_name: "Fixture".into(),
                author_username: None,
                comment: "SECRET ENDING".into(),
                spoiler: !inline,
                contains_inline_spoilers: inline,
                has_spoiler_content: true,
                review: true,
                likes: 0,
                rating: None,
                created_at: None,
                updated_at: None,
            };
            assert_eq!(comment_body(&item, false), "Spoiler hidden");
            assert_eq!(comment_body(&item, true), "SECRET ENDING");
        }
    }
}

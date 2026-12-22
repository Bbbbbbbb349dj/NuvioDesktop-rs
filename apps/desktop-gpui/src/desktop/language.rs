use super::{
    view::{button, col, heading, muted},
    *,
};
use crate::locale::{Locale, OPTIONS, tr};
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {pub(super) static DUTCH_BUTTON:std::cell::Cell<Option<(f32,f32)>> = const{std::cell::Cell::new(None)}; pub(super) static ARABIC_BUTTON: std::cell::Cell<Option<(f32,f32)>> = const{std::cell::Cell::new(None)};}
pub(super) fn screen(cx: &Context<Player>) -> gpui::Div {
    let title = tr(cx, "settings_appearance_app_language", "App language");
    let mut p = col().child(heading(title)).child(button(
        "language-back",
        tr(cx, "action_back", "Back"),
        cx,
        |v, cx| v.back_screen(cx),
    ));
    let Some(state) = cx.try_global::<Locale>() else {
        return p.child(muted("Language preferences are not available."));
    };
    for (i, &(code, key)) in OPTIONS.iter().enumerate() {
        let label = tr(cx, key, code);
        let b = button(
            ("app-language", i),
            format!("{}{}", if code == state.selected { "✓ " } else { "" }, label),
            cx,
            move |v, cx| {
                let Some(state) = cx.try_global::<Locale>().cloned() else {
                    return;
                };
                v.job(async move { state.save(code) }, cx, |_, next, cx| {
                    cx.set_global(next);
                    cx.refresh_windows();
                });
            },
        );
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let b = b.when(matches!(code, "nl" | "ar"), |b| {
            b.relative().child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| {
                        let center = bounds.center();
                        let point = Some((center.x.into(), center.y.into()));
                        if code == "ar" {
                            ARABIC_BUTTON.set(point);
                        } else {
                            DUTCH_BUTTON.set(point);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
        });
        p = p.child(b);
    }
    p
}

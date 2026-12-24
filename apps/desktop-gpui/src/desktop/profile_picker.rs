//! Native counterpart of 0.1.44-beta ProfileSelectionScreen and ProfileMeshBackground.
//! The background is an analytic, low resolution sprite, not a reference screen image.
use super::{
    parts::icon,
    profile_editor::{PinDialog, pin_dialog},
    *,
};
use gpui::{
    AnyElement, App, Div, FontWeight, RenderImage, Role, Stateful, Window, canvas, div, px, rgb, rgba,
};
use nuvio_core::theme::Rgba;
use nuvio_sync::NuvioProfile;
use std::{
    cell::RefCell,
    collections::VecDeque,
    time::{Duration, Instant},
};

const GREY: u32 = 0x969ca3;
const TEXT: u32 = 0xf5f7f8;
const FALLBACK_COLOR: u32 = 0x1e88e5;

fn color(p: &NuvioProfile) -> u32 {
    super::profile_editor::color(&p.avatar_color_hex)
}

fn center() -> Div {
    div().flex().items_center().justify_center()
}

fn col() -> Div {
    center().flex_col()
}

fn text(label: String, size: f32, height: f32, weight: FontWeight, tint: u32) -> Div {
    div()
        .lines(size, height)
        .font_weight(weight)
        .text_color(rgb(tint))
        .child(label)
}

type Click = Box<dyn Fn(&mut Player, &mut Context<Player>)>;
fn action(
    id: &'static str,
    label: &'static str,
    active: bool,
    cb: Click,
    cx: &Context<Player>,
) -> Stateful<Div> {
    center()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .reach(cx)
        .cursor_pointer()
        .flex_none()
        .h(px(39.))
        .px(px(24.))
        .rounded(px(24.))
        .border_1()
        .border_color(rgba(if active { 0xf5f5f566 } else { 0x969ca34d }))
        .when(active, |v| v.bg(rgba(0xf5f5f526)))
        .focus_visible(|s| s.border_color(rgb(0xf5f5f5)))
        .on_click(cx.listener(move |v, _, _, cx| cb(v, cx)))
        .child(text(
            label.into(),
            16.2,
            19.,
            FontWeight::SEMIBOLD,
            if active { 0xf5f5f5 } else { GREY },
        ))
}

fn card(p: &NuvioProfile, editing: bool, a: &Desktop, cx: &Context<Player>) -> Stateful<Div> {
    let n = super::profile_switcher::label(p, cx);
    let i = p.profile_index;
    let locked = p.pin_enabled;
    let (c, ground, picture) = super::profile_editor::face(p, 256, 50., a);
    col()
        .id(("profile", i as usize))
        .role(Role::Button)
        .aria_label(if locked && !editing {
            format!("{n}, PIN required")
        } else {
            n.clone()
        })
        .reach(cx)
        .w(px(150.))
        .h(px(158.))
        .p(px(8.))
        .justify_start()
        .rounded(px(20.))
        .cursor_pointer()
        .focus_visible(|s| s.bg(rgba(0xffffff12)))
        .child(
            center()
                .size(px(110.))
                .relative()
                .when(picture.is_some(), |halo| {
                    halo.rounded_full().bg(rgba(ground << 8 | 51))
                })
                .child({
                    let circle = center().size(px(100.)).rounded_full().overflow_hidden();
                    match picture {
                        Some(picture) => circle.bg(rgb(ground)).child(picture),
                        None => {
                            let circle = circle
                                .border_2()
                                .border_color(rgba(c << 8 | 102))
                                .bg(rgba(c << 8 | 38));
                            match p.name.chars().next().filter(|_| !p.name.trim().is_empty()) {
                                Some(initial) => circle.child(text(
                                    initial.to_uppercase().collect(),
                                    41.04,
                                    44.,
                                    FontWeight::BOLD,
                                    c,
                                )),
                                None => circle.child(icon("material:roundedPerson", 46., c)),
                            }
                        }
                    }
                })
                .when(editing || locked, |card| {
                    card.child(
                        center()
                            .absolute()
                            .bottom_0()
                            .right_0()
                            .size(px(if editing { 34. } else { 30. }))
                            .rounded_full()
                            .border_2()
                            .border_color(rgb(0x0d0d0d))
                            .bg(rgb(if editing { 0xf5f5f5 } else { 0x222222 }))
                            .child(if editing {
                                icon("material:roundedEdit", 16., 0x111111)
                            } else {
                                icon("material:lock", 14., GREY)
                            }),
                    )
                }),
        )
        .child(div().h(px(12.)).flex_none())
        .child(
            text(n.clone(), 17.28, 20., FontWeight::SEMIBOLD, TEXT)
                .w_full()
                .text_center()
                .truncate(),
        )
        .on_hover(cx.listener(move |v, hovered: &bool, _, cx| {
            let a = v.app();
            if *hovered {
                a.profile_hover = Some(i)
            } else if a.profile_hover == Some(i) {
                a.profile_hover = None
            }
            cx.notify()
        }))
        .on_click(cx.listener(move |v, _, _, cx| {
            if editing {
                v.edit_profile(Some(i), cx)
            } else {
                v.enter_profile(i, n.clone(), locked, cx)
            }
        }))
}

fn add(cx: &Context<Player>) -> Stateful<Div> {
    let label = crate::locale::tr(cx, "compose_profile_add_profile", "Add Profile");
    col()
        .id("create-profile")
        .role(Role::Button)
        .aria_label(label)
        .reach(cx)
        .w(px(150.))
        .h(px(158.))
        .p(px(8.))
        .justify_start()
        .rounded(px(20.))
        .cursor_pointer()
        .focus_visible(|s| s.bg(rgba(0xffffff12)))
        .child(
            center().size(px(110.)).child(
                center()
                    .size(px(100.))
                    .rounded_full()
                    .border_2()
                    .border_color(rgba(0x969ca333))
                    .bg(rgba(0x22222280))
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .h(px(3.))
                            .w(px(22.))
                            .rounded_full()
                            .bg(rgba(0x969ca3b3)),
                    )
                    .child(
                        div()
                            .absolute()
                            .w(px(3.))
                            .h(px(22.))
                            .rounded_full()
                            .bg(rgba(0x969ca3b3)),
                    ),
            ),
        )
        .child(div().h(px(12.)).flex_none())
        .child(text(label.into(), 17.28, 20., FontWeight::SEMIBOLD, GREY))
        .on_click(cx.listener(|v, _, _, cx| v.profile_editor(true, cx)))
}

/// `ProfileBackgroundBackdrop`: the picture the last profile chose, under a scrim.
fn background(state: &ProfileState, a: &Desktop) -> Option<Div> {
    let last = state.active_profile.as_ref().or(state.profiles.first())?;
    let shown = a.looks.background(last)?;
    let shown = super::profile_editor::picture(&shown, 1920, 0., a)?;
    let scrim = div().absolute().inset_0().bg(rgba(0x00000047));
    Some(div().absolute().inset_0().child(shown).child(scrim))
}

pub(super) fn render(state: &ProfileState, a: &Desktop, window: &Window, cx: &Context<Player>) -> Div {
    let tablet = f32::from(window.viewport_size().width) >= 768.;
    let tint = state
        .profiles
        .iter()
        .find(|p| Some(p.profile_index) == a.profile_hover)
        .or_else(|| {
            state
                .profiles
                .iter()
                .find(|p| p.profile_index == state.active_profile_index)
        })
        .map_or(FALLBACK_COLOR, color);

    let mut cards: Vec<_> = state
        .profiles
        .iter()
        .map(|p| card(p, a.manage_profiles, a, cx).into_any_element())
        .collect();
    if (a.manage_profiles || state.profiles.is_empty()) && state.profiles.len() < 6 {
        cards.push(add(cx).into_any_element());
    }

    let list = if tablet {
        // Center the row only while it fits. The inner minimum width centers short
        // lists; its intrinsic width makes the first and last cards reachable on
        // smaller tablets. Do not center an overflowing child in its scroll port.
        let row_width = 8. + 150. * cards.len() as f32 + 20. * cards.len().saturating_sub(1) as f32;
        div()
            .id("profiles-scroll")
            .w_full()
            .flex_none()
            .overflow_x_scroll()
            .steer(gpui::Axis::Horizontal, cx)
            .child(
                center()
                    .min_w_full()
                    .w(px(row_width))
                    .px(px(4.))
                    .gap(px(20.))
                    .children(cards),
            )
            .into_any_element()
    } else {
        // The release always uses pairs, not as many columns as fit. The blank
        // second slot keeps an unpaired final profile in the first column.
        let mut rows = col().w_full().flex_none().gap(px(20.));
        let mut cards = cards.into_iter();
        while let Some(first) = cards.next() {
            let second = cards
                .next()
                .unwrap_or_else(|| div().w(px(150.)).into_any_element());
            rows = rows.child(center().w_full().gap(px(20.)).child(first).child(second));
        }
        rows.into_any_element()
    };

    let flow = col()
        .w_full()
        .relative()
        .px(px(24.))
        .when(tablet, |p| p.h_full())
        .when(!tablet, |p| {
            p.min_h_full().justify_start().pt(px(60.)).pb(px(32.))
        })
        .child(
            div()
                .flex()
                .items_center()
                .child(crate::assets::brand_lockup(148., if tablet { 42. } else { 34. }))
                .children(member_badge::beside_name(
                    a.looks.tier,
                    if tablet { 42. } else { 34. },
                    cx,
                )),
        )
        .child(div().h(px(if tablet { 22. } else { 18. })).flex_none())
        .child(
            text(
                crate::locale::tr(cx, "profile_who_is_watching", "Who's watching?").into(),
                32.4,
                38.,
                FontWeight::BOLD,
                TEXT,
            )
            .boxed()
            .h(px(38.))
            .flex_none(),
        )
        .child(div().h(px(if tablet { 28. } else { 48. })).flex_none())
        .child(list)
        .child(div().h(px(if tablet { 28. } else { 48. })).flex_none())
        .child(action(
            "manage-profiles",
            if a.manage_profiles {
                crate::locale::tr(cx, "action_done", "Done")
            } else {
                crate::locale::tr(cx, "profile_manage_profiles", "Manage Profiles")
            },
            a.manage_profiles,
            Box::new(|v, cx| {
                let a = v.app();
                a.manage_profiles = !a.manage_profiles;
                a.profile_hover = None;
                a.selected_profile = None;
                a.fields.pin.clear();
                cx.notify()
            }),
            cx,
        ));
    div()
        .size_full()
        .relative()
        .bg(rgb(0x000000))
        .child(
            canvas(
                move |bounds, w, cx| {
                    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    if width < 1. || height < 1. {
                        return None;
                    }
                    let aspect = (width / height).clamp(0.125, 8.);
                    let clock = cx.background_executor().now();
                    let reduced_motion = cx.reduce_motion();
                    let state = w.use_keyed_state("profile-picker-mesh-motion", cx, |_, _| {
                        MeshMotion::new(tint, clock)
                    });
                    state.update(cx, |motion, cx| {
                        let (color, in_flight) = motion.advance(tint, clock, reduced_motion);
                        if in_flight {
                            w.request_animation_frame();
                        }
                        let key = (color, (aspect * 128.).round() as u16);
                        if let Some(frame) = cached_mesh(key, cx) {
                            motion.last_frame = Some(frame);
                        }
                        // Never flash black between worker-produced frames. The retained frame is
                        // window/route-local, and consists solely of generated gradient colors.
                        motion.last_frame.clone()
                    })
                },
                |bounds, image, w, _| {
                    if let Some(image) = image {
                        // Sampling immediately at the atlas edge can blend with transparent
                        // atlas padding. Overscan only the analytic gradient, retaining the viewport clip.
                        let image_bounds = gpui::Bounds::new(
                            gpui::point(bounds.left() - px(3.), bounds.top() - px(3.)),
                            gpui::size(bounds.size.width + px(6.), bounds.size.height + px(6.)),
                        );
                        let _ = w.paint_image(bounds, image_bounds, px(0.).into(), image, 0, false);
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
        .children(background(state, a))
        .child(
            div()
                .id("profiles-page")
                .size_full()
                .relative()
                .overflow_y_scroll()
                .steer(gpui::Axis::Vertical, cx)
                .child(flow),
        )
}

/// What asks for the PIN of the profile that was picked, over the others.
pub(super) fn overlay(a: &Desktop, cx: &Context<Player>) -> Option<AnyElement> {
    let (Page::Profiles(state), Some(index)) = (&a.page, a.selected_profile) else {
        return None;
    };
    let mut locked = state.profiles.iter().filter(|p| p.pin_enabled);
    let profile = locked.find(|p| p.profile_index == index)?;
    let dialog = PinDialog {
        prompt: profile.name.clone(),
        filled: if a.loading { 4 } else { a.fields.pin.len() },
        error: a.notice.clone(),
        focus: None,
        digit: Player::profile_pin_digit,
        erase: Player::erase_profile_pin,
        close: |v, _, cx| v.close_profile_pin(cx),
    };
    Some(pin_dialog(dialog, a, cx))
}

// The released Compose mesh is static at rest. Only its tint interpolates, using a
// 520ms FastOutSlowIn tween. Sample at 32.5ms to bound off-thread rasterization while
// the renderer is still free to present at the platform rate. Never tick a resting mesh.
const MESH_DURATION: Duration = Duration::from_millis(520);
const MESH_STEPS: f32 = 16.;

struct MeshMotion {
    from: u32,
    to: u32,
    started: Instant,
    last_frame: Cached,
}

impl MeshMotion {
    fn new(color: u32, at: Instant) -> Self {
        Self {
            from: color,
            to: color,
            started: at,
            last_frame: None,
        }
    }

    fn sample(&self, now: Instant) -> (u32, bool) {
        let age = now.saturating_duration_since(self.started);
        if self.from == self.to || age >= MESH_DURATION {
            return (self.to, false);
        }
        let linear = age.as_secs_f32() / MESH_DURATION.as_secs_f32();
        let phase = (linear * MESH_STEPS).floor() / MESH_STEPS;
        (mix_oklab(self.from, self.to, fast_out_slow_in(phase)), true)
    }

    fn advance(&mut self, next: u32, now: Instant, reduce_motion: bool) -> (u32, bool) {
        if reduce_motion {
            self.from = next;
            self.to = next;
            return (next, false);
        }
        if next != self.to {
            self.from = self.sample(now).0;
            self.to = next;
            self.started = now;
        }
        self.sample(now)
    }
}

/// Compose's FastOutSlowInEasing is cubic-bezier(0.4, 0, 0.2, 1).
fn fast_out_slow_in(x: f32) -> f32 {
    let curve = |u: f32, a: f32, b: f32| {
        let v = 1. - u;
        3. * v * v * u * a + 3. * v * u * u * b + u * u * u
    };
    if x <= 0. || x >= 1. {
        return x.clamp(0., 1.);
    }
    let (mut lower, mut upper) = (0., 1.);
    for _ in 0..15 {
        let mid = (lower + upper) * 0.5;
        if curve(mid, 0.4, 0.2) < x {
            lower = mid;
        } else {
            upper = mid;
        }
    }
    curve((lower + upper) * 0.5, 0., 1.)
}

// Compose Color.lerp uses Oklab for the tween and the three mesh tint derivations.
// Values enter/leave as display sRGB, matching the packaged profile color format.
fn oklab(rgb: u32) -> [f32; 3] {
    let linear = |shift| {
        let x = ((rgb >> shift) & 255_u32) as f32 / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (linear(16), linear(8), linear(0));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn mix_oklab(from: u32, to: u32, t: f32) -> u32 {
    if t <= 0. {
        return from;
    }
    if t >= 1. {
        return to;
    }
    let f = oklab(from);
    let g = oklab(to);
    let [l, a, b] = std::array::from_fn(|i| f[i] + (g[i] - f[i]) * t);
    let l3 = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m3 = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s3 = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let srgb = |x: f32| {
        let x = x.clamp(0., 1.);
        let y = if x <= 0.003_130_8 {
            x * 12.92
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        };
        (y * 255.).round() as u32
    };
    (srgb(4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3) << 16)
        | (srgb(-1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3) << 8)
        | srgb(-0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3)
}

type Key = (u32, u16);
type Cached = Option<Arc<RenderImage>>;
thread_local! {
    static MESH: RefCell<VecDeque<(Key,Cached)>> = const { RefCell::new(VecDeque::new()) };
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) fn any_mesh_ready() -> bool {
    MESH.with_borrow(|entries| entries.iter().any(|(_, image)| image.is_some()))
}

fn cached_mesh(key: Key, cx: &mut App) -> Cached {
    let previous = MESH.with_borrow_mut(|entries| {
        if let Some(index) = entries.iter().position(|(k, _)| *k == key) {
            let item = entries.remove(index).unwrap();
            let result = item.1.clone();
            entries.push_front(item);
            return Some(result);
        }
        if entries.len() >= 8 {
            if let Some(index) = entries.iter().rposition(|(_, image)| image.is_some()) {
                if let Some((_, Some(image))) = entries.remove(index) {
                    cx.drop_image(image, None)
                }
            } else {
                return Some(None);
            }
        }
        entries.push_front((key, None));
        None
    });
    if let Some(previous) = previous {
        return previous;
    }
    let worker = cx.background_executor().spawn(async move { raster_mesh(key) });
    cx.spawn(async move |cx| {
        let image = worker.await;
        cx.update(|cx| {
            MESH.with_borrow_mut(|entries| {
                if let Some((_, result)) = entries.iter_mut().find(|(k, _)| *k == key) {
                    *result = Some(image)
                }
            });
            cx.refresh_windows();
        });
    })
    .detach();
    None
}

fn raster_mesh((tint, ratio): Key) -> Arc<RenderImage> {
    let aspect = f32::from(ratio) / 128.;
    let (wi, hi) = if aspect >= 1. {
        (256, (256. / aspect).round() as u32)
    } else {
        ((256. * aspect).round() as u32, 256)
    };
    let w = wi as f32;
    let h = hi as f32;
    let scale = w.max(h);
    let color = Rgba::from_rgb_u32(tint);
    let primary = Rgba::from_rgb_u32(mix_oklab(0, tint, 0.58));
    let secondary = Rgba::from_rgb_u32(mix_oklab(tint, 0xe0e0e0, 0.32));
    let tertiary = Rgba::from_rgb_u32(mix_oklab(tint, 0xefb8c8, 0.28));
    let stops1 = [(0., 0.46), (0.38, 0.2), (0.72, 0.05), (1., 0.)];
    let stops2 = [(0., 0.24), (0.44, 0.09), (0.78, 0.02), (1., 0.)];
    let stops3 = [(0., 0.16), (0.5, 0.05), (1., 0.)];
    let stops4 = [(0., 0.08), (0.52, 0.03), (1., 0.)];
    let gradients = [
        (-0.08, -0.02, 0.7, primary, stops1.as_slice()),
        (0.16, 0.18, 0.46, color, stops2.as_slice()),
        (0.9, 0.12, 0.36, secondary, stops3.as_slice()),
        (0.28, 0.4, 0.28, tertiary, stops4.as_slice()),
    ];
    let image = image::RgbaImage::from_fn(wi, hi, |x, y| {
        let mut bgr = [0., 0., 0.];
        for (u, v, r, c, stops) in gradients {
            let d = (x as f32 + 0.5 - u * w).hypot(y as f32 + 0.5 - v * h) / (r * scale);
            let alpha = stops.windows(2).find(|s| d <= s[1].0).map_or(0., |s| {
                let t = (d - s[0].0) / (s[1].0 - s[0].0);
                s[0].1 + (s[1].1 - s[0].1) * t
            });
            for (p, value) in bgr.iter_mut().zip([c.b, c.g, c.r]) {
                *p = f32::from(value) * alpha + *p * (1. - alpha);
            }
        }
        image::Rgba([
            bgr[0].round() as u8,
            bgr[1].round() as u8,
            bgr[2].round() as u8,
            255,
        ])
    });
    Arc::new(RenderImage::new([image::Frame::new(image)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_mesh_motion_retargets_without_jumps_and_honors_reduced_motion() {
        let start = Instant::now();
        let purple = 0xa459d1;
        let green = 0x41c79f;
        let mut mesh = MeshMotion::new(purple, start);
        assert_eq!(mesh.advance(purple, start, false), (purple, false));
        assert_eq!(mesh.advance(green, start, false), (purple, true));
        let mid = start + Duration::from_millis(256);
        let (mixed, active) = mesh.sample(mid);
        assert!(active && mixed != purple && mixed != green);
        assert_eq!(mesh.sample(start + MESH_DURATION), (green, false));
        assert_eq!(mesh.advance(purple, mid, false), (mixed, true));
        assert_eq!(mesh.sample(mid + MESH_DURATION), (purple, false));
        assert_eq!(mesh.advance(green, mid, true), (green, false));
        assert_eq!(mesh.sample(mid), (green, false));
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod fixture {
    use super::*;
    use gpui::{HeadlessAppContext, WindowHandle, point, size};
    use std::{path::PathBuf, sync::Arc};

    fn move_pointer(app: &mut HeadlessAppContext, win: WindowHandle<Player>, x: f32, y: f32) {
        app.update_window(win.into(), |_, w, cx| {
            w.draw(cx).clear(cx);
            w.simulate_mouse_move(point(px(x), px(y)), cx);
        })
        .unwrap();
        app.run_until_parked();
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
    }

    fn capture(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
        path: &std::path::Path,
        expected: impl Fn([u8; 4]) -> bool,
    ) {
        let started = Instant::now();
        loop {
            app.run_until_parked();
            app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            let frame = app.capture_screenshot(win.into()).unwrap();
            assert_eq!(frame.dimensions(), (1024, 576));
            let rgb = frame.get_pixel(140, 96).0;
            if expected(rgb) {
                frame.save(path).unwrap();
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(8),
                "profile mesh phase missing: {rgb:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    #[ignore = "requires Linux offscreen GPU renderer; run tools/verify-desktop.sh"]
    fn real_desktop_profile_mesh_hover_cadence() {
        let dir = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        assert_eq!(
            std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
            Some(dir.join("config"))
        );
        assert_eq!(
            std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from),
            Some(dir.join("cache"))
        );
        let isolated = dir.join("profile-mesh-local");
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), move |w, cx| {
                cx.new(|cx| {
                    let mut player = Player::new(w, cx);
                    player.start_host(move || Host::configured(&isolated, "", ""), cx);
                    player
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.);
        move_pointer(&mut app, win, 950., 460.);
        let first = NuvioProfile {
            profile_index: 1,
            name: "fixture".into(),
            avatar_color_hex: "#A459D1".into(),
            ..Default::default()
        };
        let second = NuvioProfile {
            profile_index: 2,
            name: "Second guest".into(),
            avatar_color_hex: "#41C79F".into(),
            ..Default::default()
        };
        let start = Instant::now();
        loop {
            app.run_until_parked();
            let ready = app
                .update_window(win.into(), |view, _, cx| {
                    view.downcast::<Player>().ok().unwrap().update(cx, |v, cx| {
                        let Some(a) = v.desktop.as_mut().filter(|a| a.data.is_some() && !a.loading) else {
                            return false;
                        };
                        a.navigate(
                            Page::Profiles(ProfileState {
                                profiles: vec![first.clone(), second.clone()],
                                active_profile: Some(first.clone()),
                                active_profile_index: 1,
                                is_loaded: true,
                                ..Default::default()
                            }),
                            false,
                        );
                        cx.notify();
                        true
                    })
                })
                .unwrap();
            if ready {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "local profile host not ready"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let purple = |p: [u8; 4]| p[2] > p[1] + 20 && p[0] > 35;
        let green = |p: [u8; 4]| p[1] > p[0] + 24 && p[2] > p[0] + 18;
        capture(&mut app, win, &dir.join("native-profiles-hover-idle.png"), purple);
        move_pointer(&mut app, win, 598., 303.);
        app.advance_clock(Duration::from_millis(256));
        capture(&mut app, win, &dir.join("native-profiles-hover-256ms.png"), |p| {
            !purple(p) && !green(p) && p[1] > 35
        });
        app.advance_clock(Duration::from_millis(300));
        capture(&mut app, win, &dir.join("native-profiles-hover-end.png"), green);
        app.update_window(win.into(), |view, _, cx| {
            let view = view.downcast::<Player>().ok().unwrap();
            let a = view.read(cx).desktop.as_ref().unwrap();
            assert_eq!(a.profile_hover, Some(2));
            assert!(matches!(&a.page, Page::Profiles(info) if info.active_profile_index == 1));
        })
        .unwrap();
        move_pointer(&mut app, win, 950., 460.);
        app.advance_clock(Duration::from_millis(560));
        capture(
            &mut app,
            win,
            &dir.join("native-profiles-hover-return.png"),
            purple,
        );
        app.update(|cx| cx.set_reduce_motion(true));
        move_pointer(&mut app, win, 598., 303.);
        capture(
            &mut app,
            win,
            &dir.join("native-profiles-hover-reduced.png"),
            green,
        );
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
#[path = "profile_picker_responsive.rs"]
mod responsive_fixture;

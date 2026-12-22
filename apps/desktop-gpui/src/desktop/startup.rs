//! Post-intro launch wait, prior to resolving the isolated local/account host.
use super::{
    Desktop, Player, shell,
    view::{button, col},
};
use gpui::{
    Context, Div, LineCap, ObjectFit, PathBuilder, PathStyle, StrokeOptions, canvas, div, img, point,
    prelude::*, px, rgb,
};
use std::time::{Duration, Instant};

const INDICATOR_OFFSET: f32 = 68.5;
const INDICATOR_RADIUS: f32 = 150. * 30. / 350.;
const INDICATOR_STROKE: f32 = 50. * 30. / 350.;
const CYCLE: Duration = Duration::from_secs(2);

fn arc_at(elapsed: Duration, reduced: bool) -> (f32, f32) {
    if reduced {
        return (-90., 72.);
    }
    let frame = 60. * (elapsed.as_secs_f32() % CYCLE.as_secs_f32()) / CYCLE.as_secs_f32();
    // AndroidX's cubic-bezier(0.333,0,0.667,1) is effectively smoothstep;
    // those x-control rounding errors contribute <0.1° over this range.
    let ease = |v: f32| {
        let v = v.clamp(0., 1.);
        v * v * (3. - 2. * v)
    };
    let start = 99. * ease((frame - 10.) / 50.);
    let end = 1. + 99. * ease(frame / 50.);
    (-90. + frame / 60. * 363. + start * 3.6, (end - start) * 3.6)
}

struct StartupClock {
    began: Instant,
}

pub(super) fn screen(a: &Desktop, cx: &Context<Player>) -> Div {
    let waiting = a.loading && a.notice.is_none();
    let ink = rgb(shell::colors(a).secondary.to_rgb_u32());
    let mark = img("wordmark.png")
        // The shipping Compose bitmap rounds fractional center bounds to the next pixel.
        // Match the measured 1× origin without reflowing the independent loading arc.
        .relative()
        .left(px(1.))
        .top(px(1.))
        .w(px(49. * 1085. / 344.))
        .h(px(49.))
        .object_fit(ObjectFit::Contain);
    if !waiting && a.notice.is_some() {
        // Preserve the actual error and retry contract rather than running a misleading spinner.
        return col()
            .size_full()
            .items_center()
            .justify_center()
            .child(mark)
            .child(button("retry", "Try again", cx, |v, cx| v.start_desktop(cx)));
    }
    div()
        .size_full()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .child(mark)
        .when(waiting, |screen| {
            screen.child(
                canvas(
                    |_, w, cx| {
                        let now = cx.background_executor().now();
                        let clock =
                            w.use_keyed_state("startup-wait-clock", cx, |_, _| StartupClock { began: now });
                        let reduced = cx.reduce_motion();
                        if !reduced {
                            w.request_animation_frame();
                        }
                        arc_at(now.saturating_duration_since(clock.read(cx).began), reduced)
                    },
                    move |bounds, (start, sweep), w, _| {
                        let center = bounds.center();
                        let c = point(center.x, center.y + px(INDICATOR_OFFSET));
                        let at = |angle: f32| {
                            let r = angle.to_radians();
                            point(
                                c.x + px(r.cos() * INDICATOR_RADIUS),
                                c.y + px(r.sin() * INDICATOR_RADIUS),
                            )
                        };
                        let mut path = PathBuilder::stroke(px(INDICATOR_STROKE)).with_style(
                            PathStyle::Stroke(StrokeOptions {
                                line_width: INDICATOR_STROKE,
                                line_cap: LineCap::Round,
                                ..Default::default()
                            }),
                        );
                        let radius = point(px(INDICATOR_RADIUS), px(INDICATOR_RADIUS));
                        path.move_to(at(start));
                        path.arc_to(radius, px(0.), sweep > 180., true, at(start + sweep));
                        if let Ok(path) = path.build() {
                            w.paint_path(path, ink);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn released_ring_rotates_with_a_two_second_period_and_respects_reduced_motion() {
        let early = arc_at(Duration::from_millis(128), false);
        let later = arc_at(Duration::from_millis(832), false);
        assert!(early.1 < 15. && later.1 > 40.);
        assert_ne!(early, later);
        let repeat = arc_at(CYCLE + Duration::from_millis(128), false);
        assert!((repeat.0 - early.0).abs() < 0.001 && (repeat.1 - early.1).abs() < 0.001);
        assert_eq!(
            arc_at(Duration::ZERO, true),
            arc_at(Duration::from_secs(500), true)
        );
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod fixture {
    use super::*;
    use crate::desktop::{Host, Page, Section};
    use gpui::{HeadlessAppContext, WindowHandle, size};
    use std::{
        path::PathBuf,
        sync::{Arc, mpsc},
    };

    #[test]
    #[ignore = "requires Linux offscreen renderer; use tools/verify-desktop.sh"]
    fn real_desktop_startup_wait_visual_phases_and_home_handoff() {
        let dir = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        assert_eq!(
            std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
            Some(dir.join("config"))
        );
        assert_eq!(
            std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from),
            Some(dir.join("cache"))
        );
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let capture = |app: &mut HeadlessAppContext, win: WindowHandle<Player>, stem: &str, width: u32| {
            app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            let frame = app.capture_screenshot(win.into()).unwrap();
            assert_eq!(frame.dimensions(), (width, 576));
            assert_eq!(frame.get_pixel(10, 10).0[..3], [13, 13, 13]);
            let has = |x0, x1, y0, y1| {
                (y0..y1).any(|y| {
                    (x0..x1).any(|x| {
                        let [r, g, b, _] = frame.get_pixel(x, y).0;
                        r > 38 && g > 38 && b > 38
                    })
                })
            };
            assert!(
                has(width / 2 - 77, width / 2 + 77, 263, 314),
                "wordmark did not paint"
            );
            assert!(
                has(width / 2 - 16, width / 2 + 16, 340, 374),
                "startup indicator did not paint"
            );
            frame.save(dir.join(format!("native-{stem}.png"))).unwrap();
        };
        for width in [1024_u32, 720] {
            let root = dir.join(format!("startup-visual-{width}"));
            std::fs::create_dir_all(&root).unwrap();
            let (send, receive) = mpsc::channel::<()>();
            let win = app
                .open_window(size(px(width as f32), px(576.)), move |w, cx| {
                    cx.new(|cx| {
                        let mut view = Player::new(w, cx);
                        view.start_host(
                            move || {
                                receive
                                    .recv_timeout(Duration::from_secs(12))
                                    .map_err(|e| e.to_string())?;
                                Host::configured(&root, "", "")
                            },
                            cx,
                        );
                        view
                    })
                })
                .unwrap();
            app.simulate_window_scale_factor_change(win.into(), 1.);
            app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            let show_start = app
                .update_window(win.into(), |entity, _, cx| {
                    let view = entity.downcast::<Player>().ok().unwrap();
                    view.read(cx)
                        .desktop
                        .as_ref()
                        .is_some_and(|a| matches!(a.page, Page::Starting) && a.loading)
                })
                .unwrap();
            assert!(show_start);
            app.advance_clock(Duration::from_millis(128));
            if width == 1024 {
                capture(&mut app, win, "startup-wait-128ms", width);
            }
            app.advance_clock(Duration::from_millis(704));
            if width == 1024 {
                capture(&mut app, win, "startup-wait-832ms", width);
            }
            app.advance_clock(Duration::from_millis(784));
            capture(
                &mut app,
                win,
                if width == 1024 {
                    "startup-wait"
                } else {
                    "startup-wait-narrow"
                },
                width,
            );
            if width == 720 {
                app.update(|cx| cx.set_reduce_motion(true));
                capture(&mut app, win, "startup-wait-reduced", width);
                app.update(|cx| cx.set_reduce_motion(false));
            }
            send.send(()).unwrap();
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                app.run_until_parked();
                let ready = app
                    .update_window(win.into(), |entity, _, cx| {
                        let view = entity.downcast::<Player>().ok().unwrap();
                        view.read(cx)
                            .desktop
                            .as_ref()
                            .is_some_and(|a| matches!(a.page, Page::Section(Section::Home)) && !a.loading)
                    })
                    .unwrap();
                if ready {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "resolved isolated local host did not reach Home"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

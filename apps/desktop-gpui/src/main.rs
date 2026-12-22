//! Native Nuvio desktop application. A media argument opens the standalone player.
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]
mod assets;
mod desktop;
mod hold_speed;
mod hud;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod hud_capture;
mod launch;
mod locale;
mod locale_format;
mod main_window_state;
mod player;
mod presentation;
mod render_metrics;
mod services;
mod ui_scale;

use gpui::{
    AnyWindowHandle, App, Bounds, Context, ExternalPaths, FocusHandle, KeyDownEvent, PathPromptOptions, Task,
    Window, WindowBounds, WindowKind, WindowOptions, prelude::*, px, size,
};
use player::{Command, Output};
use std::time::Instant;

fn main() -> std::process::ExitCode {
    let launch = match launch::parse(std::env::args_os().skip(1)) {
        Ok(launch::Launch::Help) => {
            #[cfg(all(target_os = "windows", not(debug_assertions), not(test)))]
            cli_console::prepare(cli_console::STD_OUTPUT_HANDLE);
            println!(
                "nuvio-gpui [FILE | HTTP(S) URL]\nnuvio-gpui --open-uri <NUVIO LINK>\nO open   Space pause   ←/→ seek   ↑/↓ volume   M mute   A audio   S subtitles   I info   P picture-in-picture   F11 fullscreen   Esc back"
            );
            return std::process::ExitCode::SUCCESS;
        }
        Ok(input) => input,
        Err(message) => {
            #[cfg(all(target_os = "windows", not(debug_assertions), not(test)))]
            cli_console::prepare(cli_console::STD_ERROR_HANDLE);
            eprintln!("{message}");
            return std::process::ExitCode::from(2);
        }
    };
    #[cfg(target_os = "linux")]
    {
        nuvio_player::mpv_ffi::init_linux_locale();
        if ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
            .iter()
            .all(|name| std::env::var_os(name).is_none_or(|v| v.is_empty()))
        {
            eprintln!("Nuvio needs an X11 or Wayland display.");
            return std::process::ExitCode::FAILURE;
        }
    }

    let failed = std::sync::Arc::new(StartupStatus::default());
    let opening_failed = failed.clone();
    let app = ui_scale::application().with_assets(assets::Assets);
    let (sender, mut events) = tokio::sync::watch::channel(None);
    app.on_open_urls(move |urls| {
        if let Some(link) = urls.iter().rev().take(32).find_map(|u| launch::app_link(u)) {
            sender.send_replace(Some(link));
        }
    });
    app.run(move |cx: &mut App| {
        let placement = if matches!(launch, launch::Launch::App(_)) {
            services::app_data_root()
                .ok()
                .map(|root| root.join("gpui-window-state.json"))
        } else {
            None
        };
        let opening = open_main_window(cx, launch, services::Host::open, placement);
        cx.spawn(async move |cx| {
            let Some(window) = finish_main_opening(opening.await, &opening_failed, cx) else {
                return;
            };
            while events.changed().await.is_ok() {
                let Some(link) = events.borrow_and_update().clone() else {
                    continue;
                };
                if window
                    .update(cx, |v, w, cx| {
                        w.activate_window();
                        v.receive_app_link(link, cx)
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.activate(true);
    });
    failed.exit_code()
}

// A Windows GUI-subsystem release must not create a console during ordinary
// desktop/media/deep-link startup. Explicit CLI help/errors can use the current
// redirected stream or attach to an *existing* parent console, never create one.
#[cfg(all(target_os = "windows", not(debug_assertions), not(test)))]
mod cli_console {
    type Handle = *mut core::ffi::c_void;
    const STD_INPUT_HANDLE: u32 = (-10_i32) as u32;
    pub const STD_OUTPUT_HANDLE: u32 = (-11_i32) as u32;
    pub const STD_ERROR_HANDLE: u32 = (-12_i32) as u32;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(kind: u32) -> Handle;
        fn SetStdHandle(kind: u32, handle: Handle) -> i32;
        fn AttachConsole(process_id: u32) -> i32;
    }

    fn valid(handle: Handle) -> bool {
        !handle.is_null() && handle as isize != -1
    }

    pub fn prepare(output: u32) {
        // Only called by the early CLI paths, before GPUI or application data.
        // A valid redirected destination already works: preserve it unchanged.
        // SAFETY: These Win32 calls take fixed standard-handle identifiers and
        // borrow the current process's handles, without closing or dereferencing them.
        unsafe {
            if valid(GetStdHandle(output)) {
                return;
            }
            let saved = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
                .map(|kind| (kind, GetStdHandle(kind)));
            if AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
                // AttachConsole may replace standard handles. Preserve inherited
                // redirections on the other streams; never close those handles.
                for (kind, handle) in saved {
                    if valid(handle) {
                        let _ = SetStdHandle(kind, handle);
                    }
                }
            }
        }
    }
}

#[derive(Default)]
struct StartupStatus(std::sync::atomic::AtomicBool);

impl StartupStatus {
    fn fail(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }

    fn exit_code(&self) -> std::process::ExitCode {
        if self.0.load(std::sync::atomic::Ordering::Acquire) {
            std::process::ExitCode::FAILURE
        } else {
            std::process::ExitCode::SUCCESS
        }
    }
}

fn finish_main_opening(
    opening: Result<gpui::WindowHandle<Player>, String>,
    status: &StartupStatus,
    cx: &mut gpui::AsyncApp,
) -> Option<gpui::WindowHandle<Player>> {
    match opening {
        Ok(window) => Some(window),
        Err(error) => {
            status.fail();
            eprintln!("Could not open Nuvio: {error}");
            cx.update(|cx| cx.quit());
            None
        }
    }
}

// Production and the native offscreen fixture take the same window and
// content path. Only the storage factory differs, never the default CLI.
fn open_main_window<F>(
    cx: &mut App,
    launch: launch::Launch,
    open_host: F,
    state_file: Option<std::path::PathBuf>,
) -> impl Future<Output = Result<gpui::WindowHandle<Player>, String>> + use<F>
where
    F: FnOnce() -> services::Result<services::Host> + Send + 'static,
{
    assets::load_fonts(cx);
    locale::initialize(cx);
    let saved = state_file
        .filter(|_| matches!(launch, launch::Launch::App(_)))
        .map(|path| main_window_state::WindowStore::for_app(path, cx));
    let (bounds, display_id, min_size) = saved.as_ref().map_or_else(
        || {
            (
                WindowBounds::centered(None, size(px(1024.), px(576.)), cx),
                None,
                size(px(420.), px(260.)),
            )
        },
        |saved| saved.options(cx),
    );
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(bounds),
            window_min_size: Some(min_size),
            display_id,
            app_id: Some("io.github.kernexshadow.NuvioGPUI".into()),
            ..Default::default()
        },
        move |window, cx| {
            window.set_window_title("Nuvio • GPUI");
            let player = cx.new(|cx| {
                let mut player = Player::new(window, cx);
                if let Some(saved) = saved {
                    saved.install(window, cx);
                }
                match launch {
                    launch::Launch::App(link) => {
                        player.pending_link = link;
                        player.start_host(open_host, cx);
                    }
                    launch::Launch::Media(media) => player.open(&media, cx),
                    launch::Launch::Help => unreachable!(),
                }
                player
            });
            // Between the app and the player the window changes scale before the next frame.
            window
                .observe(&player, cx, |player, window, cx| {
                    let shown = player.read(cx).shows_app();
                    ui_scale::follow(window, shown, cx);
                })
                .detach();
            let shown = player.read(cx).shows_app();
            ui_scale::follow(window, shown, cx);
            player
        },
    );
    async move { opening.await.map_err(|error| format!("{error:#}")) }
}

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Audio,
    Subtitles,
    Speed,
    Info,
    Chapters,
}

struct Player {
    pending_link: Option<nuvio_core::deep_link::AppDeepLink>,
    desktop: Option<desktop::Desktop>,
    focus: FocusHandle,
    commands: Option<player::Connection>,
    updates: Option<Task<()>>,
    output: Output,
    title: String,
    panel: Option<Panel>,
    main_window: AnyWindowHandle,
    pip: Option<AnyWindowHandle>,
    opening_pip: bool,
    closing_pip: bool,
    pip_open_task: Option<Task<()>>,
    pip_request: u64,
    pip_bounds: Option<Bounds<gpui::Pixels>>,
    fullscreen_before_player: Option<bool>,
    picker_open: bool,
    control_notice: Option<(&'static str, Instant)>,
    landing_notice: Option<&'static str>,
    last_input: Instant,
    scrub_ms: Option<i64>,
    volume_drag: Option<(f32, f32, f64)>,
    remaining: bool,
    pip_locked: bool,
    subtitle_language: Option<String>,
    local_sync: desktop::caption_sync::LocalSync,
    cloud_file_lease: Option<nuvio_engines::servers::relay::Lease>,
    restore_volume: f64,
    resize_mode: nuvio_core::ResizeMode,
    hold_speed: hold_speed::HoldSpeed,
    playback_dock: desktop::PlaybackDock,
    interface: services::settings::PlaybackInterface,
}

impl Player {
    /// The app is on screen, not the player, its error, or the place a floating video left.
    fn shows_app(&self) -> bool {
        self.desktop.is_some() && self.commands.is_none() && self.output.error.is_none()
    }

    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // When navigating away from a focused control, the new page must still receive
        // keyboard input even if it has no text field to focus automatically.
        cx.on_focus_lost(window, |v, window, cx| {
            v.cancel_hold_speed();
            if let Some(target) = window.focus_lost_restore_target(cx) {
                target.focus(window, cx)
            } else {
                v.focus.focus(window, cx)
            }
        })
        .detach();
        cx.on_app_quit(|view, _| {
            if let Some(desktop) = view.desktop.as_mut() {
                desktop.library_events.reset();
            }
            view.record_snapshot(true);
            view.reset_party();
            view.commands = None;
            let updates = view.updates.take();
            let writers = view.finish_writes();
            let discord = view.finish_discord_presence();
            async move {
                if let Some(discord) = discord {
                    let _ = discord.await;
                }
                if let Some(task) = updates {
                    task.await;
                }
                for writer in writers {
                    writer.await;
                }
            }
        })
        .detach();
        cx.observe_window_activation(window, |v, window, cx| {
            if !window.is_window_active() {
                v.cancel_hold_speed();
                v.end_home_preview(cx);
            }
            cx.notify();
        })
        .detach();
        let main = window.window_handle();
        let weak = cx.weak_entity();
        cx.on_window_closed(move |cx, id| {
            if id == main.window_id() {
                cx.quit();
            } else {
                let _ = weak.update(cx, |this, cx| {
                    if this.pip.is_some_and(|pip| pip.window_id() == id) {
                        this.pip = None;
                        this.closing_pip = false;
                        this.pip_locked = false;
                        this.interact(cx);
                        let focus = this.focus.clone();
                        // Move focus back after the departing window's removal is processed.
                        cx.defer(move |cx| {
                            let _ = main.update(cx, |_, window, cx| {
                                window.activate_window();
                                focus.focus(window, cx);
                            });
                        });
                    }
                });
            }
        })
        .detach();
        Self {
            pending_link: None,
            desktop: None,
            focus,
            commands: None,
            updates: None,
            output: Output::default(),
            title: String::new(),
            panel: None,
            main_window: main,
            pip: None,
            opening_pip: false,
            closing_pip: false,
            pip_open_task: None,
            pip_request: 0,
            pip_bounds: None,
            fullscreen_before_player: None,
            picker_open: false,
            landing_notice: None,
            control_notice: None,
            last_input: Instant::now(),
            scrub_ms: None,
            volume_drag: None,
            remaining: false,
            pip_locked: false,
            subtitle_language: None,
            local_sync: Default::default(),
            cloud_file_lease: None,
            restore_volume: 1.0,
            resize_mode: nuvio_core::ResizeMode::Fit,
            hold_speed: Default::default(),
            playback_dock: desktop::PlaybackDock::new(cx),
            interface: Default::default(),
        }
    }

    fn interact(&mut self, cx: &mut Context<Self>) {
        self.last_input = Instant::now();
        cx.notify();
    }

    fn replace(&mut self, next: Output, cx: &mut Context<Self>) {
        if let Some(old) = self.output.frame.take()
            && next.frame.as_ref().is_none_or(|image| image.id != old.id)
        {
            cx.drop_image(old, None);
        }
        self.output = next;
        if self.output.error.is_some() || !self.output.playback.is_playing() || self.party_room_active() {
            self.cancel_hold_speed();
        }
        self.local_sync_readback(self.output.caption_result);
        if self.output.error.is_some() {
            self.cloud_file_lease = None;
        }
        if self.output.error.is_some() && (self.pip.is_some() || self.opening_pip) {
            self.close_pip(cx);
        }
        self.record_snapshot(false);
        self.observe_auto_stream(cx);
        self.party_snapshot();
        self.update_auto_next(cx);
        self.discover_playback_subtitles(cx);
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.cancel_hold_speed();
        self.hold_speed = Default::default();
        self.interface = Default::default();
        self.normal_player_departure();
        self.record_snapshot(true);
        self.clear_auto_stream();
        self.clear_party_media();
        self.reset_auto_next();
        self.reset_playback_subtitles();
        self.local_sync.cancel();
        self.local_sync.media = None;
        self.clear_playback_panel();
        self.commands = None;
        self.cloud_file_lease = None;
        self.landing_notice = None;
        self.control_notice = None;
        self.updates = None;
        self.panel = None;
        self.scrub_ms = None;
        self.volume_drag = None;
        self.remaining = false;
        self.pip_locked = false;
        self.subtitle_language = None;
        self.resize_mode = nuvio_core::ResizeMode::Fit;
        self.replace(Output::default(), cx);
        self.close_pip(cx);
    }

    fn open(&mut self, input: &str, cx: &mut Context<Self>) {
        match player::source(input) {
            Ok((source_url, title)) => self.open_using_current_profile(
                nuvio_core::PlayerInitConfig {
                    source_url,
                    decoder_priority: nuvio_core::DecoderPriority::Auto,
                    ..Default::default()
                },
                title,
                cx,
            ),
            Err(error) => {
                self.stop(cx);
                self.output.error = Some(error);
                cx.notify()
            }
        }
    }

    fn open_config(&mut self, cfg: nuvio_core::PlayerInitConfig, title: String, cx: &mut Context<Self>) {
        self.open_config_internal(cfg, title, None, cx)
    }

    fn open_config_with_tracks(
        &mut self,
        cfg: nuvio_core::PlayerInitConfig,
        title: String,
        tracks: player::TrackPreferences,
        resize_mode: nuvio_core::ResizeMode,
        cx: &mut Context<Self>,
    ) {
        self.open_config_internal(cfg, title, Some(tracks), cx);
        if self.commands.is_some() {
            self.resize_mode = resize_mode.supported_on_desktop();
        }
    }

    fn open_config_internal(
        &mut self,
        cfg: nuvio_core::PlayerInitConfig,
        title: String,
        tracks: Option<player::TrackPreferences>,
        cx: &mut Context<Self>,
    ) {
        self.end_home_preview(cx);
        self.stop(cx);
        self.title = title;
        let sync_media = desktop::caption_sync::eligible(&cfg);
        let started = match tracks {
            Some(tracks) => player::open_config_with_tracks(cfg, Some(tracks)),
            None => player::open_config(cfg),
        };
        match started {
            Ok((commands, mut updates)) => {
                self.commands = Some(commands);
                self.local_sync.media = sync_media;
                self.interact(cx);
                self.updates = Some(cx.spawn(async move |this, cx| {
                    while updates.changed().await.is_ok() {
                        let output = updates.borrow_and_update().clone();
                        if this.update(cx, |view, cx| view.replace(output, cx)).is_err() {
                            break;
                        }
                    }
                }));
            }
            Err(error) => self.output.error = Some(error),
        }
    }

    fn pick(&mut self, cx: &mut Context<Self>) {
        if self.picker_open {
            return;
        }
        self.picker_open = true;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open video".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = selection.await;
            let _ = this.update(cx, |view, cx| {
                view.picker_open = false;
                match result {
                    Ok(Ok(Some(paths))) if !paths.is_empty() => {
                        view.open(paths[0].to_str().unwrap_or_default(), cx);
                    }
                    Ok(Ok(_)) => {}
                    _ if view.commands.is_none() => {
                        view.landing_notice = Some("File picker unavailable. Drop a video here instead.");
                        cx.notify();
                    }
                    _ => {}
                }
            });
        })
        .detach();
    }

    fn drop_files(&mut self, paths: &ExternalPaths, _: &mut Window, cx: &mut Context<Self>) {
        if self.party_dock_open() {
            return;
        }
        if let Some(path) = paths.paths().first() {
            self.open(path.to_str().unwrap_or_default(), cx);
        }
    }

    fn send(&mut self, command: Command) {
        if matches!(
            command,
            Command::Speed(_)
                | Command::StepSpeed(_)
                | Command::Toggle
                | Command::SetPaused(true)
                | Command::SeekBy(_)
                | Command::SeekTo(_)
        ) {
            self.cancel_hold_speed();
        }
        if matches!(
            command,
            Command::Subtitle(_)
                | Command::SubtitleDelayBy(_)
                | Command::ResetSubtitleDelay
                | Command::ApplySubtitleCue(_, _)
                | Command::ToggleSubtitleVisibility
        ) {
            self.local_sync.cancel();
        }
        if self.party_dispatch(command) {
            return;
        }
        if let Some(commands) = &self.commands
            && let Err(reason) = commands.try_send(command)
        {
            self.control_notice = Some((reason, Instant::now()));
        }
    }

    fn mute(&mut self) {
        let volume = self.output.playback.volume_level;
        if volume > 0. {
            self.restore_volume = volume;
            self.send(Command::Volume(0.));
        } else {
            self.send(Command::Volume(self.restore_volume));
        }
    }

    fn toggle_panel(&mut self, panel: Panel) {
        self.cancel_hold_speed();
        self.panel = (self.panel != Some(panel)).then_some(panel);
        self.subtitle_language = None;
    }

    fn embedded_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pip.is_some() || self.opening_pip {
            self.control_notice = Some(("Return to the main player to change fullscreen.", Instant::now()));
            cx.notify();
            return;
        }
        if self.desktop.is_some() && self.commands.is_some() {
            self.fullscreen_before_player
                .get_or_insert_with(|| window.is_fullscreen());
        }
        window.toggle_fullscreen();
    }

    fn restore_player_fullscreen(&mut self, cx: &mut Context<Self>) {
        let Some(fullscreen) = self.fullscreen_before_player.take() else {
            return;
        };
        let main = self.main_window;
        cx.defer(move |cx| {
            let _ = main.update(cx, |_, window, _| {
                if window.is_fullscreen() != fullscreen {
                    window.toggle_fullscreen();
                }
            });
        });
    }

    fn remember_pip_bounds(&mut self, window: &Window) {
        if self
            .pip
            .is_some_and(|handle| handle.window_id() == window.window_handle().window_id())
        {
            self.pip_bounds = Some(window.window_bounds().get_bounds());
        }
    }

    fn close_pip(&mut self, cx: &mut Context<Self>) {
        self.pip_request = self.pip_request.wrapping_add(1);
        self.opening_pip = false;
        // GPUI cancels a window request when its pending Task is dropped. A
        // queued request should never flash a window for a superseded player.
        self.pip_open_task = None;
        if let Some(pip) = self.pip
            && !self.closing_pip
        {
            self.closing_pip = true;
            let weak = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = pip.update(cx, |_, window, cx| {
                    let _ = weak.update(cx, |v, _| v.remember_pip_bounds(window));
                    window.remove_window();
                });
            });
        }
    }

    // Both windows refer to the same entity and only one paints the video.
    // Opening and closing PiP never reloads a file or starts a second decoder.
    fn toggle_pip(&mut self, parent: &mut Window, cx: &mut Context<Self>) {
        self.reset_playback_dock();
        self.cancel_hold_speed();
        if self.pip.is_some() {
            self.close_pip(cx);
            return;
        }
        if self.opening_pip || self.commands.is_none() || self.output.error.is_some() {
            return;
        }
        self.opening_pip = true;
        self.pip_request = self.pip_request.wrapping_add(1);
        let request = self.pip_request;
        let entity = cx.entity();
        let display = self
            .pip_bounds
            .and_then(|bounds| {
                cx.displays()
                    .into_iter()
                    .find(|display| display.bounds().contains(&bounds.center()))
            })
            .or_else(|| parent.display(cx));
        let display_id = display.as_ref().map(|d| d.id());
        let aspect = self
            .output
            .frame
            .as_ref()
            .map(|frame| {
                let extent = frame.size(0);
                extent.width.0 as f32 / extent.height.0.max(1) as f32
            })
            .filter(|ratio| ratio.is_finite() && *ratio > 0.)
            .unwrap_or(16. / 9.);
        let preferred = size(px(480.), px((480. / aspect).clamp(180., 720.)));
        let bounds = display.map_or_else(
            || Bounds::centered(display_id, preferred, cx),
            |d| pip_placement(d.visible_bounds(), self.pip_bounds, preferred),
        );
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(320.), px(180.))),
                kind: WindowKind::Floating,
                display_id,
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Nuvio • Floating video (not always on top)".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                entity.update(cx, |view, cx| {
                    if view.pip_request != request || view.commands.is_none() || view.output.error.is_some() {
                        window.remove_window();
                        return;
                    }
                    view.opening_pip = false;
                    view.pip = Some(window.window_handle());
                    view.closing_pip = false;
                    view.panel = None;
                    view.scrub_ms = None;
                    view.volume_drag = None;
                    view.focus.focus(window, cx);
                    view.interact(cx);
                });
                let weak = entity.downgrade();
                window.on_window_should_close(cx, move |window, cx| {
                    let _ = weak.update(cx, |view, _| view.remember_pip_bounds(window));
                    true
                });
                entity
            },
        );
        self.pip_open_task = Some(cx.spawn(async move |this, cx| {
            let result = opening.await;
            let _ = this.update(cx, |view, cx| {
                if view.pip_request == request {
                    view.opening_pip = false;
                    view.pip_open_task = None;
                    if result.is_err() {
                        view.control_notice =
                            Some(("Floating video is unavailable on this desktop.", Instant::now()));
                        cx.notify();
                    }
                }
            });
        }));
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.party_dock_key(event, window, cx) {
            return;
        }
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;
        let mac_fullscreen =
            cfg!(target_os = "macos") && key == "f" && mods.control && mods.platform && !mods.alt;
        if mods.control || mods.platform || mods.alt {
            if mac_fullscreen && !event.is_held && !self.pip_locked {
                self.embedded_fullscreen(window, cx);
            }
            return;
        }
        if event.is_held && !matches!(key, "left" | "right" | "up" | "down" | "g" | "h") {
            return;
        }
        self.interact(cx);
        match key {
            "escape" if self.pip_locked => self.pip_locked = false,
            _ if self.pip_locked => {}
            "escape" if self.still_watching_open() => self.exit_still_watching(cx),
            // Let Tab and Enter reach the two guard actions, not the player shortcuts.
            _ if self.still_watching_open() => {}
            "escape" if self.cancel_active_auto_next() => {}
            "escape" if self.playback_panel_open() => self.clear_playback_panel(),
            // Tabs/Enter must reach GPUI's focusable drawer controls, not transport shortcuts.
            _ if self.playback_panel_open() => {}
            "escape" if self.panel.is_some() => self.panel = None,
            "escape" if self.pip.is_some() || self.opening_pip => self.close_pip(cx),
            "escape" if window.is_fullscreen() => self.embedded_fullscreen(window, cx),
            "escape" if self.commands.is_some() || self.output.error.is_some() => self.dismiss_player(cx),
            "escape" => window.remove_window(),
            "o" if self.desktop.is_none() => self.pick(cx),
            "f11" | "f" => self.embedded_fullscreen(window, cx),
            _ if self.commands.is_none() || self.output.error.is_some() => {}
            "`" => self.toggle_panel(Panel::Speed),
            "up" | "down" if self.panel == Some(Panel::Audio) => self.send(Command::StepAudio(key == "down")),
            "up" | "down" if self.panel == Some(Panel::Speed) => self.send(Command::StepSpeed(key == "down")),
            // Modal arrow presses must not change playback position or volume.
            "up" | "down" | "left" | "right" if self.panel.is_some() => {}
            "b" => self.send(Command::StepAudio(true)),
            "v" => self.send(Command::ToggleSubtitleVisibility),
            "g" | "h" => self.send(Command::SubtitleDelayBy(if key == "g" { -100 } else { 100 })),
            "space" => self.send(Command::Toggle),
            "left" => self.send(Command::SeekBy(-10_000)),
            "right" => self.send(Command::SeekBy(10_000)),
            "up" => self.send(Command::AdjustVolume(10.)),
            "down" => self.send(Command::AdjustVolume(-10.)),
            "m" => self.mute(),
            "s" => self.toggle_panel(Panel::Subtitles),
            "a" => self.toggle_panel(Panel::Audio),
            "c" if self.has_playback_chapters() => self.toggle_panel(Panel::Chapters),
            "p" => self.toggle_pip(window, cx),
            "i" => self.toggle_panel(Panel::Info),
            _ => {}
        }
    }
}

fn pip_placement(
    display: Bounds<gpui::Pixels>,
    remembered: Option<Bounds<gpui::Pixels>>,
    preferred: gpui::Size<gpui::Pixels>,
) -> Bounds<gpui::Pixels> {
    let desired = remembered.map_or(preferred, |bounds| bounds.size);
    let extent = size(
        desired.width.max(px(320.)).min(display.size.width),
        desired.height.max(px(180.)).min(display.size.height),
    );
    let right = display.origin.x + display.size.width - extent.width;
    let bottom = display.origin.y + display.size.height - extent.height;
    let origin = remembered.map_or(gpui::point(right - px(24.), bottom - px(24.)), |bounds| {
        bounds.origin
    });
    Bounds::new(
        gpui::point(
            origin.x.clamp(display.origin.x, right),
            origin.y.clamp(display.origin.y, bottom),
        ),
        extent,
    )
}

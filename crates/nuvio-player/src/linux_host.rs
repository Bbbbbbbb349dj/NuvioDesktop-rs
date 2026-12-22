//! Native GTK player. A GTK overlay on the existing toplevel keeps the video and
//! independent, transparent WebKit HUD in the same compositor on X11 and Wayland.
//! Only the token and Send/Sync data cross threads. No XID or secondary GTK loop.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use gtk::{
    gdk,
    glib::{self, Propagation, translate::ToGlibPtr},
    prelude::*,
};
use javascriptcore::ValueExt as _;
use nuvio_core::player::events;
use nuvio_core::{
    MpvTrack, PlayerError, PlayerEvent, PlayerInitConfig, PlayerPlaybackSnapshot, ResizeMode,
    SubtitleAppearance, SubtitleStyle,
};
use nuvio_platform::{linux_window, mpris};
use webkit2gtk::{
    NavigationPolicyDecision, NavigationPolicyDecisionExt, PolicyDecisionExt, PolicyDecisionType,
    URIRequestExt, UserContentManager, UserContentManagerExt, WebContext, WebView, WebViewExt,
};

use crate::backend::{NativeHostHandle, PlayerBackend, PlayerEventCallback};
use crate::controls::{
    FOCUS_PLAYER_ROOT_SCRIPT, PlayerUpdate, RESIZE_ENDED_SCRIPT, VIEWPORT_CHANGED_SCRIPT,
    player_controls_script,
};
use crate::mpv_ffi::{self, MpvEvent};
use crate::mpv_session::{MpvOptionsProfile, MpvSession};
use crate::subtitle_selection::tracks_signature;
use crate::web_message::{WebMessage, WebMessageRoute};

const CREATE_TIMEOUT: Duration = Duration::from_secs(20);
const HUD_TIMEOUT: Duration = Duration::from_secs(12);
const UI_TIMEOUT: Duration = Duration::from_secs(2);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(3);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static VIEWS: RefCell<BTreeMap<u64, Rc<View>>> = const { RefCell::new(BTreeMap::new()) };
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn view(id: u64) -> Option<Rc<View>> {
    VIEWS.with_borrow(|views| views.get(&id).cloned())
}

/// The session ID, not a pointer, crosses the main-context boundary. An old callback
/// can never affect a replacement player, even if the same window is reused.
fn dispatch(task: impl FnOnce() + Send + 'static) {
    if gtk::is_initialized_main_thread() {
        task();
    } else {
        glib::MainContext::default().spawn(async move { task() });
    }
}

type TrackOverrides = (Option<Vec<MpvTrack>>, Option<Vec<MpvTrack>>);

/// One dispatch OR one WebKit evaluation in flight. GTK accepting a script is
/// not the same thing as WebKit executing it. While the web process is busy
/// resizing, replace obsolete snapshots instead of building up an IPC queue.
#[derive(Default)]
struct HudMailbox {
    generation: u64,
    busy: bool,
    controls: Option<Arc<str>>,
    controls_dirty: bool,
    playback: Option<String>,
}

struct HudBatch {
    controls: Option<Arc<str>>,
    playback: Option<String>,
}

impl HudBatch {
    fn script(self) -> String {
        match (self.controls, self.playback) {
            (Some(json), Some(playback)) => format!("{};{}", player_controls_script(&json), playback),
            (Some(json), None) => player_controls_script(&json),
            (None, playback) => playback.unwrap_or_default(),
        }
    }
}

impl HudMailbox {
    fn set_controls(&mut self, controls: Arc<str>) {
        self.controls = Some(controls);
        self.controls_dirty = true;
    }

    fn reload(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.busy = false;
        self.controls_dirty = self.controls.is_some();
        self.playback = None;
        self.generation
    }

    fn schedule(&mut self) -> Option<u64> {
        if self.busy || (!self.controls_dirty && self.playback.is_none()) {
            return None;
        }
        self.busy = true;
        Some(self.generation)
    }

    fn take(&mut self, generation: u64) -> Option<HudBatch> {
        if self.generation != generation || !self.busy {
            return None;
        }
        let controls = if std::mem::take(&mut self.controls_dirty) {
            self.controls.clone()
        } else {
            None
        };
        Some(HudBatch {
            controls,
            playback: self.playback.take(),
        })
    }

    fn finish(&mut self, generation: u64) {
        if self.generation == generation {
            self.busy = false;
        }
    }
}

struct Shared {
    id: u64,
    session: Arc<MpvSession>,
    on_event: PlayerEventCallback,
    shutting_down: AtomicBool,
    controls_ready: AtomicBool,
    sync_requested: AtomicBool,
    mailbox: Mutex<HudMailbox>,
    track_overrides: Mutex<TrackOverrides>,
    // Avoid synchronous libmpv calls from GTK's OpenGL render thread.
    video_size: Mutex<(i32, i32)>,
    pending_resize_mode: Mutex<Option<ResizeMode>>,
    input: mpsc::SyncSender<WebMessage>,
    mpris: Mutex<Option<mpris::Player>>,
}

impl Shared {
    fn post_ui_task(&self, task: impl FnOnce(&View) + Send + 'static) {
        let id = self.id;
        // Default-idle runs *below* GTK paint. A busy software renderer can
        // otherwise starve even the fullscreen state or a pause notification.
        glib::MainContext::default().spawn(async move {
            if let Some(view) = view(id)
                && !view.shared.shutting_down.load(Ordering::Acquire)
            {
                task(&view);
            }
        });
    }

    fn emit(&self, event: PlayerEvent) {
        if !self.shutting_down.load(Ordering::Acquire) {
            (self.on_event)(event);
        }
    }

    fn send(&self, message: WebMessage) {
        // Never block GTK on a decoder/network stall or allow an unbounded input queue.
        if self.input.try_send(message).is_ok() {
            self.session.wakeup();
        }
    }

    fn request_sync(&self) {
        self.sync_requested.store(true, Ordering::Release);
        self.session.wakeup();
    }

    fn update_hud(&self, update: impl FnOnce(&mut HudMailbox)) {
        let mut mailbox = lock(&self.mailbox);
        update(&mut mailbox);
        if self.controls_ready.load(Ordering::Acquire)
            && let Some(generation) = mailbox.schedule()
        {
            drop(mailbox);
            self.post_ui_task(move |view| view.flush_hud(generation));
        }
    }

    // Mirror the WebView2 bridge's local transport handling. The shell still sees
    // both normal and quiet changes (watch parties and scrobbling depend on this).
    fn handle_input(&self, message: WebMessage) {
        match message.route() {
            WebMessageRoute::SelectSubtitleTrack(id) => self.session.select_subtitle_track(id),
            WebMessageRoute::SetPlaybackState { should_play, .. } => {
                if should_play && self.session.is_ended() {
                    self.session.seek_to_ms(0);
                }
                self.session.set_paused(!should_play);
            }
            WebMessageRoute::Forward => {}
            _ => return,
        }
        self.emit(PlayerEvent::control(message.kind, message.value));
        self.sync_requested.store(true, Ordering::Release);
    }

    fn run(&self, input: mpsc::Receiver<WebMessage>) {
        let mut last_push: Option<Instant> = None;
        let mut last_state = None;
        let mut last_tracks = String::new();
        let mut dirty = true;
        while !self.shutting_down.load(Ordering::Acquire) {
            let Some(event) = self.session.wait_event(0.05) else {
                break;
            };
            if self.shutting_down.load(Ordering::Acquire) || matches!(event, MpvEvent::Shutdown) {
                break;
            }
            dirty |= !matches!(
                event,
                MpvEvent::None | MpvEvent::LogMessage { .. } | MpvEvent::CommandReply { .. }
            );
            if matches!(
                event,
                MpvEvent::VideoReconfig | MpvEvent::FileLoaded | MpvEvent::PlaybackRestart
            ) {
                let dimensions = self.session.video_size();
                *lock(&self.video_size) = dimensions;
            }
            let resize = lock(&self.pending_resize_mode).take();
            if let Some(mode) = resize {
                self.session.set_resize_mode(mode);
            }
            if let Some(event) = self.session.handle_event(&event) {
                self.emit(event);
            }
            for message in input.try_iter().take(32) {
                if self.shutting_down.load(Ordering::Acquire) {
                    return;
                }
                self.handle_input(message);
            }
            let since = last_push.map_or(Duration::MAX, |instant| instant.elapsed());
            // Seeking can wake us before the new position is available.
            // Publish the actual post-seek snapshot on mpv's restart event.
            if !self.sync_requested.swap(false, Ordering::AcqRel)
                && !matches!(event, MpvEvent::FileLoaded | MpvEvent::PlaybackRestart)
                && since < Duration::from_millis(if dirty { 60 } else { 250 })
            {
                continue;
            }
            self.session.sync_subtitle_track_override();
            let snapshot = self.session.snapshot();
            let state = (snapshot.paused, snapshot.loading, snapshot.ended);
            if last_state != Some(state) {
                last_state = Some(state);
                if let Some(player) = lock(&self.mpris).as_ref() {
                    player.set_playing(!state.0 && !state.2);
                }
                self.emit(PlayerEvent::PlaybackState {
                    paused: state.0,
                    loading: state.1,
                    ended: state.2,
                });
            }
            let tracks = tracks_signature(&snapshot.audio_tracks, &snapshot.subtitle_tracks);
            if tracks != last_tracks {
                last_tracks = tracks;
                self.emit(PlayerEvent::TracksChanged {
                    audio_tracks: snapshot.audio_tracks.clone(),
                    subtitle_tracks: snapshot.subtitle_tracks.clone(),
                });
            }
            if self.controls_ready.load(Ordering::Acquire) {
                let mut update = PlayerUpdate::from_snapshot(&snapshot);
                let (audio, subtitles) = lock(&self.track_overrides).clone();
                if let Some(tracks) = audio {
                    update.audio_tracks = tracks;
                }
                if let Some(tracks) = subtitles {
                    update.subtitle_tracks = tracks;
                }
                let script = update.to_script();
                self.update_hud(|mailbox| mailbox.playback = Some(script));
            }
            last_push = Some(Instant::now());
            dirty = false;
        }
    }
}

/// All GTK objects stay on the main thread. The shell remains mounted while
/// hidden, so its auth, navigation and playback event handlers stay alive.
struct View {
    shared: Arc<Shared>,
    root: isize,
    host: Cell<isize>,
    container: gtk::Box,
    shell: Vec<(gtk::Widget, bool)>,
    overlay: gtk::Overlay,
    // LXV-02: replaced when the overlay moves to another toplevel on native Wayland.
    hud: RefCell<WebView>,
    hud_url: String,
    viewport_pending: Cell<bool>,
    startup: RefCell<Startup>,
}

/// Startup is complete only when *both* independent, async surfaces are ready.
/// A missing script must never leave the shell hidden behind an uncontrollable video.
struct Startup {
    pending: Option<mpsc::Sender<Result<(), PlayerError>>>,
    video: bool,
}

impl Startup {
    fn complete(&mut self, controls: bool) {
        if self.video
            && controls
            && let Some(tx) = self.pending.take()
        {
            let _ = tx.send(Ok(()));
        }
    }

    fn fail(&mut self, reason: PlayerError) -> bool {
        if let Some(tx) = self.pending.take() {
            let _ = tx.send(Err(reason));
            return true;
        }
        false
    }
}

/// `GdkWaylandDisplay`, not XWayland (which reports `GdkX11Display`).
fn is_native_wayland(widget: &impl IsA<gtk::Widget>) -> bool {
    widget.as_ref().display().type_().name() == "GdkWaylandDisplay"
}

fn controls_origin(url: &str) -> bool {
    url.strip_prefix("http://127.0.0.1:")
        .and_then(|tail| tail.strip_suffix("/controls.html"))
        .and_then(|port| port.parse::<u16>().ok().filter(|n| n.to_string() == port))
        .is_some_and(|port| port > 0)
}

/// The HUD is a separate, ephemeral webview, not a Tauri app window. Do not
/// register its native bridge on a remote document, pop-up, or linked page.
fn create_hud(id: u64, url: &str) -> Result<WebView, PlayerError> {
    if !controls_origin(url) {
        return Err(PlayerError::WebView("expected loopback controls page".into()));
    }
    let manager = UserContentManager::new();
    manager.connect_script_message_received(Some("player"), move |manager, message| {
        if let Some(view) = view(id)
            && !view.shared.shutting_down.load(Ordering::Acquire)
            && view.hud().user_content_manager().as_ref() == Some(manager)
            && let Some(json) = message.js_value().and_then(|value| value.to_json(0))
            && let Some(message) = WebMessage::parse(&json)
        {
            view.handle_message(message);
        }
    });
    if !manager.register_script_message_handler("player") {
        return Err(PlayerError::WebView(
            "could not register WebKit player bridge".into(),
        ));
    }
    let hud = WebView::builder()
        .web_context(&WebContext::new_ephemeral())
        .user_content_manager(&manager)
        .build();
    hud.set_background_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));
    hud.set_hexpand(true);
    hud.set_vexpand(true);
    hud.set_halign(gtk::Align::Fill);
    hud.set_valign(gtk::Align::Fill);
    let previous = Cell::new((0, 0, 0));
    hud.connect_size_allocate(move |hud, allocation| {
        let size = (allocation.width(), allocation.height(), hud.scale_factor());
        if previous.replace(size) != size
            && let Some(view) = view(id)
        {
            view.refresh_viewport(true);
        }
    });
    // GTK may allocate a hidden widget before mapping it, or re-map a PiP
    // surface at exactly the same size without a new allocation.
    hud.connect_map(move |_| {
        if let Some(view) = view(id) {
            view.refresh_viewport(true);
        }
    });
    hud.set_can_focus(true);
    hud.connect_context_menu(|_, _, _, _| true);
    let allowed = url.to_owned();
    hud.connect_decide_policy(move |_, decision, kind| {
        if kind == PolicyDecisionType::Response {
            return false;
        }
        let target = decision
            .downcast_ref::<NavigationPolicyDecision>()
            .and_then(|nav| nav.navigation_action())
            .and_then(|action| action.request())
            .and_then(|request| request.uri());
        if kind == PolicyDecisionType::NavigationAction && target.as_deref() == Some(allowed.as_str()) {
            return false;
        }
        decision.ignore();
        true
    });
    // GTK delivers X11/Wayland thumb buttons as 8/9 rather than DOM back/forward.
    hud.connect_button_press_event(move |_, button| {
        let kind = match button.button() {
            8 => "seekBack",
            9 => "seekForward",
            _ => return Propagation::Proceed,
        };
        if let Some(view) = view(id) {
            view.shared.send(WebMessage {
                kind: kind.into(),
                value: 0.0,
            });
        }
        Propagation::Stop
    });
    hud.connect_key_press_event(move |_, key| {
        if key.keyval() == gdk::keys::constants::F11
            && let Some(view) = view(id)
        {
            view.shared.send(WebMessage {
                kind: events::TOGGLE_FULLSCREEN.into(),
                value: 0.,
            });
            return Propagation::Stop;
        }
        Propagation::Proceed
    });
    hud.connect_load_failed(move |hud, _, _, _| {
        if let Some(view) = view(id)
            && view.is_current_hud(hud)
        {
            view.hud_failed("could not load the local controls page");
        }
        // Never allow WebKit's error document to replace the trusted player.
        true
    });
    let retries = Cell::new(0);
    let page = url.to_owned();
    hud.connect_web_process_terminated(move |hud, reason| {
        let Some(view) = view(id).filter(|view| view.is_current_hud(hud)) else {
            return;
        };
        view.shared.controls_ready.store(false, Ordering::Release);
        log::warn!("WebKit player process terminated ({reason:?})");
        if retries.get() < 2 {
            retries.set(retries.get() + 1);
            view.load_hud(&page);
        } else {
            view.hud_failed("controls process terminated repeatedly");
        }
    });
    Ok(hud)
}

impl View {
    fn attach(
        shared: Arc<Shared>,
        root: isize,
        url: &str,
        ready: mpsc::Sender<Result<(), PlayerError>>,
    ) -> Result<(), PlayerError> {
        if shared.shutting_down.load(Ordering::Acquire) {
            return Err(PlayerError::Disposed);
        }
        let window =
            linux_window(root).ok_or_else(|| PlayerError::InvalidHost("GTK window unavailable".into()))?;
        let container = window
            .child()
            .and_then(|widget| widget.downcast::<gtk::Box>().ok())
            .ok_or_else(|| PlayerError::InvalidHost("missing shell GTK box".into()))?;
        if VIEWS.with_borrow(|views| views.values().any(|view| view.root == root)) {
            return Err(PlayerError::InvalidHost(
                "a player is already attached to this window".into(),
            ));
        }
        let id = shared.id;
        let hud = create_hud(id, url)?;
        let video = crate::linux_render::new(shared.session.clone(), move |result| {
            let Some(view) = view(id) else { return };
            let mut startup = view.startup.borrow_mut();
            if let Err(error) = result {
                startup.fail(error);
            } else {
                startup.video = true;
                startup.complete(view.shared.controls_ready.load(Ordering::Acquire));
            }
        })?;
        let overlay = gtk::Overlay::new();
        overlay.add(&video);
        overlay.add_overlay(&hud);
        overlay.set_hexpand(true);
        overlay.set_vexpand(true);
        let shell = container
            .children()
            .into_iter()
            .filter(|widget| widget.is_visible())
            .map(|widget| {
                let no_show = widget.is_no_show_all();
                (widget, no_show)
            })
            .collect();
        let view = Rc::new(Self {
            shared,
            root,
            host: Cell::new(root),
            container,
            shell,
            overlay,
            hud: RefCell::new(hud),
            hud_url: url.to_owned(),
            viewport_pending: Cell::new(false),
            startup: RefCell::new(Startup {
                pending: Some(ready),
                video: false,
            }),
        });
        VIEWS.with_borrow_mut(|views| views.insert(id, view.clone()));
        view.set_shell_visible(false);
        view.container.pack_start(&view.overlay, true, true, 0);
        view.overlay.show_all();
        view.load_hud(url);
        view.hud().grab_focus();
        Ok(())
    }

    /// A clone, so no `RefCell` borrow is held while GTK or WebKit run signal handlers.
    fn hud(&self) -> WebView {
        self.hud.borrow().clone()
    }

    fn is_current_hud(&self, hud: &WebView) -> bool {
        *self.hud.borrow() == *hud
    }

    /// LXV-02: on GNOME 46 native Wayland (WebKitGTK 2.52, GTK 3), a WebKit view moved into
    /// another toplevel paints only opaque black, also after an unrealize, so the transparent
    /// HUD covered the whole PiP (video included). A view created in that toplevel paints
    /// normally; the original also paints again once back in its own toplevel. Load a new
    /// HUD after each move on native Wayland; the mailbox replays the controls state on ready.
    fn replace_hud(&self) -> Result<(), PlayerError> {
        let hud = create_hud(self.shared.id, &self.hud_url)?;
        let old = self.hud.replace(hud.clone());
        old.stop_loading();
        self.overlay.remove(&old);
        self.overlay.add_overlay(&hud);
        hud.show();
        self.load_hud(&self.hud_url);
        Ok(())
    }

    fn load_hud(&self, url: &str) {
        let id = self.shared.id;
        self.shared.controls_ready.store(false, Ordering::Release);
        self.viewport_pending.set(false);
        let generation = lock(&self.shared.mailbox).reload();
        self.hud().load_uri(url);
        glib::timeout_add_local_once(HUD_TIMEOUT, move || {
            if let Some(view) = view(id)
                && lock(&view.shared.mailbox).generation == generation
                && !view.shared.controls_ready.load(Ordering::Acquire)
            {
                view.hud_failed("timed out waiting for the controls script");
            }
        });
    }

    fn hud_failed(&self, reason: &str) {
        if self.shared.shutting_down.load(Ordering::Acquire) {
            return;
        }
        log::warn!("WebKit player: {reason}");
        if !self
            .startup
            .borrow_mut()
            .fail(PlayerError::WebView(reason.into()))
        {
            // A reload after successful startup failed. Use the same teardown
            // route as Escape, keeping the progress and fullscreen transitions.
            self.shared.send(WebMessage {
                kind: events::BACK.into(),
                value: 0.0,
            });
        }
    }

    fn set_shell_visible(&self, visible: bool) {
        for (widget, no_show) in &self.shell {
            widget.set_no_show_all(!visible || *no_show);
            widget.set_visible(visible);
        }
        if visible && let Some((widget, _)) = self.shell.iter().find(|(widget, _)| widget.can_focus()) {
            widget.grab_focus();
        }
    }

    fn detach(id: u64) {
        if let Some(view) = VIEWS.with_borrow_mut(|views| views.remove(&id)) {
            view.hud().stop_loading();
            view.overlay.hide();
            if let Some(parent) = view
                .overlay
                .parent()
                .and_then(|w| w.downcast::<gtk::Container>().ok())
            {
                parent.remove(&view.overlay);
            }
            view.set_shell_visible(true);
        }
    }

    fn reparent(&self, token: isize) -> Result<(), PlayerError> {
        if self.host.get() == token {
            return Ok(());
        }
        let window = linux_window(token)
            .ok_or_else(|| PlayerError::InvalidHost("GTK destination no longer exists".into()))?;
        let parent = if token == self.root {
            self.container.clone().upcast::<gtk::Widget>()
        } else {
            if window.child().is_some() {
                return Err(PlayerError::InvalidHost("PiP destination is occupied".into()));
            }
            window.upcast::<gtk::Widget>()
        };
        // GtkWidget.reparent is the GTK3 operation that preserves realization when
        // both containers are live. Remove+add would destroy the GL context on PiP.
        if !parent.is_realized() || !self.overlay.is_realized() {
            return Err(PlayerError::InvalidHost("GTK destination is not realized".into()));
        }
        if token == self.root {
            self.set_shell_visible(false);
        }
        // SAFETY: on the GTK thread, both strong references remain live through the
        // call. Parent is a GtkBox or an empty GtkWindow, both GtkContainers.
        unsafe {
            gtk::ffi::gtk_widget_reparent(
                self.overlay.upcast_ref::<gtk::Widget>().to_glib_none().0,
                parent.to_glib_none().0,
            );
        }
        if self.overlay.parent().as_ref() != Some(&parent) {
            if token == self.root {
                self.set_shell_visible(true);
            }
            return Err(PlayerError::InvalidHost("GTK could not move the player".into()));
        }
        self.host.set(token);
        if token != self.root {
            self.set_shell_visible(true);
        }
        if is_native_wayland(&self.overlay)
            && let Err(error) = self.replace_hud()
        {
            log::warn!("could not recreate the player controls after the move: {error}");
        }
        self.overlay.show_all();
        self.overlay.queue_resize();
        self.focus_controls();
        Ok(())
    }

    fn exec(&self, script: &str) {
        if self.shared.controls_ready.load(Ordering::Acquire) {
            self.hud()
                .evaluate_javascript(script, None, None, None::<&gtk::gio::Cancellable>, |_| {});
        }
    }

    fn focus_controls(&self) {
        self.hud().grab_focus();
        self.exec(FOCUS_PLAYER_ROOT_SCRIPT);
    }

    fn viewport_size(&self) -> [i32; 2] {
        let hud = self.hud();
        [hud.allocated_width(), hud.allocated_height()]
    }

    // GTK can paint a new video allocation while WebKit is still presenting
    // the old backing store. Wait for a layout and the following frame in the
    // web process, then invalidate both layers together. Keep this independent
    // of control delivery: a hidden window can suspend animation frames.
    fn refresh_viewport(&self, retry: bool) {
        if !self.shared.controls_ready.load(Ordering::Acquire)
            || self.shared.shutting_down.load(Ordering::Acquire)
            || !self.hud().is_mapped()
            || self.viewport_pending.replace(true)
        {
            return;
        }
        let id = self.shared.id;
        let generation = lock(&self.shared.mailbox).generation;
        let requested = self.viewport_size();
        let hud = self.hud();
        hud.queue_draw();
        self.shared.request_sync();
        hud.call_async_javascript_function(
            r#"return new Promise(resolve => {
                const root = document.getElementById("playerRoot");
                requestAnimationFrame(() => requestAnimationFrame(() =>
                    resolve([root.clientWidth, root.clientHeight])
                ));
            });"#,
            None,
            None,
            None,
            None::<&gtk::gio::Cancellable>,
            move |result| {
                let Some(view) = view(id) else { return };
                if view.shared.shutting_down.load(Ordering::Acquire)
                    || lock(&view.shared.mailbox).generation != generation
                {
                    return;
                }
                view.viewport_pending.set(false);
                let painted = result
                    .ok()
                    .and_then(|value| value.to_json(0))
                    .and_then(|json| serde_json::from_str::<[i32; 2]>(&json).ok());
                let current = view.viewport_size();
                if painted != Some(current) && (current != requested || retry) {
                    // Coalesce intermediate sizes. For a stable allocation,
                    // allow just one follow-up: rounding, zoom or a JS error
                    // must not cause a permanent frame loop.
                    view.refresh_viewport(current != requested);
                    return;
                }
                log::debug!("WebKit player viewport: GTK {current:?}, WebKit {painted:?}");
                view.overlay.queue_draw();
                view.hud().queue_draw();
            },
        );
    }

    fn flush_hud(&self, generation: u64) {
        let Some(batch) = lock(&self.shared.mailbox).take(generation) else {
            return;
        };
        let id = self.shared.id;
        self.hud().evaluate_javascript(
            &batch.script(),
            None,
            None,
            None::<&gtk::gio::Cancellable>,
            move |result| {
                if let Some(view) = view(id)
                    && !view.shared.shutting_down.load(Ordering::Acquire)
                {
                    if result.is_err() {
                        log::debug!("WebKit did not apply the HUD batch");
                    }
                    view.shared.update_hud(|mailbox| mailbox.finish(generation));
                }
            },
        );
    }

    fn handle_message(&self, message: WebMessage) {
        match message.route() {
            WebMessageRoute::ControlsReady => {
                self.shared.controls_ready.store(true, Ordering::Release);
                self.startup.borrow_mut().complete(true);
                log::info!("WebKit player controls ready");
                self.shared
                    .update_hud(|mailbox| mailbox.controls_dirty = mailbox.controls.is_some());
                self.refresh_viewport(true);
                self.focus_controls();
            }
            WebMessageRoute::DragWindow => {
                let _ = nuvio_platform::begin_window_drag(self.host.get());
            }
            WebMessageRoute::ResizeWindow(hit) => {
                let id = self.shared.id;
                let _ = nuvio_platform::begin_window_resize(self.host.get(), hit);
                nuvio_platform::on_window_resize_end(self.host.get(), move || {
                    if let Some(view) = view(id) {
                        view.exec(RESIZE_ENDED_SCRIPT);
                    }
                });
            }
            WebMessageRoute::Ignore => {}
            _ => self.shared.send(message),
        }
    }
}

/// Linux-specific inputs from the Compose Linux bridge. GTK, not mpv, owns
/// the surface (and decides EGL vs GLX), the cursor and all keyboard shortcuts.
fn linux_profile(cfg: &PlayerInitConfig) -> MpvOptionsProfile {
    let dir = glib::user_cache_dir().join("nuvio-rs/Cache/mpv-shaders");
    let mut extra_options = [
        ("osd-level", "0"),
        ("idle", "yes"),
        ("input-default-bindings", "no"),
        ("input-cursor", "no"),
        ("cursor-autohide", "no"),
        ("audio-channels", "auto"),
        ("gpu-hwdec-interop", "auto"),
        ("vd-lavc-threads", "0"),
        ("target-colorspace-hint-mode", "source"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect::<Vec<_>>();
    for (variable, name) in [
        ("NUVIO_MPV_AUDIO_DEVICE", "audio-device"),
        ("NUVIO_MPV_HWDEC", "hwdec"),
    ] {
        if name == "hwdec" && cfg.decoder_priority == nuvio_core::DecoderPriority::Software {
            continue;
        }
        if let Ok(value) = std::env::var(variable)
            && !value.trim().is_empty()
        {
            extra_options.push((name.into(), value));
        }
    }
    MpvOptionsProfile {
        shader_cache_dir: std::fs::create_dir_all(&dir)
            .ok()
            .and_then(|_| dir.to_str().map(str::to_owned)),
        extra_options,
        ..Default::default()
    }
}

#[derive(Debug)]
pub struct LinuxPlayer {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinuxSession")
            .field("id", &self.id)
            .field("disposed", &self.shutting_down.load(Ordering::Acquire))
            .finish_non_exhaustive()
    }
}

impl LinuxPlayer {
    fn session(&self) -> Option<&Arc<MpvSession>> {
        (!self.is_disposed()).then_some(&self.shared.session)
    }

    pub fn video_size(&self) -> (i32, i32) {
        *lock(&self.shared.video_size)
    }

    fn attach(&self, host: isize, url: String) -> Result<(), PlayerError> {
        let (ready, result) = mpsc::channel();
        let shared = self.shared.clone();
        dispatch(move || {
            if let Err(error) = View::attach(shared, host, &url, ready.clone()) {
                let _ = ready.send(Err(error));
            }
        });
        result
            .recv_timeout(CREATE_TIMEOUT)
            .map_err(|_| PlayerError::Timeout("initializing GTK video and controls".into()))?
    }

    fn start_media_keys(&self) {
        let weak = Arc::downgrade(&self.shared);
        let keys = mpris::Player::start(move |command| {
            let Some(shared) = weak.upgrade() else { return };
            let (kind, value) = match command {
                mpris::Command::Play => (events::SET_PLAYBACK_STATE, 1.0),
                mpris::Command::Pause => (events::SET_PLAYBACK_STATE, 0.0),
                mpris::Command::PlayPause => ("keyboardToggle", 0.0),
                mpris::Command::Stop => (events::BACK, 0.0),
            };
            shared.send(WebMessage {
                kind: kind.into(),
                value,
            });
        });
        *lock(&self.shared.mpris) = Some(keys);
    }
}

impl Drop for LinuxPlayer {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl PlayerBackend for LinuxPlayer {
    fn create(
        host: NativeHostHandle,
        cfg: PlayerInitConfig,
        on_event: PlayerEventCallback,
    ) -> Result<Self, PlayerError> {
        cfg.validate()?;
        if host.is_null() || !gtk::is_initialized() {
            return Err(PlayerError::InvalidHost(
                "expected a registered Linux window".into(),
            ));
        }
        // The GL area initializes asynchronously at realization. Never block the
        // main loop waiting on its own callback or recursively pump GTK events.
        if gtk::is_initialized_main_thread() {
            return Err(PlayerError::InvalidHost(
                "open the player on a worker thread".into(),
            ));
        }
        let api = match mpv_ffi::global_api() {
            Some(api) => api,
            // RSEC-03: `NUVIO_LIBMPV_PATH` only in debug builds; release builds use the system
            // loader (`libmpv.so.2` / `libmpv.so`).
            None => mpv_ffi::load_global(&mpv_ffi::library_candidates(
                mpv_ffi::libmpv_path_override().as_deref(),
                &[],
            ))?,
        };
        let profile = linux_profile(&cfg);
        let session = Arc::new(MpvSession::prepare_render(api, &cfg, &profile)?);
        let (tx, rx) = mpsc::sync_channel(256);
        let shared = Arc::new(Shared {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            session,
            on_event,
            shutting_down: AtomicBool::new(false),
            controls_ready: AtomicBool::new(false),
            sync_requested: AtomicBool::new(false),
            mailbox: Mutex::default(),
            track_overrides: Mutex::new((None, None)),
            video_size: Mutex::default(),
            pending_resize_mode: Mutex::default(),
            input: tx,
            mpris: Mutex::new(None),
        });
        let player = Self {
            shared: shared.clone(),
        };
        player.attach(host.raw(), cfg.controls_page_url.clone())?;
        shared.session.start_prepared(&cfg)?;
        player.start_media_keys();
        std::thread::Builder::new()
            .name("nuvio-player-events".into())
            .spawn(move || {
                shared.run(rx);
            })
            .map_err(|e| PlayerError::Platform(format!("unable to start mpv events: {e}")))?;
        Ok(player)
    }

    fn dispose(&self) {
        if self.shared.shutting_down.swap(true, Ordering::AcqRel) {
            return;
        }
        self.shared.session.wakeup();
        lock(&self.shared.mpris).take();
        let id = self.shared.id;
        let (detached, ui) = mpsc::channel();
        dispatch(move || {
            View::detach(id);
            let _ = detached.send(());
        });
        let session = self.shared.session.clone();
        let (done, worker) = mpsc::channel();
        // Removing the widget first frees its render context. If GTK is already
        // shutting down, the renderer itself still pins the mpv handle until safe.
        let _ = std::thread::Builder::new()
            .name("nuvio-player-close".into())
            .spawn(move || {
                if ui.recv_timeout(UI_TIMEOUT).is_err() {
                    log::warn!("GTK did not detach the player in time");
                }
                session.terminate(CLOSE_TIMEOUT);
                let _ = done.send(());
            });
        if !gtk::is_initialized_main_thread() && worker.recv_timeout(CLOSE_TIMEOUT).is_err() {
            log::warn!("player shutdown still finishing in background");
        }
    }

    fn update_controls_json(&self, json: &str) {
        if json.is_empty() || self.is_disposed() {
            return;
        }
        let controls = Arc::from(json);
        self.shared.update_hud(|mailbox| mailbox.set_controls(controls));
    }

    fn set_track_overrides(&self, audio: Option<Vec<MpvTrack>>, subtitles: Option<Vec<MpvTrack>>) {
        if !self.is_disposed() {
            *lock(&self.shared.track_overrides) = (audio, subtitles);
            self.shared.request_sync();
        }
    }

    fn request_focus(&self) {
        self.shared.post_ui_task(View::focus_controls);
    }

    fn layout_subviews(&self, _width: u32, _height: u32) {
        // The toplevel includes decorations and could be behind a floating
        // player. Refresh on *the HUD's* actual size-allocate signal instead.
    }

    fn reparent_surface(&self, new_host: NativeHostHandle) -> Result<(), PlayerError> {
        if self.is_disposed() {
            return Err(PlayerError::Disposed);
        }
        let (send, receive) = mpsc::channel();
        let id = self.shared.id;
        let current = Arc::new(AtomicBool::new(true));
        let active = current.clone();
        dispatch(move || {
            if active.load(Ordering::Acquire) {
                let result = view(id)
                    .ok_or(PlayerError::Disposed)
                    .and_then(|v| v.reparent(new_host.raw()));
                let _ = send.send(result);
            }
        });
        receive.recv_timeout(UI_TIMEOUT).map_err(|_| {
            current.store(false, Ordering::Release);
            PlayerError::Timeout("reparenting GTK video".into())
        })?
    }

    fn set_paused(&self, paused: bool) {
        if let Some(session) = self.session() {
            session.set_paused(paused);
            self.shared.request_sync();
        }
    }

    fn seek_to(&self, position_ms: i64) {
        if let Some(session) = self.session() {
            session.seek_to_ms(position_ms);
        }
    }

    fn seek_by(&self, offset_ms: i64) {
        if let Some(session) = self.session() {
            session.seek_by_ms(offset_ms);
        }
    }

    fn set_speed(&self, speed: f32) {
        if let Some(session) = self.session() {
            session.set_speed(f64::from(speed));
        }
    }

    fn set_volume(&self, level: f32) {
        if let Some(session) = self.session() {
            session.set_volume(f64::from(level));
            self.shared.request_sync();
        }
    }

    fn adjust_volume(&self, delta: f32) {
        if let Some(session) = self.session() {
            session.adjust_volume(f64::from(delta));
            self.shared.request_sync();
        }
    }

    fn set_resize_mode(&self, mode: ResizeMode) {
        if !self.is_disposed() {
            *lock(&self.shared.pending_resize_mode) = Some(mode);
            self.shared.request_sync();
        }
    }

    fn select_audio_track(&self, track_id: i32) {
        if let Some(session) = self.session() {
            session.select_audio_track(track_id);
            self.shared.request_sync();
        }
    }

    fn set_audio_languages(&self, languages_csv: &str) {
        if let Some(session) = self.session() {
            session.set_audio_languages(languages_csv);
        }
    }

    fn select_subtitle_track(&self, track_id: i32) {
        if let Some(session) = self.session() {
            session.select_subtitle_track(track_id);
            self.shared.request_sync();
        }
    }

    fn add_subtitle_url(&self, url: &str) {
        if let Some(session) = self.session() {
            session.add_subtitle_url(url);
        }
    }

    fn load_source(&self, url: &str, start_ms: i64, start_fraction: Option<f32>) {
        if let Some(session) = self.session() {
            session.load_source(url, start_ms, start_fraction);
        }
    }

    fn clear_external_subtitles(&self, select_track_id: Option<i32>) {
        if let Some(session) = self.session() {
            session.clear_external_subtitles(select_track_id);
            self.shared.request_sync();
        }
    }

    fn set_subtitle_visible(&self, visible: bool) {
        if let Some(session) = self.session() {
            session.set_subtitle_visible(visible);
        }
    }

    fn set_subtitle_delay_ms(&self, delay_ms: i32) {
        if let Some(session) = self.session() {
            session.set_subtitle_delay_ms(delay_ms);
        }
    }

    fn apply_subtitle_style(&self, style: &SubtitleStyle) {
        if let Some(session) = self.session() {
            session.apply_subtitle_style(style);
        }
    }

    fn set_subtitle_appearance(&self, appearance: &SubtitleAppearance) {
        if let Some(session) = self.session() {
            session.apply_subtitle_appearance(appearance);
        }
    }

    fn string_property(&self, name: &str) -> Option<String> {
        self.session()
            .map(|session| session.string_or(name, ""))
            .filter(|value| !value.is_empty())
    }

    fn snapshot(&self) -> PlayerPlaybackSnapshot {
        self.session()
            .map(|session| session.snapshot())
            .unwrap_or_default()
    }

    fn set_now_playing_metadata(&self, title: &str, subtitle: &str, artwork_url: &str) {
        if let Some(keys) = lock(&self.shared.mpris).as_ref() {
            keys.set_metadata(title, subtitle, artwork_url);
        }
    }

    fn notify_resize_started(&self) {
        self.execute_overlay_script(VIEWPORT_CHANGED_SCRIPT);
    }

    fn notify_resize_ended(&self) {
        self.execute_overlay_script(RESIZE_ENDED_SCRIPT);
    }

    fn execute_overlay_script(&self, script: &str) {
        if !script.is_empty() && !self.is_disposed() {
            let script = script.to_owned();
            self.shared.post_ui_task(move |view| view.exec(&script));
        }
    }

    fn is_disposed(&self) -> bool {
        self.shared.shutting_down.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_webkit_keeps_only_the_latest_controls_and_playhead() {
        let mut hud = HudMailbox::default();
        let generation = hud.reload();
        assert_eq!(hud.schedule(), None);
        hud.set_controls(Arc::from(r#"{"isFullscreen":false}"#));
        assert_eq!(hud.schedule(), Some(generation));
        hud.playback = Some("window.playerUpdate({position:2})".into());
        assert_eq!(hud.schedule(), None);
        let first = hud.take(generation).unwrap().script();
        assert!(first.contains("false") && first.contains("position:2"));
        // Mid-resize playback and control changes arrive while JS is executing.
        for n in 3..=12 {
            hud.set_controls(Arc::from(format!(r#"{{"revision":{n}}}"#)));
            hud.playback = Some(format!("window.playerUpdate({{position:{n}}})"));
            assert_eq!(hud.schedule(), None);
        }
        hud.finish(generation);
        assert_eq!(hud.schedule(), Some(generation));
        let batch = hud.take(generation).unwrap();
        assert_eq!(batch.controls.as_deref(), Some(r#"{"revision":12}"#));
        assert!(batch.script().ends_with(";window.playerUpdate({position:12})"));
        hud.finish(generation);
        assert_eq!(hud.schedule(), None);
    }

    #[test]
    fn hud_reload_replays_controls_and_rejects_stale_completions() {
        let mut hud = HudMailbox::default();
        let old = hud.reload();
        hud.set_controls(Arc::from(r#"{"isFullscreen":true}"#));
        assert_eq!(hud.schedule(), Some(old));
        let _ = hud.take(old).unwrap();
        hud.playback = Some("stale".into());
        let current = hud.reload();
        assert_eq!(hud.schedule(), Some(current));
        assert!(hud.take(old).is_none());
        hud.finish(old);
        assert_eq!(hud.schedule(), None);
        let batch = hud.take(current).unwrap();
        assert_eq!(batch.controls.as_deref(), Some(r#"{"isFullscreen":true}"#));
        assert!(batch.playback.is_none());
        hud.finish(current);
        assert_eq!(hud.schedule(), None);
    }

    #[test]
    fn startup_needs_both_video_and_controls_and_completes_only_once() {
        for video_first in [true, false] {
            let (tx, rx) = mpsc::channel();
            let mut startup = Startup {
                pending: Some(tx),
                video: video_first,
            };
            startup.complete(!video_first);
            assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
            startup.video = true;
            startup.complete(true);
            startup.complete(true);
            assert!(rx.try_recv().unwrap().is_ok());
            assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected)));
        }
    }

    #[test]
    fn failed_hud_never_starts_playback_even_if_the_renderer_finishes() {
        let (tx, rx) = mpsc::channel();
        let mut startup = Startup {
            pending: Some(tx),
            video: false,
        };
        assert!(startup.fail(PlayerError::WebView("missing controls".into())));
        startup.video = true;
        startup.complete(true);
        assert!(matches!(rx.try_recv(), Ok(Err(PlayerError::WebView(_)))));
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected)));
    }

    #[test]
    fn only_the_servers_exact_loopback_controls_route_is_allowed() {
        assert!(controls_origin("http://127.0.0.1:38001/controls.html"));
        for url in [
            "https://example.com/controls.html",
            "http://127.0.0.1:3333@other.example/controls.html",
            "http://127.0.0.1:0/controls.html",
            "http://127.0.0.1:65536/controls.html",
            "http://127.0.0.1:3333/controls.html?redirect=other",
            "http://127.0.0.1:3333/other.html",
        ] {
            assert!(!controls_origin(url));
        }
    }
}

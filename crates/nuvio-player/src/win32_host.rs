//! Windows native player host: a faithful Rust port of `WindowsMpvWebPlayer` in
//! NuvioDesktop `windows/player_bridge.cpp` (`upstream/Dev` @ `3bc13a527`).
//!
//! Architecture (unchanged from the proven C++ bridge):
//! - a dedicated Win32 UI thread owns a message-only window (`messageHwnd`, task queue and
//!   timer) and the player container (`containerHwnd`, `WS_CHILD | WS_VISIBLE |
//!   WS_CLIPSIBLINGS`) attached to the shell's root `HWND` only while playback is active;
//! - libmpv renders into the container (`wid`) with `vo=gpu-next`;
//! - a transparent `ICoreWebView2Controller` on the same container loads the unmodified
//!   `controls.html` from the loopback server;
//! - teardown is bounded (2 s per UI task, 3 s per thread join) so closing never hangs.
//!
//! Deliberate improvement over the C++ bridge: libmpv properties are polled on the
//! dedicated event thread (not on the UI thread's timer). The UI thread only receives a
//! ready-made `window.playerUpdate(...)` script to execute.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nuvio_core::player::events;
use nuvio_core::{
    MpvTrack, PlayerError, PlayerEvent, PlayerInitConfig, PlayerPlaybackSnapshot, ResizeMode,
    SubtitleAppearance, SubtitleStyle,
};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_COLOR, COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2Controller2, ICoreWebView2Environment, ICoreWebView2EnvironmentOptions,
    ICoreWebView2ExecuteScriptCompletedHandler,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, ProcessFailedEventHandler, WebMessageReceivedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, FillRect, GetStockObject, HBRUSH, HDC};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetFocus, VK_F11};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_DBLCLKS, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GA_ROOT,
    GWL_STYLE, GWLP_USERDATA, GetAncestor, GetClientRect, GetCursorPos, GetMessageW, GetWindowLongPtrW,
    HTCAPTION, HWND_MESSAGE, HWND_TOP, KillTimer, MSG, PostMessageW, PostQuitMessage, RegisterClassExW,
    SMTO_ABORTIFHUNG, SMTO_NORMAL, SW_SHOW, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE,
    SWP_NOCOPYBITS, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageTimeoutW, SetParent,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_APP,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_NCCREATE, WM_NCDESTROY, WM_NCLBUTTONDOWN, WM_SIZE,
    WM_SYSKEYDOWN, WM_TIMER, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY,
    WS_POPUP, WS_VISIBLE,
};
use windows_core::{HSTRING, Interface, PCWSTR, w};

use crate::backend::{NativeHostHandle, PlayerBackend, PlayerEventCallback};
use crate::controls::{
    FOCUS_PLAYER_ROOT_SCRIPT, PlayerUpdate, RESIZE_ENDED_SCRIPT, VIEWPORT_CHANGED_SCRIPT,
    player_controls_script,
};
use crate::mpv_ffi::{self, MpvEvent};
use crate::mpv_session::{MpvOptionsProfile, MpvSession};
use crate::subtitle_selection::tracks_signature;
use crate::web_message::{WebMessage, WebMessageRoute};
use crate::win32_util::{
    hwnd, is_window, mpv_shader_cache_dir, raw, unified_memory_gpu, webview_user_data_dir,
};

const WM_NUVIO_TASK: u32 = WM_APP + 0x4E50;
const NUVIO_TIMER_ID: usize = 0x4E50;
const LAYOUT_TIMER_MS: u32 = 500;

/// Bound on waiting for the UI thread to run a task during teardown.
pub const UI_TASK_TIMEOUT: Duration = Duration::from_millis(2000);
/// Bound on joining the UI/event threads during teardown.
pub const SHUTDOWN_JOIN_TIMEOUT: Duration = Duration::from_millis(3000);
/// Bound on player creation (window + WebView2 environment request + libmpv start).
const CREATE_TIMEOUT: Duration = Duration::from_secs(20);
/// Periodic `window.playerUpdate` cadence.
const UPDATE_INTERVAL: Duration = Duration::from_millis(250);
/// Minimum gap between event-driven updates (coalesces property-change bursts).
const MIN_UPDATE_GAP: Duration = Duration::from_millis(60);
/// `mpv_wait_event` timeout on the event thread.
const EVENT_WAIT_SECONDS: f64 = 0.05;

/// SEC-11: the overlay WebView2 has DevTools in debug builds only (upstream keeps them on).
const OVERLAY_DEVTOOLS_ENABLED: bool = cfg!(debug_assertions);
const MESSAGE_WINDOW_CLASS: PCWSTR = w!("NuvioRsPlayerBridgeMessageWindow");
const CONTAINER_WINDOW_CLASS: PCWSTR = w!("NuvioRsPlayerBridgeContainerWindow");

type UiTask = Box<dyn FnOnce(&UiContext) + Send + 'static>;

#[derive(Default)]
struct ControlsBuffer {
    pending: Option<String>,
    last_sent: Option<String>,
}

/// State shared between the caller, the UI thread and the event thread.
type TrackOverrides = (Option<Vec<MpvTrack>>, Option<Vec<MpvTrack>>);

struct Shared {
    on_event: PlayerEventCallback,
    session: OnceLock<Arc<MpvSession>>,
    ui_tasks: Mutex<VecDeque<UiTask>>,
    host_hwnd: AtomicIsize,
    message_hwnd: AtomicIsize,
    container_hwnd: AtomicIsize,
    ui_thread_id: AtomicU32,
    event_thread_id: AtomicU32,
    shutting_down: AtomicBool,
    stopping: AtomicBool,
    controls_ready: AtomicBool,
    layout_pending: AtomicBool,
    sync_requested: AtomicBool,
    update_task_queued: AtomicBool,
    latest_update_script: Mutex<Option<String>>,
    track_overrides: Mutex<TrackOverrides>,
    controls: Mutex<ControlsBuffer>,
    ui_thread: Mutex<Option<JoinHandle<()>>>,
    event_thread: Mutex<Option<JoinHandle<()>>>,
    controls_url: String,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn current_thread_id() -> u32 {
    // SAFETY: plain thread id query.
    unsafe { GetCurrentThreadId() }
}

thread_local! {
    static CURRENT_UI: RefCell<Option<Weak<UiContext>>> = const { RefCell::new(None) };
}

impl Shared {
    fn emit(&self, event: PlayerEvent) {
        (self.on_event)(event);
    }

    fn session(&self) -> Option<&Arc<MpvSession>> {
        if self.shutting_down.load(Ordering::SeqCst) {
            return None;
        }
        self.session.get()
    }

    /// Queues a task for the UI thread (dropped while shutting down, like `postUiTask`).
    fn post_ui_task(&self, task: impl FnOnce(&UiContext) + Send + 'static) {
        if self.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        lock(&self.ui_tasks).push_back(Box::new(task));
        let target = self.message_hwnd.load(Ordering::SeqCst);
        if target != 0 {
            // SAFETY: posting a private message to our own message window.
            unsafe {
                let _ = PostMessageW(Some(hwnd(target)), WM_NUVIO_TASK, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Runs a task on the UI thread and waits for it, bounded by [`UI_TASK_TIMEOUT`]
    /// (`sendUiTask`). A wedged UI thread costs a short delay, never a permanent hang.
    fn send_ui_task(&self, task: impl FnOnce(&UiContext) + Send + 'static) -> bool {
        if current_thread_id() == self.ui_thread_id.load(Ordering::SeqCst) {
            let ctx = CURRENT_UI.with(|current| current.borrow().as_ref().and_then(Weak::upgrade));
            if let Some(ctx) = ctx {
                task(&ctx);
                return true;
            }
            return false;
        }
        let target = self.message_hwnd.load(Ordering::SeqCst);
        if target == 0 || !is_window(target) {
            return false;
        }
        let (done_tx, done_rx) = mpsc::channel::<()>();
        lock(&self.ui_tasks).push_back(Box::new(move |ctx: &UiContext| {
            task(ctx);
            let _ = done_tx.send(());
        }));
        let mut result = 0usize;
        // SAFETY: bounded cross-thread send to our own message window.
        unsafe {
            SendMessageTimeoutW(
                hwnd(target),
                WM_NUVIO_TASK,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG | SMTO_NORMAL,
                UI_TASK_TIMEOUT.as_millis() as u32,
                Some(&mut result),
            );
        }
        done_rx.recv_timeout(UI_TASK_TIMEOUT).is_ok()
    }

    /// Asks the event thread for an immediate `playerUpdate` push.
    fn request_sync(&self) {
        self.sync_requested.store(true, Ordering::SeqCst);
        if let Some(session) = self.session.get() {
            session.wakeup();
        }
    }

    /// Queues the latest `playerUpdate` script; at most one UI task is pending at a time.
    fn post_player_update(self: &Arc<Self>, script: String) {
        *lock(&self.latest_update_script) = Some(script);
        if self.update_task_queued.swap(true, Ordering::SeqCst) {
            return;
        }
        let shared = Arc::clone(self);
        self.post_ui_task(move |ctx| {
            shared.update_task_queued.store(false, Ordering::SeqCst);
            if let Some(script) = lock(&shared.latest_update_script).take() {
                ctx.exec(&script);
            }
        });
    }

    fn layout_async(&self) {
        if self.layout_pending.swap(true, Ordering::SeqCst) {
            return;
        }
        self.post_ui_task(|ctx| {
            ctx.shared.layout_pending.store(false, Ordering::SeqCst);
            if !ctx.shared.shutting_down.load(Ordering::SeqCst) {
                ctx.layout();
            }
        });
    }

    fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::SeqCst) {
            return;
        }
        let started = Instant::now();

        // Hide the container immediately and asynchronously, before anything below can block:
        // a stalled UI thread must never leave a zombie child swallowing input over the host.
        let container = self.container_hwnd.load(Ordering::SeqCst);
        if is_window(container) {
            // SAFETY: SWP_ASYNCWINDOWPOS posts instead of sending, so it cannot block.
            unsafe {
                let _ = SetWindowPos(
                    hwnd(container),
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_HIDEWINDOW
                        | SWP_NOMOVE
                        | SWP_NOSIZE
                        | SWP_NOZORDER
                        | SWP_NOACTIVATE
                        | SWP_ASYNCWINDOWPOS,
                );
            }
        }

        let cleaned = self.send_ui_task(|ctx| {
            ctx.cleanup();
            // SAFETY: ends the UI thread's message loop.
            unsafe { PostQuitMessage(0) };
        });
        if !cleaned {
            let ui_thread_id = self.ui_thread_id.load(Ordering::SeqCst);
            if ui_thread_id != 0 && ui_thread_id != current_thread_id() {
                log::warn!("player UI thread did not run cleanup within {UI_TASK_TIMEOUT:?}");
            }
        }

        self.stopping.store(true, Ordering::SeqCst);
        if let Some(session) = self.session.get() {
            session.wakeup();
        }
        if self.event_thread_id.load(Ordering::SeqCst) != current_thread_id() {
            join_or_detach(lock(&self.event_thread).take(), "event");
        }
        if let Some(session) = self.session.get() {
            session.terminate(SHUTDOWN_JOIN_TIMEOUT);
        }
        if self.ui_thread_id.load(Ordering::SeqCst) != current_thread_id() {
            join_or_detach(lock(&self.ui_thread).take(), "UI");
        }
        log::info!("native player disposed in {} ms", started.elapsed().as_millis());
    }
}

/// Waits a bounded time for a thread, then detaches it (`joinOrDetach`).
fn join_or_detach(thread: Option<JoinHandle<()>>, name: &str) {
    let Some(thread) = thread else { return };
    let deadline = Instant::now() + SHUTDOWN_JOIN_TIMEOUT;
    while !thread.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    if thread.is_finished() {
        let _ = thread.join();
    } else {
        log::warn!("player {name} thread did not finish within {SHUTDOWN_JOIN_TIMEOUT:?}; detaching");
    }
}

/// UI-thread-only state (COM objects are not `Send`).
struct UiContext {
    shared: Arc<Shared>,
    host: Cell<isize>,
    container: Cell<isize>,
    message: Cell<isize>,
    last_layout: Cell<(i32, i32)>,
    environment: RefCell<Option<ICoreWebView2Environment>>,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    webview: RefCell<Option<ICoreWebView2>>,
    message_token: Cell<i64>,
    accelerator_token: Cell<i64>,
    process_failed_token: Cell<i64>,
    navigation_token: Cell<i64>,
    new_window_token: Cell<i64>,
    ole_initialized: Cell<bool>,
    cleaned: Cell<bool>,
}

impl UiContext {
    fn controller(&self) -> Option<ICoreWebView2Controller> {
        self.controller.borrow().clone()
    }

    fn webview(&self) -> Option<ICoreWebView2> {
        self.webview.borrow().clone()
    }

    fn exec(&self, script: &str) {
        if self.shared.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        if let Some(webview) = self.webview() {
            // SAFETY: COM call on the UI thread that owns the WebView.
            unsafe {
                let _ = webview.ExecuteScript(
                    &HSTRING::from(script),
                    None::<&ICoreWebView2ExecuteScriptCompletedHandler>,
                );
            }
        }
    }

    fn send_event(&self, name: &str, value: f64) {
        self.shared.emit(PlayerEvent::control(name, value));
    }

    fn layout(&self) {
        let host = self.host.get();
        if !is_window(host) {
            return;
        }
        let mut bounds = RECT::default();
        // SAFETY: valid host window and RECT out-parameter.
        unsafe {
            let _ = GetClientRect(hwnd(host), &mut bounds);
        }
        let width = (bounds.right - bounds.left).max(1);
        let height = (bounds.bottom - bounds.top).max(1);
        self.last_layout.set((width, height));
        let container = self.container.get();
        if is_window(container) {
            // SAFETY: our own container window; keeps it on top of the shell's own children.
            unsafe {
                let _ = SetWindowPos(
                    hwnd(container),
                    Some(HWND_TOP),
                    0,
                    0,
                    width,
                    height,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOCOPYBITS,
                );
            }
        }
        if let Some(controller) = self.controller() {
            // SAFETY: COM calls on the UI thread that owns the controller.
            unsafe {
                let _ = controller.SetBounds(RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                });
                let _ = controller.SetIsVisible(true);
            }
        }
    }

    fn layout_if_host_resized(&self) {
        let host = self.host.get();
        if !is_window(host) {
            return;
        }
        let mut bounds = RECT::default();
        // SAFETY: valid host window and RECT out-parameter.
        unsafe {
            let _ = GetClientRect(hwnd(host), &mut bounds);
        }
        let size = (
            (bounds.right - bounds.left).max(1),
            (bounds.bottom - bounds.top).max(1),
        );
        if size != self.last_layout.get() {
            self.layout();
        }
    }

    fn focus_controls(&self) {
        let container = self.container.get();
        if is_window(container) {
            // SAFETY: focusing our own window on its owning thread.
            unsafe {
                let _ = SetFocus(Some(hwnd(container)));
            }
        }
        if let Some(controller) = self.controller() {
            // SAFETY: COM call on the UI thread that owns the controller.
            unsafe {
                let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
        if self.shared.controls_ready.load(Ordering::SeqCst) {
            self.exec(FOCUS_PLAYER_ROOT_SCRIPT);
        }
    }

    /// Injects buffered `playerControls` state once the page is ready. When nothing new is
    /// pending after a (re)load, the last state is re-sent so a reloaded page is not blank.
    fn flush_controls(&self, resend_last: bool) {
        if self.webview().is_none() || !self.shared.controls_ready.load(Ordering::SeqCst) {
            return;
        }
        let json = {
            let mut buffer = lock(&self.shared.controls);
            match buffer.pending.take() {
                Some(json) => {
                    buffer.last_sent = Some(json.clone());
                    Some(json)
                }
                None if resend_last => buffer.last_sent.clone(),
                None => None,
            }
        };
        if let Some(json) = json.filter(|json| !json.is_empty()) {
            self.exec(&player_controls_script(&json));
        }
    }

    fn root_window(&self) -> Option<HWND> {
        let container = self.container.get();
        if !is_window(container) {
            return None;
        }
        // SAFETY: valid window.
        let root = unsafe { GetAncestor(hwnd(container), GA_ROOT) };
        is_window(raw(root)).then_some(root)
    }

    fn begin_window_nc_drag(&self, hit_test: u32) {
        let Some(root) = self.root_window() else { return };
        let mut point = POINT::default();
        // SAFETY: valid root window; posting a standard non-client button-down message.
        unsafe {
            let _ = ReleaseCapture();
            let _ = GetCursorPos(&mut point);
            let lparam = ((point.y as u16 as u32) << 16) | (point.x as u16 as u32);
            let _ = PostMessageW(
                Some(root),
                WM_NCLBUTTONDOWN,
                WPARAM(hit_test as usize),
                LPARAM(lparam as i32 as isize),
            );
        }
    }

    /// SEC-11: true when `uri` is on the controls page's own origin.
    fn is_overlay_uri(&self, uri: &str) -> bool {
        crate::player_http::overlay_origin(&self.shared.controls_url)
            .is_some_and(|origin| crate::player_http::is_same_overlay_origin(uri, origin))
    }

    fn handle_web_message(&self, json: &str) {
        let Some(message) = WebMessage::parse(json) else {
            return;
        };
        match message.route() {
            WebMessageRoute::ControlsReady => {
                self.shared.controls_ready.store(true, Ordering::SeqCst);
                self.flush_controls(true);
                self.shared.request_sync();
            }
            WebMessageRoute::SelectSubtitleTrack(track_id) => {
                if let Some(session) = self.shared.session() {
                    session.select_subtitle_track(track_id);
                }
                self.send_event(&message.kind, message.value);
                self.shared.request_sync();
            }
            WebMessageRoute::SetPlaybackState { should_play, .. } => {
                if let Some(session) = self.shared.session() {
                    if should_play && session.is_ended() {
                        session.seek_to_ms(0);
                    }
                    session.set_paused(!should_play);
                }
                self.send_event(&message.kind, message.value);
                self.shared.request_sync();
            }
            WebMessageRoute::DragWindow => self.begin_window_nc_drag(HTCAPTION),
            WebMessageRoute::ResizeWindow(hit_test) => self.begin_window_nc_drag(hit_test),
            WebMessageRoute::Ignore => {}
            WebMessageRoute::Forward => self.send_event(&message.kind, message.value),
        }
    }

    fn cleanup(&self) {
        if self.cleaned.replace(true) {
            return;
        }
        let message = self.message.get();
        if is_window(message) {
            // SAFETY: our own timer on our own window.
            unsafe {
                let _ = KillTimer(Some(hwnd(message)), NUVIO_TIMER_ID);
            }
        }
        let webview = self.webview.borrow_mut().take();
        let controller = self.controller.borrow_mut().take();
        // SAFETY: COM calls on the UI thread that owns these objects.
        unsafe {
            if let Some(webview) = webview.as_ref() {
                if self.message_token.get() != 0 {
                    let _ = webview.remove_WebMessageReceived(self.message_token.replace(0));
                }
                if self.process_failed_token.get() != 0 {
                    let _ = webview.remove_ProcessFailed(self.process_failed_token.replace(0));
                }
                if self.navigation_token.get() != 0 {
                    let _ = webview.remove_NavigationStarting(self.navigation_token.replace(0));
                }
                if self.new_window_token.get() != 0 {
                    let _ = webview.remove_NewWindowRequested(self.new_window_token.replace(0));
                }
            }
            if let Some(controller) = controller.as_ref() {
                if self.accelerator_token.get() != 0 {
                    let _ = controller.remove_AcceleratorKeyPressed(self.accelerator_token.replace(0));
                }
                let _ = controller.Close();
            }
        }
        drop(webview);
        drop(controller);
        self.environment.borrow_mut().take();

        let container = self.container.replace(0);
        self.shared.container_hwnd.store(0, Ordering::SeqCst);
        if is_window(container) {
            // SAFETY: destroying our own window on its owning thread.
            unsafe {
                let _ = DestroyWindow(hwnd(container));
            }
        }
        let message = self.message.replace(0);
        self.shared.message_hwnd.store(0, Ordering::SeqCst);
        if is_window(message) {
            // SAFETY: destroying our own window on its owning thread.
            unsafe {
                let _ = DestroyWindow(hwnd(message));
            }
        }
        if self.ole_initialized.replace(false) {
            // SAFETY: balances OleInitialize on this thread after all COM objects are released.
            unsafe { OleUninitialize() };
        }
    }

    fn process_tasks(&self) {
        let tasks: Vec<UiTask> = lock(&self.shared.ui_tasks).drain(..).collect();
        for task in tasks {
            task(self);
        }
    }
}

fn register_window_classes(instance: HINSTANCE) {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        // SAFETY: registering window classes with static names and valid procedures.
        unsafe {
            let message_class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(message_window_proc),
                hInstance: instance,
                lpszClassName: MESSAGE_WINDOW_CLASS,
                ..Default::default()
            };
            RegisterClassExW(&message_class);
            let container_class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: Some(container_window_proc),
                hInstance: instance,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                lpszClassName: CONTAINER_WINDOW_CLASS,
                ..Default::default()
            };
            RegisterClassExW(&container_class);
        }
    });
}

/// # Safety
/// `hwnd` must be one of our windows whose `GWLP_USERDATA` is null or a live `UiContext`.
unsafe fn context_from(window: HWND) -> Option<&'static UiContext> {
    // SAFETY: guaranteed by the caller; the pointer is cleared on WM_NCDESTROY.
    unsafe {
        let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const UiContext;
        pointer.as_ref()
    }
}

unsafe extern "system" fn message_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: window procedure contract; userdata holds the UiContext set on WM_NCCREATE.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            return LRESULT(1);
        }
        match message {
            WM_NUVIO_TASK => {
                if let Some(ctx) = context_from(window) {
                    ctx.process_tasks();
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == NUVIO_TIMER_ID => {
                if let Some(ctx) = context_from(window)
                    && !ctx.shared.shutting_down.load(Ordering::SeqCst)
                {
                    ctx.layout_if_host_resized();
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

unsafe extern "system" fn container_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: window procedure contract; userdata holds the UiContext set on WM_NCCREATE.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            return LRESULT(1);
        }
        match message {
            WM_KEYDOWN | WM_SYSKEYDOWN if wparam.0 == VK_F11.0 as usize => {
                if let Some(ctx) = context_from(window) {
                    ctx.send_event(events::TOGGLE_FULLSCREEN, 0.0);
                }
                LRESULT(0)
            }
            WM_LBUTTONDBLCLK => {
                if let Some(ctx) = context_from(window) {
                    ctx.send_event(events::TOGGLE_FULLSCREEN, 0.0);
                }
                LRESULT(0)
            }
            WM_SIZE => {
                let width = (lparam.0 & 0xFFFF) as i32;
                let height = ((lparam.0 >> 16) & 0xFFFF) as i32;
                if width > 0
                    && height > 0
                    && let Some(controller) = context_from(window).and_then(UiContext::controller)
                {
                    let _ = controller.SetBounds(RECT {
                        left: 0,
                        top: 0,
                        right: width,
                        bottom: height,
                    });
                }
                LRESULT(0)
            }
            WM_ERASEBKGND => {
                let mut rect = RECT::default();
                let _ = GetClientRect(window, &mut rect);
                FillRect(
                    HDC(wparam.0 as *mut c_void),
                    &rect,
                    HBRUSH(GetStockObject(BLACK_BRUSH).0),
                );
                LRESULT(1)
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

fn start_webview(ctx: &Rc<UiContext>) -> Result<(), PlayerError> {
    let user_data_dir = webview_user_data_dir()?;
    let weak = Rc::downgrade(ctx);
    let handler =
        CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, environment| {
            let Some(ctx) = weak.upgrade() else { return Ok(()) };
            if ctx.shared.shutting_down.load(Ordering::SeqCst) {
                return Ok(());
            }
            let Some(environment) = environment.filter(|_| result.is_ok()) else {
                log::error!("WebView2 environment creation failed: {result:?}");
                return Ok(());
            };
            *ctx.environment.borrow_mut() = Some(environment.clone());
            let controller_weak = weak.clone();
            let controller_handler =
                CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |result, controller| {
                    let Some(ctx) = controller_weak.upgrade() else {
                        return Ok(());
                    };
                    if ctx.shared.shutting_down.load(Ordering::SeqCst) {
                        if let Some(controller) = controller {
                            // SAFETY: closing a controller created for a player that is going away.
                            let _ = unsafe { controller.Close() };
                        }
                        return Ok(());
                    }
                    match controller.filter(|_| result.is_ok()) {
                        Some(controller) => on_controller_created(&ctx, &controller_weak, controller),
                        None => log::error!("WebView2 controller creation failed: {result:?}"),
                    }
                    Ok(())
                }));
            // SAFETY: COM call on the UI thread; the container outlives the controller.
            let created = unsafe {
                environment.CreateCoreWebView2Controller(hwnd(ctx.container.get()), &controller_handler)
            };
            if let Err(error) = created {
                log::error!("CreateCoreWebView2Controller failed: {error}");
            }
            Ok(())
        }));
    // SAFETY: valid strings/handler; the completion is delivered on this thread's message loop.
    unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(user_data_dir.as_os_str()),
            None::<&ICoreWebView2EnvironmentOptions>,
            &handler,
        )
    }
    .map_err(|error| {
        PlayerError::WebView(format!(
            "CreateCoreWebView2EnvironmentWithOptions failed: {error}"
        ))
    })
}

fn on_controller_created(ctx: &Rc<UiContext>, weak: &Weak<UiContext>, controller: ICoreWebView2Controller) {
    // SAFETY: COM calls on the UI thread that created the controller.
    unsafe {
        let Ok(webview) = controller.CoreWebView2() else {
            log::error!("WebView2 controller has no CoreWebView2");
            return;
        };
        if let Ok(controller2) = controller.cast::<ICoreWebView2Controller2>() {
            let _ = controller2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                R: 0,
                G: 0,
                B: 0,
                A: 0,
            });
        }
        if let Ok(settings) = webview.Settings() {
            let _ = settings.SetAreDefaultContextMenusEnabled(false);
            let _ = settings.SetIsStatusBarEnabled(false);
            // SEC-11 (deviation: upstream keeps them on): DevTools only in debug builds.
            let _ = settings.SetAreDevToolsEnabled(OVERLAY_DEVTOOLS_ENABLED);
        }

        let accelerator_weak = weak.clone();
        let mut token = 0i64;
        let _ = controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let (Some(ctx), Some(args)) = (accelerator_weak.upgrade(), args) else {
                    return Ok(());
                };
                if ctx.shared.shutting_down.load(Ordering::SeqCst) {
                    return Ok(());
                }
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                let mut key = 0u32;
                let _ = args.KeyEventKind(&mut kind);
                let _ = args.VirtualKey(&mut key);
                let key_down = kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
                if key == u32::from(VK_F11.0) && key_down {
                    let _ = args.SetHandled(true);
                    ctx.send_event(events::TOGGLE_FULLSCREEN, 0.0);
                }
                Ok(())
            })),
            &mut token,
        );
        ctx.accelerator_token.set(token);

        let message_weak = weak.clone();
        let mut token = 0i64;
        let _ = webview.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let (Some(ctx), Some(args)) = (message_weak.upgrade(), args) else {
                    return Ok(());
                };
                if ctx.shared.shutting_down.load(Ordering::SeqCst) {
                    return Ok(());
                }
                // SEC-11: only the overlay page itself may drive the player.
                let mut source = windows_core::PWSTR::null();
                if args.Source(&mut source).is_err() || !ctx.is_overlay_uri(&take_pwstr(source)) {
                    log::warn!("player overlay: ignored a web message from another origin");
                    return Ok(());
                }
                let mut json = windows_core::PWSTR::null();
                if args.WebMessageAsJson(&mut json).is_ok() {
                    ctx.handle_web_message(&take_pwstr(json));
                }
                Ok(())
            })),
            &mut token,
        );
        ctx.message_token.set(token);

        // Re-navigate after a renderer crash; `controlsReady` then re-sends the last controls.
        let failed_weak = weak.clone();
        let mut token = 0i64;
        let _ = webview.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |webview, _| {
                let Some(ctx) = failed_weak.upgrade() else {
                    return Ok(());
                };
                if ctx.shared.shutting_down.load(Ordering::SeqCst) {
                    return Ok(());
                }
                log::warn!("player overlay WebView process failed; reloading controls");
                ctx.shared.controls_ready.store(false, Ordering::SeqCst);
                if let Some(webview) = webview {
                    let _ = webview.Navigate(&HSTRING::from(ctx.shared.controls_url.as_str()));
                }
                Ok(())
            })),
            &mut token,
        );
        ctx.process_failed_token.set(token);

        // SEC-11: the overlay never leaves its own origin (links, script redirects, drops).
        let navigation_weak = weak.clone();
        let mut token = 0i64;
        let _ = webview.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let (Some(ctx), Some(args)) = (navigation_weak.upgrade(), args) else {
                    return Ok(());
                };
                let mut uri = windows_core::PWSTR::null();
                let allowed = args.Uri(&mut uri).is_ok() && ctx.is_overlay_uri(&take_pwstr(uri));
                if !allowed {
                    log::warn!("player overlay: blocked a navigation away from the controls page");
                    let _ = args.SetCancel(true);
                }
                Ok(())
            })),
            &mut token,
        );
        ctx.navigation_token.set(token);

        // SEC-11: no popups or new windows from the overlay.
        let mut token = 0i64;
        let _ = webview.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let _ = args.SetHandled(true);
                }
                Ok(())
            })),
            &mut token,
        );
        ctx.new_window_token.set(token);

        *ctx.controller.borrow_mut() = Some(controller.clone());
        *ctx.webview.borrow_mut() = Some(webview.clone());
        ctx.layout();
        if let Err(error) = webview.Navigate(&HSTRING::from(ctx.shared.controls_url.as_str())) {
            log::error!("failed to navigate player overlay: {error}");
        }
        let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    }
}

/// Everything created on the UI thread before the message loop starts.
fn initialize_ui(
    ctx: &Rc<UiContext>,
    api: &'static mpv_ffi::MpvApi,
    cfg: &PlayerInitConfig,
) -> Result<(), PlayerError> {
    // SAFETY: Win32/OLE calls on this (UI) thread with valid arguments; the context pointer
    // passed as lpParam stays alive until both windows are destroyed in `cleanup`.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)
            .map_err(|error| PlayerError::Platform(format!("GetModuleHandleW failed: {error}")))?
            .into();
        register_window_classes(instance);
        OleInitialize(None)
            .map_err(|error| PlayerError::Platform(format!("OleInitialize failed: {error}")))?;
        ctx.ole_initialized.set(true);

        let context_pointer = Rc::as_ptr(ctx) as *const c_void;
        let message = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            MESSAGE_WINDOW_CLASS,
            w!(""),
            Default::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            Some(context_pointer),
        )
        .map_err(|error| PlayerError::Platform(format!("unable to create player message window: {error}")))?;
        ctx.message.set(raw(message));
        ctx.shared.message_hwnd.store(raw(message), Ordering::SeqCst);

        let host = hwnd(ctx.host.get());
        let mut bounds = RECT::default();
        let _ = GetClientRect(host, &mut bounds);
        let width = (bounds.right - bounds.left).max(1);
        let height = (bounds.bottom - bounds.top).max(1);
        let container = CreateWindowExW(
            WS_EX_NOPARENTNOTIFY,
            CONTAINER_WINDOW_CLASS,
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            width,
            height,
            Some(host),
            None,
            Some(instance),
            Some(context_pointer),
        )
        .map_err(|error| {
            PlayerError::Platform(format!(
                "unable to create native player container window: {error}"
            ))
        })?;
        ctx.container.set(raw(container));
        ctx.shared.container_hwnd.store(raw(container), Ordering::SeqCst);

        start_webview(ctx)?;

        let profile = MpvOptionsProfile {
            unified_memory_gpu: unified_memory_gpu(),
            shader_cache_dir: mpv_shader_cache_dir(),
            d3d11_available: true,
            extra_options: Vec::new(),
        };
        let session = Arc::new(MpvSession::start(
            api,
            Some(raw(container) as i64),
            cfg,
            &profile,
        )?);
        let _ = ctx.shared.session.set(Arc::clone(&session));
        let event_shared = Arc::clone(&ctx.shared);
        let event_thread = std::thread::Builder::new()
            .name("nuvio-player-events".into())
            .spawn(move || run_event_thread(event_shared, session))
            .map_err(|error| {
                PlayerError::Platform(format!("unable to start player event thread: {error}"))
            })?;
        *lock(&ctx.shared.event_thread) = Some(event_thread);

        ctx.layout();
        if SetTimer(Some(message), NUVIO_TIMER_ID, LAYOUT_TIMER_MS, None) == 0 {
            return Err(PlayerError::Platform(
                "unable to start native player timer".into(),
            ));
        }
    }
    Ok(())
}

fn run_ui_thread(
    shared: Arc<Shared>,
    api: &'static mpv_ffi::MpvApi,
    cfg: PlayerInitConfig,
    init: mpsc::Sender<Result<(), PlayerError>>,
) {
    shared.ui_thread_id.store(current_thread_id(), Ordering::SeqCst);
    let ctx = Rc::new(UiContext {
        host: Cell::new(shared.host_hwnd.load(Ordering::SeqCst)),
        shared,
        container: Cell::new(0),
        message: Cell::new(0),
        last_layout: Cell::new((0, 0)),
        environment: RefCell::new(None),
        controller: RefCell::new(None),
        webview: RefCell::new(None),
        message_token: Cell::new(0),
        accelerator_token: Cell::new(0),
        process_failed_token: Cell::new(0),
        navigation_token: Cell::new(0),
        new_window_token: Cell::new(0),
        ole_initialized: Cell::new(false),
        cleaned: Cell::new(false),
    });
    CURRENT_UI.with(|current| *current.borrow_mut() = Some(Rc::downgrade(&ctx)));

    let result = initialize_ui(&ctx, api, &cfg);
    let failed = result.is_err();
    if failed {
        ctx.cleanup();
    }
    let _ = init.send(result);

    if !failed {
        let mut message = MSG::default();
        // SAFETY: standard message loop on this thread.
        unsafe {
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        ctx.cleanup();
    }
    CURRENT_UI.with(|current| current.borrow_mut().take());
}

/// libmpv event loop + state polling (never on the UI thread).
fn run_event_thread(shared: Arc<Shared>, session: Arc<MpvSession>) {
    shared
        .event_thread_id
        .store(current_thread_id(), Ordering::SeqCst);
    let mut last_push: Option<Instant> = None;
    let mut dirty = true;
    let mut last_state: Option<(bool, bool, bool)> = None;
    let mut last_tracks = String::new();
    // `shutting_down` is raised before the overlay is torn down, so no transient teardown
    // state (core idle, paused) is reported as playback state.
    let halted = || shared.stopping.load(Ordering::SeqCst) || shared.shutting_down.load(Ordering::SeqCst);
    while !halted() {
        let Some(event) = session.wait_event(EVENT_WAIT_SECONDS) else {
            break;
        };
        match event {
            MpvEvent::Shutdown => break,
            MpvEvent::None | MpvEvent::LogMessage { .. } | MpvEvent::CommandReply { .. } => {}
            _ => dirty = true,
        }
        if let Some(player_event) = session.handle_event(&event) {
            shared.emit(player_event);
        }
        if halted() {
            break;
        }
        if shared.sync_requested.swap(false, Ordering::SeqCst) {
            dirty = true;
            last_push = None;
        }
        let since = last_push.map_or(Duration::MAX, |instant| instant.elapsed());
        if since >= UPDATE_INTERVAL || (dirty && since >= MIN_UPDATE_GAP) {
            session.sync_subtitle_track_override();
            let snapshot = session.snapshot();
            let state = (snapshot.paused, snapshot.loading, snapshot.ended);
            if last_state != Some(state) {
                last_state = Some(state);
                shared.emit(PlayerEvent::PlaybackState {
                    paused: state.0,
                    loading: state.1,
                    ended: state.2,
                });
            }
            let tracks = tracks_signature(&snapshot.audio_tracks, &snapshot.subtitle_tracks);
            if tracks != last_tracks {
                last_tracks = tracks;
                shared.emit(PlayerEvent::TracksChanged {
                    audio_tracks: snapshot.audio_tracks.clone(),
                    subtitle_tracks: snapshot.subtitle_tracks.clone(),
                });
            }
            if shared.controls_ready.load(Ordering::SeqCst) {
                let mut update = PlayerUpdate::from_snapshot(&snapshot);
                let (audio_override, subtitle_override) = lock(&shared.track_overrides).clone();
                if let Some(audio_tracks) = audio_override {
                    update.audio_tracks = audio_tracks;
                }
                if let Some(subtitle_tracks) = subtitle_override {
                    update.subtitle_tracks = subtitle_tracks;
                }
                shared.post_player_update(update.to_script());
            }
            last_push = Some(Instant::now());
            dirty = false;
        }
    }
}

/// The Windows embedded player (`player_bridge.dll` equivalent).
pub struct Win32Player {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Win32Player {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Win32Player")
            .field("host", &self.shared.host_hwnd.load(Ordering::SeqCst))
            .field("disposed", &self.shared.shutting_down.load(Ordering::SeqCst))
            .finish()
    }
}

impl Drop for Win32Player {
    fn drop(&mut self) {
        self.shared.shutdown();
    }
}

impl Win32Player {
    fn session(&self) -> Option<&Arc<MpvSession>> {
        self.shared.session()
    }

    /// The video's display size (`desktopMpvVideoSize`); `(0, 0)` while unknown.
    pub fn video_size(&self) -> (i32, i32) {
        self.session().map_or((0, 0), |session| session.video_size())
    }
}

impl PlayerBackend for Win32Player {
    fn set_track_overrides(
        &self,
        audio_tracks: Option<Vec<MpvTrack>>,
        subtitle_tracks: Option<Vec<MpvTrack>>,
    ) {
        *lock(&self.shared.track_overrides) = (audio_tracks, subtitle_tracks);
        self.shared.sync_requested.store(true, Ordering::SeqCst);
    }

    fn create(
        host: NativeHostHandle,
        cfg: PlayerInitConfig,
        on_event: PlayerEventCallback,
    ) -> Result<Self, PlayerError> {
        cfg.validate()?;
        if !is_window(host.raw()) {
            return Err(PlayerError::InvalidHost(
                "the host HWND is not a live window".into(),
            ));
        }
        let api = match mpv_ffi::global_api() {
            Some(api) => api,
            None => mpv_ffi::load_global(&mpv_ffi::library_candidates(
                mpv_ffi::libmpv_path_override().as_deref(),
                &default_search_dirs(),
            ))?,
        };
        let shared = Arc::new(Shared {
            on_event,
            session: OnceLock::new(),
            ui_tasks: Mutex::new(VecDeque::new()),
            host_hwnd: AtomicIsize::new(host.raw()),
            message_hwnd: AtomicIsize::new(0),
            container_hwnd: AtomicIsize::new(0),
            ui_thread_id: AtomicU32::new(0),
            event_thread_id: AtomicU32::new(0),
            shutting_down: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
            controls_ready: AtomicBool::new(false),
            layout_pending: AtomicBool::new(false),
            sync_requested: AtomicBool::new(false),
            update_task_queued: AtomicBool::new(false),
            latest_update_script: Mutex::new(None),
            track_overrides: Mutex::new((None, None)),
            controls: Mutex::new(ControlsBuffer::default()),
            ui_thread: Mutex::new(None),
            event_thread: Mutex::new(None),
            controls_url: cfg.controls_page_url.clone(),
        });
        let (init_tx, init_rx) = mpsc::channel();
        let thread_shared = Arc::clone(&shared);
        let ui_thread = std::thread::Builder::new()
            .name("nuvio-player-ui".into())
            .spawn(move || run_ui_thread(thread_shared, api, cfg, init_tx))
            .map_err(|error| PlayerError::Platform(format!("unable to start player UI thread: {error}")))?;
        *lock(&shared.ui_thread) = Some(ui_thread);

        let player = Self { shared };
        match init_rx.recv_timeout(CREATE_TIMEOUT) {
            Ok(Ok(())) => Ok(player),
            Ok(Err(error)) => {
                player.shared.shutdown();
                Err(error)
            }
            Err(_) => {
                player.shared.shutdown();
                Err(PlayerError::Timeout(format!(
                    "native player creation exceeded {CREATE_TIMEOUT:?}"
                )))
            }
        }
    }

    fn dispose(&self) {
        self.shared.shutdown();
    }

    fn update_controls_json(&self, controls_json: &str) {
        if controls_json.is_empty() || self.shared.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        lock(&self.shared.controls).pending = Some(controls_json.to_string());
        self.shared.post_ui_task(|ctx| ctx.flush_controls(false));
    }

    fn request_focus(&self) {
        self.shared.post_ui_task(UiContext::focus_controls);
    }

    fn layout_subviews(&self, width: u32, height: u32) {
        if self.shared.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        let container = self.shared.container_hwnd.load(Ordering::SeqCst);
        if width > 0 && height > 0 && is_window(container) {
            // Immediate, non-blocking resize from the caller's thread for live resizing;
            // the queued layout below then re-reads the host's real client rect.
            // SAFETY: SWP_ASYNCWINDOWPOS posts to the owning thread and never blocks.
            unsafe {
                let _ = SetWindowPos(
                    hwnd(container),
                    None,
                    0,
                    0,
                    width as i32,
                    height as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS | SWP_ASYNCWINDOWPOS,
                );
            }
        }
        self.shared.layout_async();
    }

    fn reparent_surface(&self, new_host: NativeHostHandle) -> Result<(), PlayerError> {
        if !is_window(new_host.raw()) {
            return Err(PlayerError::InvalidHost(
                "the new host HWND is not a live window".into(),
            ));
        }
        let host = new_host.raw();
        let done = self.shared.send_ui_task(move |ctx| {
            let container = ctx.container.get();
            if ctx.shared.shutting_down.load(Ordering::SeqCst) || !is_window(host) || !is_window(container) {
                return;
            }
            ctx.host.set(host);
            ctx.shared.host_hwnd.store(host, Ordering::SeqCst);
            // SAFETY: re-parenting our own child window to a live window of this process.
            unsafe {
                let host_style = GetWindowLongPtrW(hwnd(host), GWL_STYLE) | WS_CLIPCHILDREN.0 as isize;
                SetWindowLongPtrW(hwnd(host), GWL_STYLE, host_style);
                let _ = SetParent(hwnd(container), Some(hwnd(host)));
                let style = (GetWindowLongPtrW(hwnd(container), GWL_STYLE) | WS_CHILD.0 as isize)
                    & !(WS_POPUP.0 as isize);
                SetWindowLongPtrW(hwnd(container), GWL_STYLE, style);
            }
            ctx.layout();
            // SAFETY: showing our own window.
            unsafe {
                let _ = ShowWindow(hwnd(container), SW_SHOW);
            }
            ctx.focus_controls();
        });
        if done {
            Ok(())
        } else {
            Err(PlayerError::Timeout(
                "reparent_surface did not complete on the UI thread".into(),
            ))
        }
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
        if let Some(session) = self.session() {
            session.set_resize_mode(mode);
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

    fn set_now_playing_metadata(&self, _title: &str, _subtitle: &str, _artwork_url: &str) {
        // Windows has no system now-playing widget hooked up yet (SMTC lands later).
    }

    fn notify_resize_started(&self) {
        self.shared.post_ui_task(|ctx| ctx.exec(VIEWPORT_CHANGED_SCRIPT));
    }

    fn notify_resize_ended(&self) {
        self.shared.post_ui_task(|ctx| {
            ctx.layout();
            ctx.exec(RESIZE_ENDED_SCRIPT);
        });
    }

    fn execute_overlay_script(&self, script: &str) {
        if script.is_empty() || self.shared.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        let script = script.to_owned();
        self.shared.post_ui_task(move |ctx| ctx.exec(&script));
    }

    fn is_disposed(&self) -> bool {
        self.shared.shutting_down.load(Ordering::SeqCst)
    }
}

/// Directories searched for libmpv when the shell did not preload it: next to the
/// executable and its `binaries/` sub-folder.
fn default_search_dirs() -> Vec<std::path::PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
        .map(|dir| vec![dir.clone(), dir.join("binaries")])
        .unwrap_or_default()
}

#[cfg(test)]
mod overlay_guard_tests {
    use super::OVERLAY_DEVTOOLS_ENABLED;

    #[test]
    fn overlay_devtools_are_debug_only_and_guards_are_wired() {
        // Run with CARGO_PROFILE_TEST_DEBUG_ASSERTIONS=false too: the release branch must be off.
        assert_eq!(OVERLAY_DEVTOOLS_ENABLED, cfg!(debug_assertions));
        let source = include_str!("win32_host.rs");
        for wired in [
            "SetAreDevToolsEnabled(OVERLAY_DEVTOOLS_ENABLED)",
            "args.Source(&mut source).is_err() || !ctx.is_overlay_uri(",
            "add_NavigationStarting(",
            "args.SetCancel(true)",
            "add_NewWindowRequested(",
            "remove_NavigationStarting(",
            "remove_NewWindowRequested(",
        ] {
            assert!(source.contains(wired), "missing SEC-11 guard: {wired}");
        }
    }
}

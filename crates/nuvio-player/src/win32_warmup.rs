//! WebView2 warmup (port of `startWebView2Warmup` / `stopWebView2Warmup`).
//!
//! Creates a hidden WebView2 controller under `HWND_MESSAGE` that loads `controls.html`
//! with the same user data folder and options as the player overlay, so the first real
//! player open does not pay WebView2's cold start.

use std::sync::{Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2EnvironmentOptions,
};
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    NavigationCompletedEventHandler, WebMessageReceivedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG, PM_NOREMOVE, PeekMessageW, PostQuitMessage,
    PostThreadMessageW, TranslateMessage, WM_QUIT, WM_USER,
};
use windows_core::{HSTRING, PCWSTR};

use crate::win32_util::webview_user_data_dir;

const WARMUP_WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct WarmupState {
    started: bool,
    ready: bool,
    succeeded: bool,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

static STATE: Mutex<WarmupState> = Mutex::new(WarmupState {
    started: false,
    ready: false,
    succeeded: false,
    thread_id: 0,
    thread: None,
});
static CHANGED: Condvar = Condvar::new();

fn notify_ready(succeeded: bool) {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    if !state.ready {
        state.ready = true;
        state.succeeded = succeeded;
    }
    CHANGED.notify_all();
}

/// Starts the warmup (once) and waits up to 5 s for the page to report ready.
pub fn start(controls_url: &str) -> bool {
    {
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.started {
            state.started = true;
            state.ready = false;
            state.succeeded = false;
            let url = controls_url.to_string();
            match std::thread::Builder::new()
                .name("nuvio-webview2-warmup".into())
                .spawn(move || run(url))
            {
                Ok(thread) => state.thread = Some(thread),
                Err(_) => {
                    state.started = false;
                    return false;
                }
            }
        }
    }
    let state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (state, timeout) = CHANGED
        .wait_timeout_while(state, WARMUP_WAIT, |state| !state.ready)
        .unwrap_or_else(PoisonError::into_inner);
    !timeout.timed_out() && state.succeeded
}

/// Stops the warmup thread (bounded: the thread only pumps messages).
pub fn stop() {
    let (thread_id, thread) = {
        let state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.started {
            return;
        }
        let (mut state, _) = CHANGED
            .wait_timeout_while(state, Duration::from_secs(1), |state| state.thread_id == 0)
            .unwrap_or_else(PoisonError::into_inner);
        (state.thread_id, state.thread.take())
    };
    if thread_id != 0 {
        // SAFETY: posting WM_QUIT to the warmup thread's queue.
        unsafe {
            let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    if let Some(thread) = thread {
        let _ = thread.join();
    }
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    *state = WarmupState::default();
}

fn run(controls_url: String) {
    {
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: plain thread id query.
        state.thread_id = unsafe { GetCurrentThreadId() };
        CHANGED.notify_all();
    }
    // Create this thread's message queue before anyone posts to it.
    let mut probe = MSG::default();
    // SAFETY: valid MSG out-parameter.
    unsafe {
        let _ = PeekMessageW(&mut probe, None, WM_USER, WM_USER, PM_NOREMOVE);
    }

    // SAFETY: OLE is initialised for this thread and balanced at the end.
    if unsafe { OleInitialize(None) }.is_err() {
        notify_ready(false);
        return;
    }

    let controller_slot: std::rc::Rc<std::cell::RefCell<Option<ICoreWebView2Controller>>> =
        Default::default();
    let webview_slot: std::rc::Rc<std::cell::RefCell<Option<ICoreWebView2>>> = Default::default();

    let started = match webview_user_data_dir() {
        Ok(dir) => {
            let controller_slot = controller_slot.clone();
            let webview_slot = webview_slot.clone();
            let url = controls_url.clone();
            let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |result, environment| {
                    let Some(environment) = environment.filter(|_| result.is_ok()) else {
                        notify_ready(false);
                        // SAFETY: ends this thread's message loop.
                        unsafe { PostQuitMessage(0) };
                        return Ok(());
                    };
                    let controller_handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                        move |result, controller| {
                            let Some(controller) = controller.filter(|_| result.is_ok()) else {
                                notify_ready(false);
                                // SAFETY: ends this thread's message loop.
                                unsafe { PostQuitMessage(0) };
                                return Ok(());
                            };
                            // SAFETY: COM calls on the thread that created the controller.
                            unsafe {
                                let _ = controller.SetIsVisible(false);
                                let Ok(webview) = controller.CoreWebView2() else {
                                    notify_ready(false);
                                    PostQuitMessage(0);
                                    return Ok(());
                                };
                                let mut token = 0i64;
                                let _ = webview.add_WebMessageReceived(
                                    &WebMessageReceivedEventHandler::create(Box::new(|_, args| {
                                        if let Some(args) = args {
                                            let mut json = windows_core::PWSTR::null();
                                            if args.WebMessageAsJson(&mut json).is_ok()
                                                && take_pwstr(json).contains("controlsReady")
                                            {
                                                notify_ready(true);
                                            }
                                        }
                                        Ok(())
                                    })),
                                    &mut token,
                                );
                                let _ = webview.add_NavigationCompleted(
                                    &NavigationCompletedEventHandler::create(Box::new(|_, args| {
                                        let mut success = windows_core::BOOL(0);
                                        if let Some(args) = args {
                                            let _ = args.IsSuccess(&mut success);
                                        }
                                        notify_ready(success.as_bool());
                                        Ok(())
                                    })),
                                    &mut token,
                                );
                                if webview.Navigate(&HSTRING::from(url.as_str())).is_err() {
                                    notify_ready(false);
                                    PostQuitMessage(0);
                                }
                                *webview_slot.borrow_mut() = Some(webview);
                            }
                            *controller_slot.borrow_mut() = Some(controller);
                            Ok(())
                        },
                    ));
                    // SAFETY: COM call on this thread; HWND_MESSAGE parents a hidden controller.
                    if unsafe { environment.CreateCoreWebView2Controller(HWND_MESSAGE, &controller_handler) }
                        .is_err()
                    {
                        notify_ready(false);
                        // SAFETY: ends this thread's message loop.
                        unsafe { PostQuitMessage(0) };
                    }
                    Ok(())
                },
            ));
            // SAFETY: valid strings/handler; completion is delivered on this thread's loop.
            unsafe {
                CreateCoreWebView2EnvironmentWithOptions(
                    PCWSTR::null(),
                    &HSTRING::from(dir.as_os_str()),
                    None::<&ICoreWebView2EnvironmentOptions>,
                    &handler,
                )
            }
            .is_ok()
        }
        Err(_) => false,
    };

    if started {
        let mut message = MSG::default();
        // SAFETY: standard message loop on this thread.
        unsafe {
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    } else {
        notify_ready(false);
    }

    if let Some(controller) = controller_slot.borrow_mut().take() {
        // SAFETY: closing the controller on its own thread.
        let _ = unsafe { controller.Close() };
    }
    webview_slot.borrow_mut().take();
    // SAFETY: balances OleInitialize above, after every COM object was released.
    unsafe { OleUninitialize() };
}

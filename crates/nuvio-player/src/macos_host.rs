//! macOS native player host foundation: main-window NSView container + custom
//! `NuvioPlayerOpenGLLayer : CAOpenGLLayer` drawing libmpv through the OpenGL render
//! API, ported 1:1 from NuvioDesktop `macos/player_bridge.mm` @ 9419c682c.
#![allow(deprecated)]

use std::ffi::{c_char, c_int, c_void};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak as StdWeak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime, MainThreadBound};
use nuvio_core::{
    DecoderPriority, MpvTrack, PlayerError, PlayerEvent, PlayerInitConfig, PlayerPlaybackSnapshot,
    ResizeMode, SubtitleAppearance, SubtitleStyle,
};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSEvent, NSEventMask, NSEventType, NSScreen, NSView, NSWindow,
    NSWindowDidEnterFullScreenNotification, NSWindowDidExitFullScreenNotification, NSWindowStyleMask,
    NSWindowWillEnterFullScreenNotification, NSWindowWillExitFullScreenNotification,
};
use objc2_foundation::{
    NSJSONSerialization, NSJSONWritingOptions, NSNotification, NSNotificationCenter, NSNotificationName,
    NSNumber, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest,
};
use objc2_quartz_core::CAOpenGLLayer;
use objc2_web_kit::{
    WKFrameInfo, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKScriptMessage,
    WKScriptMessageHandler, WKUserContentController, WKWebView, WKWebViewConfiguration,
};

use crate::backend::{NativeHostHandle, PlayerBackend, PlayerEventCallback};
use crate::controls::{PlayerUpdate, player_controls_script};
use crate::macos_config::{self, MainThreadPriorityLock};
use crate::mpv_ffi::{self, MpvEvent, MpvRenderContext, MpvRenderUpdateFn};
use crate::mpv_session::{MpvOptionsProfile, MpvSession};
use crate::subtitle_selection::tracks_signature;
use crate::web_message::{WebMessage, WebMessageRoute};

#[link(name = "MediaPlayer", kind = "framework")]
unsafe extern "C" {}

/// Owned Objective-C object that is only accessed on the main thread. `MainThreadBound`
/// guarantees Send+Sync and drops the retain on the main thread.
struct MainObj<T: objc2::Message + 'static> {
    slot: Mutex<Option<MainThreadBound<Retained<T>>>>,
}

impl<T: objc2::Message + 'static> MainObj<T> {
    const fn new() -> Self {
        Self {
            slot: Mutex::new(None),
        }
    }
    fn set(&self, value: Retained<T>, mtm: MainThreadMarker) {
        *lock(&self.slot) = Some(MainThreadBound::new(value, mtm));
    }
    fn is_some(&self) -> bool {
        lock(&self.slot).is_some()
    }
    fn with<R>(&self, mtm: MainThreadMarker, f: impl FnOnce(&Retained<T>) -> R) -> Option<R> {
        let slot = lock(&self.slot);
        slot.as_ref().map(|bound| f(bound.get(mtm)))
    }
    fn clone_on_main(&self, mtm: MainThreadMarker) -> Option<Retained<T>> {
        self.with(mtm, Retained::clone)
    }
    fn take_on_main(&self, mtm: MainThreadMarker) -> Option<Retained<T>> {
        lock(&self.slot).take().map(|bound| bound.into_inner(mtm))
    }
}

const CREATE_TIMEOUT: Duration = Duration::from_secs(20);
const SHUTDOWN_JOIN_TIMEOUT: Duration = Duration::from_secs(3);
const EVENT_WAIT_SECONDS: f64 = 0.05;
const UPDATE_INTERVAL: Duration = Duration::from_millis(250);
const MIN_UPDATE_GAP: Duration = Duration::from_millis(60);

type CglPixelFormatObj = *mut c_void;
type CglContextObj = *mut c_void;

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attribs: *const i32, pix: *mut CglPixelFormatObj, npix: *mut c_int) -> i32;
    fn CGLCreateContext(pix: CglPixelFormatObj, share: CglContextObj, ctx: *mut CglContextObj) -> i32;
    fn CGLSetParameter(ctx: CglContextObj, param: i32, value: *const i32) -> i32;
    fn CGLEnable(ctx: CglContextObj, cap: i32) -> i32;
    fn CGLRetainPixelFormat(pix: CglPixelFormatObj) -> CglPixelFormatObj;
    fn CGLReleasePixelFormat(pix: CglPixelFormatObj);
    fn CGLRetainContext(ctx: CglContextObj) -> CglContextObj;
    fn CGLReleaseContext(ctx: CglContextObj);
    fn CGLSetCurrentContext(ctx: CglContextObj) -> i32;
    fn CGLLockContext(ctx: CglContextObj) -> i32;
    fn CGLUnlockContext(ctx: CglContextObj) -> i32;
    fn glGetIntegerv(pname: u32, data: *mut c_int);
    fn glViewport(x: c_int, y: c_int, width: c_int, height: c_int);
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glClear(mask: u32);
    fn glFlush();
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFBundleGetBundleWithIdentifier(identifier: *const c_void) -> *mut c_void;
    fn CFStringCreateWithCString(alloc: *const c_void, bytes: *const c_char, encoding: u32) -> *const c_void;
    fn CFBundleGetFunctionPointerForName(bundle: *mut c_void, name: *const c_void) -> *mut c_void;
    fn CFRelease(value: *const c_void);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorSpaceCreateWithName(name: *const c_void) -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    fn CGMainDisplayID() -> u32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFGetTypeID(value: *const c_void) -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFNumberGetValue(number: *const c_void, kind: i32, value: *mut f64) -> u8;
    fn CFDictionaryGetValue(dictionary: *const c_void, key: *const c_void) -> *const c_void;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingServices(main_port: u32, matching: *mut c_void, existing: *mut u32) -> i32;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: *const c_void,
        allocator: *const c_void,
        options: u32,
    ) -> *const c_void;
    fn IOObjectRelease(object: u32) -> i32;
}

#[link(name = "System")]
unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

// kCGLCPSwapInterval and kCGLCEMPEngine from OpenGL/OpenGL.h.
const K_CGL_CP_SWAP_INTERVAL: i32 = 222;
const K_CGL_CP_MP_ENGINE: i32 = 313;

unsafe extern "C" fn gl_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        let identifier =
            CFStringCreateWithCString(std::ptr::null(), c"com.apple.opengl".as_ptr(), 0x0800_0100);
        if identifier.is_null() {
            return std::ptr::null_mut();
        }
        let bundle = CFBundleGetBundleWithIdentifier(identifier);
        CFRelease(identifier);
        if bundle.is_null() {
            return std::ptr::null_mut();
        }
        let symbol = CFStringCreateWithCString(std::ptr::null(), name, 0x0800_0100);
        if symbol.is_null() {
            return std::ptr::null_mut();
        }
        let address = CFBundleGetFunctionPointerForName(bundle, symbol);
        CFRelease(symbol);
        address
    }
}

/// Choose HDR float pixel format then 32-bit fallback; returns (pixelFormat, bufferDepth).
unsafe fn create_pixel_format() -> (CglPixelFormatObj, i32) {
    let mut pixel_format = std::ptr::null_mut();
    let mut count = 0;
    let mut error = unsafe {
        CGLChoosePixelFormat(
            macos_config::HDR_PIXEL_FORMAT_ATTRIBUTES.as_ptr(),
            &mut pixel_format,
            &mut count,
        )
    };
    if error == 0 && !pixel_format.is_null() {
        return (pixel_format, 16);
    }
    pixel_format = std::ptr::null_mut();
    count = 0;
    error = unsafe {
        CGLChoosePixelFormat(
            macos_config::FALLBACK_PIXEL_FORMAT_ATTRIBUTES.as_ptr(),
            &mut pixel_format,
            &mut count,
        )
    };
    if error == 0 && !pixel_format.is_null() {
        (pixel_format, 8)
    } else {
        (std::ptr::null_mut(), 0)
    }
}

struct LayerIvars {
    pixel_format: usize,
    gl_context: usize,
    buffer_depth: i32,
    render_context: Mutex<Option<MpvRenderContext>>,
    update_ctx: Mutex<Option<usize>>,
    needs_flip: AtomicBool,
    force_draw: AtomicBool,
    drawable_width: AtomicU32,
    drawable_height: AtomicU32,
    #[allow(dead_code)]
    priority_lock: MainThreadPriorityLock,
}

impl LayerIvars {
    fn new() -> Self {
        let (pixel_format, buffer_depth) = unsafe { create_pixel_format() };
        let mut gl_context = std::ptr::null_mut();
        if !pixel_format.is_null() {
            unsafe {
                if CGLCreateContext(pixel_format, std::ptr::null_mut(), &mut gl_context) != 0 {
                    gl_context = std::ptr::null_mut();
                }
            }
        }
        if !gl_context.is_null() {
            unsafe {
                let swap_interval: i32 = 1;
                let _ = CGLSetParameter(gl_context, K_CGL_CP_SWAP_INTERVAL, &swap_interval);
                let _ = CGLEnable(gl_context, K_CGL_CP_MP_ENGINE);
            }
        }
        Self {
            pixel_format: pixel_format as usize,
            gl_context: gl_context as usize,
            buffer_depth,
            render_context: Mutex::new(None),
            update_ctx: Mutex::new(None),
            needs_flip: AtomicBool::new(true),
            force_draw: AtomicBool::new(true),
            drawable_width: AtomicU32::new(0),
            drawable_height: AtomicU32::new(0),
            priority_lock: MainThreadPriorityLock::new(),
        }
    }
}

impl std::fmt::Debug for LayerIvars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LayerIvars")
            .field("buffer_depth", &self.buffer_depth)
            .field("pixel_format", &self.pixel_format)
            .field("gl_context", &self.gl_context)
            .finish()
    }
}

impl Drop for LayerIvars {
    fn drop(&mut self) {
        let gl = self.gl_context as CglContextObj;
        if let Some(render) = self
            .render_context
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            render.set_update_callback(None, std::ptr::null_mut());
            if let Some(raw) = self.update_ctx.lock().unwrap_or_else(|e| e.into_inner()).take() {
                // SAFETY: callback was cleared above; the Box was created in set_render_context.
                unsafe {
                    drop(Box::from_raw(raw as *mut Weak<PlayerOpenGLLayer>));
                }
            }
            if !gl.is_null() {
                unsafe {
                    CGLLockContext(gl);
                    CGLSetCurrentContext(gl);
                }
            }
            drop(render);
            if !gl.is_null() {
                unsafe {
                    CGLSetCurrentContext(std::ptr::null_mut());
                    CGLUnlockContext(gl);
                }
            }
        }
        if !gl.is_null() {
            unsafe { CGLReleaseContext(gl) };
        }
        let pixel_format = self.pixel_format as CglPixelFormatObj;
        if !pixel_format.is_null() {
            unsafe { CGLReleasePixelFormat(pixel_format) };
        }
    }
}

define_class!(
    // SAFETY: CAOpenGLLayer has no additional subclassing requirements; no Drop on the
    // class itself (all teardown lives in LayerIvars::drop).
    #[unsafe(super(CAOpenGLLayer))]
    #[name = "NuvioPlayerOpenGLLayer"]
    #[ivars = LayerIvars]
    struct PlayerOpenGLLayer;

    impl PlayerOpenGLLayer {
        #[unsafe(method(copyCGLPixelFormatForDisplayMask:))]
        fn copy_pixel_format(&self, _mask: u32) -> *mut c_void {
            let handle = self.ivars().pixel_format as CglPixelFormatObj;
            if handle.is_null() {
                std::ptr::null_mut()
            } else {
                unsafe { CGLRetainPixelFormat(handle) }
            }
        }

        #[unsafe(method(copyCGLContextForPixelFormat:))]
        fn copy_gl_context(&self, _pixel_format: *mut c_void) -> *mut c_void {
            let handle = self.ivars().gl_context as CglContextObj;
            if handle.is_null() {
                std::ptr::null_mut()
            } else {
                unsafe { CGLRetainContext(handle) }
            }
        }

        #[unsafe(method(canDrawInCGLContext:pixelFormat:forLayerTime:displayTime:))]
        fn can_draw(
            &self,
            _ctx: *mut c_void,
            _pixel_format: *mut c_void,
            _time: f64,
            _ts: *const c_void,
        ) -> bool {
            let ivars = self.ivars();
            ivars.force_draw.load(Ordering::SeqCst) || ivars.needs_flip.load(Ordering::SeqCst)
        }

        #[unsafe(method(drawInCGLContext:pixelFormat:forLayerTime:displayTime:))]
        fn draw_in_gl(
            &self,
            _ctx: *mut c_void,
            _pixel_format: *mut c_void,
            _time: f64,
            _ts: *const c_void,
        ) {
            let ivars = self.ivars();
            ivars.needs_flip.store(false, Ordering::SeqCst);
            ivars.force_draw.store(false, Ordering::SeqCst);
            let render = ivars.render_context.lock().unwrap_or_else(|e| e.into_inner());
            let Some(render_context) = render.as_ref() else {
                unsafe {
                    glClearColor(0.0, 0.0, 0.0, 1.0);
                    glClear(0x0000_4000);
                    glFlush();
                }
                return;
            };
            let mut framebuffer: c_int = 0;
            unsafe { glGetIntegerv(0x8CA6, &mut framebuffer) };
            let width = ivars.drawable_width.load(Ordering::SeqCst) as i32;
            let height = ivars.drawable_height.load(Ordering::SeqCst) as i32;
            if width <= 1 || height <= 1 {
                unsafe {
                    glClearColor(0.0, 0.0, 0.0, 1.0);
                    glClear(0x0000_4000);
                    glFlush();
                }
                return;
            }
            unsafe { glViewport(0, 0, width, height) };
            let _ = render_context.render(framebuffer, width, height, ivars.buffer_depth);
            render_context.report_swap();
            unsafe { glFlush() };
        }
    }
);

impl PlayerOpenGLLayer {
    fn new_layer() -> Option<Retained<Self>> {
        let ivars = LayerIvars::new();
        if ivars.pixel_format == 0 || ivars.gl_context == 0 {
            return None;
        }
        let this = Self::alloc().set_ivars(ivars);
        let layer: Retained<Self> = unsafe { msg_send![super(this), init] };
        unsafe {
            let _: () = msg_send![&*layer, setAsynchronous: false];
            let _: () = msg_send![&*layer, setNeedsDisplayOnBoundsChange: true];
            if layer.ivars().buffer_depth > 8 {
                let format = NSString::from_str("RGBA16Float");
                let _: () = msg_send![&*layer, setContentsFormat: &*format];
            }
        }
        Some(layer)
    }

    fn set_drawable_size(&self, width: u32, height: u32) {
        let ivars = self.ivars();
        ivars.drawable_width.store(width, Ordering::SeqCst);
        ivars.drawable_height.store(height, Ordering::SeqCst);
        ivars.force_draw.store(true, Ordering::SeqCst);
        unsafe {
            let _: () = msg_send![self, setNeedsDisplay];
        }
    }
    fn request_render(&self) {
        let ivars = self.ivars();
        ivars.needs_flip.store(true, Ordering::SeqCst);
        ivars.force_draw.store(true, Ordering::SeqCst);
        unsafe {
            let _: () = msg_send![self, setNeedsDisplay];
        }
    }

    fn set_render_context(&self, render: Option<MpvRenderContext>) {
        let ivars = self.ivars();
        if let Some(previous) = ivars
            .render_context
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let gl = ivars.gl_context as CglContextObj;
            if !gl.is_null() {
                unsafe {
                    CGLLockContext(gl);
                    CGLSetCurrentContext(gl);
                }
            }
            previous.set_update_callback(None, std::ptr::null_mut());
            if let Some(raw) = ivars.update_ctx.lock().unwrap_or_else(|e| e.into_inner()).take() {
                // SAFETY: callback cleared above; the Box was created below.
                unsafe {
                    drop(Box::from_raw(raw as *mut Weak<PlayerOpenGLLayer>));
                }
            }
            drop(previous);
            if !gl.is_null() {
                unsafe {
                    CGLSetCurrentContext(std::ptr::null_mut());
                    CGLUnlockContext(gl);
                }
            }
        }
        if let Some(render) = render {
            let gl = ivars.gl_context as CglContextObj;
            let weak = Box::into_raw(Box::new(Weak::new(self))) as usize;
            unsafe {
                CGLLockContext(gl);
                CGLSetCurrentContext(gl);
                render.set_update_callback(
                    Some(mpv_update_callback as MpvRenderUpdateFn),
                    weak as *mut c_void,
                );
                CGLSetCurrentContext(std::ptr::null_mut());
                CGLUnlockContext(gl);
            }
            *ivars.render_context.lock().unwrap_or_else(|e| e.into_inner()) = Some(render);
            *ivars.update_ctx.lock().unwrap_or_else(|e| e.into_inner()) = Some(weak);
        }
    }
}

unsafe extern "C" fn mpv_update_callback(ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: ctx is a Box<Weak<PlayerOpenGLLayer>> kept alive until after the callback is
    // cleared in LayerIvars / set_render_context.
    let weak = std::sync::Arc::new(SendWeak(unsafe {
        (*ctx.cast::<Weak<PlayerOpenGLLayer>>()).clone()
    }));
    DispatchQueue::main().exec_async(move || {
        if let Some(layer) = weak.0.load() {
            unsafe {
                let _: () = msg_send![&*layer, setNeedsDisplay];
            }
        }
    });
}

// SAFETY: `Weak` is only cloned on mpv's worker thread and loaded/dropped on the main
// queue. Objective-C weak references and retains are thread-safe; the object itself is
// only messaged from the main thread.
struct SendWeak(Weak<PlayerOpenGLLayer>);
unsafe impl Send for SendWeak {}
unsafe impl Sync for SendWeak {}

struct ScriptHandlerIvars {
    host: Mutex<Option<StdWeak<HostState>>>,
    /// SEC-11 / R11-06: origin of the controls page (`player_http::overlay_origin`).
    origin: Option<String>,
}

define_class!(
    // SAFETY: WKScriptMessageHandler only requires the main thread and NSObject conformance.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NuvioPlayerScriptHandler"]
    #[ivars = ScriptHandlerIvars]
    struct PlayerScriptHandler;

    unsafe impl NSObjectProtocol for PlayerScriptHandler {}

    unsafe impl WKScriptMessageHandler for PlayerScriptHandler {
        #[allow(non_snake_case)]
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        unsafe fn userContentController_didReceiveScriptMessage(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            self.handle_message(message);
        }
    }
);

impl std::fmt::Debug for PlayerScriptHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PlayerScriptHandler")
    }
}

impl PlayerScriptHandler {
    fn handle_message(&self, message: &WKScriptMessage) {
        // SEC-11 / R11-06: only the controls page itself (its main frame, on its own origin) may
        // drive the player, as on Windows (`WebMessageReceived` checks the message source).
        let frame = unsafe { message.frameInfo() };
        if !is_overlay_frame(&frame, self.ivars().origin.as_deref()) {
            log::warn!("player overlay: ignored a script message from another frame or origin");
            return;
        }
        let body = unsafe { message.body() };
        let Ok(data) = (unsafe {
            NSJSONSerialization::dataWithJSONObject_options_error(&body, NSJSONWritingOptions(0))
        }) else {
            return;
        };
        let Some(text) = NSString::initWithData_encoding(NSString::alloc(), &data, 4) else {
            return;
        };
        let json = text.to_string();
        let host = self
            .ivars()
            .host
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(StdWeak::upgrade);
        if let Some(host) = host {
            host.handle_web_message(&json);
        }
    }

    fn new(host: &Arc<HostState>, origin: Option<String>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ScriptHandlerIvars {
            host: Mutex::new(Some(Arc::downgrade(host))),
            origin,
        });
        unsafe { msg_send![super(this), init] }
    }
}

/// True when `frame` is the main frame of the controls page, on the controls page's origin.
fn is_overlay_frame(frame: &WKFrameInfo, origin: Option<&str>) -> bool {
    let Some(origin) = origin else {
        return false;
    };
    if !unsafe { frame.isMainFrame() } {
        return false;
    }
    let security = unsafe { frame.securityOrigin() };
    let protocol = unsafe { security.protocol() }.to_string();
    let host = unsafe { security.host() }.to_string();
    let port = unsafe { security.port() } as i64;
    crate::player_http::is_overlay_security_origin(&protocol, &host, port, origin)
}

struct NavigationDelegateIvars {
    /// SEC-11 / R11-06: origin of the controls page (`player_http::overlay_origin`).
    origin: Option<String>,
}

define_class!(
    // SAFETY: WKNavigationDelegate only requires the main thread and NSObject conformance.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NuvioPlayerNavigationDelegate"]
    #[ivars = NavigationDelegateIvars]
    struct PlayerNavigationDelegate;

    unsafe impl NSObjectProtocol for PlayerNavigationDelegate {}

    unsafe impl WKNavigationDelegate for PlayerNavigationDelegate {
        /// SEC-11 / R11-06: the overlay never leaves its own origin and opens no new window, as
        /// the Windows host's `NavigationStarting` and `NewWindowRequested` handlers.
        #[allow(non_snake_case)]
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        unsafe fn webView_decidePolicyForNavigationAction_decisionHandler(
            &self,
            _web_view: &WKWebView,
            navigation_action: &WKNavigationAction,
            decision_handler: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let allowed = self.allows(navigation_action);
            if !allowed {
                log::warn!("player overlay: blocked a navigation away from the controls page");
            }
            decision_handler.call((if allowed {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }
    }
);

impl std::fmt::Debug for PlayerNavigationDelegate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PlayerNavigationDelegate")
    }
}

impl PlayerNavigationDelegate {
    fn allows(&self, action: &WKNavigationAction) -> bool {
        // No target frame: a request for a new window (`window.open`, `target="_blank"`).
        if unsafe { action.targetFrame() }.is_none() {
            return false;
        }
        let Some(origin) = self.ivars().origin.as_deref() else {
            return false;
        };
        let request = unsafe { action.request() };
        let Some(url) = request.URL().and_then(|url| url.absoluteString()) else {
            return false;
        };
        crate::player_http::is_same_overlay_origin(&url.to_string(), origin)
    }

    fn new(origin: Option<String>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(NavigationDelegateIvars { origin });
        unsafe { msg_send![super(this), init] }
    }
}

struct ControlsWebViewIvars;

define_class!(
    // SAFETY: WKWebView has no additional subclassing requirements here.
    #[unsafe(super(WKWebView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NuvioPlayerControlsWebView"]
    #[ivars = ControlsWebViewIvars]
    struct PlayerControlsWebView;

    impl PlayerControlsWebView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            if self.is_title_bar_point(point) {
                let view: &NSView = self;
                return view as *const NSView as *mut NSView;
            }
            unsafe { msg_send![super(self), hitTest: point] }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if self.is_title_bar_point(event.locationInWindow())
                && let Some(window) = self.window()
            {
                window.performWindowDragWithEvent(event);
                return;
            }
            unsafe {
                let _: () = msg_send![super(self), mouseDown: event];
            }
        }
    }

    unsafe impl NSObjectProtocol for PlayerControlsWebView {}
);

impl PlayerControlsWebView {
    fn is_title_bar_point(&self, point: NSPoint) -> bool {
        let Some(window) = self.window() else {
            return false;
        };
        let style = window.styleMask();
        if !style.contains(NSWindowStyleMask::Titled)
            || !style.contains(NSWindowStyleMask::FullSizeContentView)
            || style.contains(NSWindowStyleMask::FullScreen)
        {
            return false;
        }
        let bounds = self.bounds();
        let inside = point.x >= bounds.origin.x
            && point.x <= bounds.origin.x + bounds.size.width
            && point.y >= bounds.origin.y
            && point.y <= bounds.origin.y + bounds.size.height;
        if !inside {
            return false;
        }
        let layout = window.contentLayoutRect();
        point.y >= layout.origin.y + layout.size.height
    }
}

impl std::fmt::Debug for PlayerControlsWebView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PlayerControlsWebView")
    }
}

#[derive(Default)]
struct ControlsState {
    pending: Option<String>,
    last_sent: Option<String>,
}

type FullscreenObserverList = Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>;
type TrackOverrides = (Option<Vec<MpvTrack>>, Option<Vec<MpvTrack>>);

struct HostState {
    on_event: PlayerEventCallback,
    session: OnceLock<Arc<MpvSession>>,
    host_view: MainObj<NSView>,
    container: MainObj<NSView>,
    video_view: MainObj<NSView>,
    layer: MainObj<PlayerOpenGLLayer>,
    webview: MainObj<PlayerControlsWebView>,
    script_handler: MainObj<PlayerScriptHandler>,
    /// Kept alive here: `WKWebView.navigationDelegate` is a weak property.
    navigation_delegate: MainObj<PlayerNavigationDelegate>,
    controls_ready: AtomicBool,
    controls: Mutex<ControlsState>,
    cached_speed: Mutex<f64>,
    ao_is_avfoundation: AtomicBool,
    paused_cache: AtomicBool,
    window_tracking: Mutex<Option<MainThreadBound<WindowTrackingState>>>,
    key_monitor: MainObj<AnyObject>,
    resize_generation: AtomicU64,
    fullscreen_transition_active: AtomicBool,
    fullscreen_generation: AtomicU64,
    fullscreen_observers: Mutex<Option<MainThreadBound<FullscreenObserverList>>>,
    remote_commands_active: AtomicBool,
    now_playing: Mutex<NowPlayingState>,
    artwork_url: Mutex<String>,
    artwork_task: MainObj<AnyObject>,
    artwork: MainObj<AnyObject>,
    hdr_layer_key: Mutex<String>,
    hdr_state_key: Mutex<String>,
    hdr_gamma: Mutex<String>,
    hdr_primaries: Mutex<String>,
    shutting_down: AtomicBool,
    stopping: AtomicBool,
    event_thread: Mutex<Option<JoinHandle<()>>>,
    track_overrides: Mutex<TrackOverrides>,
}

#[derive(Default)]
struct NowPlayingState {
    title: String,
    subtitle: String,
    last_title: String,
    last_duration: f64,
    last_position: f64,
    last_speed: f64,
    last_paused: bool,
    last_pushed_at: Option<Instant>,
    metadata_dirty: bool,
    has_pushed: bool,
}

struct WindowTrackingState {
    monitor: Option<Retained<AnyObject>>,
    window: Option<Retained<NSWindow>>,
    edge: i32,
    start_mouse_x: f64,
    start_mouse_y: f64,
    start_frame_x: f64,
    start_frame_y: f64,
    start_frame_w: f64,
    start_frame_h: f64,
}

impl HostState {
    fn emit(&self, event: PlayerEvent) {
        (self.on_event)(event);
    }
    fn session(&self) -> Option<&Arc<MpvSession>> {
        if self.shutting_down.load(Ordering::SeqCst) {
            return None;
        }
        self.session.get()
    }
    fn request_sync(&self) {
        if let Some(session) = self.session.get() {
            session.wakeup();
        }
    }
    fn send_event(&self, kind: &str, value: f64) {
        self.emit(PlayerEvent::control(kind, value));
    }
    fn focus_controls(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        DispatchQueue::main().exec_async(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let Some(host) = weak.upgrade() else {
                return;
            };
            let Some(webview) = host.webview.clone_on_main(mtm) else {
                return;
            };
            if let Some(window) = webview.window() {
                let responder: &objc2_app_kit::NSResponder = unsafe {
                    &*(&*webview as *const PlayerControlsWebView as *const objc2_app_kit::NSResponder)
                };
                let _ = window.makeFirstResponder(Some(responder));
            }
        });
    }
    fn evaluate_webview(self: &Arc<Self>, script: String) {
        if script.is_empty() {
            return;
        }
        let weak = Arc::downgrade(self);
        DispatchQueue::main().exec_async(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let Some(host) = weak.upgrade() else {
                return;
            };
            let Some(webview) = host.webview.clone_on_main(mtm) else {
                return;
            };
            let script = NSString::from_str(&script);
            unsafe {
                webview.evaluateJavaScript_completionHandler(&script, None);
            }
        });
    }
    fn flush_controls(self: &Arc<Self>, resend_last: bool) {
        if !self.controls_ready.load(Ordering::SeqCst) {
            return;
        }
        let json = {
            let mut controls = self.controls.lock().unwrap_or_else(|e| e.into_inner());
            match controls.pending.take() {
                Some(json) => {
                    controls.last_sent = Some(json.clone());
                    Some(json)
                }
                None if resend_last => controls.last_sent.clone(),
                None => None,
            }
        };
        if let Some(json) = json.filter(|json| !json.is_empty()) {
            self.evaluate_webview(player_controls_script(&json));
        }
    }
    fn handle_web_message(self: &Arc<Self>, json: &str) {
        let Some(message) = WebMessage::parse(json) else {
            return;
        };
        match message.route() {
            WebMessageRoute::ControlsReady => {
                self.controls_ready.store(true, Ordering::SeqCst);
                self.flush_controls(true);
                self.request_sync();
            }
            WebMessageRoute::SelectSubtitleTrack(track_id) => {
                if let Some(session) = self.session() {
                    session.select_subtitle_track(track_id);
                }
                self.send_event(&message.kind, message.value);
                self.request_sync();
            }
            WebMessageRoute::SetPlaybackState { should_play, .. } => {
                if let Some(session) = self.session() {
                    if should_play && session.is_ended() {
                        session.seek_to_ms(0);
                    }
                    session.set_paused(!should_play);
                }
                self.send_event(&message.kind, message.value);
                self.request_sync();
            }
            WebMessageRoute::DragWindow => self.begin_window_tracking(0),
            WebMessageRoute::ResizeWindow(hit_test) => {
                let edge = hit_test as i32;
                if (10..=17).contains(&edge) {
                    self.begin_window_tracking(edge);
                }
            }
            WebMessageRoute::Ignore => {}
            WebMessageRoute::Forward => self.send_event(&message.kind, message.value),
        }
    }
    fn push_player_update(self: &Arc<Self>, snapshot: &PlayerPlaybackSnapshot) {
        if !self.controls_ready.load(Ordering::SeqCst) {
            return;
        }
        let mut update = PlayerUpdate::from_snapshot(snapshot);
        let (audio_override, subtitle_override) = lock(&self.track_overrides).clone();
        if let Some(audio_tracks) = audio_override {
            update.audio_tracks = audio_tracks;
        }
        if let Some(subtitle_tracks) = subtitle_override {
            update.subtitle_tracks = subtitle_tracks;
        }
        self.evaluate_webview(update.to_script());
    }
    fn host_window(&self, mtm: MainThreadMarker) -> Option<Retained<NSWindow>> {
        self.host_view.with(mtm, |view| view.window()).flatten()
    }
    fn tracking_monitor_active(&self, mtm: MainThreadMarker) -> bool {
        lock(&self.window_tracking)
            .as_ref()
            .is_some_and(|bound| bound.get(mtm).monitor.is_some())
    }
    fn schedule_controls_resize_ended(self: &Arc<Self>) {
        if !self.webview.is_some() {
            return;
        }
        let generation = self.resize_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let weak = Arc::downgrade(self);
        let when: DispatchTime = match Duration::from_millis(250).try_into() {
            Ok(when) => when,
            Err(()) => return,
        };
        let _ = DispatchQueue::main()
            .after(when, move || {
                let Some(host) = weak.upgrade() else {
                    return;
                };
                let Some(mtm) = MainThreadMarker::new() else {
                    return;
                };
                if host.resize_generation.load(Ordering::SeqCst) != generation
                    || host.shutting_down.load(Ordering::SeqCst)
                    || !host.webview.is_some()
                {
                    return;
                }
                let tracking = host.tracking_monitor_active(mtm);
                if tracking && (NSEvent::pressedMouseButtons() & 1) == 0 {
                    host.end_window_tracking(mtm);
                }
                let tracking = host.tracking_monitor_active(mtm);
                let live_resize = host
                    .host_window(mtm)
                    .is_some_and(|window| window.inLiveResize());
                if tracking
                    || live_resize
                    || host.fullscreen_transition_active.load(Ordering::SeqCst)
                {
                    host.schedule_controls_resize_ended();
                    return;
                }
                host.evaluate_webview(
                    "window.nuvioNativeResizeEnded ? window.nuvioNativeResizeEnded() : document.getElementById('playerRoot')?.classList.remove('native-resizing');"
                        .to_string(),
                );
            });
    }
    fn begin_window_tracking(self: &Arc<Self>, edge: i32) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Some(window) = self.host_window(mtm) else {
            if edge != 0 {
                self.schedule_controls_resize_ended();
            }
            return;
        };
        if (NSEvent::pressedMouseButtons() & 1) == 0 {
            if edge != 0 {
                self.schedule_controls_resize_ended();
            }
            return;
        }
        self.end_window_tracking(mtm);
        let frame = window.frame();
        let mouse = NSEvent::mouseLocation();
        let weak = Arc::downgrade(self);
        let block: RcBlock<dyn Fn(NonNull<NSEvent>) -> *mut NSEvent> =
            RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
                let Some(host) = weak.upgrade() else {
                    return event.as_ptr();
                };
                let Some(mtm) = MainThreadMarker::new() else {
                    return event.as_ptr();
                };
                let event_ref = unsafe { event.as_ref() };
                let event_window = event_ref.window(mtm);
                let tracked = lock(&host.window_tracking)
                    .as_ref()
                    .and_then(|bound| bound.get(mtm).window.as_ref().cloned());
                let same_window = match (&tracked, &event_window) {
                    (Some(tracked), Some(event_window)) => {
                        Retained::as_ptr(tracked) == Retained::as_ptr(event_window)
                    }
                    _ => false,
                };
                if !same_window || event_ref.r#type() == NSEventType::LeftMouseUp {
                    host.end_window_tracking(mtm);
                } else {
                    host.track_window_to_mouse(mtm, NSEvent::mouseLocation());
                }
                event.as_ptr()
            });
        let monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp,
                &block,
            )
        };
        *lock(&self.window_tracking) = Some(MainThreadBound::new(
            WindowTrackingState {
                monitor,
                window: Some(window),
                edge,
                start_mouse_x: mouse.x,
                start_mouse_y: mouse.y,
                start_frame_x: frame.origin.x,
                start_frame_y: frame.origin.y,
                start_frame_w: frame.size.width,
                start_frame_h: frame.size.height,
            },
            mtm,
        ));
        if edge != 0 {
            self.schedule_controls_resize_ended();
        }
    }
    fn track_window_to_mouse(self: &Arc<Self>, mtm: MainThreadMarker, mouse: NSPoint) {
        let window = lock(&self.window_tracking)
            .as_ref()
            .and_then(|bound| bound.get(mtm).window.as_ref().cloned());
        let Some(window) = window else {
            self.end_window_tracking(mtm);
            return;
        };
        let Some(host_window) = self.host_window(mtm) else {
            self.end_window_tracking(mtm);
            return;
        };
        if Retained::as_ptr(&window) != Retained::as_ptr(&host_window) {
            self.end_window_tracking(mtm);
            return;
        }
        let (edge, start_mouse_x, start_mouse_y, start_x, start_y, start_w, start_h) = {
            let guard = lock(&self.window_tracking);
            let Some(state) = guard.as_ref().map(|bound| bound.get(mtm)) else {
                return;
            };
            (
                state.edge,
                state.start_mouse_x,
                state.start_mouse_y,
                state.start_frame_x,
                state.start_frame_y,
                state.start_frame_w,
                state.start_frame_h,
            )
        };
        let dx = mouse.x - start_mouse_x;
        let dy = mouse.y - start_mouse_y;
        if edge == 0 {
            window.setFrameOrigin(NSPoint::new(start_x + dx, start_y + dy));
            return;
        }
        let left = matches!(edge, 10 | 13 | 16);
        let right = matches!(edge, 11 | 14 | 17);
        let top = matches!(edge, 12..=14);
        let bottom = matches!(edge, 15..=17);
        let aspect = window.contentAspectRatio();
        let ratio: f64 = if aspect.width > 0.0 && aspect.height > 0.0 {
            (aspect.width / aspect.height) as f32 as f64
        } else {
            (start_w / start_h.max(1.0)) as f32 as f64
        };
        let width_delta = if left {
            -dx
        } else if right {
            dx
        } else {
            0.0
        };
        let height_delta = if top {
            dy
        } else if bottom {
            -dy
        } else {
            0.0
        };
        let mut width = if (left || right) && (top || bottom) {
            start_w + (width_delta * ratio * ratio + height_delta * ratio) / (ratio * ratio + 1.0)
        } else if left || right {
            start_w + width_delta
        } else {
            (start_h + height_delta) * ratio
        };
        let visible = window
            .screen()
            .or_else(|| MainThreadMarker::new().and_then(NSScreen::mainScreen))
            .map(|screen| screen.visibleFrame())
            .unwrap_or(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)));
        if visible.size.width > 0.0 && visible.size.height > 0.0 {
            let width_limit = if left {
                start_x + start_w - visible.origin.x
            } else {
                visible.origin.x + visible.size.width - start_x
            };
            let height_limit = if top {
                visible.origin.y + visible.size.height - start_y
            } else {
                start_y + start_h - visible.origin.y
            };
            let max_width = width_limit.min(height_limit * ratio);
            width = width.min(max_width.max(start_w));
        }
        let min_size = window.minSize();
        width = width.max(min_size.width.max(min_size.height * ratio)).floor();
        let height = (((width as f32) / (ratio as f32)) as i32 as f64).max(min_size.height);
        let x = if left { start_x + start_w - width } else { start_x };
        let y = if top { start_y } else { start_y + start_h - height };
        window.setFrame_display(NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)), true);
    }
    fn end_window_tracking(self: &Arc<Self>, mtm: MainThreadMarker) {
        let Some(state) = lock(&self.window_tracking)
            .take()
            .map(|bound| bound.into_inner(mtm))
        else {
            return;
        };
        if let Some(monitor) = state.monitor.as_ref() {
            unsafe { NSEvent::removeMonitor(monitor) };
        }
        if state.edge != 0 {
            self.schedule_controls_resize_ended();
        }
    }
    fn handle_key_event(&self, pointer: *mut NSEvent) -> *mut NSEvent {
        let Some(mtm) = MainThreadMarker::new() else {
            return pointer;
        };
        let Some(event) = (unsafe { pointer.as_ref() }) else {
            return pointer;
        };
        if event.r#type() == NSEventType::KeyDown
            && self.controls_ready.load(Ordering::SeqCst)
            && let Some(webview) = self.webview.clone_on_main(mtm)
            && let Some(event_window) = event.window(mtm)
            && let Some(webview_window) = webview.window()
            && std::ptr::eq(Retained::as_ptr(&event_window), Retained::as_ptr(&webview_window))
        {
            let first_responder: *mut AnyObject = unsafe { msg_send![&*event_window, firstResponder] };
            let webview_ptr = Retained::as_ptr(&webview).cast_mut().cast::<AnyObject>();
            if std::ptr::eq(first_responder, webview_ptr) {
                let chars: *mut NSString = unsafe { msg_send![event, charactersIgnoringModifiers] };
                if !chars.is_null() {
                    let len: usize = unsafe { msg_send![chars, length] };
                    if len == 1 {
                        let key: u16 = unsafe { msg_send![chars, characterAtIndex: 0usize] };
                        if (0xF700..=0xF703).contains(&key) {
                            unsafe {
                                let _: () = msg_send![&*webview, keyDown: event];
                            }
                            return std::ptr::null_mut();
                        }
                    }
                }
            }
        }
        if event.r#type() != NSEventType::SystemDefined || event.subtype().0 != 8 {
            return pointer;
        }
        let data = event.data1();
        let key_code = ((data & 0xFFFF_0000) >> 16) as i32;
        let event_type = match key_code {
            16 => Some("keyboardToggle"),
            17 | 19 => Some("keyboardSeekForward"),
            18 | 20 => Some("keyboardSeekBack"),
            _ => None,
        };
        let Some(event_type) = event_type else {
            return pointer;
        };
        let app = NSApplication::sharedApplication(mtm);
        let Some(host_window) = self.host_window(mtm) else {
            return pointer;
        };
        if !app.isActive()
            || app
                .keyWindow()
                .is_some_and(|key| !std::ptr::eq(Retained::as_ptr(&key), Retained::as_ptr(&host_window)))
        {
            return pointer;
        }
        let key_flags = (data & 0xFFFF) as i32;
        let key_state = (key_flags & 0x0000_FF00) >> 8;
        let is_key_down = key_state == 0x0A;
        let is_repeat = (key_flags & 1) != 0;
        if is_key_down && !is_repeat && !self.remote_commands_active.load(Ordering::SeqCst) {
            self.send_event(event_type, 0.0);
        }
        std::ptr::null_mut()
    }
    fn handle_fullscreen_notification(self: &Arc<Self>, kind: u8) {
        match kind {
            0 | 2 => {
                self.fullscreen_transition_active.store(true, Ordering::SeqCst);
                let generation = self.fullscreen_generation.fetch_add(1, Ordering::SeqCst) + 1;
                let weak = Arc::downgrade(self);
                if let Ok(when) = Duration::from_millis(1250).try_into() {
                    let _ = DispatchQueue::main().after(when, move || {
                        let Some(host) = weak.upgrade() else {
                            return;
                        };
                        if host.fullscreen_generation.load(Ordering::SeqCst) != generation {
                            return;
                        }
                        host.fullscreen_transition_active.store(false, Ordering::SeqCst);
                        host.schedule_controls_resize_ended();
                    });
                }
                self.schedule_controls_resize_ended();
            }
            _ => {
                self.schedule_controls_resize_ended();
                if let Some(mtm) = MainThreadMarker::new() {
                    self.reapply_hdr_from_stored(mtm);
                }
            }
        }
    }
    fn activate_remote_commands(self: &Arc<Self>) {
        if self.remote_commands_active.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(center_cls) = AnyClass::get(c"MPRemoteCommandCenter") else {
            self.remote_commands_active.store(false, Ordering::SeqCst);
            return;
        };
        let center: *mut AnyObject = unsafe { msg_send![center_cls, sharedCommandCenter] };
        let weak = Arc::downgrade(self);
        let toggle: RcBlock<dyn Fn(*mut AnyObject) -> isize> =
            RcBlock::new(move |_event: *mut AnyObject| -> isize {
                if let Some(host) = weak.upgrade() {
                    host.send_event("keyboardToggle", 0.0);
                }
                0
            });
        let weak = Arc::downgrade(self);
        let play: RcBlock<dyn Fn(*mut AnyObject) -> isize> =
            RcBlock::new(move |_event: *mut AnyObject| -> isize {
                if let Some(host) = weak.upgrade()
                    && host.paused_cache.load(Ordering::SeqCst)
                {
                    host.send_event("keyboardToggle", 0.0);
                }
                0
            });
        let weak = Arc::downgrade(self);
        let pause: RcBlock<dyn Fn(*mut AnyObject) -> isize> =
            RcBlock::new(move |_event: *mut AnyObject| -> isize {
                if let Some(host) = weak.upgrade()
                    && !host.paused_cache.load(Ordering::SeqCst)
                {
                    host.send_event("keyboardToggle", 0.0);
                }
                0
            });
        let weak = Arc::downgrade(self);
        let next: RcBlock<dyn Fn(*mut AnyObject) -> isize> =
            RcBlock::new(move |_event: *mut AnyObject| -> isize {
                if let Some(host) = weak.upgrade() {
                    host.send_event("keyboardSeekForward", 0.0);
                }
                0
            });
        let weak = Arc::downgrade(self);
        let previous: RcBlock<dyn Fn(*mut AnyObject) -> isize> =
            RcBlock::new(move |_event: *mut AnyObject| -> isize {
                if let Some(host) = weak.upgrade() {
                    host.send_event("keyboardSeekBack", 0.0);
                }
                0
            });
        unsafe {
            let command: *mut AnyObject = msg_send![center, togglePlayPauseCommand];
            let _: *mut AnyObject = msg_send![command, addTargetWithHandler: &*toggle];
            let command: *mut AnyObject = msg_send![center, playCommand];
            let _: *mut AnyObject = msg_send![command, addTargetWithHandler: &*play];
            let command: *mut AnyObject = msg_send![center, pauseCommand];
            let _: *mut AnyObject = msg_send![command, addTargetWithHandler: &*pause];
            let command: *mut AnyObject = msg_send![center, nextTrackCommand];
            let _: *mut AnyObject = msg_send![command, addTargetWithHandler: &*next];
            let command: *mut AnyObject = msg_send![center, previousTrackCommand];
            let _: *mut AnyObject = msg_send![command, addTargetWithHandler: &*previous];
        }
        if let Some(info_cls) = AnyClass::get(c"MPNowPlayingInfoCenter") {
            let info: *mut AnyObject = unsafe { msg_send![info_cls, defaultCenter] };
            unsafe {
                let _: () = msg_send![info, setPlaybackState: 1isize];
            }
        }
    }
    fn deactivate_remote_commands(&self, mtm: MainThreadMarker) {
        if !self.remote_commands_active.swap(false, Ordering::SeqCst) {
            return;
        }
        if let Some(center_cls) = AnyClass::get(c"MPRemoteCommandCenter") {
            let center: *mut AnyObject = unsafe { msg_send![center_cls, sharedCommandCenter] };
            unsafe {
                let command: *mut AnyObject = msg_send![center, togglePlayPauseCommand];
                let _: () = msg_send![command, removeTarget: None::<&AnyObject>];
                let command: *mut AnyObject = msg_send![center, playCommand];
                let _: () = msg_send![command, removeTarget: None::<&AnyObject>];
                let command: *mut AnyObject = msg_send![center, pauseCommand];
                let _: () = msg_send![command, removeTarget: None::<&AnyObject>];
                let command: *mut AnyObject = msg_send![center, nextTrackCommand];
                let _: () = msg_send![command, removeTarget: None::<&AnyObject>];
                let command: *mut AnyObject = msg_send![center, previousTrackCommand];
                let _: () = msg_send![command, removeTarget: None::<&AnyObject>];
            }
        }
        if let Some(info_cls) = AnyClass::get(c"MPNowPlayingInfoCenter") {
            let info: *mut AnyObject = unsafe { msg_send![info_cls, defaultCenter] };
            unsafe {
                let _: () = msg_send![info, setPlaybackState: 3isize];
                let _: () = msg_send![info, setNowPlayingInfo: None::<&AnyObject>];
            }
        }
        *lock(&self.now_playing) = NowPlayingState::default();
        self.clear_now_playing_artwork(mtm);
    }
    fn clear_now_playing_artwork(&self, mtm: MainThreadMarker) {
        if let Some(task) = self.artwork_task.take_on_main(mtm) {
            unsafe {
                let _: () = msg_send![&*task, cancel];
            }
        }
        let _ = self.artwork.take_on_main(mtm);
    }
    fn push_now_playing_artwork(&self, mtm: MainThreadMarker) {
        if !self.remote_commands_active.load(Ordering::SeqCst) {
            return;
        }
        let Some(info_cls) = AnyClass::get(c"MPNowPlayingInfoCenter") else {
            return;
        };
        let artwork = self.artwork.clone_on_main(mtm);
        unsafe {
            let info: *mut AnyObject = msg_send![info_cls, defaultCenter];
            let current: *mut AnyObject = msg_send![info, nowPlayingInfo];
            let current_owned = if current.is_null() {
                None
            } else {
                Retained::retain(current)
            };
            let dict = if let Some(current) = current_owned.as_ref() {
                let copy: *mut AnyObject = msg_send![&**current, mutableCopy];
                let Some(copy) = Retained::<AnyObject>::from_raw(copy) else {
                    return;
                };
                copy
            } else {
                let Some(cls) = AnyClass::get(c"NSMutableDictionary") else {
                    return;
                };
                let dict: *mut AnyObject = msg_send![cls, dictionary];
                let Some(dict) = Retained::<AnyObject>::retain(dict) else {
                    return;
                };
                dict
            };
            let key = NSString::from_str("MPMediaItemPropertyArtwork");
            if let Some(artwork) = artwork.as_ref() {
                let art_ref: &AnyObject = artwork;
                let _: () = msg_send![&*dict, setObject: art_ref, forKey: &*key];
            } else if current_owned.is_some() {
                let _: () = msg_send![&*dict, removeObjectForKey: &*key];
            }
            let _: () = msg_send![info, setNowPlayingInfo: &*dict];
        }
    }
    fn set_now_playing_artwork_url(self: &Arc<Self>, url_string: &str) {
        let cleaned = url_string.to_string();
        let weak = Arc::downgrade(self);
        DispatchQueue::main().exec_async(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let Some(host) = weak.upgrade() else {
                return;
            };
            host.set_now_playing_artwork_url_on_main(mtm, cleaned);
        });
    }
    fn set_now_playing_artwork_url_on_main(self: &Arc<Self>, mtm: MainThreadMarker, cleaned: String) {
        if *lock(&self.artwork_url) == cleaned {
            return;
        }
        *lock(&self.artwork_url) = cleaned.clone();
        self.clear_now_playing_artwork(mtm);
        if cleaned.is_empty() {
            self.push_now_playing_artwork(mtm);
            return;
        }
        let Some(url) = NSURL::URLWithString(&NSString::from_str(&cleaned)) else {
            self.push_now_playing_artwork(mtm);
            return;
        };
        let Some(session_cls) = AnyClass::get(c"NSURLSession") else {
            return;
        };
        let session: *mut AnyObject = unsafe { msg_send![session_cls, sharedSession] };
        let weak = Arc::downgrade(self);
        let expected_url = cleaned.clone();
        let completion: RcBlock<dyn Fn(*mut AnyObject, *mut AnyObject, *mut AnyObject)> = RcBlock::new(
            move |data: *mut AnyObject, _response: *mut AnyObject, error: *mut AnyObject| {
                if !error.is_null() || data.is_null() {
                    return;
                }
                let bytes = unsafe {
                    let len: usize = msg_send![data, length];
                    let ptr: *const u8 = msg_send![data, bytes];
                    if ptr.is_null() || len == 0 {
                        return;
                    }
                    std::slice::from_raw_parts(ptr, len).to_vec()
                };
                let weak = weak.clone();
                let url_check = expected_url.clone();
                DispatchQueue::main().exec_async(move || {
                    let Some(mtm) = MainThreadMarker::new() else {
                        return;
                    };
                    let Some(host) = weak.upgrade() else {
                        return;
                    };
                    if *lock(&host.artwork_url) != url_check {
                        return;
                    }
                    let Some(data_cls) = AnyClass::get(c"NSData") else {
                        return;
                    };
                    let Some(image_cls) = AnyClass::get(c"NSImage") else {
                        return;
                    };
                    let Some(artwork_cls) = AnyClass::get(c"MPMediaItemArtwork") else {
                        return;
                    };
                    let Some(image) = (unsafe {
                        let nsdata: *mut AnyObject = msg_send![
                            data_cls,
                            dataWithBytes: bytes.as_ptr(),
                            length: bytes.len()
                        ];
                        if nsdata.is_null() {
                            return;
                        }
                        let allocated: *mut AnyObject = msg_send![image_cls, alloc];
                        let nsdata_ref: &AnyObject = &*(nsdata as *const AnyObject);
                        let image: *mut AnyObject = msg_send![allocated, initWithData: nsdata_ref];
                        if image.is_null() {
                            return;
                        }
                        Retained::<AnyObject>::from_raw(image)
                    }) else {
                        return;
                    };
                    let bounds: NSSize = unsafe { msg_send![&*image, size] };
                    let image_for_block = image.clone();
                    let request_block: RcBlock<dyn Fn(NSSize) -> *mut AnyObject> =
                        RcBlock::new(move |_size: NSSize| -> *mut AnyObject {
                            Retained::as_ptr(&image_for_block) as *mut AnyObject
                        });
                    let artwork = unsafe {
                        let allocated: *mut AnyObject = msg_send![artwork_cls, alloc];
                        let artwork: *mut AnyObject = msg_send![
                            allocated,
                            initWithBoundsSize: bounds,
                            requestHandler: &*request_block
                        ];
                        Retained::<AnyObject>::from_raw(artwork)
                    };
                    let Some(artwork) = artwork else {
                        return;
                    };
                    let _ = host.artwork_task.take_on_main(mtm);
                    host.artwork.set(artwork, mtm);
                    host.push_now_playing_artwork(mtm);
                });
            },
        );
        let task: *mut AnyObject = unsafe {
            msg_send![
                session,
                dataTaskWithURL: &*url,
                completionHandler: &*completion
            ]
        };
        if task.is_null() {
            return;
        }
        let Some(task) = (unsafe { Retained::<AnyObject>::retain(task) }) else {
            return;
        };
        unsafe {
            let _: () = msg_send![&*task, resume];
        }
        self.artwork_task.set(task, mtm);
    }
    fn set_now_playing_metadata(self: &Arc<Self>, title: &str, subtitle: &str, artwork_url: &str) {
        let mut state = lock(&self.now_playing);
        if state.title != title || state.subtitle != subtitle {
            state.title = title.to_string();
            state.subtitle = subtitle.to_string();
            state.metadata_dirty = true;
        }
        drop(state);
        self.set_now_playing_artwork_url(artwork_url);
    }
    fn hdr_screen(&self, mtm: MainThreadMarker) -> Option<Retained<NSScreen>> {
        self.host_view
            .with(mtm, |view| view.window().and_then(|window| window.screen()))
            .flatten()
            .or_else(|| NSScreen::mainScreen(mtm))
    }
    fn hdr_edr_max(&self, mtm: MainThreadMarker) -> f64 {
        let Some(screen) = self.hdr_screen(mtm) else {
            return 1.0;
        };
        let raw: f64 =
            unsafe { msg_send![&*screen, maximumPotentialExtendedDynamicRangeColorComponentValue] };
        macos_config::normalize_edr_max(raw)
    }
    fn hdr_peak_nits(&self, mtm: MainThreadMarker, edr_max: f64) -> f64 {
        let screen = self.hdr_screen(mtm);
        let display_id = screen.as_ref().map_or_else(
            || unsafe { CGMainDisplayID() },
            |screen| display_id_for_screen(screen),
        );
        let core_peak = core_display_peak_nits(display_id);
        let registry_peak = if core_peak > 0.0 {
            0.0
        } else {
            io_registry_peak_nits()
        };
        macos_config::hdr_target_peak_from_candidates(core_peak, registry_peak, edr_max)
    }
    fn configure_extended_dynamic_range(
        &self,
        mtm: MainThreadMarker,
        enabled: bool,
        primaries: &str,
        target_peak_nits: f64,
    ) {
        let metadata_max = if enabled {
            macos_config::normalized_hdr_metadata_max_nits(target_peak_nits)
        } else {
            macos_config::HDR_METADATA_MAX_NITS
        };
        let key = macos_config::edr_layer_key(enabled, Some(primaries), metadata_max);
        if *lock(&self.hdr_layer_key) == key {
            return;
        }
        let wants_sel = Sel::register(c"setWantsExtendedDynamicRangeContent:");
        let set_wants = |obj: &AnyObject| unsafe {
            let responds: bool = msg_send![obj, respondsToSelector: wants_sel];
            if responds {
                let _: () = msg_send![obj, setWantsExtendedDynamicRangeContent: true];
            }
        };
        let view = self.video_view.clone_on_main(mtm);
        let window = self.host_window(mtm);
        let host_view = self.host_view.clone_on_main(mtm);
        let layer = self.layer.clone_on_main(mtm);
        if let Some(view) = view.as_ref() {
            set_wants(view);
        }
        if let Some(window) = window.as_ref() {
            set_wants(unsafe { &*(Retained::as_ptr(window) as *const AnyObject) });
            if let Some(content) = window.contentView() {
                set_wants(unsafe { &*(Retained::as_ptr(&content) as *const AnyObject) });
            }
        }
        if let Some(host_view) = host_view.as_ref() {
            set_wants(host_view);
        }
        let Some(layer) = layer.as_ref() else {
            return;
        };
        let layer_any: &AnyObject = unsafe { &*(Retained::as_ptr(layer) as *const AnyObject) };
        set_wants(layer_any);
        let space_name = if enabled {
            if primaries.eq_ignore_ascii_case("display-p3") {
                c"kCGColorSpaceDisplayP3_PQ"
            } else {
                c"kCGColorSpaceITUR_2100_PQ"
            }
        } else {
            c"kCGColorSpaceSRGB"
        };
        unsafe {
            let cf_name = CFStringCreateWithCString(std::ptr::null(), space_name.as_ptr(), 0x0800_0100);
            let space = if cf_name.is_null() {
                std::ptr::null_mut()
            } else {
                let space = CGColorSpaceCreateWithName(cf_name);
                CFRelease(cf_name);
                space
            };
            if !space.is_null() {
                let sel = Sel::register(c"setColorspace:");
                let responds: bool = msg_send![layer_any, respondsToSelector: sel];
                if responds {
                    let space_ref: &AnyObject = &*(space as *const AnyObject);
                    let _: () = msg_send![layer_any, setColorspace: space_ref];
                }
                CGColorSpaceRelease(space);
            }
            let set_meta = Sel::register(c"setEDRMetadata:");
            let responds: bool = msg_send![layer_any, respondsToSelector: set_meta];
            if responds {
                if enabled {
                    if let Some(meta_cls) = AnyClass::get(c"CAEDRMetadata") {
                        let meta: *mut AnyObject = msg_send![
                            meta_cls,
                            HDR10MetadataWithMinLuminance: 0.0f32,
                            maxLuminance: metadata_max as f32,
                            opticalOutputScale: 1.0f32
                        ];
                        let meta_ref = if meta.is_null() { None } else { Some(&*meta) };
                        let _: () = msg_send![layer_any, setEDRMetadata: meta_ref];
                    }
                } else {
                    let _: () = msg_send![layer_any, setEDRMetadata: None::<&AnyObject>];
                }
            }
        }
        layer.request_render();
        *lock(&self.hdr_layer_key) = key;
    }
    fn apply_hdr_on_main(
        self: &Arc<Self>,
        mtm: MainThreadMarker,
        session: &MpvSession,
        gamma: &str,
        primaries: &str,
        force: bool,
    ) {
        let gamma = gamma.trim().to_ascii_lowercase();
        let primaries = primaries.trim().to_ascii_lowercase();
        if gamma.is_empty() && primaries.is_empty() {
            return;
        }
        *lock(&self.hdr_gamma) = gamma.clone();
        *lock(&self.hdr_primaries) = primaries.clone();
        let edr_max = self.hdr_edr_max(mtm);
        let screen_peak = self.hdr_peak_nits(mtm, edr_max);
        let detected = macos_config::hdr_detected(&gamma, edr_max);
        let target_primaries = macos_config::hdr_target_primaries(detected, &primaries);
        let key = macos_config::hdr_state_key(detected, &gamma, &target_primaries, edr_max, screen_peak);
        if !force && *lock(&self.hdr_state_key) == key {
            return;
        }
        *lock(&self.hdr_state_key) = key;
        let target_peak = macos_config::normalized_hdr_metadata_max_nits(screen_peak);
        self.configure_extended_dynamic_range(mtm, detected, &target_primaries, target_peak);
        for (name, value) in macos_config::hdr_target_options(detected, &target_primaries, screen_peak) {
            session.set_string(name, &value);
        }
    }
    fn apply_hdr_polled(self: &Arc<Self>, session: Arc<MpvSession>, gamma: String, primaries: String) {
        let weak = Arc::downgrade(self);
        DispatchQueue::main().exec_async(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let Some(host) = weak.upgrade() else {
                return;
            };
            host.apply_hdr_on_main(mtm, &session, &gamma, &primaries, false);
        });
    }
    fn reapply_hdr_from_stored(self: &Arc<Self>, mtm: MainThreadMarker) {
        let Some(session) = self.session.get().cloned() else {
            return;
        };
        let gamma = lock(&self.hdr_gamma).clone();
        let primaries = lock(&self.hdr_primaries).clone();
        if gamma.is_empty() && primaries.is_empty() {
            return;
        }
        self.apply_hdr_on_main(mtm, &session, &gamma, &primaries, false);
    }
    fn update_now_playing(self: &Arc<Self>, snapshot: &PlayerPlaybackSnapshot) {
        if !self.remote_commands_active.load(Ordering::SeqCst) {
            return;
        }
        let duration = snapshot.duration_ms.max(0) as f64 / 1000.0;
        let position = snapshot.position_ms.max(0) as f64 / 1000.0;
        let speed = f64::from(snapshot.speed);
        let paused = snapshot.paused;
        let weak = Arc::downgrade(self);
        DispatchQueue::main().exec_async(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let Some(host) = weak.upgrade() else {
                return;
            };
            host.update_now_playing_on_main(mtm, duration, position, speed, paused);
        });
    }
    fn update_now_playing_on_main(
        &self,
        mtm: MainThreadMarker,
        duration: f64,
        position: f64,
        speed: f64,
        paused: bool,
    ) {
        if !self.remote_commands_active.load(Ordering::SeqCst) {
            return;
        }
        let mut state = lock(&self.now_playing);
        let now = Instant::now();
        let expected = state.last_position
            + if state.last_paused {
                0.0
            } else {
                state
                    .last_pushed_at
                    .map_or(0.0, |pushed| now.duration_since(pushed).as_secs_f64())
                    * state.last_speed
            };
        let seeked = !state.has_pushed || (position - expected).abs() > 3.0;
        let title = if state.title.is_empty() {
            "Nuvio".to_string()
        } else {
            state.title.clone()
        };
        let changed = state.metadata_dirty
            || paused != state.last_paused
            || (duration - state.last_duration).abs() > 0.5
            || (speed - state.last_speed).abs() > 0.01
            || seeked
            || title != state.last_title;
        if !changed {
            return;
        }
        let Some(dict_cls) = AnyClass::get(c"NSMutableDictionary") else {
            return;
        };
        let dict = unsafe {
            let ptr: *mut AnyObject = msg_send![dict_cls, dictionary];
            Retained::<AnyObject>::retain(ptr)
        };
        let Some(dict) = dict else {
            return;
        };
        unsafe {
            let set_string = |key: &str, value: &str| {
                let key_ns = NSString::from_str(key);
                let value_ns = NSString::from_str(value);
                let _: () = msg_send![&*dict, setObject: &*value_ns, forKey: &*key_ns];
            };
            let set_double = |key: &str, value: f64| {
                let key_ns = NSString::from_str(key);
                let value_ns = NSNumber::numberWithDouble(value);
                let _: () = msg_send![&*dict, setObject: &*value_ns, forKey: &*key_ns];
            };
            set_double("MPNowPlayingInfoPropertyMediaType", 2.0);
            set_string("MPMediaItemPropertyTitle", &title);
            if !state.subtitle.is_empty() {
                set_string("MPMediaItemPropertyArtist", &state.subtitle);
            }
            if duration > 0.0 {
                set_double("MPMediaItemPropertyPlaybackDuration", duration);
            }
            set_double("MPNowPlayingInfoPropertyElapsedPlaybackTime", position);
            set_double(
                "MPNowPlayingInfoPropertyPlaybackRate",
                if paused { 0.0 } else { speed },
            );
            if let Some(artwork) = self.artwork.clone_on_main(mtm) {
                let key_ns = NSString::from_str("MPMediaItemPropertyArtwork");
                let art_ref: &AnyObject = &artwork;
                let _: () = msg_send![&*dict, setObject: art_ref, forKey: &*key_ns];
            }
        }
        if let Some(info_cls) = AnyClass::get(c"MPNowPlayingInfoCenter") {
            let info: *mut AnyObject = unsafe { msg_send![info_cls, defaultCenter] };
            unsafe {
                let _: () = msg_send![info, setNowPlayingInfo: &*dict];
                let _: () = msg_send![info, setPlaybackState: if paused { 2isize } else { 1isize }];
            }
        }
        state.metadata_dirty = false;
        state.has_pushed = true;
        state.last_title = title;
        state.last_duration = duration;
        state.last_position = position;
        state.last_speed = speed;
        state.last_paused = paused;
        state.last_pushed_at = Some(now);
    }

    fn shutdown(self: &Arc<Self>) {
        if self.shutting_down.swap(true, Ordering::SeqCst) {
            return;
        }
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(session) = self.session.get() {
            session.wakeup();
        }
        if let Some(thread) = lock(&self.event_thread).take() {
            let deadline = Instant::now() + SHUTDOWN_JOIN_TIMEOUT;
            while !thread.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
        let shared_for_main = Arc::clone(self);
        run_on_main(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            shared_for_main.end_window_tracking(mtm);
            shared_for_main.deactivate_remote_commands(mtm);
            if let Some(monitor) = shared_for_main.key_monitor.take_on_main(mtm) {
                unsafe { NSEvent::removeMonitor(&monitor) };
            }
            if let Some(observers) = lock(&shared_for_main.fullscreen_observers)
                .take()
                .map(|bound| bound.into_inner(mtm))
            {
                let center = NSNotificationCenter::defaultCenter();
                for token in observers {
                    let any: &AnyObject = unsafe { &*(Retained::as_ptr(&token) as *const AnyObject) };
                    unsafe { center.removeObserver(any) };
                }
            }
            if let Some(layer) = shared_for_main.layer.take_on_main(mtm) {
                layer.set_render_context(None);
            }
            if let Some(webview) = shared_for_main.webview.take_on_main(mtm) {
                let config = unsafe { webview.configuration() };
                let controller = unsafe { config.userContentController() };
                let name = NSString::from_str("player");
                unsafe {
                    let _: () = msg_send![&*controller, removeScriptMessageHandlerForName: &*name];
                }
                unsafe { webview.setNavigationDelegate(None) };
                webview.removeFromSuperview();
            }
            let _ = shared_for_main.script_handler.take_on_main(mtm);
            let _ = shared_for_main.navigation_delegate.take_on_main(mtm);
            if let Some(video) = shared_for_main.video_view.take_on_main(mtm) {
                video.removeFromSuperview();
            }
            if let Some(container) = shared_for_main.container.take_on_main(mtm) {
                container.removeFromSuperview();
            }
            let _ = shared_for_main.host_view.take_on_main(mtm);
            shared_for_main.clear_now_playing_artwork(mtm);
        });
        if let Some(session) = self.session.get() {
            session.terminate(SHUTDOWN_JOIN_TIMEOUT);
        }
    }
}

impl std::fmt::Debug for HostState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacHostState")
            .field("host_view", &self.host_view.is_some())
            .finish()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

unsafe fn cf_string(text: &std::ffi::CStr) -> *const c_void {
    unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), 0x0800_0100) }
}

fn cf_number_double(value: *const c_void) -> f64 {
    if value.is_null() {
        return 0.0;
    }
    unsafe {
        if CFGetTypeID(value) != CFNumberGetTypeID() {
            return 0.0;
        }
        let mut result = 0.0f64;
        if CFNumberGetValue(value, 13, &mut result) != 0 {
            result
        } else {
            0.0
        }
    }
}

fn cf_value_peak_nits(value: *const c_void) -> f64 {
    if value.is_null() {
        return 0.0;
    }
    unsafe {
        let type_id = CFGetTypeID(value);
        if type_id == CFNumberGetTypeID() {
            return cf_number_double(value);
        }
        if type_id == CFDictionaryGetTypeID() {
            for key in [c"NonReferencePeakHDRLuminance", c"DisplayBacklight"] {
                let cf_key = cf_string(key);
                let entry = CFDictionaryGetValue(value, cf_key);
                CFRelease(cf_key);
                let peak = cf_value_peak_nits(entry);
                if peak > 0.0 {
                    return peak;
                }
            }
        }
        0.0
    }
}

fn display_id_for_screen(screen: &NSScreen) -> u32 {
    unsafe {
        let description: *mut AnyObject = msg_send![screen, deviceDescription];
        if description.is_null() {
            return CGMainDisplayID();
        }
        let key = NSString::from_str("NSScreenNumber");
        let number: *mut AnyObject = msg_send![description, objectForKey: &*key];
        if number.is_null() {
            CGMainDisplayID()
        } else {
            msg_send![number, unsignedIntValue]
        }
    }
}

type CoreDisplayInfoFn = unsafe extern "C" fn(u32) -> *const c_void;

fn core_display_info_fn() -> Option<CoreDisplayInfoFn> {
    static FN: OnceLock<Option<usize>> = OnceLock::new();
    let address = *FN.get_or_init(|| unsafe {
        let handle = dlopen(
            c"/System/Library/Frameworks/CoreDisplay.framework/CoreDisplay".as_ptr(),
            1 | 4,
        );
        if handle.is_null() {
            return None;
        }
        let symbol = dlsym(handle, c"CoreDisplay_DisplayCreateInfoDictionary".as_ptr());
        if symbol.is_null() {
            None
        } else {
            Some(symbol as usize)
        }
    });
    address.map(|address| unsafe { std::mem::transmute::<usize, CoreDisplayInfoFn>(address) })
}

fn core_display_peak_nits(display_id: u32) -> f64 {
    let Some(function) = core_display_info_fn() else {
        return 0.0;
    };
    let info = unsafe { function(display_id) };
    if info.is_null() {
        return 0.0;
    }
    let peak = cf_value_peak_nits(info);
    unsafe { CFRelease(info) };
    if !peak.is_finite() || !(100.0..=10000.0).contains(&peak) {
        0.0
    } else {
        peak
    }
}

fn io_registry_peak_nits() -> f64 {
    unsafe {
        let matching = IOServiceMatching(c"IOMobileFramebufferShim".as_ptr());
        if matching.is_null() {
            return 0.0;
        }
        let mut iterator: u32 = 0;
        if IOServiceGetMatchingServices(0, matching, &mut iterator) != 0 || iterator == 0 {
            return 0.0;
        }
        let mut peak = 0.0f64;
        loop {
            let service = IOIteratorNext(iterator);
            if service == 0 {
                break;
            }
            for key in [c"IOMFBIndicatorNitsCap", c"RTPLCBLNitsCap", c"BLNitsCap"] {
                let cf_key = cf_string(key);
                let value = IORegistryEntryCreateCFProperty(service, cf_key, std::ptr::null(), 0);
                CFRelease(cf_key);
                if !value.is_null() {
                    peak = peak.max(macos_config::fixed_point_nits(cf_number_double(value)));
                    CFRelease(value);
                }
            }
            IOObjectRelease(service);
        }
        IOObjectRelease(iterator);
        peak
    }
}

/// Run a closure inline on the AppKit main thread, or synchronously on the main queue.
fn run_on_main<T: Send + 'static>(task: impl FnOnce() -> T + Send + 'static) -> T {
    if MainThreadMarker::new().is_some() {
        return task();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    DispatchQueue::main().exec_sync(move || {
        let _ = tx.send(task());
    });
    rx.recv_timeout(CREATE_TIMEOUT)
        .expect("AppKit main-thread task timed out")
}

/// The macOS embedded player host.
pub struct MacPlayer {
    shared: Arc<HostState>,
}

impl std::fmt::Debug for MacPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacPlayer").field("shared", &self.shared).finish()
    }
}

impl Drop for MacPlayer {
    fn drop(&mut self) {
        self.shared.shutdown();
    }
}

impl MacPlayer {
    fn session(&self) -> Option<&Arc<MpvSession>> {
        self.shared.session()
    }
    pub fn video_size(&self) -> (i32, i32) {
        self.session().map_or((0, 0), |session| session.video_size())
    }
}

fn search_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        dirs.push(parent.to_path_buf());
        // `.app/Contents/MacOS/<exe>` -> `.app/Contents/Frameworks` and `.app/Contents/Resources`.
        dirs.push(parent.join("../Frameworks"));
        dirs.push(parent.join("../Resources"));
        dirs.push(parent.join("../Resources/binaries"));
        dirs.push(parent.join("binaries"));
        // Dev checkouts: `target/<profile>/nuvio-desktop` -> `<repo>/apps/desktop/src-tauri/binaries`
        // where `tools/dev-stage-natives.py` stages the pinned libmpv.2.dylib.
        for ancestor in parent.ancestors().take(6) {
            dirs.push(ancestor.join("apps/desktop/src-tauri/binaries"));
            dirs.push(ancestor.join("binaries"));
        }
    }
    dirs.push(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/binaries"));
    dirs.push(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/binaries/macos"),
    );
    dirs
}

fn run_event_thread(shared: Arc<HostState>, session: Arc<MpvSession>) {
    let mut last_push: Option<Instant> = None;
    let mut dirty = true;
    let mut last_state: Option<(bool, bool, bool)> = None;
    let mut last_tracks = String::new();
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
        if let MpvEvent::PropertyChange {
            name,
            string_value,
            double_value,
            flag_value,
            ..
        } = &event
        {
            match name.as_str() {
                "current-ao" => {
                    shared
                        .ao_is_avfoundation
                        .store(string_value.as_deref() == Some("avfoundation"), Ordering::SeqCst);
                }
                "speed" => {
                    if let Some(speed) = double_value {
                        *lock(&shared.cached_speed) = *speed;
                    }
                }
                "pause" => {
                    if let Some(paused) = flag_value {
                        shared.paused_cache.store(*paused, Ordering::SeqCst);
                    }
                }
                _ => {}
            }
        }
        if let Some(player_event) = session.handle_event(&event) {
            shared.emit(player_event);
        }
        if halted() {
            break;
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
            shared.push_player_update(&snapshot);
            shared.update_now_playing(&snapshot);
            let gamma = session.string_or("video-params/gamma", "");
            let primaries = session.string_or("video-params/primaries", "");
            if !gamma.is_empty() || !primaries.is_empty() {
                shared.apply_hdr_polled(Arc::clone(&session), gamma, primaries);
            }
            last_push = Some(Instant::now());
            dirty = false;
        }
    }
}

impl PlayerBackend for MacPlayer {
    fn create(
        host: NativeHostHandle,
        cfg: PlayerInitConfig,
        on_event: PlayerEventCallback,
    ) -> Result<Self, PlayerError> {
        cfg.validate()?;
        if host.is_null() {
            return Err(PlayerError::InvalidHost("the host NSView is null".into()));
        }
        let api = match mpv_ffi::global_api() {
            Some(api) => api,
            None => mpv_ffi::load_global(&mpv_ffi::library_candidates(
                mpv_ffi::libmpv_path_override().as_deref(),
                &search_dirs(),
            ))?,
        };
        if !api.has_render_api() {
            return Err(PlayerError::MissingSymbol("mpv_render_context_create".into()));
        }
        let decoder_priority = match cfg.decoder_priority {
            DecoderPriority::HardwareOnly => 0,
            DecoderPriority::Software => 2,
            _ => 1,
        };
        let profile = MpvOptionsProfile {
            unified_memory_gpu: false,
            shader_cache_dir: None,
            d3d11_available: false,
            extra_options: macos_config::stream_option_overrides(
                &cfg.header_lines,
                cfg.lavf_options.as_deref(),
                decoder_priority,
            ),
        };
        let session = Arc::new(MpvSession::start(api, None, &cfg, &profile)?);
        let shared = Arc::new(HostState {
            on_event,
            session: OnceLock::new(),
            host_view: MainObj::new(),
            container: MainObj::new(),
            video_view: MainObj::new(),
            layer: MainObj::new(),
            webview: MainObj::new(),
            script_handler: MainObj::new(),
            navigation_delegate: MainObj::new(),
            controls_ready: AtomicBool::new(false),
            controls: Mutex::new(ControlsState::default()),
            cached_speed: Mutex::new(1.0),
            ao_is_avfoundation: AtomicBool::new(false),
            paused_cache: AtomicBool::new(!cfg.play_when_ready),
            window_tracking: Mutex::new(None),
            key_monitor: MainObj::new(),
            resize_generation: AtomicU64::new(0),
            fullscreen_transition_active: AtomicBool::new(false),
            fullscreen_generation: AtomicU64::new(0),
            fullscreen_observers: Mutex::new(None),
            remote_commands_active: AtomicBool::new(false),
            now_playing: Mutex::new(NowPlayingState::default()),
            artwork_url: Mutex::new(String::new()),
            artwork_task: MainObj::new(),
            artwork: MainObj::new(),
            hdr_layer_key: Mutex::new(String::new()),
            hdr_state_key: Mutex::new(String::new()),
            hdr_gamma: Mutex::new(String::new()),
            hdr_primaries: Mutex::new(String::new()),
            shutting_down: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
            event_thread: Mutex::new(None),
            track_overrides: Mutex::new((None, None)),
        });
        let _ = shared.session.set(Arc::clone(&session));
        let host_ptr = host.raw() as usize;
        let session_for_main = Arc::clone(&session);
        let state_for_main = Arc::clone(&shared);
        let controls_url = cfg.controls_page_url.clone();
        let setup = run_on_main(move || -> Result<(), String> {
            let mtm = MainThreadMarker::new().ok_or("not on AppKit main thread")?;
            let host_view = unsafe { Retained::retain(host_ptr as *mut NSView) }
                .ok_or_else(|| "invalid host NSView".to_string())?;
            let bounds = host_view.bounds();
            let frame = NSRect::new(
                objc2_foundation::NSPoint::new(0.0, 0.0),
                NSSize::new(bounds.size.width, bounds.size.height),
            );
            let container = NSView::initWithFrame(NSView::alloc(mtm), frame);
            container.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            container.setWantsLayer(true);
            host_view.addSubview(&container);
            let video = NSView::initWithFrame(NSView::alloc(mtm), bounds);
            video.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            video.setWantsLayer(true);
            let layer = PlayerOpenGLLayer::new_layer().ok_or("OpenGL layer unavailable")?;
            let scale = video.window().map_or(1.0, |window| window.backingScaleFactor());
            let (w, h) = macos_config::drawable_size(bounds.size.width, bounds.size.height, scale);
            layer.set_drawable_size(w.max(0) as u32, h.max(0) as u32);
            video.setLayer(Some(&layer));
            container.addSubview(&video);
            let gl = layer.ivars().gl_context as CglContextObj;
            let render = unsafe {
                CGLLockContext(gl);
                CGLSetCurrentContext(gl);
                let render = session_for_main.create_render_context_opengl(
                    gl_proc_address as unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
                    std::ptr::null_mut(),
                );
                permissive_unlock(gl);
                render
            }
            .map_err(|error| error.to_string())?;
            layer.set_render_context(Some(render));
            let overlay_origin = crate::player_http::overlay_origin(&controls_url).map(str::to_owned);
            let handler = PlayerScriptHandler::new(&state_for_main, overlay_origin.clone(), mtm);
            let config = unsafe { WKWebViewConfiguration::new(mtm) };
            let content_controller = unsafe { config.userContentController() };
            let handler_name = NSString::from_str("player");
            unsafe {
                let _: () = msg_send![
                    &*content_controller,
                    addScriptMessageHandler: &*handler,
                    name: &*handler_name
                ];
            }
            let allocated = PlayerControlsWebView::alloc(mtm);
            let webview: Retained<PlayerControlsWebView> = unsafe {
                msg_send![
                    allocated,
                    initWithFrame: bounds,
                    configuration: &*config
                ]
            };
            unsafe {
                let no = NSNumber::numberWithBool(false);
                let key = NSString::from_str("drawsBackground");
                let _: () = msg_send![&*webview, setValue: &*no, forKey: &*key];
                let _: () = msg_send![&*webview, setWantsLayer: true];
                let _: () = msg_send![
                    &*webview,
                    setAutoresizingMask: NSAutoresizingMaskOptions::ViewWidthSizable
                        | NSAutoresizingMaskOptions::ViewHeightSizable
                ];
            }
            let navigation_delegate = PlayerNavigationDelegate::new(overlay_origin, mtm);
            unsafe {
                webview.setNavigationDelegate(Some(ProtocolObject::from_ref(&*navigation_delegate)));
            }
            container.addSubview(&webview);
            let weak = Arc::downgrade(&state_for_main);
            let key_block: RcBlock<dyn Fn(NonNull<NSEvent>) -> *mut NSEvent> =
                RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
                    let Some(host) = weak.upgrade() else {
                        return event.as_ptr();
                    };
                    host.handle_key_event(event.as_ptr())
                });
            let key_monitor = unsafe {
                NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                    NSEventMask::SystemDefined | NSEventMask::KeyDown,
                    &key_block,
                )
            };
            if let Some(key_monitor) = key_monitor {
                state_for_main.key_monitor.set(key_monitor, mtm);
            }
            let center = NSNotificationCenter::defaultCenter();
            let names: [&'static NSNotificationName; 4] = unsafe {
                [
                    NSWindowWillEnterFullScreenNotification,
                    NSWindowDidEnterFullScreenNotification,
                    NSWindowWillExitFullScreenNotification,
                    NSWindowDidExitFullScreenNotification,
                ]
            };
            let mut observers = Vec::new();
            for (index, name) in names.into_iter().enumerate() {
                let weak = Arc::downgrade(&state_for_main);
                let block: RcBlock<dyn Fn(NonNull<NSNotification>)> =
                    RcBlock::new(move |_notification: NonNull<NSNotification>| {
                        if let Some(host) = weak.upgrade() {
                            host.handle_fullscreen_notification(index as u8);
                        }
                    });
                let token = unsafe {
                    center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
                };
                observers.push(token);
            }
            *lock(&state_for_main.fullscreen_observers) = Some(MainThreadBound::new(observers, mtm));
            state_for_main.activate_remote_commands();
            if let Some(url) = NSURL::URLWithString(&NSString::from_str(&controls_url)) {
                let request = NSURLRequest::requestWithURL(&url);
                unsafe {
                    let _ = webview.loadRequest(&request);
                }
            }
            state_for_main.host_view.set(host_view, mtm);
            state_for_main.container.set(container, mtm);
            state_for_main.video_view.set(video, mtm);
            state_for_main.layer.set(layer, mtm);
            state_for_main.webview.set(webview, mtm);
            state_for_main.script_handler.set(handler, mtm);
            state_for_main.navigation_delegate.set(navigation_delegate, mtm);
            Ok(())
        });
        if let Err(error) = setup {
            shared.shutdown();
            return Err(PlayerError::Platform(error));
        }
        shared.focus_controls();
        let event_shared = Arc::clone(&shared);
        let session_for_thread = Arc::clone(&session);
        let thread = std::thread::Builder::new()
            .name("nuvio-player-mac-events".into())
            .spawn(move || run_event_thread(event_shared, session_for_thread))
            .map_err(|error| {
                shared.shutdown();
                PlayerError::Platform(format!("unable to start event thread: {error}"))
            })?;
        *lock(&shared.event_thread) = Some(thread);
        Ok(Self { shared })
    }

    fn dispose(&self) {
        self.shared.shutdown();
    }
    fn update_controls_json(&self, controls_json: &str) {
        if controls_json.is_empty() || self.shared.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        self.shared
            .controls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pending = Some(controls_json.to_string());
        self.shared.flush_controls(false);
    }
    fn request_focus(&self) {
        self.shared.focus_controls();
    }
    fn layout_subviews(&self, width: u32, height: u32) {
        if self.shared.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        let shared = Arc::clone(&self.shared);
        run_on_main(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let Some(container) = shared.container.clone_on_main(mtm) else {
                return;
            };
            let Some(video) = shared.video_view.clone_on_main(mtm) else {
                return;
            };
            let Some(layer) = shared.layer.clone_on_main(mtm) else {
                return;
            };
            let webview = shared.webview.clone_on_main(mtm);
            let bounds = if width > 0 && height > 0 {
                let frame = NSRect::new(
                    objc2_foundation::NSPoint::new(0.0, 0.0),
                    NSSize::new(width as f64, height as f64),
                );
                container.setFrame(frame);
                video.setFrame(frame);
                if let Some(webview) = webview.as_ref() {
                    unsafe {
                        let _: () = msg_send![
                            &**webview,
                            setFrame: frame
                        ];
                    }
                }
                frame
            } else {
                let host_bounds = unsafe { container.superview() }
                    .map_or_else(|| container.bounds(), |superview| superview.bounds());
                container.setFrame(host_bounds);
                video.setFrame(host_bounds);
                if let Some(webview) = webview.as_ref() {
                    unsafe {
                        let _: () = msg_send![&**webview, setFrame: host_bounds];
                    }
                }
                host_bounds
            };
            let scale = video.window().map_or(1.0, |window| window.backingScaleFactor());
            let (w, h) = macos_config::drawable_size(bounds.size.width, bounds.size.height, scale);
            layer.set_drawable_size(w.max(0) as u32, h.max(0) as u32);
        });
    }
    fn reparent_surface(&self, new_host: NativeHostHandle) -> Result<(), PlayerError> {
        if new_host.is_null() {
            return Err(PlayerError::InvalidHost("the new host NSView is null".into()));
        }
        let new_host = new_host.raw() as usize;
        let shared = Arc::clone(&self.shared);
        run_on_main(move || -> Result<(), PlayerError> {
            let Some(mtm) = MainThreadMarker::new() else {
                return Err(PlayerError::InvalidHost("not on AppKit main thread".into()));
            };
            if new_host == 0 {
                return Err(PlayerError::InvalidHost("the new host NSView is null".into()));
            }
            let Some(host) = (unsafe { Retained::retain(new_host as *mut NSView) }) else {
                return Err(PlayerError::InvalidHost("the new host NSView is invalid".into()));
            };
            let Some(container) = shared.container.clone_on_main(mtm) else {
                return Err(PlayerError::InvalidHost(
                    "the player container is unavailable".into(),
                ));
            };
            container.removeFromSuperview();
            host.addSubview(&container);
            let bounds = host.bounds();
            container.setFrame(bounds);
            shared.host_view.set(host, mtm);
            Ok(())
        })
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
        let Some(session) = self.session() else {
            return;
        };
        let speed = f64::from(speed);
        let clamped = if speed.is_finite() {
            speed.clamp(0.25, 4.0)
        } else {
            1.0
        };
        let cached = lock(&self.shared.cached_speed);
        let flush_buffered_audio = self.shared.ao_is_avfoundation.load(Ordering::SeqCst)
            && !self.shared.paused_cache.load(Ordering::SeqCst)
            && (clamped - *cached).abs() >= 0.25
            && session.flag_or("seekable", false);
        if !session.set_speed_checked(clamped) {
            return;
        }
        if flush_buffered_audio {
            session.command_async(&["seek", "0", "relative+exact"]);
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
    fn set_now_playing_metadata(&self, title: &str, subtitle: &str, artwork_url: &str) {
        self.shared.set_now_playing_metadata(title, subtitle, artwork_url);
    }
    fn set_track_overrides(
        &self,
        audio_tracks: Option<Vec<MpvTrack>>,
        subtitle_tracks: Option<Vec<MpvTrack>>,
    ) {
        *lock(&self.shared.track_overrides) = (audio_tracks, subtitle_tracks);
        self.shared.request_sync();
    }
    fn is_disposed(&self) -> bool {
        self.shared.shutting_down.load(Ordering::SeqCst)
    }
    fn execute_overlay_script(&self, script: &str) {
        if script.is_empty() || self.shared.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        self.shared.evaluate_webview(script.to_string());
    }
}

fn permissive_unlock(gl: CglContextObj) {
    unsafe {
        CGLSetCurrentContext(std::ptr::null_mut());
        CGLUnlockContext(gl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_nsview_is_rejected_without_touching_appkit() {
        let result = MacPlayer::create(
            NativeHostHandle::from_raw(0),
            PlayerInitConfig::default(),
            Arc::new(|_| {}),
        );
        assert!(matches!(result, Err(PlayerError::InvalidHost(_))));
    }
}

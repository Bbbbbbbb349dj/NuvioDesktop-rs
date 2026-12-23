//! GtkGLArea manages its own framebuffer. It may change on resize, scale change or
//! reparenting, so query it in the render signal, not just once during realization.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char, c_void};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use gtk::gdk::prelude::GdkContextExt;
use gtk::prelude::*;
use gtk::{cairo, gdk};
use libloading::Library;
use nuvio_core::PlayerError;
use tokio::sync::mpsc;

use super::{Ready, complete, extent, software};
use crate::mpv_ffi::RenderDisplay;
use crate::mpv_ffi::render::Context;
use crate::mpv_session::MpvSession;

type Resolve = unsafe extern "C" fn(*const c_char) -> Option<unsafe extern "C" fn()>;
type GetInteger = unsafe extern "C" fn(u32, *mut i32);
type GetAttachment = unsafe extern "C" fn(u32, u32, u32, *mut i32);
type GetString = unsafe extern "C" fn(u32) -> *const c_char;

struct Gl {
    _library: Library,
    resolve: Resolve,
    get_integer: GetInteger,
    get_attachment: GetAttachment,
    software: bool,
}

// GTK uses EGL on Wayland (and some X11 installations), GLX on other X11 installations.
// Keep the provider loaded for at least as long as mpv can call its function pointers.
static GL: OnceLock<Option<Gl>> = OnceLock::new();

impl Gl {
    fn load() -> Option<Self> {
        for (library, current, get_proc) in [
            ("libEGL.so.1", c"eglGetCurrentContext", c"eglGetProcAddress"),
            ("libGL.so.1", c"glXGetCurrentContext", c"glXGetProcAddressARB"),
        ] {
            // SAFETY: resolve only standard EGL / GLX functions with their documented
            // prototypes; use the loader for the context GTK actually made current.
            unsafe {
                let Ok(library) = Library::new(library) else {
                    continue;
                };
                let Ok(active) =
                    library.get::<unsafe extern "C" fn() -> *mut c_void>(current.to_bytes_with_nul())
                else {
                    continue;
                };
                if active().is_null() {
                    continue;
                }
                let resolve = *library.get::<Resolve>(get_proc.to_bytes_with_nul()).ok()?;
                let get_integer = resolve(c"glGetIntegerv".as_ptr())?;
                let get_string = std::mem::transmute::<unsafe extern "C" fn(), GetString>(resolve(
                    c"glGetString".as_ptr(),
                )?);
                // GL_RENDERER is a context-owned, NUL-terminated string. On llvmpipe
                // libmpv's multipass shaders can give black frames. Only on software
                // GL request the simpler single-pass pipeline, not on physical GPUs.
                let renderer = get_string(0x1F01);
                let software =
                    !renderer.is_null() && is_software_gl(&CStr::from_ptr(renderer).to_string_lossy());
                return Some(Self {
                    _library: library,
                    resolve,
                    get_integer: std::mem::transmute::<unsafe extern "C" fn(), GetInteger>(get_integer),
                    get_attachment: std::mem::transmute::<unsafe extern "C" fn(), GetAttachment>(resolve(
                        c"glGetFramebufferAttachmentParameteriv".as_ptr(),
                    )?),
                    software,
                });
            }
        }
        None
    }
}

fn is_software_gl(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "llvmpipe",
        "softpipe",
        "swrast",
        "software rasterizer",
        "swiftshader",
    ]
    .iter()
    .any(|driver| name.contains(driver))
}

unsafe extern "C" fn resolve_gl(_: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: mpv passes a NUL-terminated OpenGL function name and GTK has made
    // the context current. Both GLX and EGL return null for unresolved symbols.
    GL.get()
        .and_then(Option::as_ref)
        .and_then(|gl| unsafe { (gl.resolve)(name) })
        .map_or(std::ptr::null_mut(), |f| f as *mut c_void)
}

struct Renderer {
    // Dropped first: libmpv may use `_display`'s native pointer until its render context is freed.
    render: Context,
    _display: gdk::Display,
    gl: &'static Gl,
    context: gdk::GLContext,
    owner: gdk::Window,
    pip: Cell<Option<PipBuffer>>,
}

#[derive(Clone, Copy)]
struct PipBuffer {
    size: [i32; 2],
    fbo: i32,
    color: i32,
    kind: i32,
}

impl Renderer {
    // GtkGLArea's FBO belongs to its original toplevel's GL share group. A
    // realized reparent keeps that context (and mpv) alive, but normal GTK 3
    // drawing then tries to blit its name from the *other* window's context.
    // Recreating the renderer instead can unload a video-only/live stream.
    // Keep GTK's direct path at home. Only for a detached PiP surface, have
    // GDK copy from the original share group into a PiP-sized Cairo group.
    fn draw_detached(&self, area: &gtk::GLArea, cr: &cairo::Context) -> Result<(), PlayerError> {
        self.context.make_current();
        let size = extent(area);
        let target = match self.pip.get().filter(|target| target.size == size) {
            Some(target) => target,
            None => {
                // In our custom draw handler GTK doesn't consume its resize flag.
                // Attach once per size, not once per frame (which reallocates).
                area.attach_buffers();
                let (mut fbo, mut color, mut kind) = (0, 0, 0);
                // SAFETY: active GtkGLArea FBO; each query writes one GLint.
                // FRAMEBUFFER, COLOR_ATTACHMENT0, OBJECT_NAME / OBJECT_TYPE.
                unsafe {
                    (self.gl.get_integer)(0x8CA6, &mut fbo);
                    (self.gl.get_attachment)(0x8D40, 0x8CE0, 0x8CD1, &mut color);
                    (self.gl.get_attachment)(0x8D40, 0x8CE0, 0x8CD0, &mut kind);
                }
                if fbo == 0 || color == 0 || !matches!(kind, 0x8D41 | 0x1702) {
                    return Err(PlayerError::Platform("missing PiP color attachment".into()));
                }
                let target = PipBuffer {
                    size,
                    fbo,
                    color,
                    kind,
                };
                self.pip.set(Some(target));
                target
            }
        };
        let [w, h] = target.size;
        self.render.draw_gl(target.fbo, w, h)?;
        cr.push_group();
        // SAFETY: the live GL area's color buffer/texture belongs to the
        // original GdkWindow and spans at least w by h. The group prevents a
        // direct blit into the wrong window. GDK handles origin and format.
        unsafe {
            cr.draw_from_gl(
                &self.owner,
                target.color,
                target.kind,
                area.scale_factor().max(1),
                0,
                0,
                w,
                h,
            );
        }
        cr.pop_group_to_source()
            .and_then(|_| cr.paint())
            .map_err(|error| PlayerError::Platform(error.to_string()))
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // The GL context used at creation must also be current for the following
        // Context::drop. The unrealize signal runs before GtkGLArea frees its context.
        self.context.make_current();
    }
}

type Slot = Rc<RefCell<Option<Renderer>>>;

fn realize(area: &gtk::GLArea, session: &MpvSession, slot: &Slot, ready: &Ready) -> Result<(), PlayerError> {
    area.make_current();
    if let Some(error) = area.error() {
        return Err(PlayerError::Platform(error.to_string()));
    }
    let context = area
        .context()
        .ok_or_else(|| PlayerError::Platform("missing GTK GL context".into()))?;
    let owner = context
        .window()
        .ok_or_else(|| PlayerError::Platform("missing GL window".into()))?;
    let gl = GL
        .get_or_init(Gl::load)
        .as_ref()
        .ok_or_else(|| PlayerError::Platform("no EGL/GLX resolver".into()))?;
    let handle = session.render_handle()?;
    let (wake, mut updates) = mpsc::channel(1);
    let display = context.display().unwrap_or_else(|| area.display());
    // LXV-01: on a software GL context (llvmpipe, no GPU) VA-API interop cannot work, and
    // libva-wayland 2.20 crashes in `vaInitialize` on such a compositor's `wl_display` (seen
    // under nested Weston on Ubuntu 24.04). Pass the native display only with a GPU.
    let native = if gl.software {
        log::info!("software OpenGL: libmpv hardware decoding interop is off");
        None
    } else {
        native_display(&display)
    };
    let render = Context::opengl(handle.clone(), wake, resolve_gl, native)?;
    session.set_software_gl(gl.software);
    *slot.borrow_mut() = Some(Renderer {
        render,
        _display: display,
        gl,
        context,
        owner,
        pip: Cell::new(None),
    });
    let weak = area.downgrade();
    let state = Rc::downgrade(slot);
    glib::MainContext::default().spawn_local(async move {
        while updates.recv().await.is_some() {
            let Some(area) = weak.upgrade() else { break };
            if !area.is_realized() {
                break;
            }
            if area.is_drawable() && !minimized(&area) {
                area.queue_render();
            } else if let Some(state) = state.upgrade()
                && let Some(renderer) = state.borrow().as_ref()
            {
                // A minimized GTK window doesn't get frame clock ticks. Consume frames
                // without drawing, rather than stalling mpv's video output thread.
                renderer.context.make_current();
                let _ = renderer.render.skip();
            }
        }
    });
    log::info!("Linux video output: libmpv OpenGL (GtkGLArea)");
    complete(ready, Ok(()), &handle);
    Ok(())
}

/// RLX-03: libmpv's `render.h` takes the X11 `Display*` (`MPV_RENDER_PARAM_X11_DISPLAY`) or the
/// `wl_display*` (`MPV_RENDER_PARAM_WL_DISPLAY`) "for hwdec"; mpv's VA-API interop opens its VA
/// display from it (`hwdec_vaapi.c`). Both belong to the `GdkDisplay`, which `Renderer` keeps alive
/// until after the render context is freed. Other GDK backends pass nothing.
fn native_display(display: &gdk::Display) -> Option<(RenderDisplay, NonNull<std::ffi::c_void>)> {
    let kind = RenderDisplay::from_gdk_display_type(display.type_().name())?;
    let pointer: *mut std::ffi::c_void = match kind {
        RenderDisplay::X11 => {
            let x11 = display.downcast_ref::<gdkx11::X11Display>()?;
            // SAFETY: `gdk_x11_display_get_xdisplay` returns the display's own Xlib connection;
            // GDK closes it only when the `GdkDisplay` is finalized.
            unsafe { x11.xdisplay() }.cast()
        }
        // SAFETY: the GType name says this is a `GdkWaylandDisplay`;
        // `gdk_wayland_display_get_wl_display` returns its connection, owned by GDK.
        RenderDisplay::Wayland => {
            unsafe { gdk_wayland_sys::gdk_wayland_display_get_wl_display(display.as_ptr().cast()) }.cast()
        }
        // Only the shared pictures of the GPUI app use it; GDK never names it.
        RenderDisplay::Drm => return None,
    };
    let native = NonNull::new(pointer);
    if native.is_none() {
        log::warn!("GDK returned no native {kind:?} display; libmpv hardware decoding interop is off");
    }
    native.map(|pointer| (kind, pointer))
}

fn minimized(area: &gtk::GLArea) -> bool {
    area.toplevel()
        .and_then(|top| top.window())
        .is_some_and(|window| window.state().contains(gdk::WindowState::ICONIFIED))
}

pub(super) fn attach(host: &gtk::Box, session: Arc<MpvSession>, ready: Ready) {
    let area = gtk::GLArea::new();
    area.set_auto_render(false);
    area.set_vexpand(true);
    area.set_hexpand(true);
    let slot: Slot = Rc::new(RefCell::new(None));
    let state = slot.clone();
    let host_ref = host.downgrade();
    area.connect_realize(move |area| {
        if let Err(error) = realize(area, &session, &state, &ready) {
            log::warn!("OpenGL video initialization failed ({error}); trying software rendering");
            let host_ref = host_ref.clone();
            let area_ref = area.downgrade();
            let session = session.clone();
            let ready = ready.clone();
            // Do not change the child hierarchy inside GtkWidget::realize.
            glib::idle_add_local_once(move || {
                let (Some(host), Some(area)) = (host_ref.upgrade(), area_ref.upgrade()) else {
                    return;
                };
                host.remove(&area);
                let result = session
                    .render_handle()
                    .and_then(|handle| software::attach(&host, handle, ready.clone()));
                if let Err(error) = result
                    && let Some(callback) = ready.borrow_mut().take()
                {
                    callback(Err(error));
                }
            });
        }
    });
    let state = slot.clone();
    area.connect_unrealize(move |_| {
        state.borrow_mut().take();
    });
    let state = slot.clone();
    area.connect_draw(move |area, cr| {
        let state = state.borrow();
        let Some(renderer) = state.as_ref() else {
            return glib::Propagation::Proceed;
        };
        let Some(current) = area.toplevel().and_then(|top| top.window()) else {
            return glib::Propagation::Proceed;
        };
        if current == renderer.owner {
            renderer.pip.set(None);
            return glib::Propagation::Proceed;
        }
        let previous = gdk::GLContext::current();
        if let Err(error) = renderer.draw_detached(area, cr) {
            log::error!("PiP video frame: {error}");
        }
        if let Some(previous) = previous {
            previous.make_current();
        } else {
            gdk::GLContext::clear_current();
        }
        glib::Propagation::Stop
    });
    area.connect_render(move |area, _| {
        if let Some(renderer) = slot.borrow().as_ref() {
            let mut fbo = 0;
            // SAFETY: GtkGLArea has bound its framebuffer on this thread. The query
            // GL_FRAMEBUFFER_BINDING returns one GLint.
            unsafe { (renderer.gl.get_integer)(0x8CA6, &mut fbo) };
            let [w, h] = extent(area);
            if let Err(error) = renderer.render.draw_gl(fbo, w, h) {
                log::error!("OpenGL video frame: {error}");
            }
            // libmpv unbinds the framebuffer. Restore GTK's target before returning.
            area.attach_buffers();
        }
        glib::Propagation::Stop
    });
    host.add(&area);
    area.show();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_gpu_scaling_for_hardware_renderers() {
        assert!(is_software_gl("llvmpipe (LLVM 19.1.7, 256 bits)"));
        assert!(is_software_gl("Google SwiftShader"));
        assert!(!is_software_gl("Mesa Intel(R) Iris(R) Xe Graphics"));
        assert!(!is_software_gl(
            "AMD Radeon RX 7900 XTX (radeonsi, navi31, LLVM 19)"
        ));
    }
}

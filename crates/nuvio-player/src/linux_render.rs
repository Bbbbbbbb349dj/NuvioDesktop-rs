//! A GTK-owned video surface. Neither X11 child IDs nor a separate mpv window are needed;
//! the same widget can be placed below WebKit on X11 and Wayland.
//!
//! libmpv notifies the main context through a capacity-one queue. Never call GTK from its
//! callback, wait for the UI from mpv's video thread, or make synchronous client calls from
//! the GTK render thread. See libmpv/render.h, "Threading" and "Context and handle lifecycle".

mod opengl;
mod software;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use nuvio_core::PlayerError;

use crate::mpv_ffi::MpvHandle;
use crate::mpv_session::MpvSession;

type Completion = Box<dyn FnOnce(Result<(), PlayerError>)>;
type Ready = Rc<RefCell<Option<Completion>>>;

/// Attach and show the returned widget before waiting for `ready` on the player worker.
/// The first loadfile command must not race the creation of the render context.
pub(crate) fn new(
    session: Arc<MpvSession>,
    ready: impl FnOnce(Result<(), PlayerError>) + 'static,
) -> Result<gtk::Widget, PlayerError> {
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    host.set_hexpand(true);
    host.set_vexpand(true);
    let ready: Ready = Rc::new(RefCell::new(Some(Box::new(ready))));
    if std::env::var_os("NUVIO_RS_SOFTWARE_RENDER").is_some_and(|v| v == "1") {
        software::attach(&host, session.render_handle()?, ready)?;
    } else {
        opengl::attach(&host, session, ready);
    }
    host.show();
    Ok(host.upcast())
}

fn complete(ready: &Ready, result: Result<(), PlayerError>, handle: &MpvHandle) {
    if let Some(callback) = ready.borrow_mut().take() {
        callback(result);
    } else if let Err(error) = result {
        log::error!("Failed to restore the video surface: {error}");
    } else {
        // GTK normally preserves realization when reparenting a live widget into PiP. If
        // it cannot, freeing the previous renderer disables video; reselect it without a
        // second loadfile, losing the playhead, or restarting the audio track. Setting
        // vid=auto doesn't select a track mid-stream once mpv has switched it to "no".
        let _ = handle.command_async(0, &["cycle", "video"]);
    }
}

fn extent(area: &impl IsA<gtk::Widget>) -> [i32; 2] {
    let scale = area.scale_factor().max(1);
    [area.allocated_width(), area.allocated_height()].map(|n| n.max(1).saturating_mul(scale))
}

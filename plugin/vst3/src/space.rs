//! On Linux the plugin's window takes the keys typed over it, and VST3 has no way to give one back to the host.
//! The space bar is the host's: it is sent to the window that contains the plugin's.

use nih_plug::prelude::*;
use std::any::Any;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

/// The host's window, 0 when not known.
#[derive(Default)]
pub struct Space(AtomicU32);

pub struct Frame {
    pub inner: Box<dyn Editor>,
    pub space: Arc<Space>,
}
impl Editor for Frame {
    fn spawn(&self, parent: ParentWindowHandle, context: Arc<dyn GuiContext>) -> Box<dyn Any + Send> {
        if let ParentWindowHandle::X11Window(id) = &parent {
            self.space.0.store(*id, Relaxed);
        }
        self.inner.spawn(parent, context)
    }
    fn size(&self) -> (u32, u32) {
        self.inner.size()
    }
    fn set_scale_factor(&self, factor: f32) -> bool {
        self.inner.set_scale_factor(factor)
    }
    fn param_value_changed(&self, id: &str, v: f32) {
        self.inner.param_value_changed(id, v)
    }
    fn param_modulation_changed(&self, id: &str, v: f32) {
        self.inner.param_modulation_changed(id, v)
    }
    fn param_values_changed(&self) {
        self.inner.param_values_changed()
    }
}

impl Space {
    pub fn press(&self) {
        let id = self.0.load(Relaxed);
        #[cfg(target_os = "linux")]
        if id != 0 {
            let _ = send(id);
        }
        let _ = id;
    }
}

#[cfg(target_os = "linux")]
fn send(mut w: u32) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::*;
    let (c, screen) = x11rb::connect(None)?;
    let root = c.setup().roots[screen].root;
    // up to the application's own window, below the window manager's
    while c.get_property(false, w, AtomEnum::WM_CLASS, AtomEnum::ANY, 0, 1)?.reply()?.type_ == 0 {
        w = c.query_tree(w)?.reply()?.parent;
        if w == root || w == 0 {
            return Ok(());
        }
    }
    let (min, max) = (c.setup().min_keycode, c.setup().max_keycode);
    let map = c.get_keyboard_mapping(min, max - min + 1)?.reply()?;
    let per = map.keysyms_per_keycode.max(1) as usize;
    let Some(k) = map.keysyms.chunks(per).position(|k| k[0] == 0x20) else { return Ok(()) };
    for kind in [KEY_PRESS_EVENT, KEY_RELEASE_EVENT] {
        let e = KeyPressEvent {
            response_type: kind,
            detail: min + k as u8,
            sequence: 0,
            time: x11rb::CURRENT_TIME,
            root,
            event: w,
            child: 0,
            root_x: 1,
            root_y: 1,
            event_x: 1,
            event_y: 1,
            state: KeyButMask::default(),
            same_screen: true,
        };
        c.send_event(false, w, EventMask::NO_EVENT, e)?;
    }
    // wait until the server has them before leaving
    c.get_input_focus()?.reply()?;
    Ok(())
}

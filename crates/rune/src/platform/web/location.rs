//! Browser history (`popstate` / `hashchange`) listener guard and URL synchronization for
//! [`Running`].

use std::{cell::RefCell, rc::Weak, sync::Arc};

use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use rune_window::window::Window;

use crate::platform::web_history::UrlSyncOutcome;

use super::{Draw, Running, page, platform};

/// Guard keeping `window` `popstate` and `hashchange` listeners and the host's programmatic URL
/// sync hook active while a web app or sibling island is running, removing all of them on drop.
pub(super) struct LocationWatch {
    dispose: js_sys::Function,
    _panic_cleanup: super::panic_hook::CleanupGuard,
    _cb: Closure<dyn FnMut(String)>,
    sync_id: u64,
}

impl LocationWatch {
    pub(super) fn start(running: Weak<RefCell<Option<Running>>>, window: Arc<Window>) -> Self {
        let (cb_running, cb_window) = (running.clone(), window.clone());
        let cb = Closure::<dyn FnMut(String)>::new(move |href: String| {
            if super::panic_hook::is_panicked() { return; }
            crate::platform::web_history::set_live_page_url(Some(&href));
            if super::entry::busy(&cb_running) {
                page::defer_url_sync(&href);
                return;
            }
            super::entry::with_running(&cb_running, |r| {
                let _island = r.panic_target.enter();
                let _phase = super::panic_hook::enter_phase(crate::PanicPhase::Handler);
                if r.on_location_change(&href) {
                    r.request_redraw(&cb_window);
                }
            });
        });
        let dispose = platform::watch_location(cb.as_ref().unchecked_ref());
        let sync_id = page::register_url_sync(move |href| {
            if super::panic_hook::is_panicked() {
                return UrlSyncOutcome::Gone;
            }
            if running.strong_count() == 0 {
                return UrlSyncOutcome::Gone;
            }
            let synced = super::entry::with_running(&running, |r| {
                let _island = r.panic_target.enter();
                let _phase = super::panic_hook::enter_phase(crate::PanicPhase::Update);
                if r.sync_programmatic_url(href) {
                    r.request_redraw(&window);
                }
            });
            if synced.is_some() { UrlSyncOutcome::Synced } else { UrlSyncOutcome::Deferred }
        });
        let cleanup_dispose = dispose.clone();
        let _panic_cleanup = super::panic_hook::register_cleanup(move || {
            page::unregister_url_sync(sync_id);
            cleanup_dispose.call0(&JsValue::UNDEFINED).ok();
        });
        Self { dispose, _panic_cleanup, _cb: cb, sync_id }
    }
}

impl Drop for LocationWatch {
    fn drop(&mut self) {
        page::unregister_url_sync(self.sync_id);
        self.dispose.call0(&JsValue::UNDEFINED).ok();
    }
}

impl Running {
    /// Applies a browser `popstate` / `hashchange` URL change, returning whether to request a frame.
    pub(super) fn on_location_change(&mut self, href: &str) -> bool {
        if matches!(self.draw, Draw::TerminalFailed) {
            return false;
        }
        if !self.app.apply_url_change(href) {
            return false;
        }
        self.frame_touch.mark_full();
        true
    }

    /// Synchronizes `Cx::current_url` after a programmatic `rune::web::push_url` /
    /// `rune::web::replace_url`, returning whether to request a redraw.
    pub(super) fn sync_programmatic_url(&mut self, href: &str) -> bool {
        if matches!(self.draw, Draw::TerminalFailed) {
            return false;
        }
        let changed = self.app.rt_mut().sync_programmatic_url(href);
        let in_canvas_changed = self.in_canvas.manager.sync_programmatic_url(href);
        if !changed && !in_canvas_changed && !self.app.rt().needs_commit() {
            return false;
        }
        self.frame_touch.mark_full();
        true
    }
}

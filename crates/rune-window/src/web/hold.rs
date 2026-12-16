//! Holding event-loop turns while the host runs app code outside one.
//!
//! A DOM callback that drives the app directly (a text bridge message, page lifecycle, network
//! change) runs outside any loop turn. If the app then calls page JavaScript that fires a DOM
//! event synchronously (blurring a field focuses the canvas), that event's wake would start a
//! turn nested inside the callback, which re-borrows state the callback holds. While a
//! [`WakeHold`] lives, every loop on this thread queues its wakes instead and runs them once the
//! outermost hold drops.

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

thread_local! {
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    static HELD: RefCell<Vec<(usize, Rc<dyn Fn()>)>> = const { RefCell::new(Vec::new()) };
}

/// Defers every web event loop's wakes on this thread until the outermost hold drops.
#[must_use = "wakes are held only while the guard lives"]
pub struct WakeHold {
    _not_send: PhantomData<*const ()>,
}

/// Starts a [`WakeHold`]. Take it before borrowing app state from a DOM callback that runs
/// outside a loop turn, and drop it after that borrow ends.
pub fn hold_wakes() -> WakeHold {
    DEPTH.with(|depth| depth.set(depth.get().saturating_add(1)));
    WakeHold { _not_send: PhantomData }
}

impl Drop for WakeHold {
    fn drop(&mut self) {
        let depth = DEPTH.with(|depth| {
            let next = depth.get().saturating_sub(1);
            depth.set(next);
            next
        });
        if depth > 0 {
            return;
        }
        let held = HELD.with(|held| std::mem::take(&mut *held.borrow_mut()));
        if std::thread::panicking() {
            return;
        }
        for (_, wake) in held {
            wake();
        }
    }
}

/// Queues `wake` once per `key` while a hold lives and returns true; returns false when no hold
/// is open.
pub(crate) fn defer(key: usize, wake: impl FnOnce() -> Rc<dyn Fn()>) -> bool {
    if DEPTH.with(Cell::get) == 0 {
        return false;
    }
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        if !held.iter().any(|(queued, _)| *queued == key) {
            held.push((key, wake()));
        }
    });
    true
}

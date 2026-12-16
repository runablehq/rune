//! The one way a DOM callback outside an event-loop turn reaches the running app.

use std::cell::RefCell;
use std::rc::Weak;

use super::Running;

/// Runs `f` on the running app from a DOM callback that is not inside an event-loop turn (the
/// text bridge, page lifecycle, network, location, fonts). Every loop's wakes are held until the
/// borrow ends, so a DOM event the app fires synchronously, such as the canvas `focus` a field
/// blur causes, waits for the next turn instead of re-entering mid-borrow. Returns `None` when
/// the app is gone, not started, or already borrowed (a DOM event fired synchronously while the
/// app runs).
pub(super) fn with_running<R>(
    running: &Weak<RefCell<Option<Running>>>,
    f: impl FnOnce(&mut Running) -> R,
) -> Option<R> {
    let _hold = rune_window::platform::web::hold_wakes();
    let cell = running.upgrade()?;
    let mut guard = cell.try_borrow_mut().ok()?;
    let r = guard.as_mut()?;
    Some(f(r))
}

/// True while the app is borrowed, so a callback can defer its work to the next turn.
pub(super) fn busy(running: &Weak<RefCell<Option<Running>>>) -> bool {
    running.upgrade().is_some_and(|cell| cell.try_borrow().is_err())
}

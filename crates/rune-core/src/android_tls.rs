use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::AccessError;

static NEXT_SLOT: AtomicUsize = AtomicUsize::new(0);

struct Bank {
    slots: RefCell<Vec<Option<Rc<dyn Any>>>>,
}

impl Bank {
    const fn new() -> Self {
        Self {
            slots: RefCell::new(Vec::new()),
        }
    }
}

impl Drop for Bank {
    fn drop(&mut self) {
        for _ in 0..4 {
            let mut any = false;
            let len = self.slots.get_mut().len();
            for i in 0..len {
                let entry = self.slots.get_mut()[i].take();
                if let Some(rc) = entry {
                    any = true;
                    drop(rc);
                }
            }
            if !any {
                break;
            }
        }
    }
}

std::thread_local! {
    static BANK: Bank = const { Bank::new() };
}

#[cfg(not(target_os = "android"))]
pub type ThreadLocalKey<T> = std::thread::LocalKey<T>;

#[cfg(target_os = "android")]
pub type ThreadLocalKey<T> = LocalKey<T>;

pub struct LocalKey<T: 'static> {
    slot: AtomicUsize,
    init: fn() -> T,
}

impl<T: 'static> LocalKey<T> {
    pub const fn new(init: fn() -> T) -> Self {
        Self {
            slot: AtomicUsize::new(0),
            init,
        }
    }

    #[inline]
    fn slot_index(&self) -> usize {
        let id = self.slot.load(Ordering::Acquire);
        if id != 0 {
            return id - 1;
        }
        let assigned = NEXT_SLOT.fetch_add(1, Ordering::Relaxed) + 1;
        match self
            .slot
            .compare_exchange(0, assigned, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => assigned - 1,
            Err(existing) => existing - 1,
        }
    }

    pub fn try_with<F, R>(&'static self, f: F) -> Result<R, AccessError>
    where
        F: FnOnce(&T) -> R,
    {
        let idx = self.slot_index();
        BANK.try_with(|bank| {
            let existing = {
                let slots = bank.slots.borrow();
                slots.get(idx).and_then(|entry| entry.as_ref().cloned())
            };
            let rc = match existing {
                Some(rc) => rc,
                None => {
                    let created: Rc<dyn Any> = Rc::new((self.init)());
                    let mut slots = bank.slots.borrow_mut();
                    if slots.len() <= idx {
                        slots.resize(idx + 1, None);
                    }
                    if let Some(prev) = slots[idx].as_ref() {
                        Rc::clone(prev)
                    } else {
                        slots[idx] = Some(Rc::clone(&created));
                        created
                    }
                }
            };
            let value = rc.downcast_ref::<T>().expect("android_tls slot type mismatch");
            f(value)
        })
    }

    pub fn with<F, R>(&'static self, f: F) -> R
    where
        F: FnOnce(&T) -> R,
    {
        self.try_with(f)
            .expect("cannot access a Thread Local Storage value during or after destruction")
    }
}

impl<T: Copy + 'static> LocalKey<Cell<T>> {
    pub fn get(&'static self) -> T {
        self.with(Cell::get)
    }
}

impl<T: 'static> LocalKey<Cell<T>> {
    pub fn set(&'static self, value: T) {
        self.with(|c| c.set(value));
    }

    pub fn replace(&'static self, value: T) -> T {
        self.with(|c| c.replace(value))
    }

    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(Cell::take)
    }

    pub fn update(&'static self, f: impl FnOnce(T) -> T) -> T
    where
        T: Copy,
    {
        self.with(|c| {
            let next = f(c.get());
            c.set(next);
            next
        })
    }
}

impl<T: 'static> LocalKey<RefCell<T>> {
    pub fn with_borrow<F, R>(&'static self, f: F) -> R
    where
        F: FnOnce(&T) -> R,
    {
        self.with(|c| f(&c.borrow()))
    }

    pub fn with_borrow_mut<F, R>(&'static self, f: F) -> R
    where
        F: FnOnce(&mut T) -> R,
    {
        self.with(|c| f(&mut c.borrow_mut()))
    }

    pub fn set(&'static self, value: T) {
        self.with_borrow_mut(|v| *v = value);
    }

    pub fn replace(&'static self, value: T) -> T {
        self.with(|c| c.replace(value))
    }

    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(RefCell::take)
    }
}

#[doc(hidden)]
#[macro_export]
macro_rules! __android_thread_local_impl {
    () => {};
    ($(#[$attr:meta])* $vis:vis static $name:ident : $ty:ty = const { $init:expr }; $($rest:tt)*) => {
        $(#[$attr])*
        $vis static $name: $crate::android_tls::LocalKey<$ty> =
            $crate::android_tls::LocalKey::new(|| $init);
        $crate::__android_thread_local_impl!($($rest)*);
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident : $ty:ty = const { $init:expr }) => {
        $(#[$attr])*
        $vis static $name: $crate::android_tls::LocalKey<$ty> =
            $crate::android_tls::LocalKey::new(|| $init);
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident : $ty:ty = $init:expr; $($rest:tt)*) => {
        $(#[$attr])*
        $vis static $name: $crate::android_tls::LocalKey<$ty> =
            $crate::android_tls::LocalKey::new(|| $init);
        $crate::__android_thread_local_impl!($($rest)*);
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident : $ty:ty = $init:expr) => {
        $(#[$attr])*
        $vis static $name: $crate::android_tls::LocalKey<$ty> =
            $crate::android_tls::LocalKey::new(|| $init);
    };
}

#[macro_export]
macro_rules! thread_local {
    ($($tt:tt)*) => {
        #[cfg(not(target_os = "android"))]
        ::std::thread_local! { $($tt)* }
        #[cfg(target_os = "android")]
        $crate::__android_thread_local_impl! { $($tt)* }
    };
}

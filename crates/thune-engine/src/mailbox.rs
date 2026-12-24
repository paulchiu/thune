use std::{
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};

/// Holds at most one boxed value. Putting a new one replaces any that nobody took.
pub(crate) struct Mailbox<T>(AtomicPtr<T>);

impl<T> Mailbox<T> {
    pub fn new() -> Self {
        Self(AtomicPtr::new(ptr::null_mut()))
    }

    /// Returns the value that was waiting, so the caller decides where it is freed.
    pub fn put(&self, value: Box<T>) -> Option<Box<T>> {
        self.swap(Box::into_raw(value))
    }

    /// Never blocks, allocates or frees.
    pub fn take(&self) -> Option<Box<T>> {
        self.swap(ptr::null_mut())
    }

    fn swap(&self, new: *mut T) -> Option<Box<T>> {
        let old = self.0.swap(new, Ordering::AcqRel);
        // SAFETY: every non-null pointer stored here came from `Box::into_raw`, and swapping it out
        // makes this the only owner.
        (!old.is_null()).then(|| unsafe { Box::from_raw(old) })
    }
}

impl<T> Drop for Mailbox<T> {
    fn drop(&mut self) {
        self.take();
    }
}

// SAFETY: a mailbox only moves whole values between threads and never shares a reference to one.
unsafe impl<T: Send> Sync for Mailbox<T> {}

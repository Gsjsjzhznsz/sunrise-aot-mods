//! What a module's behaviours queue for its tick (`Queue`): a behaviour can't change the world itself (it can't hurt,
//! give effects, take an item off the ground...), so it pushes what it wants done, and the module's tick takes the lot
//! and does it (docs/CONVENTIONS.md, "Shared state").
//!
//! A queue is emptied when a world opens or closes (`crate::state::forget_all`): what it held named the entities of the
//! world before.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::sync::Locked;

/// A list of `T` pushed by behaviours and taken all at once by the tick.
pub struct Queue<T> {
    items: Mutex<Vec<T>>,
    joined: AtomicBool,
}

impl<T: Send + 'static> Queue<T> {
    pub const fn new() -> Self {
        Queue {
            items: Mutex::new(Vec::new()),
            joined: AtomicBool::new(false),
        }
    }

    /// Adds `item` for the next `take`.
    pub fn push(&'static self, item: T) {
        if !self.joined.swap(true, Ordering::AcqRel) {
            crate::state::join(self);
        }
        self.items.locked().push(item);
    }

    /// What was pushed since the last call, in order.
    pub fn take(&self) -> Vec<T> {
        std::mem::take(&mut *self.items.locked())
    }
}

impl<T: Send + 'static> Default for Queue<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Send> crate::state::Forget for Queue<T> {
    fn forget(&self, _: u32) {}
    fn forget_all(&self) {
        self.items.locked().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_pushed_is_taken_once_in_order() {
        static Q: Queue<i32> = Queue::new();
        Q.push(1);
        Q.push(2);
        assert_eq!(Q.take(), vec![1, 2]);
        assert!(Q.take().is_empty());
        Q.push(3);
        crate::state::Forget::forget_all(&Q);
        assert!(Q.take().is_empty(), "a world closing empties it");
    }
}

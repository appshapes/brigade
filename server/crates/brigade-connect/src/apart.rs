//! Reading what a stranger wrote without the server ending over it.
//!
//! A fault of the server's own ends its process: the state in memory can no longer be trusted then. A text from another tool
//! changes no state, and somebody who has never heard of this server wrote it, so a fault over one stops where it is read.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

thread_local! {
    static IS_APART: Cell<bool> = const { Cell::new(false) };
}

/// Does what only reads and makes something new of it: none when there was a fault in it. What it had begun to change is not
/// to be used afterwards, which is the caller's to see to.
pub fn apart<T>(does: impl FnOnce() -> T) -> Option<T> {
    let was = IS_APART.replace(true);
    let did = catch_unwind(AssertUnwindSafe(does));
    IS_APART.set(was);
    did.ok()
}

/// Whether this thread is in [`apart`]: what the server asks when there is a fault, before it ends itself.
#[must_use]
pub fn is_apart() -> bool {
    IS_APART.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_stops_at_what_was_read() {
        assert_eq!(apart(is_apart), Some(true));
        assert!(!is_apart());
        let text = String::from("é");
        assert_eq!(
            apart(|| {
                assert_eq!(apart(|| text[1..].len()), None);
                is_apart()
            }),
            Some(true)
        );
        assert!(!is_apart());
    }
}

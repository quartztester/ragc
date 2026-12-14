//! A memoised getenv (stock `yaGPC2/src/envcache.c`): ~165 call sites gate
//! traces/tunings/modes on the environment, many per-instruction; the
//! environment is fixed at exec, so every lookup after the first is the
//! same lookup. A miss calls the real getenv once and records it, **NULL
//! included** — "not set" is an answer worth caching, and that is the
//! observable contract: after the first lookup of a name, later changes to
//! the process environment are invisible to this function.
//!
//! Deviation from stock: the C keys the 128-slot thread-local table on the
//! *address* of the string-literal name; a Rust `forbid(unsafe_code)` port
//! cannot, so this keys on the name itself and never evicts. Unobservable
//! difference: C can evict a slot between two lookups of *different* names
//! that collide in the table and were re-queried after an `setenv` (which
//! nothing in-tree calls); same-name lookups always agree.
//!
//! Knob names kept as documentation (stock reads ~239 distinct variables;
//! full harvested list in `tests/fixtures/inputs/envcache_knobs.txt`).
//! Examples: YAGPC_EATRACE, YAGPC_WATCHRD, YAGPC_BARRIER_US,
//! YAGPC_BARRIER_SPIN_US, YAGPC_TAPE_PASSWORD, NSTS_BUS_PORT_BASE,
//! NSTS_BUS_IFACE, NSTS_GPC_ID, YAGPC_SNAPSHOT, YAGPC_POISON.

use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// name -> answer (None = "not set", a real cached answer).
    static ENV_MEMO: RefCell<HashMap<String, Option<String>>> =
        RefCell::new(HashMap::new());
}

/// Same contract as `getenv`: the value, or None when the variable is
/// unset — cached for the life of the thread after the first call.
pub fn yagpc_getenv(name: &str) -> Option<String> {
    ENV_MEMO.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(v) = m.get(name) {
            return v.clone();
        }
        // std's var() fails on non-UTF-8 too; record that as the answer
        // (stock would return the raw bytes — in-tree values are ASCII).
        let v = std::env::var(name).ok();
        m.insert(name.to_string(), v.clone());
        v
    })
}

/// Test/poison seam: forget cached answers (stock has no such operation —
/// the environment cannot change under it; Rust tests must be able to
/// re-run with a different process environment).
pub fn envcache_clear_for_tests() {
    ENV_MEMO.with(|m| m.borrow_mut().clear());
}

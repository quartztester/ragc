//! The stderr seam.  Stock prints every report and preview line with
//! fprintf(stderr, ...); this crate prints them through `emit`, which
//! writes to real stderr — the same bytes, in the same order.  The
//! co_run test cannot capture its own process stderr without unsafe
//! code, so `capture(true)` swaps stderr for a thread-local buffer and
//! `take()` returns what was printed since.  One capture per test, one
//! model lifetime per test (RUST_TEST_THREADS=1).

use std::cell::RefCell;

thread_local! {
    static CAP: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

pub fn capture(on: bool) {
    CAP.with(|c| *c.borrow_mut() = if on { Some(Vec::new()) } else { None });
}

pub fn take() -> String {
    CAP.with(|c| {
        let mut b = c.borrow_mut();
        match b.as_mut() {
            Some(v) => String::from_utf8(std::mem::take(v)).expect("model log is ASCII"),
            None => String::new(),
        }
    })
}

pub fn emit(args: std::fmt::Arguments<'_>) {
    let line = args.to_string();
    CAP.with(|c| match &mut *c.borrow_mut() {
        Some(v) => v.extend_from_slice(line.as_bytes()),
        None => eprint!("{line}"),
    });
}

/// The in-crate stand-in for fprintf(stderr, ...): one model-log line.
macro_rules! elog {
    ($($a:tt)*) => { $crate::hostlog::emit(std::format_args!($($a)*)) }
}
pub(crate) use elog;

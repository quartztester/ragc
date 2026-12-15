//! Port of unHOP.py (standalone dev tool, wave 2): parse an LVDC HOP
//! constant given in octal on stdin.  Stock crashes with a traceback on
//! unparsable input (no try/except); this exits 1 silently instead —
//! shortcut: traceback text (which embeds the script path) is not
//! reproducible, and stock offers no defined output on that path.
#![forbid(unsafe_code)]

use lvdcasm_rs::pyfmt::*;

use std::io::BufRead;

fn main() {
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let hop = match py_int(&line, 8) {
            Some(v) => v >> 1,
            None => std::process::exit(1),
        };
        let im = (hop >> 25) | ((hop & 0o3) << 1);
        let is = (hop >> 2) & 0o17;
        let s = (hop >> 6) & 0o1;
        let loc = (hop >> 7) & 0o377;
        let dupdn = (hop >> 16) & 0o1;
        let dm = (hop >> 17) & 0o7;
        let ds = (hop >> 20) & 0o17;
        let dupin = (hop >> 24) & 0o1;
        println!("IM IS S LOC DM DS DUPIN DUPDN");
        println!(
            "{}",
            pyfmt(
                " %o %02o %o %03o  %o %02o     %1o     %1o",
                &[FmtArg::I(im), FmtArg::I(is), FmtArg::I(s), FmtArg::I(loc), FmtArg::I(dm), FmtArg::I(ds), FmtArg::I(dupin), FmtArg::I(dupdn)]
            )
        );
    }
}

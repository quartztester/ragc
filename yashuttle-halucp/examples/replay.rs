//! Golden regeneration helper: replay a probe script on stdin through
//! the Rust port, byte-for-byte in oracle/probe.c's stdout format.
//! Used by oracle/gen_goldens.sh (paired with the stock C probe).
use std::io::{Read, Write};

fn main() {
    let path = std::env::args().nth(1).expect("usage: replay <script>");
    let script = std::fs::read_to_string(path).expect("read script");
    std::io::stdout()
        .write_all(&yashuttle_halucp::stream::run_script(&script))
        .unwrap();
}

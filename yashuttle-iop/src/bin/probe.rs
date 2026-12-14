//! probe — runs a scenario through the Rust port with the oracle's dump
//! formats; tests/golden.rs byte-diffs its stdout/stderr against tests/golden/.
fn main() {
    let mut a = std::env::args().skip(1);
    let scn = a.next().unwrap_or_else(|| "msc1".into());
    std::process::exit(yashuttle_iop::run(&scn, a.next().as_deref()));
}

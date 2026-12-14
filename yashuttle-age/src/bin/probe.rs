//! Rust twin of `oracle/probe.c` — same argv contract, same scenarios.
//! Goldens are pure file/stdout byte diffs between the two binaries.

use yashuttle_age::machine::Machine;
use yashuttle_age::regs::{diff_regs, set_entry_point, snapshot_regs, REG_SNAPSHOT_MAX_CHANGES};
use yashuttle_age::{dump_state, load_state, scenario};

fn usage() -> ! {
    eprintln!("usage: probe <dump-fresh|dump-rich|load-apply|diff-snap> [...]");
    std::process::exit(2);
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let Some(mode) = argv.get(1) else { usage() };
    match mode.as_str() {
        "dump-fresh" => {
            let out = argv.get(2).unwrap_or_else(|| usage());
            dump_state(&Machine::default(), out);
        }
        "dump-rich" => {
            let out = argv.get(2).unwrap_or_else(|| usage());
            dump_state(&scenario::rich(), out);
        }
        "load-apply" => {
            // <state.json> <fcm> <out.json> — fcm is a C-side formality
            // (opts_parse needs an image; its content never reaches the
            // dump, which carries no main store).
            let state = argv.get(2).unwrap_or_else(|| usage());
            let out = argv.get(4).unwrap_or_else(|| usage());
            let mut m = Machine::default();
            load_state(&mut m, state, false);
            dump_state(&m, out);
        }
        "diff-snap" => {
            // mirrors probe.c's diff-snap pokes, value for value
            let mut m = Machine::default();
            m.reg_files[1][0] = 0x0000_0042;
            m.reg_files[1][3] = 0xCAFED00D;
            m.reg_files[2][3] = 0x3F80_0000;
            m.psw2 = 0x0008_0000; // reg set 1 only
            let a = snapshot_regs(&m);
            set_entry_point(&mut m, 0x12345);
            m.reg_files[1][1] = 0x0000_0001;
            m.psw1 = 0x9AAA_B111;
            m.reg_files[2][3] = 0x4000_0000;
            let b = snapshot_regs(&m);
            let ch = diff_regs(&a, &b);
            assert!(ch.len() <= REG_SNAPSHOT_MAX_CHANGES);
            println!("{}", ch.len());
            for c in &ch {
                println!("{} {:08x} {:08x}", c.name, c.old_val, c.new_val);
            }
        }
        _ => usage(),
    }
}

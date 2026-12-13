//! `split-interp` — Rust port of `Tools/split-interp.c` (Block-1
//! interpretive-word splitter REPL). Batch 101, ragc#47.
use ragc_tools::{o_w, Sscan};
use std::io::{Read, Write};

fn main() {
    let mut reverse = false;
    for a in std::env::args().skip(1) {
        if a == "--reverse" {
            reverse = true;
        }
    }
    let mut out = std::io::stdout();
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input).unwrap();
    let mut sc = Sscan::new(&input);
    loop {
        print!("Enter an octal code: ");
        // C buffers; byte order identical
        match sc.oct() {
            Some(value) => {
                // C: `Code = ~Code;` on the int from scanf("%o").
                let code = !value;
                if reverse {
                    println!(
                        "Index={} CODE1={} CODE2={}",
                        1 & (code >> 14),
                        o_w((127 & (code >> 7)) - 1, 3),
                        o_w((127 & code) - 1, 3)
                    );
                } else {
                    println!(
                        "Index={} CODE1={} CODE2={}",
                        1 & (code >> 14),
                        o_w((127 & code) - 1, 3),
                        o_w((127 & (code >> 7)) - 1, 3)
                    );
                }
                println!(
                    "Index={} CODE={} VALUE={}",
                    1 & (code >> 14),
                    o_w(15 & (code >> 10), 2),
                    o_w((0x3ff & code) - 1, 4)
                );
            }
            None => {
                // C scanf leaves the offending byte (or EOF state) untouched
                // and loops forever; replicate the spin shape.
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
    }
}

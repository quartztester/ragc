//! `bdiffhead` — Rust port of `Tools/bdiffhead.c` (word-wise AGC core-rope
//! differ). Batch 101, ragc#47.
use ragc_tools::o_w;
use std::fs::File;
use std::io::Read;
use std::process::exit;

const CORE_LENGTH_BLOCK2: i64 = 2 * 0o44 * 0o2000;
const CORE_LENGTH_BLOCK1: i64 = 2 * 0o34 * 0o2000;

const USAGE: &str = r###"USAGE:
	bdiffhead AgcCoreFilename1 AgcCoreFilename2 [OPTIONS]
A binary-compare of two files is performed, and a list of all
differences is printed.  The files are supposed to represent
AGC (Apollo Guidance Computer) core-ropes, consisting of 16-bit
words. The output messages use the AGC addressing scheme.
The available options are:
--no-super     This option discards differences in which one
               word has 100 (binary) in bit-positions 5,6,7
               (the least-significant bit being position 1)
               and 011 in the other word.
--only-super   The opposite of the --no-super option.  Shows
               ONLY differences involving 000 vs. 100 vs. 011 in 
               bits 5,6,7.
--no-super2    Similar to --no-super, but discards ALL 
               differences which are merely in bit 7.
--no-zero      This option discards differences in which the
               word from the 2nd file is 00000.
"###;


fn main() {
    let argv: Vec<String> = std::env::args().collect();
    if argv.len() < 3 {
        print!("{USAGE}");
        exit(1);
    }
    let mut f1 = match File::open(&argv[1]) {
        Ok(f) => f,
        Err(_) => {
            println!("Could not open file \"{}\".", argv[1]);
            exit(1);
        }
    };
    let mut f2 = match File::open(&argv[2]) {
        Ok(f) => f,
        Err(_) => {
            println!("Could not open file \"{}\".", argv[2]);
            exit(2);
        }
    };
    let mut no_super = false;
    let mut no_super2 = false;
    let mut no_zero = false;
    let mut only_super = false;
    for a in &argv[3..] {
        match a.as_str() {
            "--no-super" => no_super = true,
            "--no-super2" => no_super2 = true,
            "--only-super" => only_super = true,
            "--no-zero" => no_zero = true,
            other => println!("Unrecognized option \"{other}\"."),
        }
    }

    let mut n1 = f1.metadata().map(|m| m.len() as i64).unwrap_or(0);
    let n2m = f2.metadata().map(|m| m.len() as i64).unwrap_or(0);
    let mut n2 = n2m;
    let mut block1 = false;
    for (which, n) in [(&argv[1], &mut n1), (&argv[2], &mut n2)] {
        if *n == CORE_LENGTH_BLOCK1 {
            block1 = true;
            println!("File {which} is Block 1.");
        } else if *n == CORE_LENGTH_BLOCK2 {
            println!("File {which} is Block 2.");
        } else {
            println!("File {which} is neither Block 1 nor Block 2.");
        }
    }
    if n1 != n2 {
        println!("Files {} and {} are not the same length.", argv[1], argv[2]);
    }
    if n1 < n2 {
        n2 = n1;
    } else if n2 < n1 {
        n1 = n2;
    }

    let mut b1 = Vec::new();
    let mut b2 = Vec::new();
    f1.read_to_end(&mut b1).unwrap();
    f2.read_to_end(&mut b2).unwrap();
    let nwords = std::cmp::min(b1.len(), b2.len()) / 2;
    for idx in 0..nwords {
        let (p, q) = (&b1[idx * 2..idx * 2 + 2], &b2[idx * 2..idx * 2 + 2]);
        if p[0] == q[0] && p[1] == q[1] {
            continue;
        }
        let w1 = ((p[0] as i32) << 7) | ((p[1] as i32) >> 1);
        let w2 = ((q[0] as i32) << 7) | ((q[1] as i32) >> 1);
        if no_zero && w2 == 0 {
            continue;
        }
        let i = idx as i32;
        let bank: i32;
        let offset: i32;
        if block1 {
            offset = 0o6000 + (i % 0o2000);
            bank = 1 + i / 0o2000;
        } else {
            let sub1 = 0o160 & w1;
            let sub2 = 0o160 & w2;
            if no_super2 && 0o0100 == (w1 ^ w2) {
                continue;
            } else if (!0o160 & w1) == (!0o160 & w2)
                && sub1 != sub2
                && (((0o100 == sub1 || 0o060 == sub1 || 0o000 == sub1)
                    && (0o100 == sub2 || 0o060 == sub2 || 0o000 == sub2))
                    || ((0o100 == sub1 || 0o060 == sub1 || 0o160 == sub1)
                        && (0o100 == sub2 || 0o060 == sub2 || 0o160 == sub2)))
            {
                if no_super {
                    continue;
                }
            } else if only_super {
                continue;
            }
            offset = 0o2000 + (i % 0o2000);
            bank = i / 0o2000;
            let bank = if bank < 4 { bank ^ 2 } else { bank };
            print!("0{} ({},{:04o}", o_w(i, 6), o_w(bank, 2), offset);
            if i < 0o4000 {
                print!(" or {:04o}): ", i + if block1 { 0o2000 } else { 0o4000 });
            } else {
                print!("):         ");
            }
            emit(p, q, w1, w2);
            continue;
        }
        print!("0{} ({},{:04o}", o_w(i, 6), o_w(bank, 2), offset);
        if i < 0o4000 {
            print!(" or {:04o}): ", i + if block1 { 0o2000 } else { 0o4000 });
        } else {
            print!("):         ");
        }
        emit(p, q, w1, w2);
    }
    exit(0);
}

fn emit(p: &[u8], q: &[u8], w1: i32, w2: i32) {
    if (p[1] & 1) != 0 || (q[1] & 1) != 0 {
        println!("{} {}  {} {}", o_w(w1, 5), p[1] & 1, o_w(w2, 5), q[1] & 1);
    } else {
        println!("{} {}", o_w(w1, 5), o_w(w2, 5));
    }
}

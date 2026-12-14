//! binLEMAP — binsource (AGS listing octal text) → yaAGS binary, port of
//! the pinned `binLEMAP.c` (268 lines). Reads stdin, writes binLEMAP.bin
//! in the cwd; exit code = error count.

use crate::cscanf::*;
use crate::foct;

const MEMSIZE: usize = 0o10000;

pub fn run_binlemap(argc: usize, stdin_data: &[u8]) -> i32 {
    if argc > 1 {
        println!("Usage:");
        print!("\u{8}binLEMAP <OCTALS\n");
        println!("The input, OCTALS, should be 16384 lines of text, each line");
        println!("of which is a 32-bit unsigned octal number.  The output is");
        println!("a file called binLEMAP.bin.");
        return 1;
    }
    let mut memory = vec![0i32; MEMSIZE];
    let mut valid = vec![false; MEMSIZE];
    let mut check_starts: Vec<i64> = Vec::new();
    let mut check_ends: Vec<i64> = Vec::new();
    let mut check_locs: Vec<i64> = Vec::new();
    let mut location: i64 = 0;
    let mut num_checksums = 0usize;
    let mut total_checksum: i64 = 0;
    let mut ret_val = 0i32;
    let mut lines = 0i32;

    for raw in crate::fgets_split(stdin_data) {
        lines += 1;
        // eliminate newline + toupper in one pass (C loop breaks on \n)
        let mut s: Vec<u8> = Vec::with_capacity(raw.len());
        for &c in &raw {
            if c == b'\n' {
                break;
            }
            s.push(c.to_ascii_uppercase());
        }
        // comments
        if let Some(p) = s.iter().position(|&c| c == b'#') {
            s.truncate(p);
        }
        // 'p' -> space (vestigial: toupper already made 'P', kept verbatim)
        for c in s.iter_mut() {
            if *c == b'p' {
                *c = b' ';
            }
        }
        let (n, _) = org_o_s(&s);
        if n == 1 {
            let (_, v) = org_o_s(&s);
            location = v[0];
            continue;
        }
        let (n, v) = cksm_o_o_s(&s);
        if n == 2 {
            check_starts.push(v[0]);
            check_ends.push(v[1]);
            check_locs.push(location);
            num_checksums += 1;
            continue;
        }
        let (n, v) = total_llo_s(&s);
        if n == 1 {
            total_checksum = v[0];
            continue;
        }
        let (n, ints, _) = o_o_o_s(&s);
        let mut i1: i64;
        match n {
            -1 | 0 => {
                if words(&s, 1).0 >= 1 {
                    ret_val += 1;
                    eprintln!(
                        "{}: Unrecognized line: {}",
                        lines,
                        String::from_utf8_lossy(&s)
                    );
                }
                continue;
            }
            1 => {
                i1 = ints[0];
            }
            2 => {
                ret_val += 1;
                eprintln!("{}: Wrong number of values.", lines);
                continue;
            }
            3 => {
                let (a, b, c) = (ints[0], ints[1], ints[2]);
                if a < 0 || a > 0o77 || (a & 1) != 0 {
                    ret_val += 1;
                    eprintln!("{}: Illegal opcode {}.", lines, foct(a as i32, 1));
                }
                if b != 0 && b != 1 {
                    ret_val += 1;
                    eprintln!("{}: Illegal index bit {}.", lines, foct(b as i32, 1));
                }
                if c < 0 || c >= MEMSIZE as i64 {
                    ret_val += 1;
                    eprintln!("{}: Illegal address {}.", lines, foct(c as i32, 1));
                }
                i1 = ((a | b) << 12) | c;
            }
            _ => {
                ret_val += 1;
                eprintln!(
                    "{}: Unrecognized line: {}",
                    lines,
                    String::from_utf8_lossy(&s)
                );
                continue;
            }
        }
        // BufferIt
        if location < 0 || location >= MEMSIZE as i64 {
            ret_val += 1;
            eprintln!("{}: Location Counter out of range.", lines);
        } else {
            if i1 < 0 || i1 > 0o777777 {
                ret_val += 1;
                eprintln!(
                    "{}: Octal value {} out of range.",
                    lines,
                    foct(i1 as i32, 1)
                );
                i1 &= 0o777777;
            }
            let loc = location as usize;
            if valid[loc] {
                ret_val += 1;
                eprintln!("{}: Overwriting address 0{}.", lines, foct(loc as i32, 4));
            }
            memory[loc] = i1 as i32;
            valid[loc] = true;
            location += 1;
        }
    }

    for i in 0..num_checksums {
        let mut checksum = 0i32;
        let mut j = check_starts[i];
        while j <= check_ends[i] {
            let slot = if j >= 0 && (j as usize) < MEMSIZE {
                memory[j as usize]
            } else {
                0
            };
            checksum = checksum.wrapping_add(slot);
            j += 1;
        }
        checksum = 0o777777 & checksum.wrapping_neg();
        let cl = check_locs[i];
        let cl_ok = cl >= 0 && (cl as usize) < MEMSIZE;
        let embedded = if cl_ok { memory[cl as usize] } else { 0 };
        if !cl_ok || !valid[cl as usize] || checksum != embedded {
            ret_val += 1;
            eprintln!(
                "Checksum mismatch, computed={}, embedded={}.",
                foct(checksum, 1),
                foct(embedded, 1)
            );
        }
    }

    if total_checksum != 0 {
        let mut total_sum: i64 = 0;
        for w in &memory {
            total_sum += *w as i64;
        }
        total_sum = (total_sum >> 18) | ((total_sum & 0o777777) << 18);
        if total_sum != total_checksum {
            ret_val += 1;
            eprintln!(
                "Total checksum mismatch, computed={:o}, provided={:o}",
                total_sum as u64, total_checksum as u64
            );
        }
    }

    let mut file_ok = true;
    if let Ok(mut f) = std::fs::File::create("binLEMAP.bin") {
        for w in &memory {
            let b = [
                (w & 0xFF) as u8,
                ((w >> 8) & 0xFF) as u8,
                ((w >> 16) & 0x03) as u8,
                0,
            ];
            if std::io::Write::write_all(&mut f, &b).is_err() {
                file_ok = false;
            }
        }
    } else {
        file_ok = false;
    }
    if !file_ok {
        ret_val += 1;
        eprintln!("Cannot create output file.");
    }

    if ret_val == 0 {
        eprintln!("Successful!");
    } else {
        eprintln!("{} total errors.", ret_val);
    }
    ret_val
}

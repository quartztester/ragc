//! Port of checkDuplex.py (standalone tool, wave 2): read a transcribed-LVDC
//! "octals" .tsv file on stdin, report simplex/duplex module discrepancies.
#![forbid(unsafe_code)]

use lvdcasm_rs::pyfmt::*;
use std::collections::HashMap;
use std::io::Read;

// memory[module][sector][syllable][loc]
type Mem = Vec<Vec<Vec<Vec<i128>>>>;

fn new_mem() -> Mem {
    vec![vec![vec![vec![-1i128; 256]; 3]; 16]; 8]
}

/// stock: print("...:", file=sys.stderr) — single argument.
fn die1(msg: String) -> ! {
    eprintln!("{}", msg);
    std::process::exit(1);
}

/// stock: print("...:", line.strip(), file=sys.stderr) — two arguments, so
/// the space separator is printed even when the stripped line is empty.
fn die2(msg: String, line: &str) -> ! {
    eprintln!("{} {}", msg, line.strip_suffix('\n').unwrap_or(line).trim());
    std::process::exit(1);
}

/// stock int() raises an uncaught ValueError traceback on bad fields.
fn py_int_die(s: &str, base: u32) -> i128 {
    match py_int(s, base) {
        Some(v) => v,
        None => std::process::exit(1),
    }
}

pub fn main_inner() {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).ok();
    let mut memory = new_mem();
    let mut used_modules: HashMap<i128, Vec<i128>> = HashMap::new();
    let mut sector = -1i128;
    let mut module = -1i128;
    let mut last_loc = -0o010i128;
    for line in text.lines() {
        // stock: line.strip("\n") only; .lines() already dropped the newline.
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 3 || line.starts_with('#') {
            continue;
        }
        if fields[0] == "SECTOR" {
            module = py_int_die(fields[1], 8);
            sector = py_int_die(fields[2], 8);
            used_modules.entry(module).or_default();
            if !used_modules[&module].contains(&sector) {
                used_modules.get_mut(&module).unwrap().push(sector);
            }
            last_loc = -0o010;
            continue;
        }
        let loc = py_int_die(fields[0], 8);
        if fields.len() != 17 {
            die2(
                pyfmt("Corrupted line at %o-%02o-%03o:", &[FmtArg::I(module), FmtArg::I(sector), FmtArg::I(loc)]),
                line,
            );
        }
        if loc != last_loc + 0o010 {
            die2(
                pyfmt("Bad address at %o-%02o-%03o:", &[FmtArg::I(module), FmtArg::I(sector), FmtArg::I(loc)]),
                line,
            );
        }
        last_loc = loc;
        // shortcut: module > 7 / sector > 15 / loc beyond 0o400 would be a
        // stock IndexError traceback; transcribed files are well-formed.
        for i in 0..8 {
            let data = fields[1 + 2 * i];
            let type_ = fields[2 + 2 * i];
            if data.chars().count() != 11 {
                die1(
                    pyfmt(
                        "Corrupted data at %o-%02o-%03o:",
                        &[FmtArg::I(module), FmtArg::I(sector), FmtArg::I(loc + i as i128)],
                    ));
            }
            if !["D", " ", ""].contains(&type_) {
                die1(
                    pyfmt(
                        "Corrupted type at %o-%02o-%03o:",
                        &[FmtArg::I(module), FmtArg::I(sector), FmtArg::I(loc + i as i128)],
                    ));
            }
            if type_ == " " || type_ == "" {
                if data.chars().count() == 11 && data.trim().is_empty() {
                    continue;
                } else {
                    die1(
                        pyfmt(
                            "Corrupted data at %o-%02o-%03o:",
                            &[FmtArg::I(module), FmtArg::I(sector), FmtArg::I(loc + i as i128)],
                        ),
                    );
                }
            }
            if type_ != "D" {
                die1(
                    pyfmt(
                        "Unknown type field at %o-%02o-%03o:",
                        &[FmtArg::I(module), FmtArg::I(sector), FmtArg::I(loc + i as i128)],
                    ));
            }
            // stock `data[10]` truthiness is always true for an 11-char field.
            if data.starts_with(' ') && data.trim().chars().count() == 9 {
                match py_int(data.trim(), 8) {
                    Some(v) => {
                        memory[module as usize][sector as usize][2][(loc + i as i128) as usize] = v;
                        continue;
                    }
                    None => die1(
                        pyfmt(
                            "Corrupted data at %o-%02o-%03o:",
                            &[FmtArg::I(module), FmtArg::I(sector), FmtArg::I(loc + i as i128)],
                        ),
                    ),
                }
            }
            let dfields = vec![
                data.chars().take(5).collect::<String>().trim().to_string(),
                data.chars().skip(6).collect::<String>().trim().to_string(),
            ];
            if data.chars().nth(5) != Some(' ') {
                die1(
                    pyfmt(
                        "Corrupted data at %o-%02o-%03o:",
                        &[FmtArg::I(module), FmtArg::I(sector), FmtArg::I(loc + i as i128)],
                    ));
            }
            for j in 0..2 {
                if dfields[j].is_empty() {
                    continue;
                }
                if dfields[j].chars().count() != 5 {
                    die1(
                        pyfmt(
                            "Corrupted data at %o-%02o-%o-%03o:",
                            &[FmtArg::I(module), FmtArg::I(sector), FmtArg::I(j as i128), FmtArg::I(loc + i as i128)],
                        ),
                    );
                }
                match py_int(&dfields[j], 8) {
                    Some(v) => {
                        memory[module as usize][sector as usize][1 - j][(loc + i as i128) as usize] =
                            v;
                    }
                    None => die1(
                        pyfmt(
                            "Corrupted data at %o-%02o-%o-%03o:",
                            &[FmtArg::I(module), FmtArg::I(sector), FmtArg::I(j as i128), FmtArg::I(loc + i as i128)],
                        ),
                    ),
                }
            }
        }
    }

    // Report of simplex vs duplex for the even modules.
    for m in [0i128, 2, 4, 6] {
        let even = match used_modules.get(&m) {
            Some(e) => e,
            None => {
                println!("{}", pyfmt("Module %o not used.", &[FmtArg::I(m)]));
                continue;
            }
        };
        let odd = used_modules.get(&(m + 1));
        let odd = match odd {
            None => {
                println!("{}", pyfmt("Module %o is simplex.", &[FmtArg::I(m)]));
                continue;
            }
            Some(o) => o,
        };
        println!("{}", pyfmt("Module %o/%o is duplex.", &[FmtArg::I(m), FmtArg::I(m + 1)]));
        for sec in 0..0o20i128 {
            let in_even = even.contains(&sec);
            let in_odd = odd.contains(&sec);
            if !in_even && !in_odd {
                // nothing
            } else if in_even && !in_odd {
                println!(
                    "{}",
                    pyfmt("Sector %02o in module %o but not in module %o", &[FmtArg::I(sec), FmtArg::I(m), FmtArg::I(m + 1)])
                );
            } else if !in_even && in_odd {
                println!(
                    "{}",
                    pyfmt("Sector %02o not in module %o but in module %o", &[FmtArg::I(sec), FmtArg::I(m), FmtArg::I(m + 1)])
                );
            } else {
                for loc in 0..0o400usize {
                    for s in 0..3usize {
                        let v_even = memory[m as usize][sec as usize][s][loc];
                        let v_odd = memory[(m + 1) as usize][sec as usize][s][loc];
                        if v_even != v_odd {
                            if s < 2 {
                                println!(
                                    "{}",
                                    pyfmt(
                                        "Mismatch %05o vs %05o at %o-%02o-%o-%03o vs %o-%02o-%o-%03o",
                                        &[
                                            FmtArg::I(v_even), FmtArg::I(v_odd),
                                            FmtArg::I(m), FmtArg::I(sec), FmtArg::I(s as i128), FmtArg::I(loc as i128),
                                            FmtArg::I(m + 1), FmtArg::I(sec), FmtArg::I(s as i128), FmtArg::I(loc as i128),
                                        ]
                                    )
                                );
                            } else {
                                println!(
                                    "{}",
                                    pyfmt(
                                        "Mismatch %09o vs %09o at %o-%02o-%03o vs %o-%02o-%03o",
                                        &[
                                            FmtArg::I(v_even), FmtArg::I(v_odd),
                                            FmtArg::I(m), FmtArg::I(sec), FmtArg::I(loc as i128),
                                            FmtArg::I(m + 1), FmtArg::I(sec), FmtArg::I(loc as i128),
                                        ]
                                    )
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

fn main() {
    main_inner();
}

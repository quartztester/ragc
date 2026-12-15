//! Port of leftSequence.py (wave-2 standalone tool).  Stock quirks, do not
//! "fix": (1) the sequence table comes from STDIN, the query numbers from
//! argv; (2) the "not found" report is dead code — `if i == range(...)`
//! compares an int to a range and is always False — so a query >= every
//! table entry prints nothing; (3) with an empty table and at least one
//! query, `i` is unbound and stock dies with a NameError traceback —
//! reproduced here as rc=1 (shortcut: no path-specific traceback text).
#![forbid(unsafe_code)]

use lvdcasm_rs::pyfmt::*;
use std::io::Read;

struct Row {
    sequence: Option<i64>,
    suffix: String,
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).ok();

    let mut lines: Vec<Row> = Vec::new();
    let mut suffix = String::new();
    let mut suffixes: Vec<String> = vec![String::new()];
    for raw in text.lines() {
        let fields: Vec<&str> = raw.trim().split('\t').collect();
        if fields.is_empty() || fields[0].trim().is_empty() {
            lines.push(Row { sequence: None, suffix: suffix.clone() });
            continue;
        }
        let sequence = match py_int(fields[0].trim(), 10) {
            Some(v) => v as i64,
            None => return crash(), // stock int() ValueError traceback
        };
        if fields.len() > 1 {
            suffix = fields[1].trim().to_string();
            if !suffixes.contains(&suffix) {
                suffixes.push(suffix.clone());
            }
        }
        lines.push(Row { sequence: Some(sequence), suffix: suffix.clone() });
    }

    for query in &argv {
        let mut argv_s = query.clone();
        while argv_s.chars().count() > 1 && argv_s.starts_with('0') {
            argv_s = argv_s[1..].to_string();
        }
        let mut number_s = String::new();
        loop {
            let next = argv_s.chars().next().map(|c| c.to_string()).unwrap_or_default();
            if next.is_empty() || !next.chars().all(|c| c.is_ascii_digit()) {
                break;
            }
            number_s.push_str(&next);
            argv_s = argv_s[1..].to_string();
        }
        let number = match py_int(&number_s, 10) {
            Some(v) => v as i64,
            None => return crash(),
        };
        let mut msg = String::new();
        if !suffixes.contains(&argv_s) {
            msg = pyfmt(" (illegal suffix \"%s\" given)", &[FmtArg::st(&argv_s)]);
        }
        let mut page = 0i64;
        if lines.is_empty() {
            return crash(); // stock NameError on unbound `i`
        }
        for row in &lines {
            match row.sequence {
                None => {
                    page += 1;
                    continue;
                }
                Some(seq) => {
                    if number < seq {
                        println!(
                            "{}",
                            pyfmt(
                                "Sequence number %06d%s is on page %04d%s.",
                                &[FmtArg::I(number as i128), FmtArg::st(&row.suffix), FmtArg::I(page as i128), FmtArg::st(&msg)]
                            )
                        );
                        break;
                    }
                    page += 1;
                }
            }
        }
        // stock's trailing `if i == range(len(lines)):` is never true.
    }
}

fn crash() -> ! {
    std::process::exit(1)
}

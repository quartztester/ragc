//! Port of yaASMexpression.py's `--test-expressions` REPL driver (wave 2).
//! The evaluator itself is `lvdcasm_rs::expr` (ported in wave 1).
//! EOF ends the loop; stock spins forever at EOF, so the oracle goldens go
//! through oracle/eof_exit.py (see NOTES.md).
#![forbid(unsafe_code)]

use lvdcasm_rs::expr::{ya_evaluate, ya_tokenize, ConstNum, ConstVal, OrderMap, Tok};
use lvdcasm_rs::pyfmt::*;
use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if !args.iter().any(|a| a == "--test-expressions") {
        return; // stock: module import only, no REPL, silent rc=0
    }
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).ok();
    let mut constants: OrderMap<ConstVal> = OrderMap::new();
    for raw in text.lines() {
        print!("> ");
        let line = raw.trim().to_string();
        let fields: Vec<&str> = line.split('=').collect();
        if fields.len() == 2 {
            match ya_evaluate(fields[1], &constants) {
                Err(errors) => println!("{}", errors),
                Ok(value) => constants.insert(fields[0], ConstVal::Num(value)),
            }
        } else if line.is_empty() {
            for (name, cv) in constants.iter() {
                // Only Num constants can be stored here; a missing 'scale'
                // key is stock's KeyError traceback — shortcut: rc=1.
                let c = match cv {
                    ConstVal::Num(c) => c,
                    ConstVal::Deq(_) => std::process::exit(1),
                };
                let scale = match c.scale {
                    Some(s) => s,
                    None => std::process::exit(1),
                };
                println!("{} = {}B{}", name, c.number.py_str(), scale);
            }
        } else {
            let (tokens, _error) = ya_tokenize(&line);
            println!("Tokens: {}", Tok::list_repr(&tokens));
            match ya_evaluate(&line, &constants) {
                Err(errors) => {
                    println!("Errors: {}", errors);
                    continue;
                }
                Ok(value) => {
                    let h = match hround(&HroundIn::Num(&value.number)) {
                        Some(h) => match h.as_i() {
                            Some(v) => v,
                            None => std::process::exit(1),
                        },
                        None => std::process::exit(1),
                    };
                    println!(
                        "Value: {} {}",
                        constnum_repr(&value),
                        pyfmt("%09o", &[FmtArg::I(h & 0o777777776)])
                    );
                }
            }
        }
    }
    // stock prints the prompt *before* readline, so EOF costs one more prompt.
    print!("> ");
}

/// stock prints the raw value dict; the REPL's constants never carry the
/// `pat` identity field, so ConstNum::py_repr_dict matches exactly.
fn constnum_repr(c: &ConstNum) -> String {
    c.py_repr_dict()
}

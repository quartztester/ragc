//! CLI mirror of the stock-oracle probe: dump Python-repr token lists for
//! every line of each input file, exactly like `oracle/tokenize_probe.py`
//! driving the stock `xtokenize()`.
use std::io::Read;
use std::process::exit;
use xcom_rs::{dump_tokens, xtokenize, Scope};

fn main() {
    let mut xpl = false;
    let mut scope = Scope::default();
    let mut files = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--xpl" {
            xpl = true;
        } else if arg == "--" {
            break;
        } else if let Some(rest) = arg.strip_prefix("--declared=") {
            for n in rest.split(',') {
                if !n.is_empty() {
                    scope.declared.insert(n.to_string());
                }
            }
        } else {
            files.push(arg);
        }
    }
    let mut out = String::new();
    for f in files {
        let mut buf = Vec::new();
        match std::fs::File::open(&f).and_then(|mut h| h.read_to_end(&mut buf)) {
            Ok(_) => {}
            Err(_) => {
                // Stock probe: open() exception aborts the process before
                // any further file is read; nothing extra on stdout.
                eprintln!("cannot open {}", f);
                exit(1);
            }
        }
        let text = match String::from_utf8(buf) {
            Ok(t) => t,
            Err(_) => {
                // Stock probe: UnicodeDecodeError aborts the process.
                eprintln!("UnicodeDecodeError in {}", f);
                exit(1);
            }
        };
        for line in py_universal_lines(&text) {
            match xtokenize(&scope, line, xpl) {
                Ok(tokens) => out.push_str(&dump_tokens(&tokens)),
                Err(_) => out.push_str("EXC:ValueError"),
            }
            out.push('\n');
        }
    }
    print!("{}", out);
}

/// Python text-mode line iteration: '\r\n', lone '\r', and '\n' all end a
/// line; a trailing separator produces no phantom final empty line.
fn py_universal_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let end = match bytes[i] {
            b'\r' => Some(if i + 1 < bytes.len() && bytes[i + 1] == b'\n' { i + 2 } else { i + 1 }),
            b'\n' => Some(i + 1),
            _ => None,
        };
        match end {
            Some(e) => {
                lines.push(&text[start..i]);
                start = e;
                i = e;
            }
            None => i += 1,
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

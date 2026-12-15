//! Port of yaASMdefineMacros.py: `lineSplit()` and `defineMacros()`.
//!
//! Wave 2: `defineMacros()` is implemented here (wave-1 shipped `lineSplit`
//! only and left macro registration as a stub; see NOTES.md "wave-2 seam").

use crate::errors::{add_error, Counts, Errors};
use crate::expr::OrderMap;
use crate::preprocess::MacDef;
use crate::pyfmt::py_int;


/// Python `str.split(None, maxsplit)` with maxsplit=2 on already-stripped
/// input: whitespace runs collapse; the third field keeps internal runs
/// verbatim (verified against CPython).
pub fn py_split_max2(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = s;
    while out.len() < 2 {
        let t = rest.trim_start();
        if t.is_empty() {
            return out;
        }
        match t.find(char::is_whitespace) {
            Some(i) => {
                out.push(t[..i].to_string());
                rest = &t[i..];
            }
            None => {
                out.push(t.to_string());
                return out;
            }
        }
    }
    // out.len() == 2: remainder with leading run stripped, rest verbatim.
    let t = rest.trim_start();
    if !t.is_empty() {
        out.push(t.to_string());
    }
    out
}

/// Char-indexed slice (source files may carry non-ASCII comments).
pub fn slice(s: &str, a: usize, b: usize) -> String {
    s.chars().skip(a).take(b.saturating_sub(a)).collect()
}

/// Split a line into fields: [LHS, operator, operand, comment] (stock
/// docstring semantics, including the '@_@' no-operand-with-comment hack
/// for .lvdc/.lvdc8 formats).
pub fn line_split(line: &str) -> Vec<String> {
    if line.trim().is_empty() {
        return Vec::new();
    }
    if line.starts_with('*') || line.starts_with('#') || line.starts_with('$') {
        return vec![
            String::new(),
            String::new(),
            String::new(),
            line.trim_end().to_string(),
        ];
    }
    let field0 = slice(line, 0, 7).trim_end().to_string();
    let nch = line.chars().count();
    let mut line = line.to_string();
    if nch >= 16 && slice(&line, 15, 23).trim().is_empty() {
        line = format!(
            "{}@_@{}",
            slice(&line, 0, 15),
            slice(&line, 15, nch)
        );
    }
    let rest = slice(&line, 7, line.chars().count()).trim().to_string();
    let mut field1 = py_split_max2(&rest);
    if field1.len() >= 2 && field1[1] == "@_@" {
        field1[1] = String::new();
    }
    let mut fields = vec![field0];
    fields.extend(field1);
    fields
}

/// Python str.isdigit() over ASCII digits only.
/// shortcut: non-ASCII Unicode digits (e.g. Arabic-Indic) not accepted;
/// upgrade if a corpus ever contains one.
fn py_isdigit(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// Examine the lines[] array and form the macros{} dictionary from it
/// (yaASMdefineMacros.py::defineMacros, verbatim semantics including the
/// trailing-error line index `n = len(lines)-1` loop-variable leak).
pub fn define_macros(
    lines: &[String],
    macros: &mut OrderMap<MacDef>,
    errors: &mut Errors,
    counts: &mut Counts,
) {
    let n_lines = lines.len();
    let mut in_macro = String::new();
    let mut in_error = false;
    let mut n: usize = 0;
    let mut ae = |nn: usize, msg: &str| -> Result<(), ()> {
        add_error(errors, counts, nn, msg, 0, n_lines).ok_or(())
    };
    for i in 0..n_lines {
        n = i;
        let line = lines[i].trim_end().to_string();
        let fields = line_split(&line);

        if !in_macro.is_empty() {
            if fields.len() >= 2 && fields[1] == "ENDMAC" {
                in_macro.clear();
                in_error = false;
            } else if in_error {
                // body of an errored macro definition: lines discarded
            } else if line.starts_with('#') {
                // comment lines never enter macro bodies
            } else if fields.is_empty() {
                // blank lines never enter macro bodies
            } else if fields.len() >= 3 && fields[1] == "SPACE" && py_isdigit(&fields[2]) {
                let mut space_count: i128 = py_int(&fields[2], 10).unwrap_or(0);
                let m = macros.get_mut(&in_macro).expect("registered macro");
                while space_count > 0 {
                    m.lines.push(String::new());
                    space_count -= 1;
                }
            } else {
                macros
                    .get_mut(&in_macro)
                    .expect("registered macro")
                    .lines
                    .push(line.clone());
            }
            continue;
        }

        if fields.len() >= 2 && !fields[0].is_empty() && fields[1] == "MACRO" {
            in_macro = fields[0].clone();
            in_error = false;
            // shortcut: Python isalpha() is Unicode-wide; ASCII/Latin letters
            // cover every real LVDC identifier.
            if in_macro.split_whitespace().count() != 1
                || !in_macro.chars().next().unwrap().is_alphabetic()
            {
                if ae(n, &format!("Error: Illegal macro name \"{}\"", in_macro)).is_err() {
                    std::process::exit(1);
                }
                in_error = true;
            }
            if macros.contains_key(&in_macro) {
                if ae(n, &format!("Error: Macro ({}) already exists", in_macro)).is_err() {
                    std::process::exit(1);
                }
                in_error = true;
            }
            if !in_error {
                let (num_args, formal_args) =
                    if fields.len() == 2 || fields[2].is_empty() {
                        (0i64, Vec::new())
                    } else {
                        let fa: Vec<String> =
                            fields[2].split(',').map(|s| s.to_string()).collect();
                        (fa.len() as i64, fa)
                    };
                macros.insert(
                    &in_macro,
                    MacDef {
                        formal_args,
                        num_args,
                        lines: Vec::new(),
                    },
                );
            }
            continue;
        }
    }

    if !in_macro.is_empty() {
        if ae(n, &format!("Error: MACRO ({}) without ENDMAC", in_macro)).is_err() {
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod selfcheck {

    use super::*;

    #[test]
    fn comment_and_blank() {
        assert!(line_split("   \t").is_empty());
        assert_eq!(line_split("* comment here")[3], "* comment here");
        assert_eq!(line_split("# Copyright: x")[1], "");
    }

    #[test]
    fn lvdc_fields() {
        // label cols 0..6, operator at col 7
        let f = line_split("START   CLA     775    ; go");
        assert_eq!(f[0], "START");
        assert_eq!(f[1], "CLA");
        assert_eq!(f[2], "775");
        assert_eq!(f[3], "; go");
    }

    #[test]
    fn no_operand_with_comment() {
        // lvdc line, operand field (cols 15..23) blank -> operand ""
        let f = line_split("START   CLA              a comment");
        assert_eq!(f[1], "CLA");
        assert_eq!(f[2], "");
        assert_eq!(f[3], "a comment");
    }

    #[test]
    fn lvdc8_format() {
        let f = line_split("START    CLA      775     ; go");
        assert_eq!(f[0], "START");
        assert_eq!(f[1], "CLA");
        assert_eq!(f[2], "775");
    }

    #[test]
    fn remainder_keeps_runs() {
        let f = py_split_max2("a b  c  d");
        assert_eq!(f, vec!["a", "b", "c  d"]);
    }
}

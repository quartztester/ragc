//! Port of the lexer half of yaASMdefineMacros.py: `lineSplit()`.
//!
//! WAVE-1 SEAM: `lineSplit` is carved from row 8's yaASMdefineMacros.py
//! because the row-7 lexer cannot function without it (see NOTES.md
//! "wave-2 seam").  `defineMacros()` from the same file is a stub in the
//! assembler (macro registration is wave 2).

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

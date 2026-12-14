//! xcom-rs — port of `XCOM-I/xtokenize.py` (stock tree:
//! `/home/erik/workspace/agc-tools-virtualagc/XCOM-I/`, READ-ONLY oracle).
//!
//! Ports the pseudo-statement tokenizer byte-for-byte: same token stream,
//! and the same Python-repr dump the stock objects print.  Differentials
//! run the stock `xtokenize()` under python3 as a live oracle
//! (`oracle/tokenize_probe.py`); goldens are byte-identical by assertion.

use std::collections::HashSet;

/// Scope stand-in for XCOM-I's symbol-table chain.  Stock code calls
/// `auxiliary.getAttributes(scope, ident)`; a name is "declared" when the
/// scope chain yields non-None attributes.  We model that as a name set.
#[derive(Default, Clone)]
pub struct Scope {
    pub declared: HashSet<String>,
}

impl Scope {
    pub fn get_attributes(&self, symbol: &str) -> Option<()> {
        if self.declared.contains(symbol) {
            Some(())
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// Bare punctuation appended as a raw string token: ";" "(" ")" "," ":"
    Punct(String),
    Number(i64),
    Operator(String),
    Reserved(String),
    Builtin(String),
    Identifier(String),
    Str { text: String, unterminated: bool },
    Unrecognized(char),
}

/// Error mirroring the stock exception surface (tokenize aborts the whole
/// pseudo-statement, the caller only ever sees the exception type).
#[derive(Debug, PartialEq)]
pub enum TokError {
    ValueError,
}

const BREAK_CHARS: [char; 4] = ['_', '@', '#', '$'];

fn reserved_words(xpl: bool) -> HashSet<String> {
    let mut s: HashSet<String> = [
        "BIT", "BY", "CALL", "CASE", "CHARACTER", "DO", "DECLARE", "ELSE", "END", "EOF", "FIXED",
        "GO", "GOTO", "IF", "INITIAL", "LABEL", "LITERALLY", "MOD", "PROCEDURE", "RETURN", "THEN",
        "TO", "WHILE",
        // XPL/I:
        "COMMON", "UNTIL", "ARRAY", "BASED", "RECORD", "DYNAMIC", "ESCAPE", "REPEAT",
    ]
    .iter()
    .map(|x| x.to_string())
    .collect();
    if xpl {
        for w in ["COMMON", "UNTIL", "ARRAY", "BASED", "RECORD", "DYNAMIC", "ESCAPE", "REPEAT"] {
            s.remove(w);
        }
    }
    s
}

fn built_ins(xpl: bool) -> HashSet<String> {
    let mut s: HashSet<String> = [
        "ADDR",
        "BYTE",
        "CLOCK_TRAP",
        "COREBYTE",
        "COREWORD",
        "DATE",
        "DATE_OF_GENERATION",
        "DESCRIPTOR",
        "EXIT",
        "FILE",
        "FREEBASE",
        "FREELIMIT",
        "FREEPOINT",
        "INLINE",
        "INPUT",
        "INTERRUPT_TRAP",
        "LENGTH",
        "MONITOR",
        "MONITOR_LINK",
        "NDESCRIPT",
        "OUTPUT",
        "RECORD_WIDTH",
        "SHL",
        "SHR",
        "SUBSTR",
        "TIME",
        "TIME_OF_GENERATION",
        "TRACE",
        "UNTRACE",
        // XPL/I extensions:
        "LINE_COUNT",
        "SET_LINELIM",
        "LINK",
        "PARM_FIELD",
        "STRING",
        "STRING_GT",
        "ABS",
        "COREHALFWORD",
        "XPL_COMPILER_VERSION",
    ]
    .iter()
    .map(|x| x.to_string())
    .collect();
    if xpl {
        for w in [
            "LINE_COUNT",
            "SET_LINELIM",
            "LINK",
            "PARM_FIELD",
            "STRING",
            "STRING_GT",
            "ABS",
            "COREHALFWORD",
            "RECORD_WIDTH",
            "XPL_COMPILER_VERSION",
        ] {
            s.remove(w);
        }
    }
    s
}

const OPERATOR_LEADINS: [char; 12] =
    ['|', '&', '~', '=', '<', '>', '+', '-', '*', '/', '.', '^'];
const OPERATOR_PAIRS: [&str; 6] = ["~=", "~<", "~>", "<=", ">=", "||"];

fn digits_set(kind: char) -> (HashSet<char>, u32) {
    match kind {
        'x' => (
            "0123456789ABCDEF".chars().collect::<HashSet<char>>(),
            16,
        ),
        'd' => ("0123456789".chars().collect::<HashSet<char>>(), 10),
        'o' => ("01234567".chars().collect::<HashSet<char>>(), 8),
        'q' => ("0123".chars().collect::<HashSet<char>>(), 4),
        'b' => ("01".chars().collect::<HashSet<char>>(), 2),
        _ => unreachable!(),
    }
}

/// Port of `xtokenize.xtokenize(scope, pseudoStatement)`.
/// `Err(ValueError)` mirrors the stock `int('', radix)` abort.
pub fn xtokenize(scope: &Scope, stmt: &str, xpl: bool) -> Result<Vec<Token>, TokError> {
    let s: Vec<char> = stmt.chars().collect();
    let mut tokens: Vec<Token> = Vec::new();
    // if pseudoStatement[:2] in ["/?", "/%"]: return tokens
    if s.len() >= 2 && ((s[0] == '/' && s[1] == '?') || (s[0] == '/' && s[1] == '%')) {
        return Ok(tokens);
    }
    let reserved = reserved_words(xpl);
    let builtins = built_ins(xpl);
    let mut i: usize = 0;
    let mut is_procedure_def_line = false;
    while i < s.len() {
        // lastOperator: the operator field of the last token, or ''
        let last_operator = match tokens.last() {
            Some(Token::Operator(o)) => o.clone(),
            _ => String::new(),
        };
        let c = s[i];
        i += 1;
        if c == ' ' {
            continue;
        }
        // "< =" spelled apart -> "<="  (repair mutates the previous token)
        let joined = format!("{}{}", last_operator, c);
        if OPERATOR_PAIRS.contains(&joined.as_str()) {
            if let Some(Token::Operator(o)) = tokens.last_mut() {
                *o = joined;
            }
            continue;
        }
        if [';', '(', ')', ',', ':'].contains(&c) {
            tokens.push(Token::Punct(c.to_string()));
            continue;
        }
        if c.is_ascii_digit() {
            // Python isdigit()/isalpha() are Unicode-wide; the corpus is
            // 7-bit ASCII by README contract, so ASCII sets are exact there.
            let (radix_digits, radix_len);
            if c == '0'
                && i + 1 < s.len()
                && matches!(s[i], 'x' | 'b' | 'o' | 'q')
            {
                let k = s[i];
                let (set, len) = digits_set(k);
                radix_digits = set;
                radix_len = len;
                i += 1;
            } else {
                let (set, len) = digits_set('d');
                radix_digits = set;
                radix_len = len;
                i -= 1;
            }
            let mut j = i;
            while j < s.len() && radix_digits.contains(&s[j]) {
                j += 1;
            }
            let text: String = s[i..j].iter().collect();
            match py_int_radix(&text, radix_len) {
                Some(v) => tokens.push(Token::Number(v)),
                None => return Err(TokError::ValueError),
            }
            i = j;
            continue;
        }
        if c.is_ascii_alphabetic() || BREAK_CHARS.contains(&c) {
            let mut j = i;
            while j < s.len() && (s[j].is_ascii_alphanumeric() || BREAK_CHARS.contains(&s[j])) {
                j += 1;
            }
            let identifier: String = s[i - 1..j].iter().collect::<String>().to_uppercase();
            i = j;
            if identifier == "MOD" {
                tokens.push(Token::Operator("mod".to_string()));
            } else if reserved.contains(&identifier) {
                if identifier == "PROCEDURE" {
                    is_procedure_def_line = true;
                }
                tokens.push(Token::Reserved(identifier));
            } else if builtins.contains(&identifier) && !is_procedure_def_line {
                if scope.get_attributes(&identifier) == None {
                    tokens.push(Token::Builtin(identifier));
                } else {
                    tokens.push(Token::Identifier(identifier));
                }
            } else {
                tokens.push(Token::Identifier(identifier));
            }
            continue;
        }
        if c == '\'' {
            let mut j = i;
            while j < s.len() && s[j] != '\'' {
                j += 1;
            }
            let text: String = s[i..j].iter().collect();
            if j >= s.len() {
                tokens.push(Token::Str {
                    text,
                    unterminated: true,
                });
            } else {
                tokens.push(Token::Str {
                    text,
                    unterminated: false,
                });
                j += 1;
            }
            i = j;
            continue;
        }
        if OPERATOR_LEADINS.contains(&c) {
            // The pair check slices the RAW statement: a '^' never forms
            // "~=" here even though the token becomes '~'.
            let pair_end = if i + 1 <= s.len() { i + 1 } else { s.len() };
            let pair: String = s[i - 1..pair_end].iter().collect();
            if OPERATOR_PAIRS.contains(&pair.as_str()) {
                tokens.push(Token::Operator(pair));
                i += 1;
            } else {
                let tok = if c == '^' { '~' } else { c };
                tokens.push(Token::Operator(tok.to_string()));
            }
            continue;
        }
        tokens.push(Token::Unrecognized(c));
    }
    Ok(tokens)
}

/// Python `int(text, radix)` for the ASCII shapes this tokenizer produces.
/// Empty or non-digit text -> None (ValueError).
fn py_int_radix(text: &str, radix: u32) -> Option<i64> {
    if text.is_empty() {
        return None;
    }
    let mut neg = false;
    let bytes: Vec<char> = text.chars().collect();
    let mut k = 0;
    if bytes[0] == '+' || bytes[0] == '-' {
        neg = bytes[0] == '-';
        k = 1;
    }
    if k >= bytes.len() {
        return None;
    }
    let mut acc: i64 = 0;
    for ch in &bytes[k..] {
        let d = match ch.to_digit(radix) {
            Some(d) => d as i64,
            None => return None,
        };
        acc = acc.checked_mul(radix as i64)?.checked_add(d)?;
    }
    Some(if neg { -acc } else { acc })
}

/// Python `repr()` of a str, restricted to the ranges the stock corpus and
/// our fixtures exercise (ASCII controls escaped, printable kept; non-ASCII
/// printable kept verbatim as CPython does).
pub fn py_repr_str(s: &str) -> String {
    let has_single = s.contains('\'');
    let has_double = s.contains('"');
    let quote = if has_single && !has_double { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// Python list-repr dump of the token stream, byte-identical to
/// `print(tokens)` on the stock dicts.
pub fn dump_tokens(tokens: &[Token]) -> String {
    let parts: Vec<String> = tokens.iter().map(dump_token).collect();
    format!("[{}]", parts.join(", "))
}

fn dump_token(t: &Token) -> String {
    match t {
        Token::Punct(p) => py_repr_str(p),
        Token::Number(n) => format!("{{'number': {}}}", n),
        Token::Operator(o) => format!("{{'operator': {}}}", py_repr_str(o)),
        Token::Reserved(r) => format!("{{'reserved': {}}}", py_repr_str(r)),
        Token::Builtin(b) => format!("{{'builtin': {}}}", py_repr_str(b)),
        Token::Identifier(i) => format!("{{'identifier': {}}}", py_repr_str(i)),
        Token::Str {
            text,
            unterminated,
        } => {
            if *unterminated {
                format!("{{'string': {}, 'unterminated': True}}", py_repr_str(text))
            } else {
                format!("{{'string': {}}}", py_repr_str(text))
            }
        }
        Token::Unrecognized(c) => format!("{{'unrecognized': {}}}", py_repr_str(&c.to_string())),
    }
}

#[cfg(test)]
mod selfcheck {
    use super::*;

    fn t(stmt: &str) -> String {
        dump_tokens(&xtokenize(&Scope::default(), stmt, false).unwrap())
    }

    #[test]
    fn repr_shapes_match_stock_probe() {
        // Verbatim from a live stock `python3` import probe (2026-12-14).
        assert_eq!(
            t("X = 'HELLO';"),
            "[{'identifier': 'X'}, {'operator': '='}, {'string': 'HELLO'}, ';']"
        );
        assert_eq!(t("A <= B"), "[{'identifier': 'A'}, {'operator': '<='}, {'identifier': 'B'}]");
        assert_eq!(t("N = 0x1F;"), "[{'identifier': 'N'}, {'operator': '='}, {'number': 31}, ';']");
    }

    #[test]
    fn directive_prefix_returns_empty() {
        assert_eq!(t("/?P...?/"), "[]");
        assert_eq!(t("/%INCLUDE X %/"), "[]");
    }

    #[test]
    fn spaced_pair_repairs_previous_token() {
        assert_eq!(
            t("A < = B ~ > C"),
            "[{'identifier': 'A'}, {'operator': '<='}, {'identifier': 'B'}, {'operator': '~>'}, {'identifier': 'C'}]"
        );
    }

    #[test]
    fn radix_and_errors() {
        assert_eq!(t("0x"), "[{'number': 0}, {'identifier': 'X'}]");
        assert_eq!(
            xtokenize(&Scope::default(), "A=0x;", false),
            Err(TokError::ValueError)
        );
        assert_eq!(t("Q=0q3;"), "[{'identifier': 'Q'}, {'operator': '='}, {'number': 3}, ';']");
        assert_eq!(t("O=0o17;"), "[{'identifier': 'O'}, {'operator': '='}, {'number': 15}, ';']");
    }

    #[test]
    fn mod_caret_and_unterminated() {
        assert_eq!(
            t("A MOD B"),
            "[{'identifier': 'A'}, {'operator': 'mod'}, {'identifier': 'B'}]"
        );
        assert_eq!(
            t("A ^ B"),
            "[{'identifier': 'A'}, {'operator': '~'}, {'identifier': 'B'}]"
        );
        assert_eq!(
            t("A = 'abc"),
            "[{'identifier': 'A'}, {'operator': '='}, {'string': 'abc', 'unterminated': True}]"
        );
    }
}

//! Port of yaASMpreprocessor.py, loop-for-loop.  `re` uses become the
//! hand-written matchers at the bottom of this file.
//!
//! WAVE-1 SEAM: the macro-invocation branch (`fields[1] in macros`) and
//! MACRO/ENDMAC *registration* are wave 2; MACRO/ENDMAC *skipping* and
//! the (inert) expansion branch are ported here so wave 2 only wires in
//! defineMacros().

use crate::errors::*;
use crate::expr::*;
use crate::lex::*;
use crate::pyfmt::*;
use std::collections::HashMap;

pub const UNLIST_SUFFIX: &str = " \u{7f}"; // " " + chr(127)

/// One macro as stored by defineMacros (wave-2 seam; never populated in
/// wave 1).
#[derive(Clone, Default)]
pub struct MacDef {
    pub formal_args: Vec<String>,
    pub num_args: i64,
    pub lines: Vec<String>,
}

pub struct PreEnv<'a> {
    pub constants: &'a mut OrderMap<ConstVal>,
    pub macros: &'a OrderMap<MacDef>,
    pub ptc: bool,
    pub allow_unlist: bool,
    pub errors: &'a mut Errors,
    pub counts: &'a mut Counts,
}

fn err_out() -> ! {
    // stock: "Implementation error: ..." + traceback path
    eprintln!("Implementation error: exiting");
    std::process::exit(1);
}

/// stock addError(n, msg[, nn]) inside the preprocessor.
fn ae(e: &mut PreEnv, n: usize, msg: &str, nn: i64, n_lines: usize) -> Result<(), ()> {
    add_error(e.errors, e.counts, n, msg, nn, n_lines).ok_or(())
}

pub fn preprocessor(lines: &[String], expanded: &mut Vec<Vec<String>>, e: &mut PreEnv) {
    let n_lines = lines.len();
    let mut telds: OrderMap<(String, String)> = OrderMap::new();
    let mut mangled_symbols: OrderMap<Vec<ConstNum>> = OrderMap::new();
    let mut amp_c1 = 0i64;
    let mut amp_string = "000".to_string();
    let mut amp_used = false;
    let mut in_macro = String::new();
    let mut ifs: Vec<bool> = Vec::new();
    let mut suffix = String::new();
    let max_shf: i128 = if e.ptc { 6 } else { 2 };
    let mut pat_counter = 1u64;

    for n in 0..n_lines {
        if n >= e.errors.list.len() {
            err_out();
        }
        let mut nn = 0usize;
        while nn < expanded[n].len() {
            let mut line = expanded[n][nn].clone();
            nn += 1;
            let nn_e = (nn - 1) as i64; // value passed to addError by stock

            // full-line comments / tiny lines: no processing
            let l0: Vec<char> = line.chars().take(1).collect();
            if matches!(l0.first(), Some('*') | Some('#') | Some('$'))
                || line.chars().count() < 8
            {
                continue;
            }
            let mut fields = line_split(&line);

            // MACRO / ENDMAC region skipping
            if fields.len() >= 2 {
                if !in_macro.is_empty() {
                    if fields[1] == "ENDMAC" {
                        in_macro.clear();
                        continue;
                    }
                } else if fields[1] == "MACRO" {
                    in_macro = fields[0].clone();
                }
                if !in_macro.is_empty() {
                    continue;
                }
            }

            // IF/ENDIF (nested)
            if fields.len() >= 3 && fields[1] == "IF" {
                let operand = fields[2].clone();
                let mut comparison = String::new();
                for c in ["=(", "<(", ">("] {
                    if operand.contains(c) {
                        comparison = c.to_string();
                        break;
                    }
                }
                if comparison.is_empty() {
                    let _ = ae(e, n, "Error: Illegal comparison", nn_e, n_lines);
                    continue;
                }
                let ofields: Vec<String> = split_keep(&operand, &comparison);
                let last_ok = ofields
                    .get(1)
                    .map(|s| s.ends_with(')'))
                    .unwrap_or(false);
                if ofields.len() != 2 || !last_ok {
                    let _ = ae(e, n, "Error: Illegal comparison", nn_e, n_lines);
                    continue;
                }
                let constant = ofields[0].clone();
                let mut constant_value: Option<ConstNum> = None;
                if constant.starts_with('(') && constant.ends_with(')') {
                    match ya_evaluate(&constant[1..constant.len() - 1], e.constants) {
                        Ok(v) => constant_value = Some(v),
                        Err(_) => {
                            let _ = ae(
                                e,
                                n,
                                "Error: Cannot evaluate expression",
                                nn_e,
                                n_lines,
                            );
                            continue;
                        }
                    }
                } else if !e.constants.contains_key(&constant) {
                    let _ = ae(
                        e,
                        n,
                        &format!("Error: Constant ({}) not found", constant),
                        nn_e,
                        n_lines,
                    );
                    continue;
                } else {
                    match e.constants.get(&constant) {
                        Some(ConstVal::Num(cn)) => constant_value = Some(cn.clone()),
                        Some(ConstVal::Deq(_)) => err_out(),
                        None => continue,
                    }
                }
                let expression = ofields[1][..ofields[1].len() - 1].to_string();
                let value = match ya_evaluate(&expression, e.constants) {
                    Ok(v) => v,
                    Err(_) => {
                        let _ = ae(
                            e,
                            n,
                            "Error: Cannot evaluate expression",
                            nn_e,
                            n_lines,
                        );
                        continue;
                    }
                };
                let cv = constant_value.unwrap();
                if value.scale.is_some() || cv.scale.is_some() {
                    let _ = ae(
                        e,
                        n,
                        "Implementation: Scale in IF condition",
                        nn_e,
                        n_lines,
                    );
                    continue;
                }
                let (v1, v2) = (cv.number.clone(), value.number.clone());
                let is_true = if comparison == "=(" {
                    num_eq(&v1, &v2)
                } else if comparison == "<(" {
                    num_lt(&v1, &v2)
                } else {
                    num_gt(&v1, &v2)
                };
                ifs.push(is_true);
                nn -= 1;
                expanded[n].remove(nn);
                continue;
            }
            if fields.len() >= 2 && fields[1] == "ENDIF" {
                if !ifs.is_empty() {
                    ifs.pop();
                } else {
                    let _ = ae(e, n, "Info: ENDIF without IF", nn_e, n_lines);
                }
                nn -= 1;
                expanded[n].remove(nn);
                continue;
            }
            if !ifs.iter().all(|b| *b) {
                nn -= 1;
                expanded[n].remove(nn);
                continue;
            }

            // line format (.lvdc8 vs .lvdc)
            let fmt = if line.contains('\t') || line.as_bytes().get(7) == Some(&b' ') {
                "%-8s%-8s%s"
            } else {
                "%-7s%-8s%s"
            };

            // -------- constant mangling inside (...) areas --------
            // stock comment-start detection:
            //   c = 22; for c in range(16,len(line)): if line[c].isspace(): break
            //   c += 1; c = max(c, 23)
            let line_chars: Vec<char> = line.chars().collect();
            let mut cpos: i64 = 22;
            if line_chars.len() > 16 {
                let mut c: i64 = 16;
                let mut i = 16usize;
                while i < line_chars.len() {
                    c = i as i64;
                    if line_chars[i].is_whitespace() {
                        break;
                    }
                    i += 1;
                }
                cpos = c; // if loop never broke, c == len-1 (Python semantics)
            }
            cpos += 1;
            if cpos < 23 {
                cpos = 23;
            }
            let head_count = (cpos as usize).min(line_chars.len());
            let head: String = line_chars[..head_count].iter().collect();
            let p_areas = find_paren_areas(&head); // \([^)]*\) spans
            let mut starts: HashMap<usize, String> = HashMap::new();
            {
                // iterate constants in insertion order (collect names first;
                // pat compilation mutates values, not keys)
                let names: Vec<String> = e.constants.keys().to_vec();
                for cname in names {
                    if cname.contains('#') {
                        continue;
                    }
                    // lazily compile the matchers, remembering identity
                    let (pat, is_num) = match e.constants.get(&cname) {
                        Some(ConstVal::Num(cn)) => (cn.pat, true),
                        _ => (None, false),
                    };
                    if !is_num {
                        continue;
                    }
                    let pat = match pat {
                        Some(p) => p,
                        None => {
                            let p = pat_counter;
                            pat_counter += 1;
                            if let Some(ConstVal::Num(cn)) = e.constants.get_mut(&cname) {
                                cn.pat = Some(p);
                            }
                            p
                        }
                    };
                    for (a, b) in p_areas.iter() {
                        let slice: String = line_chars[*a..*b].iter().collect();
                        // pat1: \bNAME[^.A-Z0-9#]
                        for st in pat1_starts(&cname, &slice) {
                            starts.insert(st + a, cname.clone());
                        }
                        // pat2: \bNAME$
                        if let Some(st) = pat2_start(&cname, &slice) {
                            starts.insert(st + a, cname.clone());
                        }
                    }
                }
            }
            if !starts.is_empty() {
                let mut positions: Vec<usize> = starts.keys().copied().collect();
                positions.sort_unstable();
                let mut new_line = String::new();
                let mut last_end = 0usize; // char indices
                for start in positions {
                    let constant = starts[&start].clone();
                    let c = match e.constants.get(&constant) {
                        Some(ConstVal::Num(cn)) => cn.clone(),
                        _ => continue,
                    };
                    if !mangled_symbols.contains_key(&constant) {
                        mangled_symbols.insert(&constant, Vec::new());
                    }
                    let list = mangled_symbols.get_mut(&constant).unwrap();
                    if !list.iter().any(|x| x.py_eq(&c)) {
                        list.push(c.clone());
                    }
                    let index = list.iter().position(|x| x.py_eq(&c)).unwrap();
                    let mangled = pyfmt(
                        &format!("{}#%03d", constant),
                        &[FmtArg::I(index as i128)],
                    );
                    if !e.constants.contains_key(&mangled) {
                        e.constants
                            .insert(&mangled, ConstVal::Num(c.clone()));
                    }
                    let cn_len = constant.chars().count();
                    let between: String = line_chars[last_end..start].iter().collect();
                    new_line = new_line + &between + &mangled;
                    last_end = start + cn_len;
                }
                let tail: String = line_chars[last_end.min(line_chars.len())..]
                    .iter()
                    .collect();
                new_line = new_line + &tail;
                line = new_line;
                expanded[n][nn - 1] = line.clone();
                fields = line_split(&line);
            }

            // -------- macro invocations (INERT wave 1) --------
            if fields.len() >= 2 && e.macros.contains_key(&fields[1]) {
                if amp_used {
                    amp_c1 += 1;
                    amp_string = pyfmt("%03d", &[FmtArg::I(amp_c1 as i128)]);
                    amp_used = false;
                }
                let macro_def = e.macros.get(&fields[1]).unwrap().clone();
                let ofields: Vec<String> = if fields.len() >= 3 {
                    fields[2].split(',').map(|s| s.to_string()).collect()
                } else {
                    Vec::new()
                };
                let num_args = ofields.len() as i64;
                if macro_def.num_args != 0 && num_args != macro_def.num_args {
                    let _ = ae(
                        e,
                        n,
                        &format!(
                            "Error: Wrong number ({} != {}) of macro arguments: [{}]",
                            num_args,
                            macro_def.num_args,
                            macro_def
                                .formal_args
                                .iter()
                                .map(|a| format!("'{}'", a))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        nn_e,
                        n_lines,
                    );
                } else {
                    let macro_lines = macro_def.lines.clone();
                    let formal_args = macro_def.formal_args.clone();
                    let num_args = formal_args.len();
                    let mut expanded_macro: Vec<String> = Vec::new();
                    for m in 0..macro_lines.len() {
                        let mut mline = macro_lines[m].clone();
                        if mline.contains("&C1") {
                            mline = py_replace_all(&mline, "&C1", &amp_string);
                            amp_used = true;
                        }
                        for ii in 0..num_args {
                            let replacement = ofields[ii].clone();
                            mline = re_sub_word(&formal_args[ii], &replacement, &mline);
                            if replacement.starts_with('=') && mline.contains("==") {
                                mline = mline.replace("==", "=");
                            }
                        }
                        let macro_line = line_split(&mline);
                        let skip = macro_line.is_empty()
                            || (macro_line.len() == 1
                                && (macro_line[0].starts_with('*')
                                    || macro_line[0].starts_with('#')
                                    || macro_line[0].starts_with('$')));
                        if skip {
                            continue;
                        }
                        let lhs = macro_line[0].clone();
                        let operator = macro_line[1].clone();
                        if operator == "UNLIST" && e.allow_unlist {
                            suffix = UNLIST_SUFFIX.to_string();
                        }
                        let operand = if macro_line.len() < 3 {
                            String::new()
                        } else {
                            macro_line[2].clone()
                        };
                        let lhs = if m == 0 && !fields[0].is_empty() {
                            fields[0].clone()
                        } else {
                            lhs
                        };
                        expanded_macro.push(pyfmt(
                            fmt,
                            &[FmtArg::st(lhs), FmtArg::st(operator.clone()), FmtArg::st(operand)],
                        ) + &suffix);
                        if operator == "LIST" {
                            suffix.clear();
                        }
                    }
                    nn -= 1;
                    let a = nn;
                    let b = nn + 1;
                    expanded[n].splice(a..b, expanded_macro);
                    continue;
                }
            }

            // -------- TELD / TELM --------
            if fields.len() >= 3 && fields[0].is_empty() && fields[1] == "TELD" {
                let subfields: Vec<&str> = fields[2].split(',').collect();
                if subfields.len() == 3 {
                    telds.insert(
                        subfields[0],
                        (format!("D.HTR{}", subfields[1]), subfields[2].to_string()),
                    );
                    continue;
                }
            }
            if fields.len() >= 3 && fields[1] == "TELM" {
                if !telds.contains_key(&fields[2]) {
                    let _ = ae(
                        e,
                        n,
                        &format!("Error: TELD not found for TELM {}", fields[2]),
                        nn_e,
                        n_lines,
                    );
                    continue;
                }
                let teld = telds.get(&fields[2]).unwrap().clone();
                let replacement = vec![
                    pyfmt(fmt, &[FmtArg::st(""), FmtArg::st("BLOCK"), FmtArg::st("3")]),
                    pyfmt(
                        fmt,
                        &[FmtArg::st(fields[0].clone()), FmtArg::st("HOP"), FmtArg::st(teld.0.clone())],
                    ),
                    pyfmt(
                        fmt,
                        &[FmtArg::st(""), FmtArg::st("CLA"), FmtArg::st(fields[2].clone())],
                    ),
                    pyfmt(fmt, &[FmtArg::st(""), FmtArg::st("PIO"), FmtArg::st(teld.1.clone())]),
                ];
                nn -= 1;
                let a = nn;
                let b = nn + 1;
                expanded[n].splice(a..b, replacement);
                continue;
            }

            // -------- LHS+(expr) / LHS-(expr) inline evaluation --------
            if fields.len() >= 3 {
                let mut fields2 = fields[2].clone();
                loop {
                    if !fields2.contains("+(") && !fields2.contains("-(") {
                        break;
                    }
                    let mut index = find_sub(&fields2, "+(");
                    if index < 0 {
                        index = find_sub(&fields2, "-(");
                    }
                    if index < 0 {
                        break;
                    }
                    index += 1; // point at '('
                    let index2 = find_sub(&fields2, ")");
                    if index2 < 0 {
                        let _ = ae(
                            e,
                            n,
                            "Error: No end parenthesis in expression",
                            nn_e,
                            n_lines,
                        );
                        break;
                    }
                    let index2 = index2 + 1;
                    let sub: String = chars(&fields2)[index as usize..index2 as usize]
                        .iter()
                        .collect();
                    let value = match ya_evaluate(&sub, e.constants) {
                        Ok(v) => v,
                        Err(error) => {
                            let _ = ae(e, n, &error, nn_e, n_lines);
                            break;
                        }
                    };
                    let v = match hround(&HroundIn::Num(&value.number)) {
                        Some(Num::I(i)) => i,
                        Some(Num::F(f)) => f as i128,
                        None => err_out(), // TypeError on None >= 0
                    };
                    let fc = chars(&fields2);
                    if v >= 0 {
                        let mut s: String = fc[..index as usize].iter().collect();
                        s += &pyfmt("%d", &[FmtArg::I(v)]);
                        s += &fc[index2 as usize..].iter().collect::<String>();
                        fields2 = s;
                    } else {
                        let c = if fc[(index - 1) as usize] == '+' {
                            "-"
                        } else {
                            "+"
                        };
                        let mut s: String = fc[..(index - 1) as usize].iter().collect();
                        s.push_str(c);
                        s += &pyfmt("%d", &[FmtArg::I(-v)]);
                        s += &fc[index2 as usize..].iter().collect::<String>();
                        fields2 = s;
                    }
                }
                if fields2 != fields[2] {
                    nn -= 1;
                    expanded[n][nn] = py_replace_all(&line, &fields[2], &fields2);
                    fields[2] = fields2.clone();
                }
            }

            // -------- TABLE / DEC with (expression) operand --------
            let fields2_for_eval = if fields.len() >= 3 {
                fields[2].clone()
            } else {
                String::new()
            };
            if fields.len() >= 3
                && (fields[1] == "TABLE" || fields[1] == "DEC")
                && fields[2].starts_with('(')
            {
                let value = match ya_evaluate(&fields2_for_eval, e.constants) {
                    Ok(v) => v,
                    Err(error) => {
                        let _ = ae(e, n, &error, nn_e, n_lines);
                        continue;
                    }
                };
                let mut fields2 = value.number.py_str().to_uppercase();
                if fields[1] == "DEC" {
                    if let Some(s) = value.scale {
                        fields2 += &format!("B{}", s);
                    }
                }
                if fields[2] != fields2 {
                    nn -= 1;
                    expanded[n][nn] = py_replace_all(&line, &fields[2], &fields2);
                    continue;
                }
            }

            if fields.len() >= 3 && !fields[0].is_empty() && (fields[1] == "DEQD" || fields[1] == "DEQS") {
                let mut f: Vec<String> = vec![fields[1].clone()];
                f.extend(fields[2].split(',').map(|s| s.to_string()));
                e.constants.insert(&fields[0], ConstVal::Deq(f));
            } else if e.ptc
                && fields.len() >= 3
                && fields[1] == "CDS"
                && fields[2].split(',').count() == 2
            {
                // stock: entire replacement commented out -> pass
            } else if !e.ptc
                && fields.len() >= 3
                && fields[1] == "CDS"
                && e.constants.contains_key(&fields[2])
            {
                let deq = match e.constants.get(&fields[2]) {
                    Some(ConstVal::Deq(l)) if l.len() >= 3 => l.clone(),
                    _ => Vec::new(),
                };
                if !deq.is_empty() {
                    let op = if deq[0] == "DEQS" {
                        "CDSS"
                    } else if deq[0] == "DEQD" {
                        "CDSD"
                    } else {
                        "CDS"
                    };
                    let newline = pyfmt(
                        fmt,
                        &[
                            FmtArg::st(fields[0].clone()),
                            FmtArg::st(op),
                            FmtArg::st(format!("{},{}", deq[1], deq[2])),
                        ],
                    );
                    nn -= 1;
                    expanded[n][nn] = newline;
                    continue;
                }
            } else if fields.len() >= 3 && !fields[0].is_empty() && (fields[1] == "EQU" || fields[1] == "REQ") {
                match ya_evaluate(&fields[2], e.constants) {
                    Err(error) => {
                        let _ = ae(e, n, &("Error: ".to_string() + &error), nn_e, n_lines);
                    }
                    Ok(mut value) => {
                        if fields[1] == "EQU" && e.constants.contains_key(&fields[0]) {
                            // re-EQU keeps the OLD value (stock quirk);
                            // reuse its compiled pat identity as well.
                            if let Some(ConstVal::Num(old)) = e.constants.get(&fields[0]) {
                                value.pat = old.pat;
                            }
                        }
                        value.scale = value.scale; // no-op keep
                        e.constants.insert(&fields[0], ConstVal::Num(value));
                    }
                }
            } else if fields.len() >= 3 && fields[1] == "CALL" {
                let ofields: Vec<String> = fields[2].split(',').map(|s| s.to_string()).collect();
                if ofields.len() == 1 {
                    nn -= 1;
                    expanded[n][nn] = pyfmt(
                        fmt,
                        &[
                            FmtArg::st(fields[0].clone()),
                            FmtArg::st("HOP"),
                            FmtArg::st(ofields[0].clone()),
                        ],
                    );
                    continue;
                } else if ofields.len() == 2 {
                    let line1 = pyfmt(
                        fmt,
                        &[
                            FmtArg::st(fields[0].clone()),
                            FmtArg::st("CLA"),
                            FmtArg::st(ofields[1].clone()),
                        ],
                    );
                    let line2 = pyfmt(
                        fmt,
                        &[FmtArg::st(""), FmtArg::st("HOP"), FmtArg::st(ofields[0].clone())],
                    );
                    nn -= 1;
                    let a = nn;
                    let b = nn + 1;
                    expanded[n].splice(a..b, vec![line1, line2]);
                    continue;
                } else if ofields.len() == 3 {
                    let line1 = pyfmt(
                        fmt,
                        &[
                            FmtArg::st(fields[0].clone()),
                            FmtArg::st("CLA"),
                            FmtArg::st(ofields[2].clone()),
                        ],
                    );
                    let line2 = pyfmt(fmt, &[FmtArg::st(""), FmtArg::st("STO"), FmtArg::st("775")]);
                    let line3 = pyfmt(
                        fmt,
                        &[FmtArg::st(""), FmtArg::st("CLA"), FmtArg::st(ofields[1].clone())],
                    );
                    let line4 = pyfmt(
                        fmt,
                        &[FmtArg::st(""), FmtArg::st("HOP"), FmtArg::st(ofields[0].clone())],
                    );
                    nn -= 1;
                    let a = nn;
                    let b = nn + 1;
                    expanded[n].splice(a..b, vec![line1, line2, line3, line4]);
                    continue;
                }
            } else if fields.len() >= 3 && (fields[1] == "SHL" || fields[1] == "SHR") {
                let mut count: i128 = 0;
                let eval_error = match ya_evaluate(&fields[2], e.constants) {
                    Err(error) => {
                        let _ = ae(
                            e,
                            n,
                            &("Error: ".to_string() + &error),
                            nn_e,
                            n_lines,
                        );
                        count = 0;
                        true
                    }
                    Ok(v) => {
                        let mut num = v.number.clone();
                        if let Some(sc) = v.scale {
                            let p = num_pow(&Num::I(2), &Num::I(sc as i128));
                            num = if sc >= 0 { num_mul(&num, &p) } else { num_div(&num, &p) };
                        }
                        count = match hround(&HroundIn::Num(&num)) {
                            Some(Num::I(i)) => i,
                            Some(Num::F(f)) => f as i128,
                            None => err_out(),
                        };
                        false
                    }
                };
                let _ = eval_error;
                let mut expanded_sh: Vec<String> = Vec::new();
                let mut this_label = fields[0].clone();
                let operator = fields[1].clone();
                if count > 2 {
                    let mut count = count;
                    while count > 0 {
                        let mut this_count = max_shf;
                        if this_count > count {
                            this_count = count;
                        }
                        expanded_sh.push(pyfmt(
                            fmt,
                            &[
                                FmtArg::st(this_label.clone()),
                                FmtArg::st(operator.clone()),
                                FmtArg::I(this_count),
                            ],
                        ));
                        this_label.clear();
                        count -= this_count;
                    }
                } else {
                    expanded_sh.push(pyfmt(
                        fmt,
                        &[
                            FmtArg::st(this_label.clone()),
                            FmtArg::st(operator.clone()),
                            FmtArg::I(count),
                        ],
                    ));
                }
                if fields[2] != "0" && fields[2] != "1" && fields[2] != "2" {
                    nn -= 1;
                    let a = nn;
                    let b = nn + 1;
                    let l = expanded_sh.len();
                    expanded[n].splice(a..b, expanded_sh);
                    nn += l;
                }
                continue;
            } else if fields.len() >= 3
                && fields[2].starts_with('=')
                && !fields[2].starts_with("=H'")
                && !fields[2].starts_with("=O")
            {
                let mut operand = fields[2].clone();
                if !operand.starts_with("=(") && operand.contains("B(") {
                    operand = operand.replace('=', "=(").replace("B(", ")B(");
                }
                let rest: String = operand.chars().skip(1).collect();
                let value = match ya_evaluate(&rest, e.constants) {
                    Ok(v) => v,
                    Err(error) => {
                        // stock catches only *exceptions* here for the
                        // Implementation-error exit; yaEvaluate returns
                        // error strings, which take the addError path.
                        let _ = ae(e, n, &("Error: ".to_string() + &error), nn_e, n_lines);
                        continue;
                    }
                };
                let mut replacement = "=".to_string() + &value.number.py_str().to_uppercase();
                if let Some(s) = value.scale {
                    replacement += &format!("B{}", s);
                }
                if replacement != fields[2] {
                    nn -= 1;
                    expanded[n][nn] = py_replace_all(&line, &fields[2], &replacement);
                    continue;
                }
            }
        }
    }
}

// ------------------------------------------------------------------ helpers

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// Python `str.split(sep)` keeping empty fields (opposite of split()).
fn split_keep(s: &str, sep: &str) -> Vec<String> {
    s.split(sep).map(|x| x.to_string()).collect()
}

/// Python `str.replace(old, new)` — replace all occurrences.
pub fn py_replace_all(s: &str, old: &str, new: &str) -> String {
    s.replace(old, new)
}

/// `str.find(sub)` returning -1-style negative via i64.
fn find_sub(s: &str, sub: &str) -> i64 {
    // char-indexed, matching Python
    let sc: Vec<char> = s.chars().collect();
    let pc: Vec<char> = sub.chars().collect();
    if pc.is_empty() || sc.len() < pc.len() {
        return -1;
    }
    for i in 0..=(sc.len() - pc.len()) {
        if sc[i..i + pc.len()] == pc[..] {
            return i as i64;
        }
    }
    -1
}

/// `\([^)]*\)` matches within `s`: returns (start,end) char spans.
fn find_paren_areas(s: &str) -> Vec<(usize, usize)> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < c.len() {
        if c[i] == '(' {
            if let Some(j) = c[i + 1..].iter().position(|x| *x == ')') {
                out.push((i, i + 1 + j + 1));
                i = i + 1 + j + 1;
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `\bNAME[^.A-Z0-9#]` start positions inside `s` (NAME may contain '.';
/// stock escapes them via "[.]", which means literal '.' — handled).
pub fn pat1_starts(name: &str, s: &str) -> Vec<usize> {
    let sc: Vec<char> = s.chars().collect();
    let nc: Vec<char> = name.chars().collect();
    let mut out = Vec::new();
    if nc.is_empty() {
        return out;
    }
    let mut i = 0usize;
    while i + nc.len() <= sc.len() {
        if sc[i..i + nc.len()] == nc[..] {
            let before_ok = i == 0 || !is_word(sc[i - 1]);
            // \b needs a boundary only when name starts with a word char
            let name_word_start = is_word(nc[0]);
            let after = sc.get(i + nc.len()).copied();
            // pattern requires a following char NOT in [.A-Z0-9#]
            let after_ok = match after {
                Some(c) => !(c == '.' || c.is_ascii_uppercase() || c.is_ascii_digit() || c == '#'),
                None => false,
            };
            if after_ok && (!name_word_start || before_ok) {
                out.push(i);
            }
        }
        i += 1;
    }
    out
}

/// `\bNAME$` start position inside `s` (first match or None).
pub fn pat2_start(name: &str, s: &str) -> Option<usize> {
    let sc: Vec<char> = s.chars().collect();
    let nc: Vec<char> = name.chars().collect();
    if nc.is_empty() || sc.len() < nc.len() {
        return None;
    }
    let i = sc.len() - nc.len();
    if sc[i..] == nc[..] {
        let before_ok = i == 0 || !is_word(sc[i - 1]);
        if before_ok || !is_word(nc[0]) {
            return Some(i);
        }
    }
    None
}

/// `re.sub("\\bNAME\\b", replacement, mline)` — wave-2 seam path, all
/// occurrences.
fn re_sub_word(name: &str, replacement: &str, s: &str) -> String {
    let sc: Vec<char> = s.chars().collect();
    let nc: Vec<char> = name.chars().collect();
    let rc: Vec<char> = replacement.chars().collect();
    let mut out: Vec<char> = Vec::new();
    let mut i = 0usize;
    if nc.is_empty() {
        return s.to_string();
    }
    while i < sc.len() {
        if i + nc.len() <= sc.len()
            && sc[i..i + nc.len()] == nc[..]
            && (i == 0 || !is_word(sc[i - 1]) || !is_word(nc[0]))
            && match sc.get(i + nc.len()) {
                Some(c) => !is_word(*c) || !is_word(*nc.last().unwrap()),
                None => true,
            }
        {
            out.extend_from_slice(&rc);
            i += nc.len();
        } else {
            out.push(sc[i]);
            i += 1;
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod selfcheck {
    use super::*;

    fn run(lines: &[&str], ptc: bool) -> (Vec<Vec<String>>, Errors) {
        let lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
        let mut expanded: Vec<Vec<String>> =
            lines.iter().map(|l| vec![l.clone()]).collect();
        let mut errors = Errors::new();
        errors.list = vec![Vec::new(); lines.len()];
        let mut counts = Counts::new();
        let mut constants: OrderMap<ConstVal> = OrderMap::new();
        let macros: OrderMap<MacDef> = OrderMap::new();
        {
            let mut e = PreEnv {
                constants: &mut constants,
                macros: &macros,
                ptc,
                allow_unlist: true,
                errors: &mut errors,
                counts: &mut counts,
            };
            preprocessor(&lines, &mut expanded, &mut e);
        }
        (expanded, errors)
    }

    #[test]
    fn equ_then_paren_mangling() {
        let (expanded, errors) = &run(
            &[
                "FOO     EQU     277           ; a constant",
                "        CLA     (FOO+3)       ; use it",
            ],
            false,
        );
        // second operand of the second line gets FOO -> FOO#000
        assert!(expanded[1][0].contains("FOO#000"), "{:?}", expanded[1]);
        // EQU line itself untouched
        assert!(expanded[0][0].starts_with("FOO     EQU"));
        assert_eq!(errors.list.iter().map(|l| l.len()).sum::<usize>(), 0);
    }

    #[test]
    fn call_expands() {
        let (expanded, _) = &run(&["ABC     CALL    RTN,AC      ; 2-arg"], false);
        assert_eq!(expanded[0].len(), 2);
        assert!(expanded[0][0].contains("CLA"));
        assert!(expanded[0][1].contains("HOP"));
    }

    #[test]
    fn shl_expands() {
        let (expanded, _) = &run(&["ABC     SHL     5           ; shift"], false);
        assert_eq!(expanded[0].len(), 3);
        assert!(expanded[0][0].contains("SHL     2"));
    }


    #[test]
    fn if_blocks_and_equals() {
        let (expanded, _) = &run(
            &[
                "FOO     EQU     3             ;",
                "        IF      FOO<(5)       ; take it",
                "ABC     CLA     (FOO+1)       ; in block",
                "        ENDIF                 ;",
                "DEF     CLA     =(3+4)        ; equals",
            ],
            false,
        );
        assert!(expanded[2][0].contains("FOO#000"));
        assert!(expanded[4][0].contains("=7"), "{:?}", expanded[4]);
    }

    #[test]
    fn if_false_drops_block() {
        let (expanded, _) = &run(
            &[
                "FOO     EQU     7             ;",
                "        IF      FOO<(5)       ; false",
                "ABC     CLA     (FOO+1)       ; dropped",
                "        ENDIF                 ;",
            ],
            false,
        );
        assert!(expanded[2].is_empty());
    }

    #[test]
    fn telm_needs_teld() {
        let (_, errors) = &run(&["X       TELM    DELAY1        ;"], false);
        let msgs: Vec<&String> = errors.list.iter().flatten().map(|(_, m)| m).collect();
        assert_eq!(msgs, vec!["Error: TELD not found for TELM DELAY1"]);
    }
}
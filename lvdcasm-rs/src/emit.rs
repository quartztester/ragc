//! Pass 4: assembly + listing (transcription of yaASM.py 2107-3475,
//! html branches ported in wave-3a via crate::html; flowchart *graphics*
//! generation remains EVIDENCE-SKIPped — see NOTES).

use crate::expr::*;
use crate::html::{self, ColorCtx, Html};
use crate::pyfmt::*;
use crate::state::*;

pub struct Lf {
    pub formats: Vec<&'static str>,
    pub header: &'static str,
    pub tra: usize,
    pub im: usize,
    pub is: usize,
    pub syl: usize,
    pub loc: usize,
    pub op: usize,
    pub dm: usize,
    pub ds: usize,
    pub a9: usize,
    pub adr: usize,
    pub constant: usize,
    pub expansion: usize,
    pub raw: usize,
}

pub fn lf(ptc: bool) -> Lf {
    if ptc {
        Lf {
            formats: vec!["%1s", "   %2s ", "%2s ", "%1s ", "%03s    ", "%02s ", "%2s ", "%02s ", "%1s ", "%03s    ", "%9s  ", "%1s ", "%s"],
            header: "    IM IS S LOC    OP DM DS 9 ADR     OCT VAL     LHS     OPC     VARIABLE                COMMENT",
            tra: 0, im: 1, is: 2, syl: 3, loc: 4, op: 5, dm: 6, ds: 7, a9: 8, adr: 9, constant: 10, expansion: 11, raw: 12,
        }
    } else {
        Lf {
            formats: vec!["%1s", "   %2s ", "%02s ", "%1s ", "%03s ", "%2s ", "%02s   ", " %03s  ", "%1s  ", "%02s    ", "%09s ", "%1s ", "%s"],
            header: "    IM IS S LOC DM DS   A8-A1 A9 OP    CONSTANT    SOURCE STATEMENT",
            tra: 0, im: 1, is: 2, syl: 3, loc: 4, dm: 5, ds: 6, adr: 7, a9: 8, op: 9, constant: 10, expansion: 11, raw: 12,
        }
    }
}

pub const UNLIST_SUFFIX: &str = " \u{7f}";

pub struct Listing {
    pub fields: Vec<String>,
    pub w_pending: bool,
}

impl Listing {
    pub fn new() -> Listing {
        Listing { fields: vec![], w_pending: false }
    }
    pub fn clear(&mut self, lf: &Lf) {
        self.fields = vec![String::new(); lf.formats.len()];
        if self.w_pending {
            self.fields[lf.tra] = "W".to_string();
            self.w_pending = false;
        }
    }
    pub fn print(&self, lf: &Lf, out: &mut String, hx: &mut Html, ctx: Option<&ColorCtx>) {
        let mut line = String::new();
        for n in 0..lf.formats.len() {
            line += &pyfmt(lf.formats[n], &[FmtArg::st(self.fields[n].clone())]);
        }
        if line.ends_with(UNLIST_SUFFIX) {
            return;
        }
        out.push_str(&line);
        out.push('\n');
        // stock 2318-2343: html re-render of the same fields (H11)
        let ctx = match ctx {
            Some(c) => if hx.on { c } else { return },
            None => return,
        };
        let mut fields = self.fields.clone();
        let mut flowchart_name = String::new();
        if !hx.folder.is_empty() {
            let raw: Vec<char> = fields[lf.raw].chars().collect();
            let tail: String = if raw.len() > 70 { raw[70..].iter().collect() } else { String::new() };
            if raw.first() == Some(&'*') && tail == "J" {
                // stock 2322-2330: normalize the flowchart title to a filename
                let t0: String = raw[..raw.len().min(70)].iter().collect();
                flowchart_name = t0
                    .trim_matches(|c| c == ' ' || c == '*')
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join("_")
                    .replace('/', "-");
            }
        }
        let r71: String = fields[lf.raw].chars().take(71).collect();
        fields[lf.raw] = html::colorize(&r71, ctx);
        let mut hline = String::new();
        let mut flowchart_link = String::new();
        for n in 0..lf.formats.len() {
            let mut field = pyfmt(lf.formats[n], &[FmtArg::st(fields[n].clone())]);
            if n == lf.tra && field.starts_with('W') {
                field = html::apply_class("wn", &field, None, false);
            }
            if n == lf.constant && !flowchart_name.is_empty() {
                flowchart_link = format!(
                    "<a href=\"{}/{}.dot.ps.png\" target=\"_blank\" rel=\"noopener noreferrer\" style=\"float:right\"><img src=\"flowchart.png\"></a>",
                    hx.folder, flowchart_name
                );
            }
            hline += &field;
        }
        hx.raw(&hline);
        hx.raw(&flowchart_link);
        hx.raw("\n");
    }
}

fn oct_str(v: i64) -> FmtArg {
    FmtArg::I(v as i128)
}

#[allow(clippy::too_many_arguments)]
pub fn assemble(
    st: &mut State,
    lines: &[String],
    lf: &Lf,
    out: &mut String,
    hx: &mut Html,
    ctx: Option<&ColorCtx>,
) {
    let ptc = st.flags.ptc;
    let newer = st.flags.newer;
    let past_bugs = st.flags.past_bugs;
    let legal = legal_chars_bci();
    let mut use_dat = false;
    let mut ud_dm = st.ud_dm;
    let mut ud_ds = st.ud_ds;
    let mut last_line_number: i64 = -1;
    // stock quirk: the errorsPrinted reset at yaASM.py:3272 is dead code (the
    // sync at 2484 keeps lineNumber==lastLineNumber), so dedup by message
    // text is GLOBAL for the whole run.
    let mut errors_printed: Vec<String> = Vec::new();
    let mut expansion_marker = " ".to_string();
    let mut page_number = 0i64;
    let mut page_title = String::new();
    let mut in_literal_memory = false;
    let mut listing = Listing::new();
    // yaASM.src
    let mut src: Vec<String> = Vec::new();

    let n_entries = st.input_file.len();
    for ei in 0..n_entries {
        let line_number = st.input_file[ei].line_number;
        st.line_number = line_number;
        let input_line = st.input_file[ei].expanded_line.clone();
        if input_line.raw.starts_with("# PAGE ") {
            let fields: Vec<&str> = input_line.raw.split_whitespace().collect();
            page_number = match fields.get(2) {
                Some(s) => {
                    let t = if s.ends_with(',') { &s[..s.len() - 1] } else { s };
                    t.parse::<i64>().unwrap_or_else(|_| {
                        st.ae("Warning: Corrupted page marker");
                        page_number
                    })
                }
                None => {
                    st.ae("Warning: Corrupted page marker");
                    page_number
                }
            };
        }
        let original_line = lines[line_number].clone();
        let mut constant_string = String::new();
        listing.clear(lf);
        let mut star = false;
        if original_line.starts_with("# PAGE ") || original_line.starts_with("# Copyright") {
            out.push('\u{c}');
            out.push('\n');
            if page_number > 0 {
                hx.raw("\n<hr>\n"); // stock 2475-2476
            }
        }
        if let Some(v) = input_line.ud_dm {
            ud_dm = v;
        }
        if let Some(v) = input_line.ud_ds {
            ud_ds = v;
        }

        if (line_number as i64) != last_line_number {
            last_line_number = line_number as i64;
            if !input_line.not_raw {
                expansion_marker = " ".to_string();
            } else {
                expansion_marker = "+".to_string();
                listing.fields[lf.raw] = crate::lex::slice(&original_line, 0, 71);
                listing.print(lf, out, hx, ctx);
                listing.clear(lf);
            }
        }

        // ---- automatic sector switch -------------------------------------
        let mut a81 = String::new();
        let mut a9 = String::new();
        let mut op = String::new();
        if let Some(switch) = input_line.switch_sector_at {
            st.count_rollovers += 1;
            let (im0, is0, s0, loc0, im1, is1, s1, loc1) =
                (switch[0], switch[1], switch[2], switch[3], switch[4], switch[5], switch[6], switch[7]);
            let assembled: i64;
            if st.im == im1 && st.is == is1 {
                assembled = st.operators["TRA"].opcode | (loc1 << 5) | (s1 << 4);
                a81 = pyfmt("%03o", &[FmtArg::I(loc1 as i128)]);
                a9 = pyfmt("%o", &[FmtArg::I(s1 as i128)]);
                op = pyfmt("%02o", &[FmtArg::I(st.operators["TRA"].opcode as i128)]);
            } else {
                let hop_constant = st.form_constant_hop(input_line.hop);
                constant_string = pyfmt("%09o", &[FmtArg::I(hop_constant)]);
                let (loc, residual) = st.allocate_nameless(line_number, &constant_string, newer, true);
                assembled = st.operators["HOP"].opcode | (loc << 5) | (residual << 4);
                a81 = pyfmt("%03o", &[FmtArg::I(loc as i128)]);
                a9 = pyfmt("%o", &[FmtArg::I(residual as i128)]);
                op = pyfmt("%02o", &[FmtArg::I(st.operators["HOP"].opcode as i128)]);
                let mut ds = st.ds;
                if residual != 0 {
                    ds = 0o17;
                }
                let h = Hop::new(st.im, st.dupin, st.is, residual, loc, st.dm, st.dupdn, ds, loc);
                let idx = st.push_hop(h);
                st.store_assembled(line_number, hop_constant, idx, true);
            }
            let h = Hop::new(im0, st.dupin, is0, s0, loc0, 0, 0, 0, 0);
            let idx = st.push_hop(h);
            st.store_assembled(line_number, assembled as i128, idx, false);
            listing.fields[lf.im] = pyfmt("%2o", &[FmtArg::I(im0 as i128)]);
            listing.fields[lf.is] = pyfmt("%02o", &[FmtArg::I(is0 as i128)]);
            listing.fields[lf.syl] = pyfmt("%1o", &[FmtArg::I(s0 as i128)]);
            listing.fields[lf.loc] = pyfmt("%03o", &[FmtArg::I(loc0 as i128)]);
            let hopdm = st.hops[input_line.hop.unwrap()].dm;
            let hopds = st.hops[input_line.hop.unwrap()].ds;
            listing.fields[lf.dm] = pyfmt("%2o", &[FmtArg::I(hopdm as i128)]);
            listing.fields[lf.ds] = pyfmt("%02o", &[FmtArg::I(hopds as i128)]);
            listing.fields[lf.op] = op.clone();
            listing.fields[lf.a9] = a9.clone();
            listing.fields[lf.adr] = a81.clone();
            if newer {
                listing.fields[lf.tra] = " ".to_string();
                listing.fields[lf.constant] = "        *".to_string();
            } else {
                listing.fields[lf.tra] = "*".to_string();
                listing.fields[lf.constant] = pyfmt("%9s", &[FmtArg::st(constant_string.clone())]);
            }
            listing.print(lf, out, hx, ctx);
            listing.clear(lf);
            constant_string = String::new();
        }

        let mut operator = String::new();
        if let Some(o) = &input_line.operator {
            operator = o.clone();
        }
        let mut operand = String::new();
        let mut operand_modifier_operation = String::new();
        let mut operand_modifier: i64 = 0;
        if let Some(o) = &input_line.operand {
            operand = o.clone();
            if operand.chars().next().map(|c| c.is_alphabetic() || c == '*').unwrap_or(false) {
                let mut where_i: i64 = -1;
                if let Some(p) = operand.find('+') {
                    where_i = p as i64;
                } else if let Some(p) = operand.find('-') {
                    where_i = p as i64;
                }
                if where_i > 0 {
                    let modifier = operand[where_i as usize..].to_string();
                    operand = operand[..where_i as usize].to_string();
                    operand_modifier_operation = modifier[..1].to_string();
                    let mm = &modifier[1..];
                    if mm.is_empty() || !mm.chars().all(|c| c.is_ascii_digit()) {
                        st.ae("Error: Improper modifer for symbol in operand");
                        operand_modifier_operation = String::new();
                        operand_modifier = 0;
                    } else {
                        operand_modifier = mm.parse().unwrap_or(0);
                    }
                }
            }
        }

        // ---- print address portion ---------------------------------------
        if let Some(hop_idx) = input_line.hop {
            if input_line.syn.is_none() && !input_line.is_table && !input_line.is_block {
                let hop = st.hops[hop_idx].clone();
                st.dm = hop.dm;
                st.ds = hop.ds;
                st.dloc = hop.dloc;
                st.im = hop.im;
                st.is = hop.is;
                st.s = hop.s;
                st.loc = hop.loc;
                if input_line.use_dat {
                    listing.fields[lf.syl] = pyfmt("%1o", &[oct_str(hop.s)]);
                    listing.fields[lf.loc] = pyfmt("%03o", &[oct_str(hop.dloc)]);
                    listing.fields[lf.dm] = pyfmt("%2o", &[oct_str(hop.dm)]);
                    listing.fields[lf.ds] = pyfmt("%02o", &[oct_str(hop.ds)]);
                } else if ["DEC", "OCT", "DFW", "BSS", "HPC", "HPCSS", "HPCSD", "HPCDS", "HPCDD"].contains(&operator.as_str())
                    || st.forms.contains_key(&operator)
                {
                    if ptc {
                        listing.fields[lf.adr] = pyfmt("%03o", &[oct_str(hop.dloc)]);
                    } else {
                        listing.fields[lf.loc] = pyfmt("%03o", &[oct_str(hop.dloc)]);
                    }
                    listing.fields[lf.dm] = pyfmt("%2o", &[oct_str(hop.dm)]);
                    listing.fields[lf.ds] = pyfmt("%02o", &[oct_str(hop.ds)]);
                } else if ["CDS", "CDSS", "CDSD", "SHL", "SHR", "SHF"].contains(&operator.as_str()) {
                    listing.fields[lf.im] = pyfmt("%2o", &[oct_str(hop.im)]);
                    listing.fields[lf.is] = pyfmt("%02o", &[oct_str(hop.is)]);
                    listing.fields[lf.syl] = pyfmt("%1o", &[oct_str(hop.s)]);
                    listing.fields[lf.loc] = pyfmt("%03o", &[oct_str(hop.loc)]);
                    if ptc {
                        listing.fields[lf.dm] = pyfmt("%2o", &[oct_str(hop.dm)]);
                        listing.fields[lf.ds] = pyfmt("%02o", &[oct_str(hop.ds)]);
                    }
                } else if operator == "DEQD" || operator == "DEQS" {
                    // pass
                } else {
                    listing.fields[lf.im] = pyfmt("%2o", &[oct_str(hop.im)]);
                    listing.fields[lf.is] = pyfmt("%02o", &[oct_str(hop.is)]);
                    listing.fields[lf.syl] = pyfmt("%1o", &[oct_str(hop.s)]);
                    listing.fields[lf.loc] = pyfmt("%03o", &[oct_str(hop.loc)]);
                    listing.fields[lf.dm] = pyfmt("%2o", &[oct_str(hop.dm)]);
                    listing.fields[lf.ds] = pyfmt("%02o", &[oct_str(hop.ds)]);
                }
            }
        }
        use_dat = input_line.use_dat;

        // ---- Assemble ------------------------------------------------------
        a81 = "   ".to_string();
        a9 = " ".to_string();
        op = "  ".to_string();
        constant_string = String::new();
        let raw_line = input_line.raw.clone();
        let mut continue_without_print = false;
        if raw_line.trim_start().starts_with("TITLE") {
            let lfields: Vec<&str> = raw_line.splitn(2, "TITLE").collect();
            if lfields.len() != 2 {
                continue;
            }
            page_title = lfields[1]
                .trim()
                .trim_matches('\'')
                .replace("''", "'")
                .replace("&&", "&");
            continue;
        } else if operator == "BSS" {
            if let Some(hop_idx) = input_line.hop {
                let mut bss_hop = st.hops[hop_idx].clone();
                for _ in 0..py_int(&operand, 10).unwrap_or(0) {
                    let idx = st.push_hop(bss_hop.clone());
                    st.store_assembled(line_number, 0, idx, true);
                    bss_hop.dloc += 1;
                }
            }
        } else if ptc && operator == "BCI" {
            if let Some(hop_idx) = input_line.hop {
                let mut bci_hop = st.hops[hop_idx].clone();
                let inner = if operand.len() >= 2 {
                    &operand[1..operand.len() - 1]
                } else {
                    ""
                };
                let text = bci_pad(inner);
                let _ = text.chars().count();
                let operand2 = text.replace('_', " ");
                let op_len = operand2.chars().count();
                let ochars: Vec<char> = operand2.chars().collect();
                let mut print_array: Vec<String> = Vec::new();
                let mut n = 0usize;
                while n < op_len {
                    let mut print_line = String::new();
                    let mut octal: i128 = 0;
                    for i in 0..4 {
                        let mut ch = ochars[n + i];
                        if !legal.contains(&ch) {
                            st.ae(&format!("Error: Character {} not legal for BCI", ch));
                            ch = ' ';
                            print_line.push('?');
                        } else {
                            let ba = BA8421.iter().position(|c| *c == ch).unwrap() as i128;
                            if past_bugs {
                                print_line.push(EBCDICLIKE[ba as usize]);
                            } else {
                                print_line.push(ch);
                            }
                            octal |= ba << (21 - 6 * i);
                        }
                    }
                    print_array.push(print_line);
                    let idx = st.push_hop(bci_hop.clone());
                    st.store_assembled(line_number, octal, idx, true);
                    bci_hop.dloc += 1;
                    n += 4;
                }
                st.input_file[ei].bci_lines = Some(print_array);
            }
        } else if operator == "LIT" {
            in_literal_memory = true;
        } else if operator == "ENDLIT" {
            in_literal_memory = false;
        } else if ["DEC", "OCT", "HPC", "HPCSS", "HPCSD", "HPCDS", "HPCDD", "DFW"].contains(&operator.as_str())
            || st.forms.contains_key(&operator)
        {
            let mut assembled: i128 = 0;
            if st.forms.contains_key(&operator) {
                let form_def = st.forms.get(&operator).cloned().unwrap_or_default().clone();
                let ofields: Vec<String> = operand.split(',').map(|s| s.to_string()).collect();
                if form_def.len() != ofields.len() {
                    st.ae("Error: Wrong number of operand fields");
                } else {
                    let calc = (|| -> Option<i128> {
                        let mut num_bits = 0i64;
                        let mut cumulative = 0i128;
                        for n in 0..form_def.len() {
                            let form = form_def[n].clone();
                            let fchars: Vec<char> = form.chars().collect();
                            let last = if fchars.is_empty() { ' ' } else { fchars[fchars.len() - 1] };
                            let first = if fchars.is_empty() { String::new() } else { fchars[..fchars.len() - 1].iter().collect() };
                            let ofield = ofields[n].clone();
                            let mut pattern_value = 0i64;
                            let mut usage_value: i128 = 8;
                            if "BODP0123456789".contains(last)
                                && (first.is_empty() || first.chars().all(|c| c.is_ascii_digit()))
                            {
                                if last.is_ascii_digit() {
                                    pattern_value = py_int(&form, 10)? as i64;
                                } else {
                                    pattern_value = py_int(&first, 10)? as i64;
                                }
                                if let Some(ConstVal::Num(c)) = st.constants.get(&ofield).cloned() {
                                    usage_value = c.number.as_i()?;
                                } else if ofield.contains('(') || ofield.contains('B') {
                                    match ya_evaluate(&ofield, &st.constants) {
                                        Ok(value) => {
                                            let mut v = value.number.clone();
                                            let mut s = 0i64;
                                            if let Some(sc) = value.scale {
                                                s = sc;
                                                if last == 'P' {
                                                    s -= 29;
                                                }
                                            }
                                            v = num_mul(&v, &num_pow(&Num::I(2), &Num::I(s as i128)));
                                            usage_value = hround(&HroundIn::Num(&v))?.as_i()?;
                                        }
                                        Err(_) => {
                                            st.add_error(
                                                line_number,
                                                &format!("Cannot evaluate constant expression ({})", ofield),
                                                0,
                                                st.errors.list.len(),
                                            );
                                        }
                                    }
                                } else if last == 'B' {
                                    usage_value = py_int(&ofield, 2)?;
                                } else if last == 'O' {
                                    usage_value = py_int(&ofield, 8)?;
                                } else if last == 'D' || last == 'P' {
                                    usage_value = hround(&HroundIn::Str(&ofield))?.as_i()?;
                                } else {
                                    usage_value = py_int(&ofield, 8)?;
                                }
                            } else if form == "DM" {
                                match st.symbols.get(&ofield) {
                                    Some(&sidx) => {
                                        pattern_value = 3;
                                        usage_value = st.hops[sidx].dm as i128;
                                    }
                                    None => st.add_error(line_number, &format!("Error: Symbol ({}) not found", ofield), 0, st.errors.list.len()),
                                }
                            } else if form == "DS" {
                                match st.symbols.get(&ofield) {
                                    Some(&sidx) => {
                                        pattern_value = 4;
                                        usage_value = st.hops[sidx].ds as i128;
                                    }
                                    None => st.add_error(line_number, &format!("Error: Symbol ({}) not found", ofield), 0, st.errors.list.len()),
                                }
                            } else if form == "DA" {
                                match st.symbols.get(&ofield) {
                                    Some(&sidx) => {
                                        pattern_value = 8;
                                        usage_value = st.hops[sidx].dloc as i128;
                                    }
                                    None => st.add_error(line_number, &format!("Error: Symbol ({}) not found", ofield), 0, st.errors.list.len()),
                                }
                            } else {
                                st.add_error(line_number, &format!("Error: Unknown form parameter ({})", form), 0, st.errors.list.len());
                            }
                            let ceiling = 1i128 << pattern_value;
                            if usage_value >= ceiling {
                                st.add_error(line_number, "Error: Field value too large for defined form", 0, st.errors.list.len());
                                usage_value &= ceiling - 1;
                            }
                            cumulative <<= pattern_value;
                            cumulative |= usage_value & ((1i128 << pattern_value) - 1);
                            num_bits += pattern_value;
                        }
                        if num_bits > 26 {
                            st.add_error(line_number, "Error: Form definition was too big", 0, st.errors.list.len());
                            cumulative >>= num_bits - 26;
                            num_bits = 26;
                        }
                        Some(cumulative << (27 - num_bits))
                    })();
                    match calc {
                        Some(hop_constant) => {
                            let key = (st.dm, st.ds, st.dloc);
                            let hop_constant = if st.inc_workarounds.contains(&key) {
                                hop_constant + 2
                            } else if st.dec_workarounds.contains(&key) {
                                hop_constant - 2
                            } else {
                                hop_constant
                            };
                            constant_string = pyfmt("%09o", &[FmtArg::I(hop_constant)]);
                        }
                        None => st.ae("Error: Illegal operand or form definition"),
                    }
                }
            } else if operator == "DEC" {
                constant_string = st.convert_numeric_literal(&operand, false);
            } else if operator == "OCT" {
                constant_string = st.convert_numeric_literal(&operand, true);
            } else if operator == "HPC" {
                let mut ofields: Vec<String> = operand.split(',').map(|s| s.to_string()).collect();
                if ofields.len() == 1 {
                    ofields.push(ofields[0].clone());
                }
                if ofields.len() < 2 || !st.symbols.contains_key(&ofields[0]) || !st.symbols.contains_key(&ofields[1]) {
                    st.ae("Error: Symbol(s) not found");
                    constant_string = String::new();
                } else {
                    let s1 = st.hops[st.symbols[&ofields[0]]].clone();
                    let s2 = st.hops[st.symbols[&ofields[1]]].clone();
                    let h = Hop::new(s1.im, s1.dupin, s1.is, s1.s, s1.loc, s2.dm, s2.dupdn, s2.ds, 0);
                    let idx = st.push_hop(h);
                    let hop_constant = st.form_constant_hop(Some(idx));
                    constant_string = pyfmt("%09o", &[FmtArg::I(hop_constant)]);
                }
            } else if ["HPCSS", "HPCSD", "HPCDS", "HPCDD"].contains(&operator.as_str()) {
                let b = operator.as_bytes();
                let mut dupin = if b[b.len() - 2] == b'D' { 1 } else { 0 };
                let mut dupdn = if b[b.len() - 1] == b'D' { 1 } else { 0 };
                let ofields: Vec<String> = operand.split(',').map(|s| s.to_string()).collect();
                let (mut im, mut isc, mut s, mut loc, mut dm, mut ds);
                if ofields.len() == 2 && st.symbols.contains_key(&ofields[0]) && st.symbols.contains_key(&ofields[1]) {
                    let s1 = st.hops[st.symbols[&ofields[0]]].clone();
                    let s2 = st.hops[st.symbols[&ofields[1]]].clone();
                    im = s1.im;
                    dupin = s1.dupin;
                    isc = s1.is;
                    s = s1.s;
                    loc = s1.loc;
                    dm = s2.dm;
                    dupdn = s2.dupdn;
                    ds = s2.ds;
                } else if ofields.len() != 6
                    || !ofields.iter().all(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
                    || py_int(&ofields[0], 8).unwrap_or(99) > 7
                    || py_int(&ofields[1], 8).unwrap_or(99) > 15
                    || py_int(&ofields[2], 8).unwrap_or(99) > 1
                    || py_int(&ofields[3], 8).unwrap_or(999) > 255
                    || py_int(&ofields[4], 8).unwrap_or(99) > 7
                    || py_int(&ofields[5], 8).unwrap_or(99) > 15
                {
                    st.ae("Error: Illegal operand for HPC");
                    im = 0;
                    dupin = 0;
                    isc = 0;
                    s = 0;
                    loc = 0;
                    dm = 0;
                    dupdn = 0;
                    ds = 0;
                } else {
                    im = py_int(&ofields[0], 8).unwrap_or(0) as i64;
                    isc = py_int(&ofields[1], 8).unwrap_or(0) as i64;
                    s = py_int(&ofields[2], 8).unwrap_or(0) as i64;
                    loc = py_int(&ofields[3], 8).unwrap_or(0) as i64;
                    dm = py_int(&ofields[4], 8).unwrap_or(0) as i64;
                    ds = py_int(&ofields[5], 8).unwrap_or(0) as i64;
                }
                let h = Hop::new(im, dupin, isc, s, loc, dm, dupdn, ds, 0);
                let idx = st.push_hop(h);
                let hop_constant = st.form_constant_hop(Some(idx));
                constant_string = pyfmt("%09o", &[FmtArg::I(hop_constant)]);
            } else if operator == "DFW" {
                constant_string = String::new();
                let ofields: Vec<String> = operand.split(',').map(|s| s.to_string()).collect();
                if ofields.len() != 4 {
                    st.ae("Error: Improperly-formed operand for DFW");
                } else if !st.operators.contains_key(&ofields[0]) || !st.operators.contains_key(&ofields[2]) {
                    st.ae("Error: Unknown operator");
                } else if !st.symbols.contains_key(&ofields[1]) {
                    st.ae(&format!("Error: Symbol ({}) not found", ofields[1]));
                } else if !st.symbols.contains_key(&ofields[3]) {
                    st.ae(&format!("Error: Symbol ({}) not found", ofields[3]));
                } else {
                    let assembled1 = st.operators[&ofields[0]].opcode;
                    let assembled0 = st.operators[&ofields[2]].opcode;
                    let symbol1 = st.hops[st.symbols[&ofields[1]]].clone();
                    let symbol0 = st.hops[st.symbols[&ofields[3]]].clone();
                    let mut residual1 = 0i64;
                    let mut residual0 = 0i64;
                    let mut loc1 = symbol1.loc;
                    let mut loc0 = symbol0.loc;
                    let ds1 = symbol1.ds;
                    let ds0 = symbol0.ds;
                    if let Some(bits) = st.dfw_bits.get(&ds1).copied() {
                        residual1 = bits.2;
                        loc1 = (loc1 & !3) | (bits.1 << 1) | bits.0;
                    } else {
                        st.ae("Error: Wrong sector in DFW constant for syllable 1");
                    }
                    if let Some(bits) = st.dfw_bits.get(&ds0).copied() {
                        residual0 = bits.2;
                        loc0 = (loc0 & !3) | (bits.1 << 1) | bits.0;
                    } else {
                        st.ae("Error: Wrong sector in DFW constant for syllable 0");
                    }
                    let assembled1 = assembled1 | (residual1 << 4) | (loc1 << 5);
                    let assembled0 = assembled0 | (residual0 << 4) | (loc0 << 5);
                    let hop_constant = (assembled1 << 14) | (assembled0 << 1);
                    constant_string = pyfmt("%09o", &[FmtArg::I(hop_constant as i128)]);
                }
            } else {
                constant_string = String::new();
            }
            if constant_string.is_empty() {
                st.ae("Error: Invalid operand");
            } else {
                assembled = py_int(&constant_string, 8).unwrap_or(0);
            }
            if let Some(hop_idx) = input_line.hop {
                st.store_assembled(line_number, assembled, hop_idx, true);
            }
            if newer && in_literal_memory && constant_string.len() == 9 {
                let key = pyfmt(
                    "%o_%02o_%s",
                    &[FmtArg::I(st.dm as i128), FmtArg::I(st.ds as i128), FmtArg::st(constant_string.clone())],
                );
                if !st.nameless.contains_key(&key) {
                    st.nameless.insert(key, st.dloc);
                }
            }
        } else if st.operators.contains_key(&operator) {
            let opdef_opcode = st.operators[&operator].opcode;
            let mut loc = 0i64;
            let mut residual = match st.operators[&operator].a9 {
                Some(a9v) => a9v,
                None => 0,
            };
            let mut assembled = opdef_opcode;
            op = pyfmt("%02o", &[FmtArg::I(assembled as i128)]);
            let mut hop_arena_for_star: Option<usize> = None;
            if operand.is_empty() {
                st.ae("Error: Operand is empty");
            } else if operand.chars().all(|c| c.is_ascii_digit()) && !operand.is_empty() {
                if operator == "SHL" || operator == "SHR" {
                    loc = py_int(&operand, 10).unwrap_or(0) as i64;
                } else {
                    loc = py_int(&operand, 8).unwrap_or(0) as i64;
                    if loc > 0o777 {
                        st.ae("Error: Operand is out of range");
                        loc = 0;
                    }
                }
            }
            if operator == "EXM" {
                let ofields: Vec<String> = operand.split(',').map(|s| s.to_string()).collect();
                let calc = || -> Option<(i64, i64, i64)> {
                    let a76 = py_int(&ofields[0], 8)? as i64;
                    let a5 = py_int(&ofields[1], 8)? as i64;
                    let a41 = py_int(&ofields[2], 8)? as i64;
                    Some((a76, a5, a41))
                };
                match calc() {
                    Some((a76, a5, a41)) => {
                        if a76 > 3 || a5 > 1 || a41 > 15 {
                            st.ae("Error: Illegal operands");
                        } else {
                            loc = (a76 << 5) | (a5 << 4) | a41;
                            residual = 1;
                        }
                    }
                    None => st.ae("Error: Illegal operands"),
                }
            } else if operator == "SHR" || operator == "SHL" {
                if ptc {
                    if loc < 1 || loc > 6 {
                        st.ae("Error: Shift count must be 1, 2, 3, 4, 5, or 6");
                    } else {
                        loc = 1 << (loc - 1);
                        if operator == "SHR" {
                            loc |= 0o100;
                        }
                    }
                } else if loc == 0 {
                    // pass
                } else if operator == "SHR" && loc <= 2 {
                    // pass
                } else if operator == "SHL" && loc <= 2 {
                    loc <<= 4;
                } else {
                    st.ae("Error: Shift count must be 0, 1, or 2");
                }
            } else if operator.starts_with("TRA") || operator.starts_with("TNZ") || operator.starts_with("TMI") {
                let base = &operator[..3];
                let is_star = operator.len() > 3;
                if operand == "*" {
                    loc = st.loc;
                    residual = st.s;
                    if operand_modifier_operation == "+" {
                        loc = st.loc + operand_modifier;
                    } else if operand_modifier_operation == "-" {
                        loc = st.loc - operand_modifier;
                    }
                    if loc < 0 || loc > 0o377 {
                        st.ae("Error: Target location out of range");
                        loc = 0;
                        residual = 0;
                    }
                } else if operand.chars().all(|c| c.is_ascii_digit()) {
                    // pass
                } else if !st.symbols.contains_key(&operand) {
                    st.ae("Error: Target location of TRA not found");
                } else {
                    let hop2 = st.hops[st.symbols[&operand]].clone();
                    let same_sector = hop2.im == st.im
                        && hop2.is == st.is
                        && ((hop2.dm == st.dm && (hop2.ds == st.ds || hop2.ds == 0o17))
                            || hop2.is_cds.unwrap_or(false)
                            || st.cds_workarounds.contains(&operand));
                    if same_sector {
                        loc = hop2.loc;
                        if operand_modifier_operation == "+" {
                            loc += operand_modifier;
                        } else if operand_modifier_operation == "-" {
                            loc -= operand_modifier;
                        }
                        residual = hop2.s;
                    } else if base == "TRA" {
                        // convert to HOP
                        let hop_constant = st.form_constant_hop(Some(st.symbols[&operand]));
                        constant_string = pyfmt("%09o", &[FmtArg::I(hop_constant)]);
                        let (l, r) = st.allocate_nameless(line_number, &constant_string, newer, true);
                        loc = l;
                        residual = r;
                        assembled = st.operators["HOP"].opcode;
                        op = pyfmt("%02o", &[FmtArg::I(assembled as i128)]);
                        let mut ds = st.ds;
                        if residual != 0 {
                            ds = 0o17;
                        }
                        let h = Hop::new(st.im, st.dupin, st.is, residual, loc, st.dm, st.dupdn, ds, loc);
                        let idx = st.push_hop(h);
                        st.store_assembled(line_number, hop_constant, idx, true);
                        star = true;
                    } else {
                        // TNZ*/TMI* out-of-sector: stash HOP at top of syllable 1
                        star = true;
                        residual = 1;
                        let hop_constant2 = st.form_constant_hop(Some(st.symbols[&operand]));
                        let constant_string2 = pyfmt("%09o", &[FmtArg::I(hop_constant2)]);
                        let key = pyfmt(
                            "%s_%o_%03o",
                            &[FmtArg::st(operand.clone()), FmtArg::I(st.dm as i128), FmtArg::I(st.ds as i128)],
                        );
                        let roofed_list = &st.roofed[st.im as usize][st.is as usize];
                        let hopped_already = roofed_list.contains(&key);
                        let start: i64 = if st.is == 0o17 { 0o374 } else { 0o377 };
                        if hopped_already {
                            let index = roofed_list.iter().position(|k| k == &key).unwrap();
                            loc = start - index as i64;
                            if loc <= 0o375 && st.is != 0o17 {
                                loc -= 1;
                            }
                        } else {
                            let mut l = start;
                            while l >= 0 {
                                if !st.used(st.im, st.is, 1, l).unwrap_or(true) && l != 0o375 {
                                    break;
                                }
                                l -= 1;
                            }
                            loc = l;
                            st.roofed[st.im as usize][st.is as usize].push(key);
                            let (loc2, residual2) = st.allocate_nameless(line_number, &constant_string2, true, true);
                            let mut ds = st.ds;
                            if residual2 != 0 {
                                ds = 0o17;
                            }
                            let h = Hop::new(st.im, st.dupin, st.is, residual2, loc2, st.dm, st.dupdn, ds, loc2);
                            let idx = st.push_hop(h);
                            st.store_assembled(line_number, hop_constant2, idx, true);
                            let mut assembled2 = st.operators["HOP"].opcode;
                            assembled2 |= (loc2 << 5) | (residual2 << 4);
                            let h = Hop::new(st.im, st.dupin, st.is, 1, loc, st.dm, st.dupdn, st.ds, 0);
                            let idx = st.push_hop(h);
                            st.store_assembled(line_number, assembled2 as i128, idx, false);
                            let _ = st.set_used(st.im, st.is, 1, loc);
                            st.set_duplex_inst(st.im, st.is, loc);
                        }
                        let _ = &mut hop_arena_for_star;
                        constant_string = constant_string2;
                    }
                    let _ = is_star;
                }
            } else if operator == "HOP" {
                if operand.chars().all(|c| c.is_ascii_digit()) {
                    // pass
                } else if operand.starts_with("=H'") {
                    let idx = equals_h(st, line_number, &operand);
                    let hop2 = st.hops[idx].clone();
                    hop_star(st, line_number, &hop2, &mut loc, &mut residual, &mut star);
                } else if !st.symbols.contains_key(&operand) {
                    st.ae("Error: Target location of HOP not found");
                } else {
                    let mut hop2 = st.hops[st.symbols[&operand]].clone();
                    if hop2.in_data_memory.unwrap_or(false) {
                        if operand_modifier_operation == "+" {
                            hop2.dloc += operand_modifier;
                        } else if operand_modifier_operation == "-" {
                            hop2.dloc -= operand_modifier;
                        }
                        if !in_sector_or_residual(st.flags.ptc, hop2.dm, hop2.ds, st.dm, st.ds, use_dat) {
                            st.ae(&pyfmt(
                                "Error: Operand not in current data-memory sector or residual sector (%o-%02o-%03o)",
                                &[FmtArg::I(hop2.dm as i128), FmtArg::I(hop2.ds as i128), FmtArg::I(hop2.dloc as i128)],
                            ));
                        }
                        loc = hop2.dloc;
                        residual = residual_bit(st.flags.ptc, hop2.dm, hop2.ds, st.dm, st.ds);
                    } else {
                        if operand_modifier_operation == "+" {
                            hop2.loc += operand_modifier;
                        } else if operand_modifier_operation == "-" {
                            hop2.loc -= operand_modifier;
                        }
                        hop_star(st, line_number, &hop2, &mut loc, &mut residual, &mut star);
                    }
                }
            } else if ptc && operator == "CDS" {
                let ofields: Vec<String> = operand.split(',').map(|s| s.to_string()).collect();
                if ofields.len() != 2
                    || !ofields.iter().all(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
                    || py_int(&ofields[0], 8).unwrap_or(9) > 1
                    || py_int(&ofields[1], 8).unwrap_or(99) > 15
                {
                    loc = 0;
                    st.ae("Error: Illegal operand for CDS");
                }
                loc = (0x80 | (py_int(&ofields[0], 8).unwrap_or(0) << 4) | py_int(&ofields[1], 8).unwrap_or(0)) as i64;
                loc = loc as i64;
                residual = 0;
            } else if !ptc && operator == "CDS" {
                if !st.symbols.contains_key(&operand) {
                    st.ae(&("Error: Symbol not found, ".to_string() + &operand));
                    loc = 0;
                } else {
                    let hop2 = st.hops[st.symbols[&operand]].clone();
                    loc = if hop2.in_data_memory.unwrap_or(false) {
                        hop2.dupdn | (hop2.dm << 1) | (hop2.ds << 4)
                    } else {
                        hop2.dupdn | (hop2.im << 1) | (hop2.is << 4)
                    };
                }
                residual = 0;
            } else if operator == "CDSS" || operator == "CDSD" {
                let ofields: Vec<String> = operand.split(',').map(|s| s.to_string()).collect();
                let mut duplex = 1i64;
                if ofields.len() != 2
                    || !ofields.iter().all(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
                    || py_int(&ofields[0], 8).unwrap_or(99) > 7
                    || py_int(&ofields[1], 8).unwrap_or(99) > 15
                {
                    loc = 0;
                    st.ae("Error: Illegal operand for CDSS/CDSD");
                }
                if operator == "CDSS" {
                    duplex = 0;
                }
                loc = (duplex as i128 | (py_int(&ofields[0], 8).unwrap_or(0) << 1) | (py_int(&ofields[1], 8).unwrap_or(0) << 4)) as i64;
                loc = loc as i64;
                residual = 0;
            } else {
                // regular instruction
                let mut search_residual = true;
                if operand.starts_with('=') {
                    if operand.starts_with("=H'") {
                        let idx = equals_h(st, line_number, &operand);
                        let hop_constant = st.form_constant_hop(Some(idx));
                        constant_string = pyfmt("%09o", &[FmtArg::I(hop_constant)]);
                        search_residual = false;
                    } else if operand.contains('(') {
                        st.ae(&format!("Implementation: Expression {} unevaluated", &operand[1..]));
                        constant_string = "000000000".to_string();
                    } else {
                        constant_string = st.convert_numeric_literal(&operand[1..], false);
                    }
                    if constant_string.is_empty() {
                        st.ae("Error: Illegal \"=...\" string");
                        loc = 0;
                    } else {
                        let (mut l, mut r) =
                            st.allocate_nameless(line_number, &constant_string, true, search_residual);
                        let mut ds = st.ds;
                        if l > 0o377 || st.ds == 0o17 || r != 0 {
                            l &= 0o377;
                            r = 1;
                            ds = 0o17;
                        }
                        loc = l;
                        residual = r;
                        let h = Hop::new(st.im, st.dupin, st.is, r, l, st.dm, st.dupdn, ds, l);
                        let hi = st.push_hop(h);
                        if let Some(v) = py_int(&constant_string, 8) {
                            st.store_assembled(line_number, v, hi, true);
                        }
                    }
                } else if operand.chars().all(|c| c.is_ascii_digit()) && !operand.is_empty() {
                    // pass
                } else if matches!(st.constants.get(&operand), Some(ConstVal::Deq(c)) if c.len() == 4) {
                    if let Some(ConstVal::Deq(c)) = st.constants.get(&operand).cloned() {
                        let dm = py_int(&c[1], 8).unwrap_or(0) as i64;
                        let ds = py_int(&c[2], 8).unwrap_or(0) as i64;
                        let dloc = py_int(&c[3], 8).unwrap_or(0) as i64;
                        if !in_sector_or_residual(ptc, dm, ds, st.dm, st.ds, use_dat) {
                            st.ae(&pyfmt(
                                "Error: Operand not in current data-memory sector or residual sector (%o-%02o-%03o)",
                                &[FmtArg::I(dm as i128), FmtArg::I(ds as i128), FmtArg::I(dloc as i128)],
                            ));
                        } else {
                            loc = dloc;
                            if ds == 0o17 {
                                residual = 1;
                            }
                        }
                    }
                } else if !st.symbols.contains_key(&operand) {
                    if ptc {
                        let (l, r) = st.allocate_nameless(line_number, &operand, false, true);
                        loc = l;
                        residual = r;
                    } else {
                        st.ae(&format!("Error: Symbol ({}) from operand not found", operand));
                    }
                } else {
                    let hop2 = st.hops[st.symbols[&operand]].clone();
                    if hop2.in_data_memory.unwrap_or(false) {
                        loc = hop2.dloc;
                        if !in_sector_or_residual(ptc, hop2.dm, hop2.ds, st.dm, st.ds, use_dat) {
                            st.ae(&pyfmt(
                                "Error: Operand not in current data-memory sector or residual sector (%o-%02o-%03o)",
                                &[FmtArg::I(hop2.dm as i128), FmtArg::I(hop2.ds as i128), FmtArg::I(loc as i128)],
                            ));
                        }
                        if operand_modifier_operation == "+" {
                            loc += operand_modifier;
                        } else if operand_modifier_operation == "-" {
                            loc -= operand_modifier;
                        }
                        residual = residual_bit(ptc, hop2.dm, hop2.ds, st.dm, st.ds);
                    } else {
                        if hop2.im != st.dm || (hop2.is != 0o17 && hop2.is != st.ds) { // stock compares against DM
                            let etype = if use_dat { "Warning" } else { "Error" };
                            if etype == "Error" && (!use_dat || st.s == 1) {
                                st.ae(&pyfmt(
                                    "%s: Operand not in current data-memory sector (%o-%02o-%o-%03o)",
                                    &[
                                        FmtArg::st(etype),
                                        FmtArg::I(hop2.im as i128),
                                        FmtArg::I(hop2.is as i128),
                                        FmtArg::I(hop2.s as i128),
                                        FmtArg::I(hop2.loc as i128),
                                    ],
                                ));
                            }
                        }
                        loc = hop2.loc;
                        if operand_modifier_operation == "+" {
                            loc += operand_modifier;
                        } else if operand_modifier_operation == "-" {
                            loc -= operand_modifier;
                        }
                        residual = residual_bit(ptc, hop2.im, hop2.is, st.dm, st.ds);
                    }
                }
            }
            if loc > 0o377 {
                loc &= 0o377;
                residual = 1;
            }
            if let Some(a8) = st.operators[&operator].a8 {
                loc = (loc & 0o177) | (a8 << 7);
            }
            a81 = pyfmt("%03o", &[FmtArg::I(loc as i128)]);
            a9 = pyfmt("%o", &[FmtArg::I(residual as i128)]);
            assembled |= (loc << 5) | (residual << 4);
            if let Some(hop_idx) = input_line.hop {
                st.store_assembled(line_number, assembled as i128, hop_idx, false);
            }
            let hop = input_line.hop.map(|i| st.hops[i].clone());
            if let Some(hop) = hop {
                let msg = pyfmt(
                    "%o\t%02o\t%o\t%03o\t%d\t%05o\t%o\t%02o\t%s",
                    &[
                        FmtArg::I(hop.im as i128),
                        FmtArg::I(hop.is as i128),
                        FmtArg::I(hop.s as i128),
                        FmtArg::I(hop.loc as i128),
                        FmtArg::I(line_number as i128),
                        FmtArg::I((assembled & 0o77777) as i128),
                        FmtArg::I(hop.dm as i128),
                        FmtArg::I(hop.ds as i128),
                        FmtArg::st(input_line.raw.clone()),
                    ],
                );
                src.push(msg);
            }
        }

        // ---- errors ------------------------------------------------------
        let error_list = st.errors.list.get(line_number).cloned().unwrap_or_default();

        for (nn, msg) in error_list.iter() {
            let _ = nn;
            if !errors_printed.contains(msg) {
                errors_printed.push(msg.clone());
                if msg.starts_with("Warning") {
                    if msg.contains("Skipping memory locations") {
                        listing.w_pending = true;
                        continue;
                    }
                }
                let emsg = pyfmt("%d: %s", &[FmtArg::I(*nn as i128), FmtArg::st(msg.clone())]);
                out.push_str(&emsg);
                out.push('\n');
                // stock 3286-3294: class by message prefix
                let pre = msg.as_str();
                let cls = if pre.starts_with("Error")
                    || pre.starts_with("Implementation")
                    || pre.starts_with("Mismatch")
                {
                    "fe"
                } else if pre.starts_with("Warning") || pre.starts_with("Rounding") {
                    "wn"
                } else {
                    ""
                };
                hx.say(&html::apply_class(cls, &emsg, None, false));
            }
        }

        // ---- print --------------------------------------------------------
        let mut raw = input_line.raw.clone();
        if star && ["HOP", "TRA", "TNZ", "TMI"].contains(&operator.as_str()) {
            let chars: Vec<char> = raw.chars().collect();
            let mut n = 0usize;
            while n < chars.len() {
                if chars[n] == ' ' || chars[n] == '\t' {
                    break;
                }
                n += 1;
            }
            let mut m = n;
            while m < chars.len() {
                if chars[m] != ' ' && chars[m] != '\t' {
                    break;
                }
                m += 1;
            }
            if m + 3 < chars.len() {
                let mut r2 = raw.clone();
                let idx = char_index(&r2, m + 3);
                let c = chars[m + 3];
                if c == ' ' {
                    r2.replace_range(idx..idx + 1, "*");
                    raw = r2;
                } else if c == '\t' {
                    r2.replace_range(idx..idx, "*");
                    raw = r2;
                }
            }
        }
        let ofields: Vec<&str> = original_line.split_whitespace().collect();
        if original_line.starts_with('#') {
            let msg = "    ".to_string() + &original_line;
            out.push_str(&msg);
            out.push('\n');
            let mo_line = msg.replace('<', "&lt;");
            hx.say(&html::apply_class("mo", &mo_line, None, false)); // stock 3313-3314
            if ofields.len() > 1 && ofields[1] == "PAGE" {
                let first_part = 87usize;
                let len_title = page_title.chars().count();
                let lead_in = 35usize;
                let lead_out = first_part as i64 - lead_in as i64 - len_title as i64;
                let header0 = pyfmt(
                    "%*s%s%*s%25sPAGE %03d",
                    &[
                        FmtArg::I(lead_in as i128),
                        FmtArg::st(""),
                        FmtArg::st(page_title.clone()),
                        FmtArg::I(lead_out.max(0) as i128),
                        FmtArg::st(""),
                        FmtArg::st(""),
                        FmtArg::I(page_number as i128),
                    ],
                );
                out.push('\n');
                out.push_str(&header0);
                out.push_str("\n\n");
                out.push_str(lf.header);
                out.push_str("\n\n"); // print(msg) where msg ends in \n
                // stock 3324-3325: PAGE header block re-emitted raw into html
                hx.raw("\n");
                hx.raw(&header0);
                hx.raw("\n\n");
                hx.raw(lf.header);
                hx.raw("\n\n");
            }
        } else {
            if st.input_file[ei].bci_lines.is_some() {
                listing.clear(lf);
            }
            listing.fields[lf.op] = op.clone();
            listing.fields[lf.constant] = pyfmt("%9s", &[FmtArg::st(constant_string.clone())]);
            listing.fields[lf.expansion] = expansion_marker.clone();
            if st.input_file[ei].bci_lines.is_some()
                && raw.contains("BCI")
                && raw.contains('^')
                && raw.contains('$')
            {
                let i_bci = raw.find("BCI").unwrap();
                let i_carat = raw.find('^').unwrap();
                let i_dollar = raw.find('$').unwrap();
                if i_bci < i_carat && i_carat < i_dollar {
                    let seg = raw[i_carat..i_dollar].replace('_', " ");
                    raw = raw[..i_carat].to_string() + &seg + &raw[i_dollar..];
                }
            }
            listing.fields[lf.raw] = crate::lex::slice(&raw, 0, 71);
            if a9 == "1" || !ptc {
                listing.fields[lf.a9] = a9.clone();
            }
            if listing.fields[lf.adr].is_empty() {
                listing.fields[lf.adr] = a81.clone();
            }
            listing.print(lf, out, hx, ctx);
            if let Some(bci_lines) = st.input_file[ei].bci_lines.clone() {
                let hop = st.hops[input_line.hop.unwrap()].clone();
                for (n, bci_line) in bci_lines.iter().enumerate() {
                    listing.clear(lf);
                    listing.fields[lf.dm] = pyfmt("%o", &[FmtArg::I(hop.dm as i128)]);
                    listing.fields[lf.ds] = pyfmt("%02o", &[FmtArg::I(hop.ds as i128)]);
                    listing.fields[lf.adr] = pyfmt("%03o", &[FmtArg::I((hop.dloc + n as i64) as i128)]);
                    listing.fields[lf.constant] = pyfmt("%-9s", &[FmtArg::st(bci_line.clone())]);
                    listing.print(lf, out, hx, ctx);
                }
            }
        }
        let _ = &mut continue_without_print;
    }
    let _ = ud_ds;
    // write yaASM.src
    std::fs::write("yaASM.src", src.join("\n") + if src.is_empty() { "" } else { "\n" }).ok();
}

fn char_index(s: &str, char_i: usize) -> usize {
    s.char_indices().nth(char_i).map(|(i, _)| i).unwrap_or(s.len())
}

pub fn in_sector_or_residual(ptc: bool, dm: i64, ds: i64, dm0: i64, ds0: i64, use_dat: bool) -> bool {
    if use_dat {
        return true;
    }
    if ptc {
        if dm == 0 && ds == 0o17 {
            return true;
        }
        if dm == dm0 && ds == ds0 {
            return true;
        }
    } else if dm == dm0 && (ds == ds0 || ds == 0o17) {
        return true;
    }
    false
}

pub fn residual_bit(ptc: bool, dm: i64, ds: i64, dm0: i64, ds0: i64) -> i64 {
    if ptc {
        if dm == 0 && ds == 0o17 && !(dm0 == 0 && ds0 == 0o17) {
            return 1;
        }
    } else if dm == dm0 && ds == 0o17 {
        return 1;
    }
    0
}

/// stock equalsH: on error returns {} (== zero hop, constant 0); hopStar
/// still allocates/stores, so this always returns a hop index.
pub fn equals_h(st: &mut State, line_number: usize, operand: &str) -> usize {
    let zero = st.push_hop(Hop::new(0, 0, 0, 0, 0, 0, 0, 0, 0));
    let rest = &operand[3..];
    let rest = rest.trim_end_matches('\'');
    let ofields: Vec<&str> = rest.split(',').collect();
    let (symbol, symbold) = match ofields.len() {
        1 => (ofields[0].to_string(), String::new()),
        2 => (ofields[0].to_string(), ofields[1].to_string()),
        _ => {
            st.add_error(line_number, "Error: Corrupt =H'...", 0, st.errors.list.len());
            return zero;
        }
    };
    if !st.symbols.contains_key(&symbol) {
        st.add_error(line_number, &format!("Error: Symbol ({}) not found", symbol), 0, st.errors.list.len());
        return zero;
    }
    if !symbold.is_empty() && !st.symbols.contains_key(&symbold) {
        st.add_error(line_number, &format!("Error: Symbol ({}) not found", symbold), 0, st.errors.list.len());
        return zero;
    }
    let symbol1 = st.hops[st.symbols[&symbol]].clone();
    let symbol2 = if symbold.is_empty() {
        symbol1.clone()
    } else {
        st.hops[st.symbols[&symbold]].clone()
    };
    let h = Hop::new(symbol1.im, symbol1.dupin, symbol1.is, symbol1.s, symbol1.loc, symbol2.dm, symbol2.dupdn, symbol2.ds, symbol2.dloc);
    st.push_hop(h)
}

/// stock hopStar(hop2): assemble HOP constant into a nameless variable, set
/// the outer loc/residual used as the HOP instruction operand.
fn hop_star(
    st: &mut State,
    line_number: usize,
    hop2: &Hop,
    loc: &mut i64,
    residual: &mut i64,
    star: &mut bool,
) {
    *star = true;
    let idx = st.push_hop(hop2.clone());
    let hop_constant = st.form_constant_hop(Some(idx));
    let constant_string = pyfmt("%09o", &[FmtArg::I(hop_constant)]);
    let (mut l, mut r) = st.allocate_nameless(line_number, &constant_string, true, true);
    let mut ds = st.ds;
    if l > 0o377 || st.ds == 0o17 || r != 0 {
        l &= 0o377;
        r = 1;
        ds = 0o17;
    }
    let h = Hop::new(st.im, st.dupin, st.is, st.s, l, st.dm, st.dupdn, ds, l);
    let hi = st.push_hop(h);
    st.store_assembled(line_number, hop_constant, hi, true);
    *loc = l;
    *residual = r;
}
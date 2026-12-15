//! Tail output: summary, symbol/literal/constant tables, octal listing
//! (transcription of yaASM.py 3426-3667; html branches omitted — wave-2).

use crate::expr::*;
use crate::pyfmt::*;
use crate::state::*;

pub struct Table {
    pub plain: String,
    pub out: String,
}

impl Table {
    pub fn new() -> Table {
        Table { plain: String::new(), out: String::new() }
    }
    pub fn flush(&mut self) {
        if !self.plain.is_empty() {
            self.out.push_str(&self.plain);
            self.out.push('\n');
            self.plain.clear();
        }
    }
    pub fn print_entry(&mut self, raw: &str) {
        let column_width = 38usize;
        let next_column = (self.plain.chars().count() + column_width - 1) / column_width;
        let pad_length = next_column * column_width - self.plain.chars().count();
        let pad = if pad_length <= 0 {
            " ".to_string()
        } else {
            pyfmt("%*s", &[FmtArg::I(pad_length as i128), FmtArg::st("")])
        };
        self.plain.push_str(&pad);
        self.plain.push_str(raw);
        if next_column >= 3 {
            self.flush();
        }
    }
    pub fn advance(&mut self) {
        self.flush();
        self.out.push('\n');
    }
}

pub fn summary(st: &State, out: &mut String) {
    out.push('\u{c}');
    out.push('\n');
    out.push('\n');
    out.push_str("Assembly-message summary:\n");
    out.push_str(&pyfmt("\tImplementation errors:  %d\n", &[FmtArg::I(st.counts.get("implementation") as i128)]));
    out.push_str(&pyfmt("\tErrors:                 %d\n", &[FmtArg::I(st.counts.get("errors") as i128)]));
    out.push_str(&pyfmt("\tWarnings:               %d\n", &[FmtArg::I(st.counts.get("warnings") as i128)]));
    if st.check_the_octals && st.flags.fuzzy {
        out.push_str(&pyfmt("\tRounding-mismatches:    %d\n", &[FmtArg::I(st.counts.get("rounding") as i128)]));
    }
    if st.check_the_octals {
        out.push_str(&pyfmt(
            "\tMismatches:             %d (vs %s)\n",
            &[FmtArg::I(st.counts.get("mismatches") as i128), FmtArg::st(st.check_filename.clone())],
        ));
    } else {
        out.push_str("\tMismatches:             (not checked)\n");
    }
    out.push_str(&pyfmt("\tRollovers:              %d\n", &[FmtArg::I(st.count_rollovers as i128)]));
    out.push_str(&pyfmt("\tInfos:                  %d\n", &[FmtArg::I(st.counts.get("infos") as i128)]));
    out.push_str(&pyfmt("\tOther:                  %d\n", &[FmtArg::I(st.counts.get("others") as i128)]));
}

pub fn work_roof_fill(st: &mut State, out: &mut String) {
    let ws = st.roof_workarounds.clone();
    for w in ws {
        let (m, s, y, o) = w;
        if st.used(m, s, y, o + 1) == Some(true) {
            let msg = pyfmt(
                "Warning: Location following WORK ROOF %o,%02o,%o,%03o already filled",
                &[FmtArg::I(m as i128), FmtArg::I(s as i128), FmtArg::I(y as i128), FmtArg::I(o as i128)],
            );
            let ln = st.line_number;
            st.counts.bump("warnings");
            out.push_str(&msg);
            out.push('\n');
        } else {
            let h = Hop::new(m, st.dupin, s, y, o + 1, 0, 0, 0, 0);
            let idx = st.push_hop(h);
            let ln = st.line_number;
            st.store_assembled(ln, 0o00000, idx, false);
        }
    }
    // stock prints these warnings directly to stdout (print(msg)), not addError
    // — counts["warnings"] is bumped by hand in stock too.
}

pub fn missing_octals(st: &mut State, out: &mut String) {
    if !st.check_the_octals {
        return;
    }
    let ptc = st.flags.ptc;
    for module in (0..8).step_by(2) {
        for sector in 0..16 {
            for syllable in 0..3 {
                for location in 0..0o400 {
                    if ptc && syllable < 2 && st.octal(module, sector, 2, location).is_some() {
                        continue;
                    }
                    let assembled = st.octal(module, sector, syllable, location);
                    let check = st.octal_check(module, sector, syllable, location);
                    if assembled.is_none() && check.is_some() {
                        if ptc && syllable == 2 {
                            continue;
                        }
                        st.counts.bump("mismatches");
                        out.push_str(&pyfmt(
                            "Mismatch: Missing octal at %o,%02o,%o,%03o\n",
                            &[
                                FmtArg::I(module as i128),
                                FmtArg::I(sector as i128),
                                FmtArg::I(syllable as i128),
                                FmtArg::I(location as i128),
                            ],
                        ));
                    }
                }
            }
        }
    }
}

pub fn symbol_table(st: &State, out: &mut String) -> String {
    let mut sym: Vec<String> = Vec::new();
    out.push_str("\n\nSymbol Table:\n");
    out.push('\n');
    let mut table = Table::new();
    let mut last_initial = String::new();
    let mut keys: Vec<&String> = st.symbols.keys().collect();
    keys.sort();
    for key in keys {
        if key[..1] != last_initial {
            table.advance();
            last_initial = key[..1].to_string();
        }
        let hop = st.hops[st.symbols[key]].clone();
        if hop.in_data_memory.unwrap_or(false) {
            let msg = pyfmt(
                "%o %02o   %03o",
                &[FmtArg::I(hop.dm as i128), FmtArg::I(hop.ds as i128), FmtArg::I(hop.dloc as i128)],
            ) + "  "
                + key;
            table.print_entry(&msg);
            let syl = 2;
            sym.push(pyfmt(
                "%s\t%o\t%02o\t%o\t%03o",
                &[
                    FmtArg::st(key.clone()),
                    FmtArg::I(hop.dm as i128),
                    FmtArg::I(hop.ds as i128),
                    FmtArg::I(syl),
                    FmtArg::I(hop.dloc as i128),
                ],
            ));
        } else {
            let msg = pyfmt(
                "%o %02o %o %03o",
                &[
                    FmtArg::I(hop.im as i128),
                    FmtArg::I(hop.is as i128),
                    FmtArg::I(hop.s as i128),
                    FmtArg::I(hop.loc as i128),
                ],
            ) + "  "
                + key;
            table.print_entry(&msg);
            sym.push(pyfmt(
                "%s\t%o\t%02o\t%o\t%03o",
                &[
                    FmtArg::st(key.clone()),
                    FmtArg::I(hop.im as i128),
                    FmtArg::I(hop.is as i128),
                    FmtArg::I(hop.s as i128),
                    FmtArg::I(hop.loc as i128),
                ],
            ));
        }
    }
    table.flush();
    out.push_str(&table.out);
    sym.join("\n") + if sym.is_empty() { "" } else { "\n" }
}

pub fn literal_table(st: &State, out: &mut String) -> String {
    out.push_str("\n\nLiteral Table:\n");
    out.push('\n');
    let mut sym: Vec<String> = Vec::new();
    let mut keys: Vec<&String> = st.nameless.keys().collect();
    keys.sort();
    let mut last_key = String::new();
    let mut table = Table::new();
    for key in keys {
        let loc = st.nameless[key];
        let fields: Vec<&str> = key.split('_').collect();
        sym.push(pyfmt(
            "%s\t%s\t%s\t2\t%03o",
            &[FmtArg::st(fields[2]), FmtArg::st(fields[0]), FmtArg::st(fields[1]), FmtArg::I(loc as i128)],
        ));
        let new_key = fields[0].to_string() + "_" + fields[1];
        if new_key != last_key {
            table.advance();
            last_key = new_key;
        }
        let msg = fields[0].to_string() + " " + fields[1] + "   " + &pyfmt("%03o", &[FmtArg::I(loc as i128)]) + "  " + fields[2];
        table.print_entry(&msg);
    }
    table.flush();
    out.push_str(&table.out);
    sym.join("\n") + if sym.is_empty() { "" } else { "\n" }
}

pub fn constant_table(st: &State, out: &mut String) {
    out.push_str("\n\nConstant Table:\n");
    out.push('\n');
    let mut table = Table::new();
    let mut last_initial = String::new();
    let mut keys: Vec<String> = st.constants.keys().iter().cloned().collect();
    keys.sort();
    for key in keys {
        if key[..1] != last_initial {
            table.advance();
            last_initial = key[..1].to_string();
        }
        let c = st.constants.get(&key).cloned().unwrap();
        if !key.contains('#') {
            if let ConstVal::Num(_) = c {
                continue;
            }
        }
        let mut number = String::new();
        match &c {
            ConstVal::Num(n) => {
                number = n.number.py_str();
                if let Some(scale) = n.scale {
                    number += &pyfmt("B%d", &[FmtArg::I(scale as i128)]);
                }
            }
            ConstVal::Deq(l) => {
                if l.len() >= 4 && (l[0] == "DEQS" || l[0] == "DEQD") {
                    number = pyfmt(
                        "%o-%02o-%03o",
                        &[
                            FmtArg::I(py_int(&l[1], 8).unwrap_or(0)),
                            FmtArg::I(py_int(&l[2], 8).unwrap_or(0)),
                            FmtArg::I(py_int(&l[3], 8).unwrap_or(0)),
                        ],
                    );
                } else {
                    number = format!("{:?}", l);
                }
            }
        }
        let constant = pyfmt("%-11s", &[FmtArg::st(key.replace("#000", ""))]);
        table.print_entry(&(constant + &number));
    }
    table.flush();
    out.push_str(&table.out);
}

pub fn octal_listing(st: &State, out: &mut String) -> String {
    out.push_str("\n\nOctal Listing:\n");
    let mut tsv: Vec<String> = Vec::new();
    let mut format_line = " %03o".to_string();
    for _ in 0..8 {
        format_line += "   %s %1s";
    }
    let mut format_file_line = "%03o".to_string();
    for _ in 0..8 {
        format_file_line += "\t%s\t%s";
    }
    let mut heading = "      ".to_string();
    for n in 0..8 {
        heading += &pyfmt("      %o         ", &[FmtArg::I(n as i128)]);
    }
    for module in 0..8 {
        for sector in 0..16 {
            let mut sector_used = false;
            for syllable in 0..2 {
                if sector_used {
                    break;
                }
                for loc in 0..256 {
                    if st.used(module, sector, syllable, loc) == Some(true) {
                        sector_used = true;
                        break;
                    }
                }
            }
            if !sector_used {
                continue;
            }
            tsv.push(pyfmt(
                "SECTOR\t%o\t%02o",
                &[FmtArg::I(module as i128), FmtArg::I(sector as i128)],
            ));
            out.push('\n');
            out.push('\n');
            out.push_str(&pyfmt(
                "%57sMODULE %o      SECTOR %02o",
                &[FmtArg::st(""), FmtArg::I(module as i128), FmtArg::I(sector as i128)],
            ));
            out.push_str("\n\n\n");
            out.push_str(&heading);
            out.push('\n');
            out.push('\n');
            for row in (0..256).step_by(8) {
                let mut args: Vec<FmtArg> = vec![FmtArg::I(row as i128)];
                for loc in row..row + 8 {
                    if !(st.used(module, sector, 0, loc) == Some(true)
                        || st.used(module, sector, 1, loc) == Some(true))
                    {
                        args.push(FmtArg::st("           "));
                        args.push(FmtArg::st(" "));
                    } else if let Some(v) = st.octal(module, sector, 2, loc) {
                        args.push(FmtArg::st(pyfmt(" %09o ", &[FmtArg::I(v)])));
                        args.push(FmtArg::st(if st.duplex(module, sector, loc) != 0 { "D" } else { " " }));
                    } else {
                        let mut col = String::new();
                        let mut used_entry = false;
                        for syl in [1, 0] {
                            if syl == 0 {
                                col += " ";
                            }
                            if st.used(module, sector, syl, loc) != Some(true) {
                                col += "     ";
                            } else {
                                match st.octal(module, sector, syl, loc) {
                                    None => {
                                        col += "-----";
                                        used_entry = true;
                                    }
                                    Some(v) => {
                                        col += &pyfmt("%05o", &[FmtArg::I(v)]);
                                        used_entry = true;
                                    }
                                }
                            }
                        }
                        args.push(FmtArg::st(col));
                        args.push(FmtArg::st(if used_entry && st.duplex(module, sector, loc) != 0 { "D" } else { " " }));
                    }
                }
                out.push_str(&pyfmt(&format_line, &args));
                out.push('\n');
                tsv.push(pyfmt(&format_file_line, &args));
            }
        }
    }
    tsv.join("\n") + if tsv.is_empty() { "" } else { "\n" }
}
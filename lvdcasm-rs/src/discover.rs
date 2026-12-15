//! Pass 3: symbol-table generation (transcription of yaASM.py 1362-2087).

use crate::expr::*;
use crate::pyfmt::*;
use crate::state::*;

fn hround_const(v: &Num, scale: Option<i64>) -> Option<i64> {
    let mut v = v.clone();
    if let Some(sc) = scale {
        v = num_mul(&v, &num_pow(&Num::I(2), &Num::I(sc as i128)));
    }
    hround(&HroundIn::Num(&v)).and_then(|x| x.as_i()).map(|x| x as i64)
}

fn py_int_oct(s: &str) -> Option<i64> {
    py_int(s, 8).map(|v| v as i64)
}

fn parse_fields(line: &str) -> Vec<String> {
    let mut l = line.to_string();
    if (l.starts_with(' ') || l.starts_with('\t')) && !l.chars().all(|c| c.is_whitespace()) {
        l.insert(0, '@');
    }
    let mut fields: Vec<String> = l.split_whitespace().map(|s| s.to_string()).collect();
    if !fields.is_empty() && fields[0] == "@" {
        fields[0] = String::new();
    }
    fields
}

pub fn discover(st: &mut State, lines: &[String], expanded_lines: &[Vec<String>]) {
    let ptc = st.flags.ptc;
    let newer = st.flags.newer;
    st.page = 0;
    let mut in_macro = String::new();
    let mut pending_syn: i64 = -1;

    for line_number in 0..expanded_lines.len() {
        st.line_number = line_number;
        for expanded_number in 0..expanded_lines[line_number].len() {
            let line = expanded_lines[line_number][expanded_number].clone();
            if ptc {
                st.ptc_dloc[(st.dm * 16 + st.ds) as usize] = st.dloc;
            }
            let l_fields: Vec<&str> = line.split_whitespace().collect();
            if l_fields.len() >= 3
                && l_fields[0] == "#"
                && l_fields[1] == "PAGE"
                && {
                    let s = l_fields[2];
                    let t = &s[..s.len().saturating_sub(1)];
                    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())
                }
            {
                let s = l_fields[2];
                st.page = s[..s.len() - 1].parse().unwrap_or(st.page);
            }
            let mut in_data_memory = true;
            let mut input_line = InputLine {
                raw: line.clone(),
                num_expanded: expanded_lines[line_number].len(),
                page: st.page,
                ..Default::default()
            };
            if expanded_number == 0 && line != lines[line_number] {
                input_line.not_raw = true;
            }
            let mut is_cds = false;

            let mut fields = parse_fields(&line);
            let mut lhs = String::new();
            if !fields.is_empty() {
                lhs = fields[0].clone();
            }
            if line.starts_with('*') || line.starts_with('#') || line.starts_with('$') {
                fields = vec![];
            }
            let ofields: Vec<String> = if fields.len() >= 3 {
                fields[2].split(',').map(|s| s.to_string()).collect()
            } else {
                vec![]
            };

            // WORK directives
            if fields.len() >= 3 && fields[1] == "WORK" {
                let parameters: Vec<&str> = fields[2].split(',').collect();
                if parameters.len() == 2 && parameters[0] == "CDS" {
                    st.cds_workarounds.insert(parameters[1].to_string());
                } else if parameters.len() == 5
                    && ["ROOF", "BLOCK", "FLOOR"].contains(&parameters[0])
                {
                    let name = parameters[0];
                    match (
                        py_int_oct(parameters[1]),
                        py_int_oct(parameters[2]),
                        py_int_oct(parameters[3]),
                        py_int_oct(parameters[4]),
                    ) {
                        (Some(a), Some(b), Some(c), Some(d)) => {
                            let params = (a, b, c, d);
                            match name {
                                "ROOF" => {
                                    if !st.roof_workarounds.contains(&params) {
                                        st.roof_workarounds.push(params);
                                    }
                                }
                                "FLOOR" => st.floor_workarounds.push(params),
                                _ => {
                                    if !st.block_workarounds.contains(&params) {
                                        st.block_workarounds.push(params);
                                    }
                                }
                            }
                        }
                        _ => {
                            let msg = "Info: Illegal workaround parameters: ".to_string() + &fields[2];
                            st.add_error(line_number, &msg, expanded_number as i64, st.errors.list.len());
                        }
                    }
                } else if parameters.len() == 4 && ["INC", "DEC"].contains(&parameters[0]) {
                    let name = parameters[0];
                    match (
                        py_int_oct(parameters[1]),
                        py_int_oct(parameters[2]),
                        py_int_oct(parameters[3]),
                    ) {
                        (Some(a), Some(b), Some(c)) => {
                            let params = (a, b, c);
                            if name == "INC" {
                                if !st.inc_workarounds.contains(&params) {
                                    st.inc_workarounds.push(params);
                                }
                            } else if !st.dec_workarounds.contains(&params) {
                                st.dec_workarounds.push(params);
                            }
                        }
                        _ => {
                            let msg = "Info: Illegal workaround parameters: ".to_string() + &fields[2];
                            st.add_error(line_number, &msg, expanded_number as i64, st.errors.list.len());
                        }
                    }
                } else {
                    let msg = "Info: Unknown workaround: ".to_string() + &fields[2];
                    st.add_error(line_number, &msg, expanded_number as i64, st.errors.list.len());
                }
                continue;
            }

            // MACRO / ENDMAC detection (wave-2 seam: definitions are inert in wave 1)
            if fields.len() >= 2 {
                if !in_macro.is_empty() {
                    input_line.in_macro_def = true;
                    if fields[1] == "ENDMAC" {
                        in_macro = String::new();
                        fields = vec![];
                    }
                } else if fields[1] == "MACRO" {
                    in_macro = fields[0].clone();
                }
            }
            if !in_macro.is_empty() {
                input_line.in_macro_def = true;
                fields = vec![];
            }

            let mut handled = false;
            let mut hop_idx: Option<usize> = None;

            if fields.len() >= 2 && fields[1] == "VEC" {
                while st.dloc < 256 {
                    st.dloc = (st.dloc + 3) & !3;
                    st.check_dloc(3);
                    if (st.dloc & 3) == 0 {
                        break;
                    }
                }
                input_line.vec_ = true;
            } else if fields.len() >= 2 && fields[1] == "MAT" {
                while st.dloc < 256 {
                    st.dloc = (st.dloc + 15) & !15;
                    st.check_dloc(9);
                    if (st.dloc & 15) == 0 {
                        break;
                    }
                }
                input_line.mat_ = true;
            // Stock 1480: only a zero-arg macro call is a `pass` here; a
            // wrong-arg-count call leaves its line unexpanded with the macro
            // operator, which must fall through to the unknown-operator error.
            } else if fields.len() >= 2
                && st.macros.get(&fields[1]).map(|m| m.num_args == 0).unwrap_or(false)
            {
            } else if fields.len() >= 2 && ["ENDIF", "END"].contains(&fields[1].as_str()) {
                // pass
            } else if fields.len() >= 3 {
                if st.ignore.contains(&fields[1].as_str()) {
                    // pass
                } else if fields[1] == "USE" {
                    match fields[2].as_str() {
                        "INST" => st.use_dat = false,
                        "DAT" => {
                            st.d_s = 1;
                            st.use_dat = true;
                        }
                        _ => st.ae("Error: Wrong operand for USE"),
                    }
                } else if fields[1] == "TABLE" {
                    match py_int(&fields[2], 10) {
                        Some(length) => {
                            st.check_dloc(length as i64);
                        }
                        None => st.ae("Implementation: Error in TABLE"),
                    }
                    if fields[0] != "" {
                        lhs = fields[0].clone();
                        input_line.lhs = Some(lhs.clone());
                        let h = Hop::new(st.dm, st.dupin, st.ds, 0, st.dloc, st.dm, st.dupdn, st.ds, st.dloc);
                        hop_idx = Some(st.push_hop(h));
                        input_line.hop = hop_idx;
                        input_line.is_table = true;
                        let mut is_table_flag = true;
                        let _ = &mut is_table_flag;
                        if st.symbols.contains_key(&lhs) {
                            st.ae("Error: Symbol already defined");
                        }
                        let idx = hop_idx.unwrap();
                        st.symbols.insert(lhs.clone(), idx);
                        let h = &mut st.hops[idx];
                        h.in_data_memory = Some(in_data_memory);
                        h.is_cds = Some(false);
                        h.is_table = true;
                    }
                } else if fields[1] == "BLOCK" {
                    in_data_memory = false;
                    let (length, index): (i64, Option<[i64; 4]>) = match ya_evaluate(&fields[2], &st.constants) {
                        Err(error) => {
                            st.ae(&("Error: ".to_string() + &error));
                            (0, None)
                        }
                        Ok(value) => {
                            let len = hround_const(&value.number, value.scale).unwrap_or(0);
                            let idx = st.check_block_after_org(len, 0);
                            (len, idx)
                        }
                    };
                    let _ = length;
                    let index = match index {
                        Some(v) => v,
                        None => {
                            st.ae("Error: No space for BLOCK");
                            [st.im, st.is, st.s, st.loc]
                        }
                    };
                    let cur = [st.im, st.is, st.s, st.loc];
                    if index == cur {
                        // okay as-is
                    } else if st.last_org || st.block_workarounds.contains(&(st.im, st.is, st.s, st.loc)) {
                        [st.im, st.is, st.s, st.loc] = index;
                    } else {
                        input_line.switch_sector_at = Some([cur[0], cur[1], cur[2], cur[3], index[0], index[1], index[2], index[3]]);
                        let _ = st.set_used(cur[0], cur[1], cur[2], cur[3]);
                        st.set_duplex_inst(cur[0], cur[1], cur[3]);
                        [st.im, st.is, st.s, st.loc] = index;
                        let h = Hop::new(index[0], st.dupin, index[1], index[2], index[3], st.dm, st.dupdn, st.ds, st.dloc);
                        hop_idx = Some(st.push_hop(h));
                        input_line.hop = hop_idx;
                    }
                    if fields[0] != "" {
                        lhs = fields[0].clone();
                        input_line.lhs = Some(lhs.clone());
                        // deepcopy of the hop in stock
                        let h = match hop_idx {
                            Some(i) => st.hops[i].clone(),
                            None => Hop::new(st.im, st.dupin, st.is, st.s, st.loc, st.dm, st.dupdn, st.ds, st.dloc),
                        };
                        let idx = st.push_hop(h);
                        if hop_idx.is_none() {
                            hop_idx = Some(idx);
                            input_line.hop = Some(idx);
                        } else {
                            input_line.hop = Some(idx);
                        }
                        input_line.is_block = true;
                        if st.symbols.contains_key(&lhs) {
                            st.ae("Error: Symbol already defined");
                        }
                        st.symbols.insert(lhs.clone(), idx);
                        let h = &mut st.hops[idx];
                        h.in_data_memory = Some(in_data_memory);
                        h.is_cds = Some(false);
                        h.is_block = true;
                    }
                } else if fields[0] != "" && fields[1] == "SYN" {
                    if fields[2] == "*INS" {
                        input_line.syn = Some("ins".into());
                        in_data_memory = false;
                        input_line.lhs = Some(fields[0].clone());
                        let h = Hop::new(st.im, st.dupin, st.is, st.s, st.loc, st.dm, st.dupdn, st.ds, st.dloc);
                        hop_idx = Some(st.push_hop(h));
                        input_line.hop = hop_idx;
                        // `if False and synFix` in stock — dead branch preserved.
                        st.add_remover(&fields[0], st.im, st.is, st.s, st.loc, st.dm, st.ds);
                    } else if fields[2] == "*DAT" {
                        input_line.syn = Some("dat".into());
                        input_line.lhs = Some(fields[0].clone());
                        let h = Hop::new(st.dm, st.dupin, st.ds, 0, st.dloc, st.dm, st.dupdn, st.ds, st.dloc);
                        hop_idx = Some(st.push_hop(h));
                        input_line.hop = hop_idx;
                        if st.flags.syn_fix {
                            pending_syn = 0;
                        } else {
                            st.add_remover(&fields[0], st.dm, st.ds, 0, st.dloc, st.dm, st.ds);
                        }
                    } else {
                        input_line.syn = Some("symbol".into());
                        st.synonyms.insert(&fields[0], fields[2].clone());
                    }
                } else if fields[0] != "" && fields[1] == "FORM" {
                    if st.forms.contains_key(&fields[0]) {
                        let n = st.line_number as i64;
                        st.add_error(0, "Error: Form already defined", 0, n as usize);
                    }
                    let mut of = ofields.clone();
                    for i in 0..of.len() {
                        let ofield = of[i].clone();
                        if ofield.starts_with('(') {
                            match ya_evaluate(&ofield, &st.constants) {
                                Err(error) => st.ae(&error),
                                Ok(value) => {
                                    let v = hround_const(&value.number, value.scale).unwrap_or(0);
                                    of[i] = pyfmt("%d", &[FmtArg::I(v as i128)]);
                                }
                            }
                        } else if st.constants.contains_key(&ofield) {
                            // pass
                        } else if !ofield.is_empty()
                            && ofield[..ofield.len() - 1].chars().all(|c| c.is_ascii_digit())
                            && !ofield[..ofield.len() - 1].is_empty()
                            && ["B", "O", "D", "P"].contains(&&ofield[ofield.len() - 1..])
                        {
                            of[i] = ofield;
                        }
                    }
                    st.forms.insert(&fields[0], of);
                } else if !ptc && ["ORGSS", "ORGSD", "ORGDS", "ORGDD"].contains(&fields[1].as_str()) {
                    st.last_org = true;
                    st.dupin = if fields[1].as_bytes()[fields[1].len() - 2] == b'D' { 1 } else { 0 };
                    st.dupdn = if fields[1].as_bytes()[fields[1].len() - 1] == b'D' { 1 } else { 0 };
                    if ofields.len() != 7 {
                        st.ae("Error: Wrong number of ORGDD arguments");
                    } else {
                        st.im = py_int_oct(&ofields[0]).unwrap_or(0);
                        st.is = py_int_oct(&ofields[1]).unwrap_or(0);
                        st.s = py_int_oct(&ofields[2]).unwrap_or(0);
                        st.loc = py_int_oct(&ofields[3]).unwrap_or(0);
                        st.dm = py_int_oct(&ofields[4]).unwrap_or(0);
                        st.ds = py_int_oct(&ofields[5]).unwrap_or(0);
                        st.dloc = if ofields[6].trim() != "" {
                            py_int_oct(&ofields[6]).unwrap_or(0)
                        } else {
                            0
                        };
                        input_line.ud_dm = Some(st.dm);
                        input_line.ud_ds = Some(st.ds);
                    }
                } else if fields[1] == "ORG" {
                    st.last_org = true;
                    if ofields.len() == 1 {
                        let symbol = &ofields[0];
                        match st.symbols.get(symbol).copied() {
                            None => st.ae(&("Error: Undefined symbol ".to_string() + symbol)),
                            Some(idx) => {
                                let h = st.hops[idx].clone();
                                st.im = h.im;
                                st.dupin = h.dupin;
                                st.is = h.is;
                                st.s = h.s;
                                st.loc = h.loc;
                            }
                        }
                    } else if ofields.len() == 2 {
                        let (symbol, symbol2) = (&ofields[0], &ofields[1]);
                        let mut bad = false;
                        if !st.symbols.contains_key(symbol) {
                            st.ae(&("Error: Undefined symbol ".to_string() + symbol));
                            bad = true;
                        }
                        if !st.symbols.contains_key(symbol2) {
                            st.ae(&("Error: Undefined symbol ".to_string() + symbol2));
                            bad = true;
                        }
                        if !bad {
                            let hop = st.hops[st.symbols[symbol]].clone();
                            let hop2 = st.hops[st.symbols[symbol2]].clone();
                            st.im = hop.im;
                            st.dupin = if hop.in_data_memory.unwrap_or(false) { hop.dupdn } else { hop.dupin };
                            st.is = hop.is;
                            st.s = hop.s;
                            st.loc = hop.loc;
                            st.dm = hop2.dm;
                            st.dupdn = hop2.dupdn;
                            st.ds = hop2.ds;
                            st.dloc = hop2.dloc;
                        }
                    } else if ofields.len() != 7 {
                        st.ae("Error: Wrong number of ORG arguments");
                    } else {
                        let fs: Vec<String> = ofields.iter().map(|s| s.trim().to_string()).collect();
                        let (f_im, f_is, f_s, f_loc, f_dm, f_ds, f_dloc) =
                            (fs[0].clone(), fs[1].clone(), fs[2].clone(), fs[3].clone(), fs[4].clone(), fs[5].clone(), fs[6].clone());
                        if f_im.starts_with('*') {
                            st.im = st.adjust_dog_field(line_number, st.im, &f_im);
                        } else if f_im != "" {
                            st.im = py_int_oct(&f_im).unwrap_or(0);
                        } else {
                            st.im = 0;
                        }
                        if f_is.starts_with('*') {
                            st.is = st.adjust_dog_field(line_number, st.is, &f_is);
                        } else if f_is != "" {
                            st.is = py_int_oct(&f_is).unwrap_or(0);
                        } else {
                            st.is = 0;
                        }
                        if f_s.starts_with('*') {
                            st.s = st.adjust_dog_field(line_number, st.s, &f_s);
                            if st.s == 2 {
                                st.s = 0;
                            }
                        } else if f_s != "" {
                            st.s = py_int_oct(&f_s).unwrap_or(0);
                        } else {
                            st.s = 0;
                        }
                        if f_loc.starts_with('*') {
                            st.loc = st.adjust_dog_field(line_number, st.loc, &f_loc);
                            if st.loc >= 0o400 {
                                st.s += st.loc / 0o400;
                                st.loc %= 0o400;
                                if st.s >= 2 {
                                    st.is += st.s / 2;
                                    st.s %= 2;
                                    if st.is >= 0o20 {
                                        st.im += st.is / 0o20;
                                        st.is %= 0o20;
                                    }
                                }
                            }
                        } else if f_loc != "" {
                            st.loc = py_int_oct(&f_loc).unwrap_or(0);
                        } else {
                            st.loc = 0;
                        }
                        if f_dm.starts_with('*') {
                            st.dm = st.adjust_dog_field(line_number, st.dm, &f_dm);
                        } else if f_dm != "" {
                            st.dm = py_int_oct(&f_dm).unwrap_or(0);
                        } else {
                            st.dm = 0;
                        }
                        if f_ds.starts_with('*') {
                            st.ds = st.adjust_dog_field(line_number, st.ds, &f_ds);
                        } else if f_ds != "" {
                            st.ds = py_int_oct(&f_ds).unwrap_or(0);
                        } else {
                            st.ds = 0;
                        }
                        if f_dloc.starts_with('*') {
                            st.dloc = st.adjust_dog_field(line_number, st.dloc, &f_dloc);
                        } else if f_dloc != "" {
                            st.dloc = py_int_oct(&f_dloc).unwrap_or(0);
                        } else if !ptc {
                            st.dloc = 0;
                        } else {
                            st.dloc = st.ptc_dloc[(st.dm * 16 + st.ds) as usize];
                        }
                    }
                } else if ["DOGS", "DOGD", "DOG"].contains(&fields[1].as_str()) {
                    if ofields.len() == 1 {
                        let symbol = &ofields[0];
                        let in_consts = st.constants.contains_key(symbol);
                        let len_c = st
                            .constants
                            .get(symbol)
                            .map(|c| match c {
                                ConstVal::Deq(v) => v.len() > 0,
                                _ => false,
                            })
                            .unwrap_or(false);
                        if in_consts && len_c && !st.symbols.contains_key(symbol) {
                            match st.constants.get(symbol) {
                                Some(ConstVal::Deq(c))
                                    if (c[0] == "DEQS" || c[0] == "DEQD") && c.len() >= 4 =>
                                {
                                    st.dm = py_int_oct(&c[1]).unwrap_or(0);
                                    st.dupdn = if c[0].ends_with('D') { 1 } else { 0 };
                                    st.ds = py_int_oct(&c[2]).unwrap_or(0);
                                    st.dloc = py_int_oct(&c[3]).unwrap_or(0);
                                }
                                Some(ConstVal::Deq(c)) => {
                                    let s = format!("{:?}", c);
                                    st.ae(&("Implementation: ".to_string() + symbol + " " + &s));
                                }
                                _ => {
                                    st.ae(&("Implementation: ".to_string() + symbol));
                                }
                            }
                        } else if !st.symbols.contains_key(symbol) {
                            st.ae(&("Error: Undefined symbol ".to_string() + symbol));
                        } else {
                            let h = st.hops[st.symbols[symbol]].clone();
                            if !h.in_data_memory.unwrap_or(false) {
                                st.dm = h.im;
                                st.dupdn = h.dupin;
                                st.ds = h.is;
                                st.dloc = h.loc;
                            } else {
                                st.dm = h.dm;
                                st.dupdn = h.dupdn;
                                st.ds = h.ds;
                                st.dloc = h.dloc;
                            }
                        }
                    } else if ofields.len() != 3 {
                        st.ae("Error: Wrong number of DOGD/DOG arguments");
                    } else {
                        let f_dm = ofields[0].trim().to_string();
                        let f_ds = ofields[1].trim().to_string();
                        let f_dloc = ofields[2].trim().to_string();
                        if fields[1] == "DOGS" || fields[1] == "DOGD" {
                            st.dupdn = if fields[1].ends_with('D') { 1 } else { 0 };
                        }
                        if f_dm.starts_with('*') {
                            st.dm = st.adjust_dog_field(line_number, st.dm, &f_dm);
                        } else if f_dm != "" {
                            st.dm = py_int_oct(&f_dm).unwrap_or(0);
                        } else {
                            st.dm = 0;
                        }
                        if f_ds.starts_with('*') {
                            st.ds = st.adjust_dog_field(line_number, st.ds, &f_ds);
                        } else if f_ds != "" {
                            st.ds = py_int_oct(&f_ds).unwrap_or(0);
                        } else {
                            st.ds = 0;
                        }
                        if f_dloc.starts_with('*') {
                            st.dloc = st.adjust_dog_field(line_number, st.dloc, &f_dloc);
                        } else if f_dloc != "" {
                            st.dloc = py_int_oct(&f_dloc).unwrap_or(0);
                        } else if ptc {
                            st.dloc = st.ptc_dloc[(st.dm * 16 + st.ds) as usize];
                        } else {
                            st.dloc = 0;
                        }
                    }
                    input_line.ud_dm = Some(st.dm);
                    input_line.ud_ds = Some(st.ds);
                } else if (fields[1] == "DEQS" || fields[1] == "DEQD")
                    && st.constants.contains_key(&fields[0])
                {
                    if let Some(ConstVal::Deq(c)) = st.constants.get(&fields[0]).cloned() {
                        if c.len() >= 4 {
                            let new_dm = py_int_oct(&c[1]).unwrap_or(0);
                            let new_ds = py_int_oct(&c[2]).unwrap_or(0);
                            let new_dloc = py_int_oct(&c[3]).unwrap_or(0);
                            let new_dupdn = if fields[1].ends_with('D') { 1 } else { 0 };
                            let mut h = Hop::new(new_dm, new_dupdn, new_ds, 0, new_dloc, new_dm, new_dupdn, new_ds, new_dloc);
                            h.in_data_memory = Some(true);
                            let idx = st.push_hop(h);
                            st.symbols.insert(fields[0].clone(), idx);
                            input_line.ud_dm = Some(new_dm);
                            input_line.ud_ds = Some(new_ds);
                        }
                    }
                } else if fields[1] == "BSS" {
                    match py_int(&fields[2], 10) {
                        Some(count) => {
                            st.check_dloc(count as i64);
                            if fields[0] != "" {
                                input_line.lhs = Some(fields[0].clone());
                            }
                            input_line.operator = Some(fields[1].clone());
                            input_line.operand = Some(fields[2].clone());
                            let h = Hop::new(st.dm, st.dupin, st.ds, 0, st.dloc, st.dm, st.dupdn, st.ds, st.dloc);
                            hop_idx = Some(st.push_hop(h));
                            input_line.hop = hop_idx;
                            st.inc_dloc(count as i64, true);
                        }
                        None => st.ae("Error: Improper BSS"),
                    }
                } else if ptc && fields[1] == "BCI" {
                    let text = bci_pad(&fields[2][1..fields[2].len().saturating_sub(1)]);
                    let text_length = text.chars().count() as i64 / 4;
                    st.check_dloc(text_length);
                    if fields[0] != "" {
                        input_line.lhs = Some(fields[0].clone());
                    }
                    input_line.operator = Some(fields[1].clone());
                    input_line.operand = Some(fields[2].clone());
                    let h = Hop::new(st.dm, st.dupin, st.ds, 0, st.dloc, st.dm, st.dupdn, st.ds, st.dloc);
                    hop_idx = Some(st.push_hop(h));
                    input_line.hop = hop_idx;
                    st.inc_dloc(text_length, true);
                } else if ["DEC", "OCT", "HPC", "HPCSS", "HPCSD", "HPCDS", "HPCDD", "DFW"].contains(&fields[1].as_str())
                    || st.forms.contains_key(&fields[1])
                {
                    st.check_dloc(1);
                    if fields[0] != "" {
                        input_line.lhs = Some(fields[0].clone());
                    }
                    input_line.operator = Some(fields[1].clone());
                    input_line.operand = Some(fields[2].clone());
                    let h = Hop::new(st.dm, st.dupin, st.ds, 0, st.dloc, st.dm, st.dupdn, st.ds, st.dloc);
                    hop_idx = Some(st.push_hop(h));
                    input_line.hop = hop_idx;
                    st.inc_dloc(1, true);
                } else if st.operators.contains_key(&fields[1]) {
                    in_data_memory = false;
                    let mut extra = 0i64;
                    if fields[2].starts_with("*+")
                        && fields[2].len() > 2
                        && fields[2][2..].chars().all(|c| c.is_ascii_digit())
                    {
                        extra += fields[2][2..].parse::<i64>().unwrap_or(0);
                    }
                    if ptc
                        && (fields[1] == "TRA" || fields[1] == "HOP")
                        && !st.used(st.im, st.is, st.s, st.loc).unwrap_or(false)
                    {
                        // pass
                    } else if newer && st.last_org {
                        if !st.move_loc(0) {
                            st.ae("Error: No free memory in sector");
                        }
                    } else {
                        let old = st.check_loc(extra);
                        if let Some(o) = old {
                            input_line.switch_sector_at = Some(o);
                        }
                    }
                    st.last_org = false;
                    if fields[0] != "" {
                        input_line.lhs = Some(fields[0].clone());
                    }
                    input_line.operator = Some(fields[1].clone());
                    input_line.operand = Some(fields[2].clone());

                    if fields[0] != "" {
                        st.add_remover(&fields[0], st.im, st.is, st.s, st.loc, st.dm, st.ds);
                    }
                    if (fields[1] == "TMI" || fields[1] == "TNZ")
                        && fields[2].chars().next().map(|c| c.is_alphabetic()).unwrap_or(false)
                    {
                        let symbol = fields[2].split('+').next().unwrap().split('-').next().unwrap().to_string();
                        st.add_adder(&symbol, st.im, st.is, st.s, st.loc, st.dm, st.ds);
                    }

                    if st.use_dat {
                        let h = Hop::new(st.dm, st.dupdn, st.ds, st.d_s, st.dloc, st.dm, st.dupdn, st.ds, st.dloc);
                        hop_idx = Some(st.push_hop(h));
                        input_line.hop = hop_idx;
                        input_line.use_dat = true;
                        input_line.in_data_memory = true;
                        let _ = st.set_used(st.dm, st.ds, st.d_s, st.dloc);
                        st.set_duplex_data(st.dm, st.ds, st.dloc);
                    } else {
                        let h = Hop::new(st.im, st.dupin, st.is, st.s, st.loc, st.dm, st.dupdn, st.ds, st.dloc);
                        hop_idx = Some(st.push_hop(h));
                        input_line.hop = hop_idx;
                        let _ = st.set_used(st.im, st.is, st.s, st.loc);
                        st.set_duplex_inst(st.im, st.is, st.loc);
                    }
                    st.inc_loc();
                    if fields[1] == "CDS" || fields[1] == "CDSD" || fields[1] == "CDSS" {
                        is_cds = true;
                        if ofields.len() == 1 {
                            if !st.use_dat {
                                let mut found = false;
                                if let Some(ConstVal::Deq(constant)) = st.constants.get(&fields[2]).cloned() {
                                    if constant.len() >= 3 {
                                        st.dm = py_int_oct(&constant[1]).unwrap_or(0);
                                        st.ds = py_int_oct(&constant[2]).unwrap_or(0);
                                        input_line.ud_dm = py_int_oct(&constant[1]);
                                        input_line.ud_ds = py_int_oct(&constant[2]);
                                        if fields[1] == "CDSS" {
                                            st.dupdn = 0;
                                        } else if fields[1] == "CDSD" {
                                            st.dupdn = 1;
                                        }
                                        found = true;
                                    }
                                }
                                if !found {
                                    for test_entry in st.input_file.iter() {
                                        let test_line = &test_entry.expanded_line;
                                        if test_line.lhs.as_deref() == Some(&fields[2])
                                            && test_line.hop.is_some()
                                        {
                                            if fields[1] == "CDSS" || fields[1] == "CDSD" {
                                                let th = st.hops[test_line.hop.unwrap()].clone();
                                                if !st.use_dat {
                                                    st.dm = th.dm;
                                                    st.ds = th.ds;
                                                    st.dupdn = if fields[1].ends_with('D') { 1 } else { 0 };
                                                }
                                                input_line.ud_dm = Some(th.dm);
                                                input_line.ud_ds = Some(th.ds);
                                            } else if fields[1] == "CDS" {
                                                let th = st.hops[test_line.hop.unwrap()].clone();
                                                if !st.use_dat {
                                                    st.dm = th.im;
                                                    st.ds = th.is;
                                                    st.dupdn = th.dupdn;
                                                }
                                                input_line.ud_dm = Some(th.im);
                                                input_line.ud_ds = Some(th.is);
                                            }
                                            found = true;
                                            break;
                                        }
                                    }
                                }
                                if !found {
                                    st.ae(&("Error: Symbol not found, ".to_string() + &fields[2]));
                                }
                            }
                        } else if ofields.len() != 2 {
                            st.ae("Error: Wrong number of CDS/CDSD arguments");
                        } else if !st.use_dat {
                            st.dm = py_int_oct(&ofields[0]).unwrap_or(0);
                            st.ds = py_int_oct(&ofields[1]).unwrap_or(0);
                            input_line.ud_dm = py_int_oct(&ofields[0]);
                            input_line.ud_ds = py_int_oct(&ofields[1]);
                            if fields[1] == "CDSS" {
                                st.dupdn = 0;
                            } else if fields[1] == "CDSD" {
                                st.dupdn = 1;
                            }
                        }
                        if ptc {
                            st.dloc = st.ptc_dloc[(st.dm * 16 + st.ds) as usize];
                        }
                    }
                } else if st.preprocessed.contains(&fields[1].as_str()) || st.pseudos.contains(&fields[1]) {
                    // pass
                } else {
                    st.ae(&("Error: Unrecognized operator: ".to_string() + &fields[1]));
                }
                handled = true;
            } else if fields.len() > 1 && ["LIT", "ENDLIT", "LIST", "UNLIST"].contains(&fields[1].as_str()) {
                input_line.operator = Some(fields[1].clone());
            } else if !fields.is_empty() {
                {
                    // python list-repr of fields (single quotes)
                    let r = format!("[{}]", fields.iter().map(|f| format!("'{}'", f)).collect::<Vec<_>>().join(", "));
                    st.ae(&format!("Error: Wrong number of fields: {}", r));
                }
            }
            let _ = handled;
            input_line.in_data_memory = input_line.in_data_memory || in_data_memory && !input_line.use_dat;
            // stock overwrites unconditionally:
            input_line.in_data_memory = in_data_memory;
            input_line.use_dat = st.use_dat;
            input_line.is_cds = is_cds;
            if let Some(h) = hop_idx {
                input_line.hop = Some(h);
            }
            let lhs_final = lhs.clone();
            st.input_file.push(Entry {
                line_number,
                expanded_line: input_line,
                bci_lines: None,
            });
            let idx_opt = st.input_file.last().unwrap().expanded_line.hop;
            if lhs_final != "" {
                if let Some(idx) = idx_opt {
                    st.symbols.insert(lhs_final.clone(), idx);
                    let idm = st.input_file.last().unwrap().expanded_line.in_data_memory
                        || st.use_dat;
                    let iscds = st.input_file.last().unwrap().expanded_line.is_cds;
                    let h = &mut st.hops[idx];
                    h.in_data_memory = Some(idm);
                    h.is_cds = Some(iscds);
                    h.first_pass = true;
                    if let Some(s) = &st.input_file.last().unwrap().expanded_line.syn {
                        h.syn = Some(s.clone());
                    }
                }
            }
            if pending_syn > 1 {
                if let Some(new_hop) = idx_opt {
                    let mut found = None;
                    for pi in (0..st.input_file.len()).rev() {
                        let pl = &st.input_file[pi].expanded_line;
                        if matches!(pl.syn.as_deref(), Some("ins") | Some("dat")) {
                            found = Some((pi, pl.lhs.clone().unwrap_or_default(), pl.syn.clone().unwrap()));
                            break;
                        }
                    }
                    if let Some((pi, lhs2, syn)) = found {
                        let hop_src = st.hops[new_hop].clone();
                        // symbols[lhs2] shares the pending line's hop object in
                        // stock; one arena update covers both.
                        if let Some(ph) = st.input_file[pi].expanded_line.hop {
                            st.hops[ph].base_update(&hop_src);
                        }
                        let odd = pending_syn & 1;
                        if odd == 1 {
                            st.add_remover(&lhs2, st.im, st.is, st.s, st.loc, st.dm, st.ds);
                        } else {
                            st.add_remover(&lhs2, st.dm, st.ds, 0, st.dloc, st.dm, st.ds);
                        }
                        let _ = &syn;
                    }
                    pending_syn = -1;
                }
            }
            if pending_syn >= 0 {
                pending_syn += 2;
            }
        }
    }
    // (the 1stPass / autoVariable / SYN mini-passes are in discover_tail)
}

fn ph_guard(x: usize) -> usize {
    x
}

pub fn discover_tail(st: &mut State) {
    // Second symbol-table loop (stock 1992-2028).
    let mut i = 0;
    while i < st.input_file.len() {
        let input_line = st.input_file[i].expanded_line.clone();
        i += 1;
        if input_line.is_table {
            continue;
        }
        let line_number = st.input_file[i - 1].line_number;
        if let Some(lhs) = input_line.lhs.clone() {
            if let Some(hop) = input_line.hop {
                if st.symbols.contains_key(&lhs) {
                    let si = st.symbols[&lhs];
                    if !st.hops[si].first_pass {
                        st.add_error(
                            line_number,
                            &format!("Error: Symbol ({}) already defined", lhs),
                            0,
                            st.errors.list.len(),
                        );
                    } else {
                        st.hops[si].first_pass = false;
                    }
                } else {
                    let using_dat = input_line.use_dat;
                    st.symbols.insert(lhs.clone(), hop);
                    let h = &mut st.hops[hop];
                    h.in_data_memory = Some(input_line.in_data_memory);
                    h.is_cds = Some(input_line.is_cds);
                    h.use_dat = Some(using_dat);
                }
            }
        } else {
            // lhs unset — stock references `lhs` NameError here only when
            // "hop" not in inputLine; unreachable for well-formed lines.
        }
    }
    // SYN mini-pass (stock 2031-2043).
    let keys: Vec<String> = st.synonyms.keys().to_vec();
    for s0 in keys {
        let mut s = s0.clone();
        let mut upper = vec![s.clone()];
        while let Some(next) = st.synonyms.get(&s).cloned() {
            if !st.synonyms.contains_key(&next) {
                let original = next;
                if !st.symbols.contains_key(&original) {
                    st.ae(&format!(
                        "Error: Referent ({}) not found for synonyms {:?}",
                        original, upper
                    ));
                } else {
                    let src = st.symbols[&original];
                    for u in upper.iter() {
                        if !st.symbols.contains_key(u) {
                            st.symbols.insert(u.clone(), src);
                        }
                    }
                }
                break;
            }
            s = next;
            upper.push(s.clone());
        }
    }
}
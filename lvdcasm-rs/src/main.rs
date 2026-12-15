//! lvdcasm CLI: port of yaASM.py's main-line flow (waves 1-3a).
//! WAVE-2 seam: --flowcharts graphics (EVIDENCE-SKIP); wave-3b: html macros.

use lvdcasm_rs::pyfmt::py_int;
use lvdcasm_rs::preprocess::*;
use lvdcasm_rs::state::*;
use lvdcasm_rs::*;

fn help() {
    let lines = [
        "Usage:",
        "\tyaASM.py [OPTIONS] [OCTALS.tsv] <INPUT.lvdc >OUTPUT.listing",
        "The OPTIONS are",
        "\t--help -- to print this message.",
        "\t--html -- create syntax-highlighted listing.",
        "\t--flowcharts=D -- flowchart folder for html.",
        "\t--newer -- assemble for AS-512/513 rather than AS-206RAM.",
        "\t--ceiling=n -- (leave at default 1000) octal limit forward TNZ/TMI distance.",
        "\t--no-unlist -- (debugging) option to ignore UNLIST directives.",
        "\t--fuzzy -- (debugging) in octal-mismatch check, ignore rounding error.",
        "\t--no-syn-fix -- (debugging) do not fix SYN *DAT and SYN *INS.",
        "\t--debug-roof=n -- debug automatic sector changes to level n>0.",
        "\t--ptc -- to use PTC source/octal input rather than the default LVDC.",
        "\t--past-bugs -- only with --ptc, reproduces some original assembler bugs.",
        "\t--ignore-residuals -- (debug) for --ptc octal checks, ignore residual flag.",
        "Files produced by the assembly are:",
        "\tyaASM.tsv\tAn octal-listing file.",
        "\tyaASM.sym\tA symbol file.",
        "\tyaASM.src\tA source file.",
    ];
    for l in lines {
        eprintln!("{}", l);
    }
}

pub fn run(args: &[String], stdin_data: &str) -> i32 {
    let mut flags = Flags::default();
    flags.ceiling = 0o1000;
    flags.allow_unlist = true;
    flags.syn_fix = true;
    let mut check_filename = String::new();
    let mut octals_check_src: Option<String> = None;
    for arg in args {
        if arg.starts_with("--") {
            if arg == "--ptc" {
                flags.ptc = true;
            } else if arg == "--past-bugs" {
                flags.past_bugs = true;
            } else if arg == "--ignore-residuals" {
                flags.ignore_residuals = true;
            } else if let Some(v) = arg.strip_prefix("--debug-roof=") {
                flags.debug_roof = v.parse().unwrap_or(0);
            } else if let Some(v) = arg.strip_prefix("--ceiling=") {
                flags.ceiling = py_int(v, 8).unwrap_or(0) as i64;
            } else if arg == "--newer" {
                flags.newer = true;
            } else if arg == "--no-unlist" {
                flags.allow_unlist = false;
            } else if arg == "--fuzzy" {
                flags.fuzzy = true;
            } else if arg == "--no-syn-fix" {
                flags.syn_fix = false;
            } else if arg == "--html" {
                flags.html = true;
            } else if let Some(v) = arg.strip_prefix("--flowcharts=") {
                flags.flowchart_folder = v.to_string(); // wave-2 seam
            } else if arg == "--help" {
                help();
                return 0;
            } else {
                eprintln!("Unknown command-line option {}", arg);
                return 1;
            }
        } else {
            check_filename = arg.clone();
            octals_check_src = std::fs::read_to_string(arg).ok();
        }
    }

    let mut st = State::new(flags.clone());
    st.apply_ptc_operator_adjustments();
    st.check_filename = check_filename.clone();
    let mut out = String::new();

    // ---- H1/H2: html stream + template pass-through (stock 407-408, 549-562)
    let mut h = lvdcasm_rs::html::Html::new(flags.html, flags.flowchart_folder.clone());
    if flags.html {
        let (header, footer) = lvdcasm_rs::html::template_split(lvdcasm_rs::html::TEMPLATE);
        h.buf.push_str(&header); // print(line, end="")
        h.say("<a id=\"source\"></a><h1>Assembly Listing</h1>");
        h.footer = footer; // replayed at exit (H24)
    }

    // ---- octal comparison file load (stock 437-531) ----------------------
    match &octals_check_src {
        Some(text) => load_octals_check(&mut st, text, &mut out),
        None => {
            if !check_filename.is_empty() {
                st.counts.bump("warnings");
                out.push_str(&pyfmt::pyfmt(
                    "Warning (%o %02o %03o): Cannot open octal-comparison file %s or file is corrupted\n",
                    &[
                        pyfmt::FmtArg::I(-1),
                        pyfmt::FmtArg::I(-1),
                        pyfmt::FmtArg::I(-1),
                        pyfmt::FmtArg::st(check_filename.clone()),
                    ],
                ));
                st.check_filename = String::new();
            }
        }
    }

    // ---- pass 0: read lines ----------------------------------------------
    let mut lines: Vec<String> = stdin_data.lines().map(|l| l.to_string()).collect();
    // stock: readlines keeps "\n"; the loop below rstrips and drops blanks.
    let mut n = 0usize;
    while n < lines.len() {
        if lines[n].trim().is_empty() {
            lines.remove(n);
            continue;
        }
        let mut line = expandtabs(&lines[n]).trim_end().to_string();
        if line.starts_with(' ') && line.trim_start().starts_with("FLOW") {
            lines.remove(n);
            continue;
        }
        if line.chars().count() >= 6
            && line.starts_with(' ')
            && !line[1..6].chars().all(|c| c.is_whitespace())
        {
            line = "      ".to_string() + &line[6..];
        }
        lines[n] = line.clone();
        if flags.ptc && line.contains("BCI") && line.contains('^') && line.contains('$') {
            let p = line.find("BCI").unwrap();
            let a = line.find('^').unwrap();
            let b = line.find('$').unwrap();
            if p < a && a < b {
                lines[n] =
                    line[..a].to_string() + &line[a..b].replace(' ', "_") + &line[b..];
            }
        }
        n += 1;
    }

    st.errors.list = vec![Vec::new(); lines.len()];

    // ---- pass 1: macros -----------------------------------------------------
    // stock yaASM.py:1294 defineMacros(lines, macros)
    lex::define_macros(&lines, &mut st.macros, &mut st.errors, &mut st.counts);

    // ---- pass 2: preprocess ----------------------------------------------
    let mut expanded: Vec<Vec<String>> = lines.iter().map(|l| vec![l.clone()]).collect();
    {
        let mut env = PreEnv {
            constants: &mut st.constants,
            macros: &st.macros,
            ptc: flags.ptc,
            allow_unlist: flags.allow_unlist,
            errors: &mut st.errors,
            counts: &mut st.counts,
        };
        preprocessor(&lines, &mut expanded, &mut env);
    }

    // ---- pass 3: discovery -------------------------------------------------
    discover::discover(&mut st, &lines, &expanded);
    discover::discover_tail(&mut st);

    // ---- pass 4: assembly + listing ---------------------------------------
    let lf = emit::lf(flags.ptc);
    // stock 2073-2087: html anchor tables, built between discovery and pass 4
    let ctx = if flags.html { Some(lvdcasm_rs::html::build_ctx(&st)) } else { None };
    emit::assemble(&mut st, &lines, &lf, &mut out, &mut h, ctx.as_ref());

    tables::work_roof_fill(&mut st, &mut out, &mut h);
    tables::missing_octals(&mut st, &mut out, &mut h);
    tables::summary(&st, &mut out, &mut h);

    // ---- tables -------------------------------------------------------------
    let sym1 = tables::symbol_table(&st, &mut out, &mut h, ctx.as_ref());
    let sym2 = tables::literal_table(&st, &mut out, &mut h);
    tables::constant_table(&st, &mut out, &mut h, ctx.as_ref());
    let tsv = tables::octal_listing(&st, &mut out, &mut h);

    std::fs::write("yaASM.sym", sym1 + &sym2).ok();
    std::fs::write("yaASM.tsv", tsv).ok();
    // yaASM.src is written by emit::assemble.

    // ---- H24: footer replay + close (stock 3670-3673) ------------------------
    if flags.html {
        let footer = h.footer.clone();
        h.buf.push_str(&footer);
        std::fs::write("yaASM.html", &h.buf).ok();
    }

    print!("{}", out);
    0
}

fn fmt_i(v: i64) -> lvdcasm_rs::pyfmt::FmtArg { lvdcasm_rs::pyfmt::FmtArg::I(v as i128) }

fn expandtabs(s: &str) -> String {
    // python expandtabs(8)
    let mut out = String::new();
    let mut col = 0usize;
    for c in s.chars() {
        match c {
            '\t' => {
                let n = 8 - (col % 8);
                for _ in 0..n {
                    out.push(' ');
                }
                col += n;
            }
            '\n' => {
                out.push(c);
                col = 0;
            }
            _ => {
                out.push(c);
                col += 1;
            }
        }
    }
    out
}

fn load_octals_check(st: &mut State, text: &str, out: &mut String) {
    let ptc = st.flags.ptc;
    let mut module = -1i64;
    let mut sector = -1i64;
    let mut offset = -1i64;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.is_empty() {
            continue;
        }
        if fields[0] == "SECTOR" {
            module = py_int(fields[1], 8).unwrap_or(99) as i64;
            sector = py_int(fields[2], 8).unwrap_or(99) as i64;
            if module > 7 || sector > 15 {
                // stock raise(...) -> caught below as corrupted-file warning
                out.push_str(&pyfmt::pyfmt(
                    "Warning (%o %02o %03o): Cannot open octal-comparison file %s or file is corrupted\n",
                    &[
                        fmt_i(module),
                        fmt_i(sector),
                        fmt_i(offset),
                        pyfmt::FmtArg::st(st.check_filename.clone()),
                    ],
                ));
                st.counts.bump("warnings");
                st.check_filename = String::new();
                return;
            }
            continue;
        }
        offset = py_int(fields[0], 8).unwrap_or(0) as i64;
        if ptc {
            let r = (|| -> Result<(), ()> {
                if fields.len() != 9 {
                    return Err(());
                }
                for n in 1..9 {
                    let entry = fields[n].trim();
                    if entry.is_empty() {
                        continue;
                    }
                    if entry.chars().count() != 12 || !entry.chars().all(|c| c.is_ascii_digit()) {
                        return Err(());
                    }
                    let value = py_int(entry, 8).ok_or(())? as i64;
                    let valid = value & 0o777;
                    let value = value >> 9;
                    if valid > 3 {
                        return Err(());
                    }
                    if valid != 3 {
                        st.set_octal_check(module, sector, 2, offset, None);
                    } else {
                        st.set_octal_check(module, sector, 2, offset, Some(value as i128));
                    }
                    let syl1 = (value >> 12) & 0o77774;
                    let syl0 = value & 0o37776;
                    let (syl1, syl0) = (
                        if valid & 2 == 0 {
                            if syl1 != 0 {
                                return Err(());
                            }
                            None
                        } else {
                            Some(syl1 as i128)
                        },
                        if valid & 1 == 0 {
                            if syl0 != 0 {
                                return Err(());
                            }
                            None
                        } else {
                            Some(syl0 as i128)
                        },
                    );
                    st.set_octal_check(module, sector, 1, offset, syl1);
                    st.set_octal_check(module, sector, 0, offset, syl0);
                    offset += 1;
                }
                Ok(())
            })();
            if r.is_err() {
                out.push_str(&pyfmt::pyfmt(
                    "Warning (%o %02o %03o): Cannot open octal-comparison file %s or file is corrupted\n",
                    &[
                        fmt_i(module),
                        fmt_i(sector),
                        fmt_i(offset),
                        pyfmt::FmtArg::st(st.check_filename.clone()),
                    ],
                ));
                st.counts.bump("warnings");
                st.check_filename = String::new();
                return;
            }
        } else {
            let mut ptr = 1usize;
            let count = (fields.len() - 1) / 2;
            for _ in 0..count {
                let ok = (|| -> Result<(), ()> {
                    if fields[ptr].chars().count() != 11 {
                        return Err(());
                    } else if fields[ptr].trim().is_empty() && fields[ptr + 1].trim().is_empty() {
                        // unused word
                    } else if fields[ptr + 1] == "D"
                        && fields[ptr].starts_with(' ')
                        && fields[ptr].ends_with(' ')
                        && !fields[ptr][1..fields[ptr].chars().count() - 2].is_empty()
                        && fields[ptr][1..fields[ptr].chars().count() - 2].chars().all(|c| c.is_ascii_digit())
                    {
                        let value = py_int(fields[ptr].trim(), 8).ok_or(())?;
                        st.set_octal_check(module, sector, 2, offset, Some(value));
                    } else if fields[ptr + 1] == "D"
                        && (&fields[ptr][..5] == "     "
                            || fields[ptr][..5].chars().all(|c| c.is_ascii_digit()))
                        && fields[ptr].chars().nth(5) == Some(' ')
                        && (fields[ptr].chars().skip(6).collect::<String>() == "     "
                            || fields[ptr]
                                .chars()
                                .skip(6)
                                .all(|c| c.is_ascii_digit()))
                    {
                        let syl1: String = fields[ptr].chars().take(5).collect();
                        let syl0: String = fields[ptr].chars().skip(6).collect();
                        if !syl1.trim().is_empty() {
                            let value = py_int(syl1.trim(), 8).ok_or(())?;
                            st.set_octal_check(module, sector, 1, offset, Some(value));
                        }
                        if !syl0.trim().is_empty() {
                            let value = py_int(syl0.trim(), 8).ok_or(())?;
                            st.set_octal_check(module, sector, 0, offset, Some(value));
                        }
                    } else {
                        return Err(());
                    }
                    Ok(())
                })();
                if ok.is_err() {
                    out.push_str(&pyfmt::pyfmt(
                        "Warning (%o %02o %03o): Cannot open octal-comparison file %s or file is corrupted\n",
                        &[
                            fmt_i(module),
                            fmt_i(sector),
                            fmt_i(offset),
                            pyfmt::FmtArg::st(st.check_filename.clone()),
                        ],
                    ));
                    st.counts.bump("warnings");
                    st.check_filename = String::new();
                    return;
                }
                ptr += 2;
                offset += 1;
            }
        }
    }
    st.check_the_octals = true;
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    use std::io::Read;
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).ok();
    std::process::exit(run(&args, &input));
}

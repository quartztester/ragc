//! yayul-rs CLI: port of yaYUL.c main() — argument parsing, banner, usage,
//! progress lines, diagnostics, summary, bugger-word report, exit codes.
//!
//! Behaviour source: /home/erik/workspace/agc-tools-virtualagc/yaYUL/yaYUL.c
//! (pinned oracle, read-only). Output formats are copied from the stock
//! binary's captured stdout (src/usage.txt is the verbatim `--help` output).
//!
//! Known deliberate gaps (see yayul-rs/NOTES.md): per-source-line listing
//! echo, stdout symbol-table dump, `.symtab` file, `--html`, `--format` /
//! `--to-yul` bodies, `--block1` assembly, multiply-defined symbol
//! counting (prints 0). Flag *parsing* matches stock for every switch.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;
use yayul_rs::{assemble_with, BuggerEvent, EmitOpts};

fn usage_text(max_passes: usize) -> String {
    let base = include_str!("usage.txt");
    base.replace(
        "makes at most\n                 10 passes",
        &format!("makes at most\n                 {} passes", max_passes),
    )
}

/// C `sscanf(s, "--flag=%d", &j) == 1`: exact prefix, then an optional
/// sign/spaces + digits parse; trailing junk after the int is accepted.
fn sscanf_int(arg: &str, prefix: &str) -> Option<i32> {
    let rest = arg.strip_prefix(prefix)?;
    let b = rest.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    let neg = if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        let n = b[i] == b'-';
        i += 1;
        n
    } else {
        false
    };
    let start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return None;
    }
    rest[start..i].parse::<i32>().ok().map(|v| if neg { -v } else { v })
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut help = false;
    let mut max_passes: usize = 10;
    let mut force = false;
    let mut pos_checksums = false;
    let mut no_checksums = false;
    let mut parity = false;
    let mut hardware = false;
    let mut block1 = false;
    let mut blk2 = false;
    let mut format_only = false;
    let mut to_yul = false;
    let mut syntax_only = false;
    // Accepted-but-inert here (semantics unported or global-only):
    let mut _ignored = 0usize;
    let mut input: Option<String> = None;
    let mut bin_created: Option<String> = None;

    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        i += 1;
        if a == "--help" || a == "/?" {
            help = true;
            break;
        } else if a == "--reconstruction"
            || a == "--unpound-page"
            || a == "--g"
            || a == "--yul"
            || a == "--trace"
            || a == "--early-sbank"
            || a == "--raytheon"
            || a == "--ascii"
            || a == "--simulation"
        {
            _ignored += 1;
        } else if sscanf_int(a, "--debug=").is_some() {
            _ignored += 1;
        } else if let Some(n) = sscanf_int(a, "--max-passes=") {
            max_passes = if n < 1 { 1 } else { n as usize };
        } else if a == "--pos-checksums" {
            pos_checksums = true;
        } else if a == "--force" {
            force = true;
        } else if a == "--html" {
            _ignored += 1;
        } else if a == "--block1" {
            block1 = true;
        } else if a == "--blk2" {
            blk2 = true;
            pos_checksums = true;
        } else if a == "--no-checksums" {
            no_checksums = true;
        } else if a == "--hardware" {
            hardware = true;
        } else if a == "--parity" {
            parity = true;
        } else if a == "--format" {
            format_only = true;
        } else if a == "--ebcdic" || a == "--honeywell" {
            _ignored += 1;
        } else if a == "--syntax" {
            syntax_only = true;
            max_passes = 3;
        } else if a.starts_with("--to-yul=") {
            // C: sscanf(arg, "--to-yul=%d,%[^\n]", &j, s) == 2
            let rest = &a["--to-yul=".len()..];
            let b = rest.as_bytes();
            let mut k = 0;
            while k < b.len() && b[k].is_ascii_digit() {
                k += 1;
            }
            if k > 0 && k + 1 < b.len() && b[k] == b',' {
                to_yul = true;
            } else {
                print!("Unknown switch \"{}\".\n", a);
                return usage_exit(force, bin_created.take(), max_passes);
            }
        } else if a.starts_with('-') || a.starts_with('/') {
            print!("Unknown switch \"{}\".\n", a);
            return usage_exit(force, bin_created.take(), max_passes);
        } else if input.is_none() {
            input = Some(a.clone());
            let out_name = format!("{}.bin", a);
            if File_open(a).is_err() {
                println!("Input file does not exist.");
                return ExitCode::from(1);
            }
            match fs::File::create(&out_name) {
                Ok(_) => bin_created = Some(out_name),
                Err(_) => {
                    println!("Cannot create output file.");
                    return ExitCode::from(1);
                }
            }
        } else {
            println!("Two input files defined.");
            return usage_exit(force, bin_created.take(), max_passes);
        }
    }
    let _ = _ignored;
    let _ = block1;

    if help {
        return usage_exit(force, bin_created.take(), max_passes);
    }

    // C: --format / --to-yul run Pass(0) and return 0 before the banner.
    // Stubbed here (body unported); exit code + no-banner match stock.
    if format_only || to_yul {
        return ExitCode::from(0);
    }

    let target = if block1 {
        "BLK1"
    } else if blk2 {
        "BLK2"
    } else {
        "AGC4"
    };
    print!(
        "Apollo Guidance Computer (AGC) assembler, version , built Dec  8 2026, target {}\n\
(c)2026 Ronald S. Burkey\n\
Refer to https://www.ibiblio.org/apollo/index.html for more information.\n",
        target
    );

    let input = match &input {
        Some(f) => f.clone(),
        None => return usage_exit(force, bin_created.take(), max_passes),
    };

    let emit = EmitOpts {
        no_checksums,
        pos_checksums,
        blk2,
        hardware,
    };
    let res = match assemble_with(Path::new(&input), max_passes, &emit, &mut |s| {
        print!("{}", s);
        let _ = std::io::stdout().flush();
    }) {
        Ok(r) => r,
        Err(e) => {
            // Pass.c include-failure lines (stock prints + stderr-mirrors).
            println!("{}", e);
            eprintln!("{}", e);
            if let Some(b) = bin_created.take() {
                if !force {
                    let _ = fs::remove_file(b);
                }
            }
            return ExitCode::from(1);
        }
    };

    // Pass.c write-pass stdout stream, in source order: diagnostics plus
    // Pass.c:1619 include-EOF echoes. Fatal on stdout+stderr, warning with
    // bare-message form on stdout and file:line form on stderr.
    for ev in &res.stdout_events {
        match ev {
            yayul_rs::StdoutEvent::Line(t) => println!("{t}"),
            yayul_rs::StdoutEvent::Diag(d) => {
                if d.fatal {
                    println!("{}:{}: Fatal Error: {}", d.file, d.line, d.msg);
                    eprintln!("{}:{}: Fatal Error: {}", d.file, d.line, d.msg);
                } else {
                    println!("Warning: {}:", d.msg);
                    eprintln!("{}:{}: Warning: {}", d.file, d.line, d.msg);
                }
            }
        }
    }
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();

    if syntax_only {
        // C lines 458-463: no usage table, no object output.
        println!("Fatal errors:  {}", res.fatals);
        println!("Warnings:  {}", res.warnings);
        return ExitCode::from((res.fatals & 0xff) as u8);
    }

    let bank_full = res
        .bugger_events
        .iter()
        .filter(|e| matches!(e, BuggerEvent::BankFull { .. }))
        .count() as u32;
    // res.fatals already includes bank-full counts (finish()); stock adds
    // them only during the output phase, after the first summary line.
    let fatals_pre = res.fatals - bank_full;

    print!("\n\n");
    println!("Usage Table for Fixed-Memory Banks");
    println!("----------------------------------");
    for (i, u) in res.used.iter().enumerate() {
        println!("Bank {:02o}:  {:04o}/2000 words used.", i, u);
    }
    print!("\n\n");
    println!("\nUnresolved symbols:  {}", res.unresolved);
    println!("Fatal errors:  {}", fatals_pre);
    println!("Warnings:  {}", res.warnings);
    println!("Multiply-defined symbols:  0");

    // yaYUL.c output block (bugger words + object file).
    let rc = if fatals_pre == 0 || force {
        println!();
        for ev in &res.bugger_events {
            match ev {
                BuggerEvent::Written { bugger, bank, addr } => {
                    println!("Bugger word {:05o} at {:02o},{:04o}.", bugger, bank, addr);
                }
                BuggerEvent::BankFull { bank, addr } => {
                    print!(
                        "Fatal error: bank {:02o} is full; cannot insert automatic bugger-word infrastructure\n\
             at offset {:04o} without overwriting user data.\n",
                        bank, addr
                    );
                    print!(
                        "             Either free at least one word in the bank, or assemble with --no-checksums\n\
             to disable bugger-word emission entirely.\n"
                    );
                    eprintln!(
                        "Fatal: bank {:02o} full at offset {:04o}; bugger word would overwrite user data.",
                        bank, addr
                    );
                }
            }
        }
        if res.fatals > 0 {
            println!("Fatal errors (final):  {}", res.fatals);
        }
        let out_name = format!("{}.bin", input);
        let _ = fs::write(&out_name, res.bin_image_opts(parity, hardware));
        res.fatals
    } else {
        if let Some(b) = bin_created.take() {
            let _ = fs::remove_file(b);
        }
        fatals_pre
    };
    ExitCode::from((rc & 0xff) as u8)
}

fn File_open(p: &str) -> std::io::Result<fs::File> {
    fs::File::open(p)
}

fn usage_exit(force: bool, bin_created: Option<String>, max_passes: usize) -> ExitCode {
    let _ = std::io::stdout().flush();
    print!("{}", usage_text(max_passes));
    let _ = std::io::stdout().flush();
    // C: if ((RetVal || Fatals) && !Force) remove(OutputFilename);
    if let Some(b) = bin_created {
        if !force {
            let _ = fs::remove_file(b);
        }
    }
    ExitCode::from(1)
}

//! Port of main()'s dispatch tree and the pre-execution half of
//! run_single()/run_linked()/run_linked_container()/write_container().
//! Everything up to (not including) interp_run()/debug_run() is ported
//! here; what remains is handed to H3 as an opaque `Plan`. The debugger
//! REPL behind --debug is document-skipped per the recon (jWiz
//! precedent): --debug is parsed/validated, its srcmap companion is
//! loaded exactly as stock does, and the debug_run() handoff is Plan.

use crate::args::{parse, Args};
use crate::companion::{self, UnitMode};
use crate::listfile::read_list_file;
use crate::unit::{self, Unit};
use std::io::Write;
use yashuttle_halmat_loader::container::{self, ContainerUnit};
use yashuttle_halmat_loader::disasm::halmat_disasm_program;
use yashuttle_halmat_loader::halmat::HalmatProgram;
use yashuttle_halmat_loader::literal::HalmatLiteralTable;
use yashuttle_halmat_loader::loader::halmat_load;
use yashuttle_halmat_loader::srcmap;
use yashuttle_halmat_loader::symtab::Symtab;

/// Everything an executor (H3) needs after the CLI has resolved every
/// file, plus the fully-parsed option surface.
pub struct Plan {
    pub args: Args,
    pub mode: UnitMode,
    pub program: Option<HalmatProgram>,
    pub literals: Option<HalmatLiteralTable>,
    pub symtab: Option<Symtab>,
    /// run_single: pass1.rpt source map, loaded only under --debug
    pub srcmap_loaded: bool,
    /// @list / linked-archive: every loaded unit + resolved primary idx
    pub units: Option<Vec<Unit>>,
    pub primary: Option<usize>,
    pub container_run: bool,
}

/// Outcome of a CLI invocation: an exit code already fully reported on
/// out/err, or a Plan for the executor tier.
pub enum Outcome {
    Exit(i32),
    Execute(Plan),
}

/// Stock main() for argv (argv[0] included), isatty(1) pre-queried by
/// the caller. Mirrors main()'s exact branch order after parsing.
pub fn run(
    argv: &[String],
    is_stdout_tty: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let a = match parse(argv, is_stdout_tty, err) {
        Ok(a) => a,
        Err(rc) => return Outcome::Exit(rc),
    };
    let mode = if a.use_py {
        UnitMode::Py
    } else if a.use_opt {
        UnitMode::Opt
    } else {
        UnitMode::Halmat
    };

    if let Some(link_out) = &a.link_only_opt {
        if !a.path.starts_with('@') {
            let _ = writeln!(err, "{}: --link-only requires an @list argument", a.prog);
            return Outcome::Exit(1);
        }
        if a.disasm || a.debug_mode {
            let _ = writeln!(
                err,
                "{}: --link-only is mutually exclusive with --disasm/--debug",
                a.prog
            );
            return Outcome::Exit(1);
        }
        let dirs = match read_list_file(&a.path[1..], crate::args::MAX_UNITS) {
            Some(d) if !d.is_empty() => d,
            Some(_) => {
                let _ = writeln!(err, "{}: '{}' lists no directories", a.prog, &a.path[1..]);
                return Outcome::Exit(1);
            }
            None => {
                let _ = writeln!(err, "{}: cannot read list file '{}'", a.prog, &a.path[1..]);
                return Outcome::Exit(1);
            }
        };
        let rc = write_container(&dirs, mode, a.entry_opt.as_deref(), link_out, out, err);
        return Outcome::Exit(rc);
    }

    if !a.path.starts_with('@') && container::halmat_container_sniff(&a.path) {
        if a.use_opt
            || a.use_py
            || a.entry_opt.is_some()
            || a.litfile_opt.is_some()
            || a.memory_opt.is_some()
        {
            let _ = writeln!(
                err,
                "{}: --opt/--py/--entry/--litfile/--memory have no effect on a linked-archive file (these were fixed when it was built with --link-only)",
                a.prog
            );
            return Outcome::Exit(1);
        }
        let c = match container::halmat_container_read(&a.path) {
            Ok(c) => c,
            Err(e) => {
                let _ = writeln!(err, "{}: {e}", a.prog);
                return Outcome::Exit(1);
            }
        };
        // units from the container's in-memory bytes (run_linked_container)
        if c.units.len() > crate::args::MAX_UNITS {
            let _ = writeln!(
                err,
                "yaHALMAT2: too many units in linked-archive container (max {})",
                crate::args::MAX_UNITS
            );
            return Outcome::Exit(1);
        }
        let mut units: Vec<Unit> = Vec::new();
        for cu in &c.units {
            let prog = match yashuttle_halmat_loader::loader::halmat_load_from_buffer(&cu.halmat_bytes) {
                Ok(p) => p,
                Err(e) => {
                    let _ = writeln!(err, "yaHALMAT2: {}: {}", cu.label, errbuf512(&e));
                    return Outcome::Exit(1);
                }
            };
            let literals = match cu.have_lit.then(|| {
                yashuttle_halmat_loader::literal::halmat_literal_load_from_buffer(
                    &cu.litfile_bytes,
                    &cu.string_blob,
                )
                .map_err(|e| e)
            }) {
                Some(Ok(l)) => Some(l),
                Some(Err(e)) => {
                    let _ = writeln!(err, "yaHALMAT2: {}: {}", cu.label, errbuf512(&e));
                    return Outcome::Exit(1);
                }
                None => None,
            };
            let symtab = match cu.have_sym.then(|| {
                yashuttle_halmat_loader::symtab::halmat_symtab_load_from_buffer(&cu.symtab_bytes)
            }) {
                Some(t) => Some(t),
                None => None,
            };
            units.push(Unit { dir: cu.label.clone(), prog, literals, symtab });
        }
        if a.disasm {
            let rc = disasm_units(&units, out);
            return Outcome::Exit(rc);
        }
        return Outcome::Execute(Plan {
            args: a,
            mode,
            program: None,
            literals: None,
            symtab: None,
            srcmap_loaded: false,
            units: Some(units),
            primary: Some(c.primary_idx as usize),
            container_run: true,
        });
    }

    if a.path.starts_with('@') {
        let dirs = match read_list_file(&a.path[1..], crate::args::MAX_UNITS) {
            Some(d) if !d.is_empty() => d,
            Some(_) => {
                let _ = writeln!(err, "{}: '{}' lists no directories", a.prog, &a.path[1..]);
                return Outcome::Exit(1);
            }
            None => {
                let _ = writeln!(err, "{}: cannot read list file '{}'", a.prog, &a.path[1..]);
                return Outcome::Exit(1);
            }
        };
        // run_linked: load every unit, resolve the primary, then
        // disasm-and-exit or Plan for the wiring+run.
        let mut units: Vec<Unit> = Vec::new();
        for d in &dirs {
            match unit::load_unit(d, mode) {
                Ok(u) => units.push(u),
                Err(e) => {
                    let _ = writeln!(err, "yaHALMAT2: {d}: {}", errbuf512(&e));
                    return Outcome::Exit(1);
                }
            }
        }
        let primary = match unit::find_primary_unit(&units, a.entry_opt.as_deref()) {
            Ok(p) => p,
            Err(e) => {
                let _ = writeln!(err, "yaHALMAT2: {}", errbuf512(&e));
                return Outcome::Exit(1);
            }
        };
        if a.disasm {
            let rc = disasm_units(&units, out);
            return Outcome::Exit(rc);
        }
        return Outcome::Execute(Plan {
            args: a,
            mode,
            program: None,
            literals: None,
            symtab: None,
            srcmap_loaded: false,
            units: Some(units),
            primary: Some(primary),
            container_run: false,
        });
    }

    run_single(a, mode, out, err)
}

/// Stock's errbuf[512] snprintf clamp: loader messages print at most
/// 511 bytes (this is observable on long @list paths — the golden pins
/// it). shortcut: stock emits raw split bytes; we stop at a UTF-8
/// boundary — identical for ASCII paths, upgrade if a non-ASCII path
/// fixture lands.
fn errbuf512(s: &str) -> String {
    if s.len() <= 511 {
        return s.to_string();
    }
    let mut n = 511;
    while n > 0 && !s.is_char_boundary(n) {
        n -= 1;
    }
    s[..n].to_string()
}

fn disasm_units(units: &[Unit], out: &mut dyn Write) -> i32 {
    for u in units {
        let _ = writeln!(out, "=== {} ===", u.dir);
        let mut s = String::new();
        halmat_disasm_program(&u.prog, &mut s);
        let _ = out.write_all(s.as_bytes());
    }
    0
}

/// Stock run_single(): load, disasm-and-exit, companion auto-discovery,
/// literal + symtab (+ --debug srcmap) loading, device/raf open +
/// error paths; then Plan for interp_init/interp_run.
fn run_single(mut a: Args, mode: UnitMode, out: &mut dyn Write, err: &mut dyn Write) -> Outcome {
    let path = a.path.clone();
    let prog = match halmat_load(&path) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(err, "yaHALMAT2: {}", errbuf512(&e));
            return Outcome::Exit(1);
        }
    };
    if a.disasm {
        let mut s = String::new();
        halmat_disasm_program(&prog, &mut s);
        let _ = out.write_all(s.as_bytes());
        return Outcome::Exit(0);
    }

    let lit_path = a.litfile_opt.clone().or_else(|| {
        companion::find_companion(&path, companion::lit_candidates(mode), 1024)
    });
    let mem_path = a.memory_opt.clone().or_else(|| {
        companion::find_companion(&path, companion::mem_candidates(mode), 1024)
    });

    let mut literals = None;
    if let Some(lp) = &lit_path {
        match yashuttle_halmat_loader::literal::halmat_literal_load(lp, mem_path.as_deref()) {
            Ok(t) => literals = Some(t),
            Err(e) => {
                let _ = writeln!(err, "yaHALMAT2: {}", errbuf512(&e));
                return Outcome::Exit(1);
            }
        }
    }

    // Optional COMMON*.out symbol table, silently degrading (loaded
    // unconditionally in stock — MATRIX/VECTOR dim lookups need it).
    let mut symtab = None;
    if mode != UnitMode::Py {
        let cands: &[&str] =
            if mode == UnitMode::Opt { &["COMMON3.out"] } else { &["COMMON0.out"] };
        if let Some(sp) = companion::find_companion(&path, cands, 1024) {
            symtab = yashuttle_halmat_loader::symtab::halmat_symtab_load(&sp).ok();
        }
    }

    // pass1.rpt source map: only relevant under --debug in stock.
    let mut srcmap_loaded = false;
    if a.debug_mode {
        if let Some(sb) = companion::find_companion(&path, &["pass1.rpt"], 1024) {
            srcmap_loaded = srcmap::halmat_srcmap_load(&sb).is_ok();
        }
    }

    // apply_device_maps / apply_raf_maps: open failures error out here,
    // before any execution. Files stay open in the Plan for the executor.
    let mut opened: Vec<std::fs::File> = Vec::new();
    for m in &a.maps {
        let f = open_map_path(&m.path, m.is_output);
        match f {
            Some(f) => opened.push(f),
            None => {
                let _ = writeln!(err, "yaHALMAT2: cannot open '{}' for device {}", m.path, m.device);
                return Outcome::Exit(1);
            }
        }
    }
    let mut opened_raf: Vec<std::fs::File> = Vec::new();
    for r in &a.raf_maps {
        let f = open_raf_path(&r.path);
        match f {
            Some(f) => opened_raf.push(f),
            None => {
                let _ = writeln!(err, "yaHALMAT2: cannot open '{}' for --raf channel {}", r.path, r.channel);
                return Outcome::Exit(1);
            }
        }
    }
    let _ = opened;
    let _ = opened_raf;

    // stock hands off to debug_run()/interp_run() — executor tier.
    a.path = path;
    Outcome::Execute(Plan {
        args: a,
        mode,
        program: Some(prog),
        literals,
        symtab,
        srcmap_loaded,
        units: None,
        primary: None,
        container_run: false,
    })
}

fn open_map_path(path: &str, is_output: bool) -> Option<std::fs::File> {
    if is_output {
        std::fs::File::create(path).ok() // stock "w"
    } else {
        std::fs::File::open(path).ok() // stock "r"
    }
}

/// stock "r+b", falling back to create-and-open "w+b".
fn open_raf_path(path: &str) -> Option<std::fs::File> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .ok()
        .or_else(|| {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .open(path)
                .ok()
        })
}

/// Stock write_container(): load every @list unit the ordinary way to
/// resolve the primary/companions, re-read the raw original bytes, and
/// hand the verbatim blobs to the container writer.
fn write_container(
    dirs: &[String],
    mode: UnitMode,
    entry_dir: Option<&str>,
    out_path: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut units: Vec<Unit> = Vec::new();
    for d in dirs {
        match unit::load_unit(d, mode) {
            Ok(u) => units.push(u),
            Err(e) => {
                let _ = writeln!(err, "yaHALMAT2: {d}: {}", errbuf512(&e));
                return 1;
            }
        }
    }
    let primary = match unit::find_primary_unit(&units, entry_dir) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(err, "yaHALMAT2: {}", errbuf512(&e));
            return 1;
        }
    };

    let halmat_name = companion::halmat_name(mode);
    let mut ok = true;
    // raw re-reads, kept as owned buffers; indexed per unit
    let mut halmat_bytes: Vec<Vec<u8>> = Vec::new();
    let mut litfile_bytes: Vec<Vec<u8>> = Vec::new();
    let mut symtab_bytes: Vec<Vec<u8>> = Vec::new();

    for (i, d) in dirs.iter().enumerate() {
        let halmat_path = format!("{d}/{halmat_name}");
        match std::fs::read(&halmat_path) {
            Ok(b) => halmat_bytes.push(b),
            Err(_) => {
                let _ = writeln!(err, "yaHALMAT2: cannot read '{halmat_path}' for --link-only");
                ok = false;
                break;
            }
        }
        if units[i].literals.is_some() {
            let lp = companion::find_companion(&halmat_path, companion::lit_candidates(mode), 1024);
            let lp = match lp {
                Some(p) => p,
                None => {
                    let _ = writeln!(
                        err,
                        "yaHALMAT2: {d}: literal table loaded but its file vanished before --link-only could re-read it raw"
                    );
                    ok = false;
                    break;
                }
            };
            match std::fs::read(&lp) {
                Ok(b) => litfile_bytes.push(b),
                Err(_) => {
                    let _ = writeln!(err, "yaHALMAT2: cannot read '{lp}' for --link-only");
                    ok = false;
                    break;
                }
            }
        } else {
            litfile_bytes.push(Vec::new());
        }
        if units[i].symtab.is_some() {
            if let Some(sym_name) = companion::sym_name(mode) {
                let sym_path = format!("{d}/{sym_name}");
                match std::fs::read(&sym_path) {
                    Ok(b) => symtab_bytes.push(b),
                    Err(_) => {
                        let _ = writeln!(err, "yaHALMAT2: cannot read '{sym_path}' for --link-only");
                        ok = false;
                        break;
                    }
                }
            } else {
                symtab_bytes.push(Vec::new());
            }
        } else {
            symtab_bytes.push(Vec::new());
        }
    }

    if !ok {
        return 1;
    }

    let cunits: Vec<ContainerUnit> = dirs
        .iter()
        .enumerate()
        .map(|(i, d)| ContainerUnit {
            label: d,
            halmat_bytes: &halmat_bytes[i],
            have_lit: units[i].literals.is_some(),
            litfile_bytes: &litfile_bytes[i],
            literals: units[i].literals.as_ref(),
            have_sym: units[i].symtab.is_some(),
            symtab_bytes: &symtab_bytes[i],
        })
        .collect();

    match container::halmat_container_write(out_path, &cunits, primary as i32) {
        Ok(()) => {
            let _ = writeln!(
                out,
                "yaHALMAT2: wrote linked-archive container '{out_path}' ({} unit{}, primary '{}')",
                dirs.len(),
                if dirs.len() == 1 { "" } else { "s" },
                units[primary].dir
            );
            0
        }
        Err(e) => {
            let _ = writeln!(err, "yaHALMAT2: {}", errbuf512(&e));
            1
        }
    }
}

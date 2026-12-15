#!/usr/bin/env python3
"""Poison matrix for yaasm-rs (#48 row F, batch sw-152, fleet v3).

Whole-table anchor pre-flight: every mutation pattern must occur EXACTLY
ONCE in the source before anything runs. Then, sequentially, each mutant
gets a fresh mkdtemp under SCRATCH_ROOT containing a throwaway copy of
the crate; the copy gets `[workspace]` appended to its Cargo.toml (the
committed crate deliberately has no [workspace] stanza and is not in the
root workspace members — throwaway-copy trick), the mutation is applied
to the copy (real tree never touched), and `cargo test -j2 --offline`
runs there with its OWN CARGO_TARGET_DIR, in its own process session;
a wall-timeout SIGKILLs the whole process group (killpg) and counts as
KILLED. Exit non-zero iff any mutant SURVIVED (killed-or-swept-proof
gate: survivors need a written equivalence proof in NOTES.md, none here).

Usage:  python3 oracle/poison.py [--smoke NAME] [logfile]
"""
import os, shutil, signal, subprocess, sys, tempfile

CRATE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(CRATE, "src")
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
LOG = os.path.join(CRATE, "logs", "sw152_poison_yaasm.log")
TIMEOUT_S = 420

A = "asm.rs"

# (name, file, old, new) — one semantic flip each; every one must turn
# at least one cargo test (deck + invocation goldens, unit tests) red.
MUTATIONS = [
    ("nl_not_crlf", A, 'const NL: &[u8] = b"\\r\\n";', 'const NL: &[u8] = b"\\n";'),
    ("const_mask_26bit", A, "ov &= 0x3FF_FFFF; // stock 26-bit mask", "ov &= 0x1FF_FFFF;"),
    ("opcode_shift9_to8", A, "ov |= pto.opcode << 9;", "ov |= pto.opcode << 8;"),
    ("hopconst_page_shift", A, "v |= ((a.page as u32) & 0x0F) << 9;", "v |= ((a.page as u32) & 0x0F) << 8;"),
    ("hopconst_syl_bit", A, "v |= ((a.syllable as u32) & 3) << 14;", "v |= ((a.syllable as u32) & 3) << 15;"),
    ("hopconst_half_bit", A, "v |= 0o400000;", "v |= 0o200000;"),
    ("write_binary_syl_shift", A, "value >> (13 * i)", "value >> (12 * i)"),
    ("write_binary_mask", A, "(0x1FFF & (value", "(0x0FFF & (value"),
    ("illegal_value", A, "const ILLEGAL_VALUE: u16 = 0xFFFF;", "const ILLEGAL_VALUE: u16 = 0xFFFE;"),
    ("nop_operand_off_by_one", A, "OperandType::Nop => ov = self.ip.word as i32 + 1,", "OperandType::Nop => ov = self.ip.word as i32,"),
    ("shr_default", A, 'self.err_line(b"SHR operand must be 1 or 2.");\n                                ov = 0o21;', 'self.err_line(b"SHR operand must be 1 or 2.");\n                                ov = 0o20;'),
    ("shl_default", A, 'self.err_line(b"SHL operand must be 1 or 2.");\n                                ov = 0o30;', 'self.err_line(b"SHL operand must be 1 or 2.");\n                                ov = 0o21;'),
    ("cyx_third_digit_4", A, "(f.len() == 3 && f[2] != b'0' && f[2] != b'4')", "(f.len() == 3 && f[2] != b'0')"),
    ("yx_len_check", A, "let ok = f.len() == 2", "let ok = f.len() == 3"),
    ("yx_default_operand", A, 'self.fields[cf] = b"00".to_vec();', 'self.fields[cf] = b"11".to_vec();'),
    ("cyx_no_error_value", A, 'self.err_line(b"Not a legal operand.");', 'let _ = 0;'),
    ("data_syllable1_check", A, "if s == 1 {", "if s == 2 {"),
    ("hwm_follows_syllable", A, "self.hwm = s != 0;", "self.hwm = s == 1;"),
    ("residual_sector", A, "const RESIDUAL_SECTOR: i16 = 0o17;", "const RESIDUAL_SECTOR: i16 = 0o7;"),
    ("operand_residual_bit", A, "v |= 0o400; // residual sector bit", "v |= 0o200; // residual sector bit"),
    ("page_check_gone", A, "} else if r.addr.page != addr.page {", "} else if false {"),
    ("wrong_type_check_flipped", A, "&& r.symtype != SymType::Constant)", "&& r.symtype == SymType::Code)"),
    ("syl2_access_check", A, "if r.addr.syllable != 0 {", "if r.addr.syllable != 1 {"),
    ("hwm_error_gone", A, 'self.err_line(b"Half-word mode not implemented yet.");', "let _ = 0;"),
    ("dec_range_threshold", A, "if ov >= (2 << shift) || ov < -(2 << shift) {", "if ov >= (4 << shift) || ov < -(4 << shift) {"),
    ("dec_range_zeroes_value", A, 'self.fields[cf] = b"0".to_vec();\n                                // stock deliberately keeps ov', 'self.fields[cf] = b"0".to_vec();\n                                ov = 0;'),
    ("oct_range_threshold", A, "if ov >= (2 << 26) {", "if ov >= (2 << 25) {"),
    ("lround_ties_even", A, "let r = if t - f >= 0.5 { f + 1.0 } else { f };", "let r = if t - f > 0.5 { f + 1.0 } else { f };"),
    ("dup_lines_swapped", A, "a.symbols[k - 1].line, a.symbols[k].line", "a.symbols[k].line, a.symbols[k - 1].line"),
    ("syn_ref_gone", A, "s.reftype = SymType::Syn;", "s.reftype = SymType::None;"),
    ("equ_ref_gone", A, "s.reftype = SymType::Equ;", "s.reftype = SymType::None;"),
    ("hopc_ref_gone", A, "s.reftype = SymType::Hopc;", "s.reftype = SymType::None;"),
    ("addr_sort_reftype_gone", A, ".then(x.reftype.cmp(&y.reftype))", ".then(std::cmp::Ordering::Equal)"),
    ("obcenter_name", A, 'sym.name == b"OBCENTRY"', 'sym.name == b"OBCCENTR"'),
    ("hopreg_syl_shift", A, "(((e.syllable as u32) & 3) << 14)", "(((e.syllable as u32) & 3) << 13)"),
    ("octlist_pad_width", A, "a.pf(&oct(v as u32, 5));", "a.pf(&oct(v as u32, 4));"),
    ("uninit_block_repeat", A, "} else if jstate != 0 {", "} else if false {"),
    ("octlist_words8", A, "if w & 3 == 0 {", "if w & 7 == 0 {"),
    ("fgets_one_less", A, "while n < LINESIZE - 1 {", "while n < LINESIZE - 2 {"),
    ("comment_char_semicolon", A, "buf.iter().position(|&c| c == b'#')", "buf.iter().position(|&c| c == b';')"),
    ("include_alias_offset", A, "self.input = InputRef::FieldAlias(1); // Input = &Fields[0][1]", "self.input = InputRef::FieldAlias(0);"),
    ("garbage_gate_offbyone", A, "if cf + 1 < self.num_fields {", "if cf + 2 < self.num_fields {"),
    ("tape_endian_be", A, "b.extend_from_slice(&a.binary[m][p][s2][w].to_le_bytes());", "b.extend_from_slice(&a.binary[m][p][s2][w].to_be_bytes());"),
    ("op_oct_const_off", A, "const OP_OCT: usize = 20;", "const OP_OCT: usize = 19;"),
    ("var_alloc_past_page_gone", A, 'self.err_line(b"Variable allocation past end of page.");', "let _ = 0;"),
    ("hop_lhs_create_untrunc", A, "create.extend_from_slice(&key[..key.len().min(MAX_SYMSIZE)]);", "create.extend_from_slice(&operand);"),
    ("equ_hopc_no_word_advance", A, "if op == OP_EQU || op == OP_HOPC {", "if op == OP_SYN {"),
    ("hop_lhs_opcode_gate", A, "(pto.opcode == 0 || pto.opcode == 6 || pto.opcode == 0o14)", "(pto.opcode == 0 || pto.opcode == 6)"),
    ("hopauto_sector017_scan", A, "if s.addr.page == 0o17 && s.addr.syllable == 0", "if s.addr.page == 0o17 && s.addr.syllable == 1"),
]


def preflight():
    bad = []
    for name, f, old, new in MUTATIONS:
        with open(os.path.join(SRC, f)) as fh:
            c = fh.read().count(old)
        if c != 1:
            bad.append(f"{name}: anchor found {c}x in {f}")
    if bad:
        for b in bad:
            print("PREFLIGHT FAIL:", b)
        sys.exit(2)
    print(f"preflight: {len(MUTATIONS)} anchors unique")


def run_tests(work):
    env = dict(os.environ,
               CARGO_TARGET_DIR=os.path.join(work, "target"),
               RUST_TEST_THREADS="1",
               SCRATCH_ROOT=SCRATCH)
    p = subprocess.Popen(
        ["cargo", "test", "-j2", "--offline", "--quiet"],
        cwd=os.path.join(work, "crate"), env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True,
    )
    try:
        return p.wait(timeout=TIMEOUT_S)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)  # hang == killed
        p.wait()
        return "TIMEOUT(killpg)"


def run_mutant(name, f, old, new, log):
    work = tempfile.mkdtemp(prefix=f"yaasm-poison.{name}.", dir=SCRATCH)
    crate = os.path.join(work, "crate")
    try:
        shutil.copytree(
            CRATE, crate,
            ignore=shutil.ignore_patterns("target", "logs", ".git",
                                          "yaasm-probe"),
        )
        # throwaway-copy trick: the committed Cargo.toml has no
        # [workspace] stanza (root workspace untouched per batch rules)
        with open(os.path.join(crate, "Cargo.toml"), "a") as fh:
            fh.write("\n[workspace]\n")
        path = os.path.join(crate, "src", f)
        s = open(path).read()
        assert s.count(old) == 1
        open(path, "w").write(s.replace(old, new, 1))
        rc = run_tests(work)
        status = "KILLED" if rc != 0 else "SURVIVED"
        line = f"[{name}] rc={rc} {status}"
        log.write(line + "\n"); log.flush()
        print(line, flush=True)
        return rc != 0
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main():
    smoke = None
    if len(sys.argv) > 1 and sys.argv[1] == "--smoke":
        smoke = sys.argv[2]
        sys.argv = sys.argv[:1] + sys.argv[3:]
    logpath = sys.argv[1] if len(sys.argv) > 1 else LOG
    os.makedirs(os.path.dirname(logpath), exist_ok=True)
    preflight()
    sel = [m for m in MUTATIONS if smoke is None or m[0] == smoke]
    if smoke is not None and not sel:
        sys.exit(f"no mutant named {smoke}")
    failures = 0
    with open(logpath, "a" if smoke else "w") as log:
        for m in sel:
            if not run_mutant(*m, log):
                failures += 1
        summary = f"poison: {len(sel) - failures} killed, {failures} survived"
        log.write(summary + "\n")
        print(summary)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

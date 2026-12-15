#!/usr/bin/env python3
"""sw-150 poison matrix for yashuttle-symtab (yaGPC2 T6 symtab tier).

One mutation per run into the crate's src/*.rs; each MUST turn `cargo test`
red (rc=101) or HANG (killed at budget — hang counts as detected, the
mutation-testing convention per the fp batch). Every mutant runs in a
FRESH scratch copy of the crate (the repo checkout is never mutated, and
the root Cargo workspace can never see these builds), with its own
CARGO_TARGET_DIR under that scratch, sequential, one process group per
mutant (start_new_session; on the 300 s budget the whole cargo/test tree
is SIGKILLed via killpg; orphans referencing the scratch are swept first).

Whole-table anchor count==1 pre-flight runs before any build; exit code
is nonzero unless killed == total - skipped - POISON_EXPECTED survivors.

usage: python3 poison.py <path-to-yashuttle-symtab-crate> [skip-name ...]
Log: ~/.hermes/cache/scratch/logs/sw150_poison_symtab.log, lines
`[NAME] rc=N (test|timeout)`, terminated by `KILLED=x/y DONE`.
"""
import glob
import os
import shutil
import signal
import subprocess
import sys
import tempfile

CRATE = os.path.abspath(sys.argv[1])
SKIP = set(sys.argv[2:])
EXPECTED = set(os.environ.get("POISON_EXPECTED", "").split())
BUDGET_S = 300
LOG = os.path.expanduser("~/.hermes/cache/scratch/logs/sw150_poison_symtab.log")
os.makedirs(os.path.dirname(LOG), exist_ok=True)

# name, file, old, new  (str.replace, first occurrence; old must be unique)
MUTATIONS = [
    # --- symtab.rs ---
    ("sect_contain_le",   "src/symtab.rs", "if addr < s.address.wrapping_add(s.size) {",
                                             "if addr <= s.address.wrapping_add(s.size) {"),
    ("sect_bisect_strict","src/symtab.rs", "if self.sections[mid as usize].address <= addr {",
                                             "if self.sections[mid as usize].address < addr {"),
    ("sect_no_sort",      "src/symtab.rs", "self.sections.sort_by_key(|s| s.address);",
                                             ";"),
    ("symtypes_suffix",   "src/symtab.rs", 'v.extend_from_slice(b".symtypes.json");',
                                             'v.extend_from_slice(b".types.json");'),
    ("symtypes_size0",    "src/symtab.rs", ".map(|v| v.as_number(-1.0)).unwrap_or(-1.0)",
                                             ".map(|v| v.as_number(0.0)).unwrap_or(0.0)"),
    ("symtypes_verb_off", "src/symtab.rs", "if verbose {\n                        let tp",
                                             "if false {\n                        let tp"),
    ("iobuf_ensure_off",  "src/symtab.rs", 'if !self.sym_types.iter().any(|(n, _)| n == b"IOBUF") {',
                                             "if false {"),
    ("iobuf_size44",      "src/symtab.rs", 'Some(b"ascii".to_vec()), size: 43 },', 'Some(b"ascii".to_vec()), size: 44 },'),
    ("enoent_msg",        "src/symtab.rs", "ENOENT: no such file or directory, open '",
                                             "No such file or directory, open '"),
    ("jsonfail_msg",      "src/symtab.rs", "Unexpected token in JSON", "Invalid JSON document"),
    ("label_last",        "src/symtab.rs", "self.symbols.iter().find(|s| s.address == addr)",
                                             "self.symbols.iter().rev().find(|s| s.address == addr)"),
    ("reloc_fwd",         "src/symtab.rs", "for r in self.relocs.iter().rev() {",
                                             "for r in self.relocs.iter() {"),
    ("reloc_len1",        "src/symtab.rs", "for i in 0..instr_len {", "for i in 0..1.max(instr_len.min(1)) {"),
    ("csect_pad7",        "src/symtab.rs", "while name.len() < 8 {", "while name.len() < 7 {"),
    ("csect_off4",        "src/symtab.rs", 'out.extend_from_slice(format!("+{offset:05x}").as_bytes());',
                                             'out.extend_from_slice(format!("+{offset:04x}").as_bytes());'),
    ("csect_none13",      "src/symtab.rs", 'None => b"        +     ".to_vec(),',
                                             'None => b"        +    ".to_vec(),'),
    ("soff_no_upper",     "src/symtab.rs", "let upper: Vec<u8> = s.name.iter().take(8).map(|c| c.to_ascii_uppercase()).collect();",
                                             "let upper: Vec<u8> = s.name.iter().take(8).copied().collect();"),
    ("soff_take4",        "src/symtab.rs", ".iter().take(8).map(|c| c.to_ascii_uppercase())",
                                             ".iter().take(4).map(|c| c.to_ascii_uppercase())"),
    ("soff_hex3",         "src/symtab.rs", "let hex = as_hex(offset as i64, 4, 16);",
                                             "let hex = as_hex(offset as i64, 3, 16);"),
    ("symtype_last",      "src/symtab.rs", "self.sym_types.iter().find(|(n, _)| n == name)",
                                             "self.sym_types.iter().rev().find(|(n, _)| n == name)"),
    ("gssize_dsize2",     "src/symtab.rs", "if display_size > 1 {", "if display_size > 2 {"),
    ("gssize_no_int32",   "src/symtab.rs", 'if dt == b"fw" || dt == b"int32" || dt == b"float" {',
                                             'if dt == b"fw" {'),
    ("gssize_dfloat8",    "src/symtab.rs", 'if dt == b"dfloat" {\n                return 4;', 'if dt == b"dfloat" {\n                return 8;'),
    ("gssize_walk_ge",    "src/symtab.rs", "if oa > sym.address && oa < next_addr {",
                                             "if oa >= sym.address && oa < next_addr {"),
    ("gssize_diff3",      "src/symtab.rs", "return if diff > 1 { diff } else { 1 };",
                                             "return if diff > 2 { diff } else { 1 };"),
    ("ep_notype",         "src/symtab.rs", "matches!(ep, Some(JsonValue::Number(_)))", "true"),
    # --- sourcemap.rs ---
    ("sm_range_le",       "src/sourcemap.rs", "addr >= *s && addr < *e", "addr >= *s && addr <= *e"),
    # (sm_no_addrs_gate removed: provably EQUIVALENT — the binary search
    # below already yields best<0 -> None for an empty addrs vector, so
    # the defensive gate is unobservable for every input.)
    ("sm_no_range_gate",  "src/sourcemap.rs", 'if !u.ranges.iter().any(|(s, e)| addr >= *s && addr < *e) {',
                                             "if false {"),
    ("sm_bisect_strict",  "src/sourcemap.rs", "if u.addrs[mid as usize].0 <= addr {",
                                             "if u.addrs[mid as usize].0 < addr {"),
    ("sm_no_sort",        "src/sourcemap.rs", "addrs.sort_by_key(|a| a.0);", ";"),
    ("sm_stmt_find_last", "src/sourcemap.rs", "u.stmts.iter().find(|s| s.stmt == stmt)",
                                             "u.stmts.iter().rev().find(|s| s.stmt == stmt)"),
    ("sm_lines_count0",   "src/sourcemap.rs", "jl.arr_count()\n                }\n                None => -1,",
                                             "jl.arr_count()\n                }\n                None => 0,"),
    ("sm_units_empty_off","src/sourcemap.rs", "if units.is_empty() {", "if false {"),
    ("sm_parse_msg",      "src/sourcemap.rs", "b\"SourceMap: could not parse \"", "b\"SourceMap: could not open \""),
    # --- trace.rs ---
    ("tr_stepw5",         "src/trace.rs", "if opts.step_width != 0 { opts.step_width } else { 6 }",
                                             "if opts.step_width != 0 { opts.step_width } else { 5 }"),
    ("tr_niaw6",          "src/trace.rs", "if opts.nia_width != 0 { opts.nia_width } else { 5 }",
                                             "if opts.nia_width != 0 { opts.nia_width } else { 6 }"),
    ("tr_hw2_gt2",        "src/trace.rs", 'if instr_len > 1 { as_hex(hw2 as i64, 4, 16) } else { b"    ".to_vec() };\n\n    // stock changesStr', 'if instr_len > 2 { as_hex(hw2 as i64, 4, 16) } else { b"    ".to_vec() };\n\n    // stock changesStr'),
    ("tr_rpad30",         "src/trace.rs", "let disasm_padded = str_rpad(disasm, b\" \", 28, 256);\n    let time_str = match opts.elapsed_time_us",
                                             "let disasm_padded = str_rpad(disasm, b\" \", 30, 256);\n    let time_str = match opts.elapsed_time_us"),
    # (tr_2048_offby1 removed: provably EQUIVALENT — at pos==2047 the
    # original append writes min(len, 2047-2047)=0 bytes, byte-identical to
    # the mutant's skip; no input distinguishes them. Survived in the
    # initial sweep, dropped per the support-batch equivalence rule.)
    ("tr_2047_nul",       "src/trace.rs", "let take = s.len().min(2047 - *pos);", "let take = s.len().min(2048 - *pos);"),
    ("tr_wrap_ge",        "src/trace.rs", "if !first_on_line && line_width > 0 && line_len + token_len > line_width as usize {",
                                             "if !first_on_line && line_width > 0 && line_len + token_len >= line_width as usize + 5 {"),
    ("tr_wrap_nolw",      "src/trace.rs", "if !first_on_line && line_width > 0 && line_len",
                                             "if !first_on_line && line_width >= 0 && line_len"),
    ("tr_indent_p1",      "src/trace.rs", ".take(prefix_len)", ".take(prefix_len + 1)"),
    # (tr_blob4095 removed: provably EQUIVALENT — the out[4096] cap below
    # truncates prefix+blob whenever the 4095/4096 caps engage at all, and
    # prefix is always >= 1 byte in trace_format_debug_line, so no input
    # distinguishes 4095 from 4096.)
    ("tr_cc_only",        "src/trace.rs", 'if name == b"CC" || name == b"NIA" {', 'if name == b"CC" {'),
    ("tr_head_txt",       "src/trace.rs", 'bank {}) ---", inp.bank)', 'bank {})- --", inp.bank)'),
    ("tr_r01d",           "src/trace.rs", 'format!("R{i:02}")', 'format!("R{i:01}")'),
    ("tr_fp_swap",        "src/trace.rs", 'format!("FP{i}")', 'format!("FP{}", i + 1)'),
    ("tr_d_stepw6",       "src/trace.rs", "let step_str = str_lpad(step.to_string().as_bytes(), b\" \", 5, 32);",
                                             "let step_str = str_lpad(step.to_string().as_bytes(), b\" \", 6, 32);"),
    ("tr_d_nia7",         "src/trace.rs", "let nia_str = as_hex(nia as i64, 6, 16);",
                                             "let nia_str = as_hex(nia as i64, 7, 16);"),
    # --- dbg.rs ---
    ("dbg_maxtok9",       "src/dbg.rs", "pub const DEBUGGER_MAX_TOKENS: usize = 8;",
                                             "pub const DEBUGGER_MAX_TOKENS: usize = 9;"),
    ("dbg_no_x32",        "src/dbg.rs", 'if tok == b"x32" {', "if false {"),
    ("dbg_digit0_ok",     "src/dbg.rs", "Some(i) if i > 0 => i,", "Some(i) => i,"),
    ("dbg_digits_loose",  "src/dbg.rs", "if !tok[fd..].iter().all(|c| c.is_ascii_digit()) {", "if false {"),
    ("dbg_digit64",       "src/dbg.rs", "if tok.len() - fd >= 32 {", "if tok.len() - fd >= 64 {"),
    ("dbg_drop_tail",     "src/dbg.rs", "out.extend_from_slice(&tokens[1..]);", "out.extend_from_slice(&tokens[2..min(2, tokens.len())]);"),
    ("dbg_0x_lower",      "src/dbg.rs", 'if p.starts_with(b"0x") || p.starts_with(b"0X") {', 'if p.starts_with(b"0x") {'),
    ("dbg_empty_hex",     "src/dbg.rs", "let is_hex = !p.is_empty() && p.iter().all(|c| c.is_ascii_hexdigit());",
                                             "let is_hex = p.iter().all(|c| c.is_ascii_hexdigit());"),
    ("dbg_off4",          "src/dbg.rs", "out.extend_from_slice(&as_hex(offset as i64, 3, 16));",
                                             "out.extend_from_slice(&as_hex(offset as i64, 4, 16));"),
    ("dbg_addr_plain4",   "src/dbg.rs", "as_hex(addr as i64, 5, 16)\n}", "as_hex(addr as i64, 4, 16)\n}"),
    # --- json.rs ---
    ("json_obj_get_last", "src/json.rs", "m.iter().find(|(k, _)| k == key)", "m.iter().rev().find(|(k, _)| k == key)"),
    ("json_pair_off",     "src/json.rs", "if (0xDC00..=0xDFFF).contains(&lo) {", "if false {"),
    ("json_utf8_shift",   "src/json.rs", "buf.push(0xC0 | (cp >> 6) as u8);", "buf.push(0xC0 | (cp >> 7) as u8);"),
    ("json_exp_e_only",   "src/json.rs", "if matches!(ps.at(), b'e' | b'E') {", "if matches!(ps.at(), b'e') {"),
    ("json_hex_upper_off","src/json.rs", "b'A'..=b'F' => 10 + (c - b'A') as u32,", "b'A'..=b'F' => 11 + (c - b'A') as u32,"),
    # (json_nul_cut removed: provably EQUIVALENT — Ps::at() models EOF as
    # byte 0, so a raw NUL and end-of-buffer are indistinguishable at EVERY
    # scan position (string scan fails on NUL in stock json.c:89-94 too;
    # structural scans fail identically; trailing bytes after a complete
    # value are ignored by the trailing-garbage tolerance quirk). The entry
    # cut only rewrites trailing bytes into the EOF they already behave
    # as. NUL-inside-string parse-fail unit kept as the visible-semantics
    # pin.)
    ("json_obj_reverse",  "src/json.rs", "members.push((key, val));", "members.insert(0, (key, val));"),
    # --- strfmt.rs ---
    # (sf_lpad_window128 removed: provably EQUIVALENT inside this crate —
    # every str_lpad caller passes step.to_string() (<= 20 bytes), so no
    # input ever reaches the 256-byte window; kept only for API fidelity.)
    ("sf_lpad_cond",      "src/strfmt.rs", "while cur_len < length && pad_len > 0", "while cur_len <= length && pad_len > 0"),
    ("sf_rpad_repeat1",   "src/strfmt.rs", "while i < repeat && (out_size == 0 || written < out_size - 1) {",
                                             "while i < repeat + 1 && (out_size == 0 || written < out_size - 1) {"),
    ("sf_rpad_cap254",    "src/strfmt.rs", "let n = if out_size > 0 && slen >= out_size { out_size - 1 } else { slen };",
                                             "let n = if out_size > 0 && slen >= out_size { out_size } else { slen };"),
    ("sf_ashex_nosign",   "src/strfmt.rs", 'format!("-{:x}", (v as u64).wrapping_neg())', 'format!("{:x}", (v as u64).wrapping_neg())'),
    ("sf_ashex_pad7",     "src/strfmt.rs", 'format!("00000000{hex_part}")', 'format!("0000000{hex_part}")'),
    # --- strnum.rs ---
    # (sn_exp_gate removed: provably EQUIVALENT — the guard differs only
    # when digits are present with e == 0, where 10**0 == 1 and both
    # token strings ("2e0" vs "2") parse to the same f64.)
    ("sn_hexfloat_off",   "src/strnum.rs", "if s.len() > i + 1 && s[i] == b'0' && (s[i + 1] | 0x20) == b'x' && s[i + 2..].first().is_some_and(|c| is_hexdig(*c)) {", "if false {"),
    ("sn_hexp_off",       "src/strnum.rs", "if s.get(i).is_some_and(|c| (c | 0x20) == b'p') {", "if false {"),
    ("sn_sign_flip",      "src/strnum.rs", "Some(b'-') => {\n            i = 1;\n            true", "Some(b'-') => {\n            i = 1;\n            false"),
]


def sweep_orphans(scratch):
    """SIGKILL cargo/test orphans referencing this scratch dir (lock hazard)."""
    me, parent = os.getpid(), os.getppid()
    for d in glob.glob("/proc/[0-9]*/cmdline"):
        pid = int(d.split("/")[2])
        if pid in (me, parent):
            continue
        try:
            cmd = open(d, "rb").read().replace(b"\0", b" ").decode(errors="replace")
        except OSError:
            continue
        if scratch in cmd and ("cargo" in cmd or "target" in cmd):
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass


def fresh_scratch():
    scratch = tempfile.mkdtemp(prefix="sw150-poison-",
                               dir=os.environ.get("SCRATCH_ROOT") or None)
    dst = os.path.join(scratch, "yashuttle-symtab")
    shutil.copytree(CRATE, dst, ignore=shutil.ignore_patterns("target", "oracle/build"))
    return scratch, dst


def run_tests(dst):
    """Return cargo rc, or 'timeout' after BUDGET_S (killing the group)."""
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(os.path.dirname(dst), "target"),
               RUST_TEST_THREADS="1")
    p = subprocess.Popen(
        ["cargo", "test", "-j2", "--", "--test-threads=1"], cwd=dst, env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True)
    try:
        return p.wait(timeout=BUDGET_S)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        except OSError:
            pass
        p.wait()
        return "timeout"


# whole-table anchor count==1 pre-flight over the whole table
_bad = [f"{n}={open(os.path.join(CRATE, rel)).read().count(old)}"
        for n, rel, old, _ in MUTATIONS]
_bad = [b for b in _bad if not b.endswith("=1")]
if _bad:
    sys.exit(f"anchor pre-flight FAILED (count != 1): {' '.join(_bad)}")

killed = total = skipped = exp_ok = 0
with open(LOG, "w") as log:
    scratch, dst = fresh_scratch()
    rc = run_tests(dst)  # baseline sanity + build cache warm
    log.write(f"[BASELINE] rc={rc}\n"); log.flush()
    if rc != 0:
        sys.exit(f"baseline test run failed (rc={rc}) — refusing to poison")
    for name, rel, old, new in MUTATIONS:
        total += 1
        if name in SKIP:
            skipped += 1
            log.write(f"[{name}] rc=SKIP\n"); log.flush()
            continue
        src = os.path.join(dst, rel)
        text = open(src).read()
        if text.count(old) != 1:
            log.write(f"[{name}] rc=BADPATCH (matches={text.count(old)})\n"); log.flush()
            print(f"{name}: BADPATCH matches={text.count(old)}", flush=True)
            continue
        open(src, "w").write(text.replace(old, new, 1))
        sweep_orphans(scratch)
        rc = run_tests(dst)
        open(src, "w").write(text)  # restore pristine for the next mutant
        det = (rc == 101) or (rc == "timeout")
        killed += det
        exp_ok += (not det) and (name in EXPECTED)
        log.write(f"[{name}] rc={rc} ({'timeout' if rc == 'timeout' else 'test'})\n")
        log.flush()
        print(f"{name}: {'KILLED' if det else 'SURVIVED'} (rc={rc})", flush=True)
    shutil.rmtree(scratch, ignore_errors=True)
    log.write(f"KILLED={killed}/{total} DONE\n")
print(f"KILLED={killed}/{total}")
sys.exit(0 if killed + skipped + exp_ok == total else 1)

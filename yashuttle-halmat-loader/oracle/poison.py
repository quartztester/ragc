#!/usr/bin/env python3
"""sw-151 poison matrix for yashuttle-halmat-loader (yaHALMAT2 H1 loader tier).

One mutation per run into the crate's src/*.rs; each MUST turn `cargo test`
red (rc=101) or HANG (killed at budget — hang counts as detected). Every
mutant runs in a FRESH scratch copy of the crate (repo checkout never
mutated, repo-root cargo workspace never sees these builds), with its own
CARGO_TARGET_DIR under that scratch, sequential, one process group per
mutant (start_new_session; on the 300 s budget the whole cargo/test tree
is SIGKILLed via killpg; orphans referencing the scratch are swept first).

usage: python3 poison.py <path-to-yashuttle-halmat-loader-crate> [skip-name ...]
Log: ~/.hermes/cache/scratch/logs/sw151_poison_halmat_loader.log
"""
import glob
import os
import shutil
import signal
import subprocess
import sys
import tempfile

CRATE = os.path.abspath(sys.argv[1])
SKIP = set(a for a in sys.argv[2:] if not a.startswith("--"))
ONLY = set(os.environ["POISON_ONLY"].split(",")) if os.environ.get("POISON_ONLY") else None
BUDGET_S = 300
LOG = os.path.expanduser("~/.hermes/cache/scratch/logs/sw151_poison_halmat_loader.log")
os.makedirs(os.path.dirname(LOG), exist_ok=True)

# name, file, old, new  (str.replace, first occurrence; old must be unique)
MUTATIONS = [
    # --- ebcdic table ---
    ("e_a_c1",       "src/ebcdic.rs", "97, 98, 99", "97, 99, 98"),
    # --- opcode table / lookup ---
    ("op_nop_mn",    "src/opcode.rs", 'mnemonic: "NOP"', 'mnemonic: "NQP"'),
    ("op_bfnc_gloss", "src/opcode.rs", 'gloss: "Built-in function call (e.g. PRIO, SINCOS)"',
                                      'gloss: "Built-in function call"'),
    ("op_val_121",   "src/opcode.rs", "opcode: 0x121", "opcode: 0x122"),
    # --- loader ---
    ("ld_bit_test",  "src/loader.rs", "if w & 1 != 0 {", "if w & 1 == 0 {"),
    ("ld_opcode_shift", "src/loader.rs", "opcode: ((((w >> 12) & 0xF) << 8) | ((w >> 4) & 0xFF)) as u16,",
                         "opcode: ((((w >> 12) & 0xF) << 8) | ((w >> 4) & 0x7F)) as u16,"),
    ("ld_operand_fields", "src/loader.rs", "qual: ((w >> 4) & 0xF) as u8,", "qual: ((w >> 4) & 0x7) as u8,"),
    ("ld_xrec_val",  "src/loader.rs", "const HALMAT_OPCODE_XREC: u16 = 0x002;", "const HALMAT_OPCODE_XREC: u16 = 0x003;"),
    ("ld_overrun_msg", "src/loader.rs", "overruns its record boundary", "overrun record bound"),
    ("ld_subst_nul", "src/loader.rs", '+ "<buffer>".len()..', '+ "<buffer".len()..'),
    # --- disasm ---
    ("ds_index_width", "src/disasm.rs", '"#{:<6} 0x{:03X} {:<4}', '"#{:<5} 0x{:03X} {:<4}'),
    ("ds_unknown_gloss", "src/disasm.rs", '"unknown opcode -- not in the 179-entry inventory"',
                                  '"unknown opcode - not in the 179-entry inventory"'),
    # --- literal ---
    ("lit_pow56",    "src/literal.rs", "2f64.powi(56)", "2f64.powi(55)"),
    ("lit_char_bias", "src/literal.rs", "characteristic - 64", "characteristic - 63"),
    ("lit_char_mask", "src/literal.rs", "((msw >> 24) & 0x7F) as i32", "((msw >> 24) & 0x3F) as i32"),
    ("lit_bit_width_src", "src/literal.rs", "e.bit_width = read_be32(c3) as i32;", "e.bit_width = read_be32(c2) as i32;"),
    ("lit_bothzero", "src/literal.rs", "if length_minus_1 == 0 && pointer == 0 {", "if length_minus_1 == 0 || pointer == 0 {"),
    ("lit_mem_oob",  "src/literal.rs", "if p + length <= *memory_size {", "if p + length < *memory_size {"),
    ("lit_blob_4to3", "src/literal.rs", "if self.blob_pos + 4 > blob.len() {", "if self.blob_pos + 3 > blob.len() {"),
    ("lit_type_double", "src/literal.rs", "1 | 5 => {", "1 => {"),
    ("lit_nul_cut",  "src/literal.rs", "let cut = s.iter().position(|&b| b == 0).unwrap_or(s.len());",
                       "let cut = s.len();"),
    # --- symtab ---
    ("st_tabs_6",    "src/symtab.rs", "if fields.len() == 7 {", "if fields.len() == 6 {"),
    ("st_hex_base",  "src/symtab.rs", "let val16 = || strtoul(fields[4], 16) as u32;", "let val16 = || strtoul(fields[4], 10) as u32;"),
    ("st_unquote3",  "src/symtab.rs", "if s.len() >= 2 && s[0] == b'\\''", "if s.len() >= 3 && s[0] == b'\\''"),
    ("st_class3_only", "src/symtab.rs", "if r.sym_type == 1 || r.sym_type == 2 {", "if r.sym_type == 1 {"),
    ("st_majstruc",  "src/symtab.rs", "if r.sym_type == 0x0A {", "if r.sym_type == 0x0B {"),
    ("st_sign_first", "src/symtab.rs", "e.struct_first_field = (r.sym_link1 as u16) as i16 as i32;",
                        "e.struct_first_field = (r.sym_link1 & 0x7FFF) as i32;"),
    ("st_dims_unsigned", "src/symtab.rs", "e.array_dims[d] =\n                                (self.extarray[base + 1 + d] as u16) as i16 as i32;",
                           "e.array_dims[d] = self.extarray[base + 1 + d] as i32;"),
    ("st_tpl_nonneg", "src/symtab.rs", "if r.sym_length != 0 { r.sym_length as i32 } else { -1 };", "r.sym_length as i32;"),
    ("st_matrix_rows", "src/symtab.rs", "e.rows = ((r.sym_length >> 8) & 0xFF) as i32;\n                e.cols = (r.sym_length & 0xFF) as i32;\n            } else if r.sym_type == 4 {\n                e.shape = SymShape::Vector;",
                         "e.rows = (r.sym_length & 0xFF) as i32;\n                e.cols = ((r.sym_length >> 8) & 0xFF) as i32;\n            } else if r.sym_type == 4 {\n                e.shape = SymShape::Vector;"),
    # --- srcmap ---
    ("sm_bar2",      "src/srcmap.rs", "const SRCMAP_TEXT_START: usize = 7;", "const SRCMAP_TEXT_START: usize = 8;"),
    ("sm_no_srn_fb", "src/srcmap.rs", "if lines.is_empty() {", "if false {"),
    ("sm_stmt_width3", "src/srcmap.rs", "let field = &line[prefix..prefix + SRCMAP_STMT_FIELD_WIDTH];", "let field = &line[prefix..prefix + 3];"),
    ("sm_stmt_parse", "src/srcmap.rs", "let s = std::str::from_utf8(field).ok()?.trim();", "let s = std::str::from_utf8(field).ok()?;"),
    # --- container ---
    ("ct_magic",     "src/container.rs", "const MAGIC: &[u8; 4] = b\"YHLA\";", "const MAGIC: &[u8; 4] = b\"YLHA\";"),
    ("ct_label_be",  "src/container.rs", "p.extend_from_slice(&(label_len as u16).to_be_bytes());", "p.extend_from_slice(&(label_len as u16).to_le_bytes());"),
    ("ct_blob_all",  "src/container.rs", "if e.kind != LitType::Str {", "if false {"),
    ("ct_ver_ok",    "src/container.rs", "if version != VERSION {", "if false {"),
    ("ct_label_cap", "src/container.rs", "let copy_len = label_len.min(128 - 1);", "let copy_len = label_len.min(64 - 1);"),
    ("ct_primary",   "src/container.rs", "if primary_idx >= num_units {", "if primary_idx > num_units {"),
    ("ct_clen_check", "src/container.rs", "if (filebuf.len() as u64 - HEADER_BYTES as u64) != compressed_len {", "if false {"),
    ("ct_hdr_off",   "src/container.rs", "let uncompressed_len = u64::from_be_bytes(filebuf[5..13].try_into().unwrap());",
                      "let uncompressed_len = u64::from_be_bytes(filebuf[5..13].try_into().unwrap()) + 1;"),
    # --- zlib ---
    ("zl_adler_mod", "src/zlib.rs", "a = (a + byte as u32) % 65521;", "a = (a + byte as u32) % 65520;"),
    ("zl_len_base",  "src/zlib.rs", "3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,",
                     "3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 116,"),
    ("zl_dist_base", "src/zlib.rs", "1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,",
                     "1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1024, 1537,"),
    ("zl_nlen",      "src/zlib.rs", "if len as u16 ^ 0xFFFF != nlen {", "if false {"),
    ("zl_eob",       "src/zlib.rs", "} else if sym == 256 {", "} else if sym == 255 {"),
    ("zl_huff_shift", "src/zlib.rs", "first = (first + count) << 1;", "first = (first + count) << 2;"),
    ("zl_gzip_magic", "src/zlib.rs", "if src.len() < 10 || src[0] != 0x1f || src[1] != 0x8b", "if src.len() < 10 || src[0] != 0x1f || src[1] != 0x8a"),
    ("zl_hdist32",   "src/zlib.rs", "if hdist > 32 || hlit > 288 {", "if hdist > 29 || hlit > 288 {"),
    # --- H3a interp: control flow / loops / case dispatch ---
    ("it_bra_polarity", "src/interp.rs", "if op == OP_BRA || !cond_ok {", "if !cond_ok {"),
    ("it_fbra_polarity", "src/interp.rs", "to_int(&a) != 0 // true: fall through, no branch",
                           "to_int(&a) == 0 // true: fall through, no branch"),
    ("it_ctst_tag", "src/interp.rs",
     "let exit_loop = if ins.tag == 1 { cond_true } else { !cond_true };\n                if exit_loop {\n                    let target = self.ctst_exit[pc0];",
     "let exit_loop = if ins.tag == 0 { cond_true } else { !cond_true };\n                if exit_loop {\n                    let target = self.ctst_exit[pc0];"),
    ("it_cfor_tag", "src/interp.rs",
     "let exit_loop = if ins.tag == 1 { cond_true } else { !cond_true };\n                if exit_loop {\n                    let target = self.cfor_exit[pc0];",
     "let exit_loop = if ins.tag == 0 { cond_true } else { !cond_true };\n                if exit_loop {\n                    let target = self.cfor_exit[pc0];"),
    ("it_etst_lbl_operand", "src/interp.rs", "} else if ins.opcode == OP_ETST && ins.operand_count == 1 {",
                               "} else if ins.opcode == OP_ETST && ins.operand_count == 2 {"),
    ("it_repeat_target", "src/interp.rs", "self.label_pos[label + 1] = self.etst_back[i];",
                          "self.label_pos[label + 1] = i + 1;"),
    ("it_dfor_bound", "src/interp.rs",
     "let in_range = if incr_d >= 0.0 { initial_d <= final_d } else { initial_d >= final_d };",
     "let in_range = if incr_d >= 0.0 { initial_d < final_d } else { initial_d > final_d };"),
    ("it_afor_control", "src/interp.rs", "self.afor_control[i] = top.control_var;", "self.afor_control[i] = 0;"),
    ("it_afor_return_tail", "src/interp.rs", "if k + 1 < count { fr.afor_positions[k + 1] } else { i + 1 };",
                              "if k + 1 < count { fr.afor_positions[k + 1] } else { i };"),
    ("it_dcas_range", "src/interp.rs", "if sel >= 1 && (sel as usize) <= count {", "if sel >= 1 && (sel as usize) <= count + 1 {"),
    ("it_dcas_sel_off", "src/interp.rs", "let sel = to_int(&a);", "let sel = to_int(&a) + 1;"),
    ("it_clbl_join", "src/interp.rs", "self.clbl_ecas[clbl_pos] = i + 1;", "self.clbl_ecas[clbl_pos] = clbl_pos + 1;"),
    ("it_coerce_i16", "src/interp.rs", "return (value as i16) as i32;", "return value;"),
    # --- H3a interp: WRITE device mechanics ---
    ("it_wrap_col", "src/interp.rs", "let wrap_col: i32 = 132; // default paged line length (state->line_length < 0)",
                   "let wrap_col: i32 = 20; // default paged line length (state->line_length < 0)"),
    ("it_num_blanks", "src/interp.rs", "num_blanks: 5,", "num_blanks: 4,"),
    ("it_page_length", "src/interp.rs", "page_length: 66,", "page_length: 3,"),
    ("it_int_field_w", "src/interp.rs", 'let s = format!("{v:>11}");', 'let s = format!("{v:>12}");'),
    # --- H3a scalar WRITE format (pinned by case_else Sc fields) ---
    ("sc_frac_digits", "src/scalar.rs", "let frac_digits = if s.double_precision { 16 } else { 7 };",
                      "let frac_digits = if s.double_precision { 16 } else { 8 };"),
    ("sc_exp_width", "src/scalar.rs", "{exp_sign}{exp_abs:02}", "{exp_sign}{exp_abs:03}"),
    # --- sw-154 deck wiring: 2-D ARRAY materialization + rows>0 DSUB +
    #     whole-VAC-container WRITE + kind-dispatched INITIAL store
    #     (killed by interp_hal array2d/mismatch_array, h3b_engine
    #     write_bit_array/h3b_bitarr12, h3c_engine fixtures) ---
    ("md_2darr_sum", "src/interp.rs",
     "e.el_count = (dims[0] * dims[1]) as usize;", "e.el_count = (dims[0] * dims[1] + 1) as usize;"),
    ("md_2darr_gate", "src/interp.rs",
     "if shape == SymShape::Array && dimc == 2 && dims[0] > 0 && dims[1] > 0 {",
     "if shape == SymShape::Array && dimc == 3 && dims[0] > 0 && dims[1] > 0 {"),
    ("md_dsub_gate", "src/interp.rs", "if rows > 0 && num == 2 {", "if rows > 0 && num == 3 {"),
    ("md_dsub_mod", "src/interp.rs",
     "let off = (r * cols + c) as usize % ec;", "let off = (r * cols + c) as usize;"),
    ("md_xxac_noitem", "src/interp.rs",
     "if self.arrayed_index <= 0 {\n                            self.io_pending.items.push(IoItem::Cont {",
     "if false {\n                            self.io_pending.items.push(IoItem::Cont {"),
    ("md_elem_nostore", "src/interp.rs", "e.els[idx] = s;", "let _ = s;"),
    ("md_chr_zero", "src/interp.rs", "e.char_els[idx] = s.clone();", "e.char_els[idx] = Vec::new();"),
    ("md_bits_zero", "src/interp.rs", "e.bit_els[idx] = *b;", "e.bit_els[idx] = 0;"),
]

# Mutants proven SEMANTICALLY EQUIVALENT (documented in NOTES.md quirks):
# the mutated value is never consumed by any stock-observable output, so
# rc=0 is the correct outcome, not a coverage gap.
EXPECTED_SURVIVORS = {"st_tabs_6"}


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
        if scratch in cmd:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass


def run_mutant(name, rel, old, new, logf):
    scratch = tempfile.mkdtemp(prefix=f"sw151_poison_{name}_")
    crate = os.path.join(scratch, "crate")
    shutil.copytree(CRATE, crate, ignore=shutil.ignore_patterns("target"))
    path = os.path.join(crate, rel)
    src = open(path).read()
    if src.count(old) != 1:
        line = f"[{name}] SKIP (pattern count={src.count(old)})"
        print(line); logf.write(line + "\n"); logf.flush()
        shutil.rmtree(scratch, ignore_errors=True)
        return None
    open(path, "w").write(src.replace(old, new, 1))
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(scratch, "target"),
               RUST_TEST_THREADS="1")
    sweep_orphans(scratch)
    # build gate: a compile failure is NOT a kill (rc 101 covers build
    # errors too) -- build the test targets first; failure means SKIP.
    bgate = subprocess.run(
        ["cargo", "test", "-j2", "--no-run"], cwd=crate, env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=BUDGET_S)
    if bgate.returncode != 0:
        line = f"[{name}] SKIP (build-fail rc={bgate.returncode})"
        print(line); logf.write(line + "\n"); logf.flush()
        sweep_orphans(scratch)
        shutil.rmtree(scratch, ignore_errors=True)
        return "SKIP"
    proc = subprocess.Popen(
        ["cargo", "test", "-j2", "--", "--test-threads=1"],
        cwd=crate, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True)
    kind = "test"
    try:
        rc = proc.wait(timeout=BUDGET_S)
    except subprocess.TimeoutExpired:
        kind = "timeout"
        try:
            os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
        except OSError:
            pass
        proc.wait()
        rc = -9
    sweep_orphans(scratch)
    shutil.rmtree(scratch, ignore_errors=True)
    line = f"[{name}] rc={rc} ({kind})"
    print(line); logf.write(line + "\n"); logf.flush()
    return rc


def main():
    killed = total = 0
    with open(LOG, "w") as logf:
        survivors = []
        skips = []
        for name, rel, old, new in MUTATIONS:
            if name in SKIP:
                continue
            if ONLY is not None and name not in ONLY:
                continue
            total += 1
            rc = run_mutant(name, rel, old, new, logf)
            if rc == "SKIP":
                skips.append(name)
                total -= 1
                continue
            if rc is None:
                total -= 1
                continue
            if rc != 0:
                killed += 1
            elif name in EXPECTED_SURVIVORS:
                logf.write(f"[{name}] expected-equivalent survivor (see NOTES.md)\n")
            else:
                survivors.append(name)
        logf.write(f"KILLED={killed}/{total} DONE\n")
        if survivors:
            logf.write(f"SURVIVORS: {' '.join(survivors)}\n")
    print(f"KILLED={killed}/{total}")
    if skips:
        print("SKIPS(build-fail):", " ".join(skips))
    if survivors or skips:
        if survivors:
            print("SURVIVORS:", " ".join(survivors))
        sys.exit(1)


if __name__ == "__main__":
    main()

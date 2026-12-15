#!/usr/bin/env python3
"""sw-151 H3b poison matrix (classes 1-6 + I/O + paragraph replay delta).

One mutation per run into the crate's src/*.rs; each MUST turn `cargo test`
red (rc=101) or HANG (killed at budget — hang counts as detected). Every
mutant runs in a FRESH scratch copy of the crate (repo checkout never
mutated, repo-root cargo workspace never sees these builds), with its own
CARGO_TARGET_DIR under that scratch, sequential, one process group per
mutant (start_new_session; on the 300 s budget the whole cargo/test tree
is SIGKILLed via killpg; orphans referencing the scratch are swept first).

usage: python3 poison.py <path-to-yashuttle-halmat-loader-crate> [skip-name ...]
Log: ~/.hermes/cache/scratch/logs/sw151b_poison_h3b.log
"""
import glob
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile

CRATE = os.path.abspath(sys.argv[1])
SKIP = set(sys.argv[2:])
BUDGET_S = 300
LOG = os.path.expanduser("~/.hermes/cache/scratch/logs/sw151b_poison_h3b.log")
os.makedirs(os.path.dirname(LOG), exist_ok=True)

# name, file, old, new  (str.replace, first occurrence; old must be unique)
MUTATIONS = [
    # ---- format_bit_field (BIT array WRITE, USA003087 App. F) ----
    ("h_bit_order",     "src/interp.rs", "let bit_index = width - 1 - i;", "let bit_index = i;"),
    ("h_bit_wide",      "src/interp.rs", "let bit_index = width - 1 - i;", "let bit_index = width - i;"),
    ("h_bit_grp3",      "src/interp.rs", "if (i + 1) % 4 == 0 && (i + 1) != width {", "if (i + 1) % 3 == 0 && (i + 1) != width {"),
    ("h_bit_grp8",      "src/interp.rs", "if (i + 1) % 4 == 0 && (i + 1) != width {", "if (i + 1) % 8 == 0 && (i + 1) != width {"),
    ("h_bit_lastspace", "src/interp.rs", "if (i + 1) % 4 == 0 && (i + 1) != width {", "if (i + 1) % 4 == 0 {"),
    ("h_bit_flip",      "src/interp.rs", "& 1u32 != 0 { b'1' } else { b'0' }", "& 1u32 != 0 { b'0' } else { b'1' }"),
    # ---- container WRITE capture (classes 1..6 args) ----
    ("h_cap_tag3",      "src/interp.rs", "1..=6", "1..=5"),
    ("h_vecmat_sym2",   "src/interp.rs", "let vecmat = matches!(self.sym_of(syt).map(|s| s.shape),", "let vecmat = !matches!(self.sym_of(syt).map(|s| s.shape),"),
    # ---- flush_write container layout ----
    ("h_mmwsnp_off",    "src/interp.rs", "if *vecmat && self.mech[device].col != 1 {", "if false && *vecmat && self.mech[device].col != 1 {"),
    ("h_mmwsnp_all",    "src/interp.rs", "if *vecmat && self.mech[device].col != 1 {", "if *vecmat {"),
    ("h_rows_nonvec",   "src/interp.rs", "if *rows > 0 && *vecmat {", "if *rows > 0 {"),
    ("h_align_offby",   "src/interp.rs", "align_col = self.mech[device].col - blen;", "align_col = self.mech[device].col - blen - 1;"),
    ("h_align_none",    "src/interp.rs", "align_col = self.mech[device].col - blen;", "align_col = 1;"),
    ("h_firstbreak",    "src/interp.rs", "                            if r > 0 {", "                            if r > 1 {"),
    ("h_intwidth",      "src/interp.rs", 'format!("{:>11}", Scalar::to_integer(*el))', 'format!("{:>10}", Scalar::to_integer(*el))'),
    ("h_intleft",       "src/interp.rs", 'format!("{:>11}", Scalar::to_integer(*el))', 'format!("{:<11}", Scalar::to_integer(*el))'),
    ("h_inttoflt",      "src/interp.rs", 'let buf = if *is_int {\n                                format!("{:>11}", Scalar::to_integer(*el))', 'let buf = if false {\n                                format!("{:>11}", Scalar::to_integer(*el))'),
    ("h_majormin",      "src/interp.rs", "let buf = Scalar::format(els[(r * cols + c) as usize]);", "let buf = Scalar::format(els[(r * cols + c).saturating_sub(1) as usize]);"),
    ("h_colsmin",       "src/interp.rs", "                            for c in 0..*cols {", "                            for c in 0..cols.saturating_sub(1) {" ),
    ("h_rddest_ok",     "src/interp.rs", 'self.fail(ins, "H3b: WRITE reached a READ destination item".into());', "let _ = ins;"),
    # ---- precompute_arrayed_paragraphs ----
    ("h_para_smrk",     "src/interp.rs", "                boundary = i + 1;", "                boundary = i;"),
    ("h_para_notrail",  "src/interp.rs", "while j < n && (self.prog.instrs[j].opcode == OP_ADLP || self.prog.instrs[j].opcode == OP_IDLP) {",
                         "while false && (self.prog.instrs[j].opcode == OP_ADLP || self.prog.instrs[j].opcode == OP_IDLP) {"),
    ("h_para_imd16",    "src/interp.rs", "count = adlp.operands[0].data as i16 as i32;", "count = adlp.operands[0].data as u16 as i32;"),
    ("h_para_nochain",  "src/interp.rs", "if qual != QUAL_VAC && qual != QUAL_XPT {", "if qual != QUAL_VAC {"),
    ("h_para_allext",   "src/interp.rs", "&& self.prog.instrs[candidate - 1].index >= target_word", "&& self.prog.instrs[candidate - 1].index >= 0"),
    ("h_para_prevsfar", "src/interp.rs", "                    && !prev_is_whole_array_sfar\n", "\n"),
    ("h_para_noreg",    "src/interp.rs", "                    self.para_end[start] = j + 1;", "                    self.para_end[start] = j + 2;"),
    ("h_para_count0",   "src/interp.rs", "OP_DLPE && count > 0", "OP_DLPE && count >= 0"),
    ("h_slri_imdswap",  "src/interp.rs", "let count = slri.operands[0].data as i16 as i32;\n                    let unit_size = slri.operands[1].data as i16 as i32;",
                         "let count = slri.operands[1].data as i16 as i32;\n                    let unit_size = slri.operands[0].data as i16 as i32;"),
    ("h_slri_noterm",   "src/interp.rs", "&& self.prog.instrs[j].tag == slri.tag)", "&& self.prog.instrs[j].opcode == OP_ELRI)"),
    ("h_slri_unitneg",  "src/interp.rs", "if j < n && count > 0 && unit_size > 0 && j + 1 <= n {", "if j < n && count > 0 && unit_size != 0 && j + 1 <= n {"),
    # ---- run()/paragraph replay hook ----
    ("h_run_nohook",    "src/interp.rs", "            if para_e != NO_TARGET {", "            if false && para_e != NO_TARGET {"),
    ("h_run_idxout",    "src/interp.rs", "                self.arrayed_index = -1;\n                if !self.halted {\n                    self.pc = para_e;",
                         "                if !self.halted {\n                    self.pc = para_e;"),
    ("h_rep_halt",      "src/interp.rs", "        for idx in 0..count {\n            if self.halted {", "        for idx in 0..count {\n            if false {"),
    ("h_rep_unitoff",   "src/interp.rs", "outer_base + idx * unit_size } else { idx }", "outer_base + idx * unit_size + 1 } else { idx }"),
    ("h_rep_flatidx",   "src/interp.rs", "let level_base = if unit_size > 0 { outer_base + idx * unit_size } else { idx };", "let level_base = idx;"),
    ("h_rep_nestedall", "src/interp.rs", "if nested_end != NO_TARGET && nested_end <= end {", "if nested_end != NO_TARGET {"),
    ("h_rep_startreg",  "src/interp.rs", "                let nested_end = if self.pc == start {\n                    NO_TARGET", "                let nested_end = if false {\n                    NO_TARGET"),
    ("h_rep_idxouter",  "src/interp.rs", "self.run_arrayed_paragraph(p, ne, nc, nu, level_base);", "self.run_arrayed_paragraph(p, ne, nc, nu, outer_base);"),
    ("h_rep_restore",   "src/interp.rs", "                    self.pc = ne;\n                    self.arrayed_index = level_base;", "                    self.pc = ne;"),
    ("h_rep_pcstart",   "src/interp.rs", "            self.pc = start;\n            while self.pc < end && !self.halted {", "            while self.pc < end && !self.halted {"),
    # ---- BINT / CINT initializer guards ----
    ("h_bint_anykind",  "src/interp.rs", 'if !matches!(a, Value::Bits(_)) {\n                    self.fail(ins, "BINT: initializer is not BIT".into());', 'if false {\n                    self.fail(ins, "BINT: initializer is not BIT".into());'),
    ("h_bint_noqual",   "src/interp.rs", 'if o[0].qual != QUAL_SYT {\n                    self.fail(ins, "BINT: unsupported destination qualifier".into());', 'if false {\n                    self.fail(ins, "BINT: unsupported destination qualifier".into());'),
    # ---- container-family shapes (MTOM/VTOV/MADD) ----
    ("h_scale_never",   "src/interp.rs", "let to_double = ins.tag == 2;", "let to_double = false;"),
    ("h_scale_always",  "src/interp.rs", "let to_double = ins.tag == 2;", "let to_double = true;"),
    ("h_mtov_twoops",   "src/interp.rs", 'need_cnt!(1, "MTOM/VTOV");', 'need_cnt!(2, "MTOM/VTOV");'),
    ("h_xadd_swap",     "src/interp.rs", "if op == OP_MADD || op == OP_VADD {\n                            Scalar::add(*x, *y)", "if op == OP_MADD || op == OP_VADD {\n                            Scalar::sub(*y, *x)"),
    ("h_xadd_shapeeq",  "src/interp.rs", "if ea.len() != eb.len() {\n                    self.fail(ins, \"xADD/xSUB: operand shape mismatch\".into());", "if ea.len() > eb.len() + 4 {\n                    self.fail(ins, \"xADD/xSUB: operand shape mismatch\".into());"),
    ("h_madd_storepc",  "src/interp.rs", "                self.store_container_result(ins.index, els, ra, ca);", "                self.store_container_result(ins.index + 1, els, ra, ca);"),
    ("h_scale_store",   "src/interp.rs", "                self.store_container_result(ins.index, els, rows, cols);\n            }\n            OP_MNEG | OP_VNEG => {", "                self.store_container_result(ins.index + 1, els, rows, cols);\n            }\n            OP_MNEG | OP_VNEG => {"),
    # ---- taskctx cost table (H3b shared helper) ----
    ("h_cost_efor",     "src/taskctx.rs", "0x011 => 1, // EFOR", "0x011 => 2, // EFOR"),
    ("h_cost_sasn",     "src/taskctx.rs", "0x501 => 9, // SASN", "0x501 => 8, // SASN"),
    ("h_cost_iasn",     "src/taskctx.rs", "0x601 => 5, // IASN", "0x601 => 6, // IASN"),
    ("h_cost_4",        "src/taskctx.rs", "0x030 => 4,", "0x030 => 0,"),
    # ---- READALL (green: rdal, readall_fixed_width, read_eof_no_trailing_blank) ----
    ("h_rdal_notchar",  "src/interp.rs", "if class != 2 {\n                    self.fail(ins, format!(\n                        \"READALL({device}): item {i} is not CHARACTER", "if class != 6 {\n                    self.fail(ins, format!(\n                        \"READALL({device}): item {i} is not CHARACTER"),
    ("h_rdal_cap254",   "src/interp.rs", "let mut maxlen = 255usize;", "let mut maxlen = 254usize;"),
    ("h_rdal_wmax",     "src/interp.rs", "if dsym.hal_class == 2 && dsym.bit_width > 0 && (dsym.bit_width as usize) < maxlen {", "if dsym.hal_class == 2 && dsym.bit_width > 0 {"),
    ("h_rdal_eofempty", "src/interp.rs", "if buf.is_empty() && got_eof {", "if got_eof {"),
    ("h_para_dlnz",     "src/interp.rs", "if j < n && self.prog.instrs[j].opcode == OP_DLPE && count > 0 && i > 0", "if j < n && self.prog.instrs[j].opcode == OP_DLPE && count > 0 && i >= 0"),
    ("h_para_dup2",     "src/interp.rs", "self.para_unit[i + 1] = unit_size;", "self.para_unit[i + 1] = unit_size + 1;"),
    ("h_slri_imdq",     "src/interp.rs", "slri.operands[0].qual == QUAL_IMD", "slri.operands[0].qual == QUAL_SYT"),
    ("h_rep_execpc",    "src/interp.rs", "                } else {\n                    let ins = &self.prog.instrs[self.pc];\n                    self.exec_one(ins);\n                }\n            }\n        }\n    }", "                } else {\n                    self.pc += 1;\n                }\n            }\n        }\n    }"),
    ("h_rdal_nonl",     "src/interp.rs", "Some(b'\\n') => {\n                            line_consumed = true;\n                            break;\n                        }\n                        Some(c) => buf.push(c),", "Some(b'\\n') => { break; }\n                        Some(c) => buf.push(c),"),
    # ---- fscanf family / separators ----
    ("h_lf_noexp",      "src/interp.rs", "if matches!(self.stdin_peek(), Some(b'E') | Some(b'e')) {\n            let save = self.stdin_pos;", "if false {\n            let save = self.stdin_pos;"),
    ("h_lf_nodig",      "src/interp.rs", "        if !digits {\n            self.stdin_pos = start;\n            return None;\n        }", "        if false {\n            self.stdin_pos = start;\n            return None;\n        }"),
    ("h_sep_nocomma",   "src/interp.rs", "if require_separator && c == Some(b',') {\n            c = self.stdin_skip_ws();\n        }", "if false {\n            c = self.stdin_skip_ws();\n        }"),
    ("h_sep_semino",    "src/interp.rs", "if c == Some(b';') {\n            self.stdin_unget();\n            return 1; // TERMINATE\n        }", "if false {\n            self.stdin_unget();\n            return 1; // TERMINATE\n        }"),
    ("h_sep_nullno",    "src/interp.rs", "if c == Some(b',') {\n            self.stdin_unget();\n            return 2; // NULL\n        }", "if false {\n            self.stdin_unget();\n            return 2; // NULL\n        }"),
    # ---- RAF plumbing ----
    ("h_raf_recsize",   "src/interp.rs", "self.raf = Some((recsize, path.to_path_buf()));", "self.raf = Some((recsize + 1, path.to_path_buf()));"),
    # ---- READ value class routing ----
    ("h_read_bitsint",  "src/interp.rs", "Some(v) => Value::Bits(v as u32),", "Some(v) => Value::Int(v as i32),"),
    ("h_read_fanlast",  "src/interp.rs", "                    if have_last\n                        && op0.qual == QUAL_SYT\n                        && self.is_array_shaped(op0.data as usize)\n                    {", "                    if false {"),
    ("h_read_fanjump",  "src/interp.rs", "                                    self.arrayed_index = j as i32;", "                                    self.arrayed_index = i as i32;"),
    # ---- WRIT/READ capture guards ----
    ("h_cap_inactive",  "src/interp.rs", "if !self.io_pending.active {\n            self.fail(ins, \"READ/READALL outside of an XXST...XXND block\".into());", "if false {\n            self.fail(ins, \"READ/READALL outside of an XXST...XXND block\".into());"),
    ("h_bint_store",    "src/interp.rs", "                if !self.write_destination(&o[0], &a, ins) {\n                    self.pc = pc0 + 1;\n                    return false;\n                }\n            }\n\n            // ---- xASN family", "                if false && !self.write_destination(&o[0], &a, ins) {\n                    self.pc = pc0 + 1;\n                    return false;\n                }\n            }\n\n            // ---- xASN family"),
    ("h_ld_exp",        "src/interp.rs", "if matches!(self.stdin_peek(), Some(b'+') | Some(b'-')) {", "if false {"),
    ("h_cost_rows1",    "src/taskctx.rs", "if matrix_rows > 0", "if matrix_rows > 1"),
]


# Mutants proven SEMANTICALLY EQUIVALENT (documented in NOTES.md quirks):
# the mutated value is never consumed by any stock-observable output, so
# rc=0 is the correct outcome, not a coverage gap.
# Not proven-equivalent: COVERAGE holes, not behavior holes. These four
# are detected only by fixtures that are DEFERRED in oracle/h3b/manifest.tsv
# (documented unported pins), so the mutant output still byte-matches every
# GREEN case. They survived the branch-tip matrix too — that run was
# trivially red (manifest.tsv shipped truncated; queue10 restored it, which
# is what surfaced them honestly). Kill-owners to promote when the pins land:
#   h_cap_tag3     — READ vecmat tag-5/6 capture  (read_vecmat, read_vecmat_edge, read_array)
#   h_mmwsnp_all   — vecmat col-guard              (read_vecmat, read_vecmat_edge)
#   h_rows_nonvec  — vecmat multi-row capture      (read_vecmat_edge, read_array)
#   h_intwidth     — INTEGER {:>11} WRITE width    (vecmat WRITE is_int line; no green fixture emits it)
EXPECTED_SURVIVORS = set()

# Retired-superseded (q10 mount disposition): after the H3c scheduler mounted
# on H3b's run() loop, these mutation sites lost their live path on the q10
# tree — the panic-probe triage (q10-coverage-probe.json / NOTES "q10
# survivor disposition") showed the mutated statement executes 0 times under
# the 76-test suite. Each entry maps to the live site that now carries the
# behavior, or NO-LIVE-PATH when the whole feature is deferred. NOT counted
# as kills; counted in the retired bucket so the tally is closed and the
# harness exits 0 only with zero UNEXPLAINED survivors.
RETIRED_SUPERSEDED = {}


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
    # Shared target dir (opt-in, serial matrices only): the crate has zero
    # deps, so per-mutant rebuild is one crate — cold scratch targets made
    # the 76-table needlessly 4h+. NEVER share across CONCURRENT lanes.
    shared = os.environ.get("Q10_SHARED_TARGET")
    env = dict(os.environ,
               CARGO_TARGET_DIR=shared or os.path.join(scratch, "target"),
               RUST_TEST_THREADS="1")
    # Build-gate (adopted from poison_h3c.py @91f802d): a mutant that does
    # not COMPILE was previously counted as a kill (cargo test rc=101 covers
    # compile errors too). A non-compiling mutant tests nothing — SKIP it.
    with open(os.path.join(scratch, "build.err"), "wb") as berr:
        b = subprocess.run(["cargo", "build", "--tests", "-j2"], cwd=crate,
                           env=env, stdout=subprocess.DEVNULL, stderr=berr,
                           start_new_session=True, timeout=BUDGET_S)
    if b.returncode != 0:
        line = f"[{name}] SKIP (build-fail; mutant does not compile)"
        print(line); logf.write(line + "\n"); logf.flush()
        sweep_orphans(scratch)
        shutil.rmtree(scratch, ignore_errors=True)
        return None
    out_path = os.path.join(scratch, "cargo-test.out")
    sweep_orphans(scratch)
    with open(out_path, "wb") as outf:
        proc = subprocess.Popen(
            ["cargo", "test", "-j2", "--", "--test-threads=1"],
            cwd=crate, env=env, stdout=outf, stderr=subprocess.STDOUT,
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
    # Non-vacuity gate (q10): a verdict from zero executed tests is not a
    # verdict. Count executed tests from the captured stream.
    try:
        tout = open(out_path, errors="replace").read()
    except OSError:
        tout = ""
    n_tests = sum(int(m_) for m_ in re.findall(r"test result: \w+\. (\d+) passed", tout)) \
        + sum(int(m_) for m_ in re.findall(r"(\d+) failed", tout))
    if n_tests == 0 and rc == 0:
        kind = "VACUOUS-zero-tests"
    sweep_orphans(scratch)
    shutil.rmtree(scratch, ignore_errors=True)
    line = f"[{name}] rc={rc} ({kind}) tests={n_tests}"
    print(line); logf.write(line + "\n"); logf.flush()
    return rc


def main():
    lane, lanes, maxn = 0, 1, 0
    for a in sys.argv[2:]:
        if a.startswith("--lane="):
            lane, lanes = (int(x) for x in a.split("--lane=", 1)[1].split("/"))
        elif a.startswith("--max="):
            maxn = int(a.split("--max=", 1)[1])
    if "--verify" in sys.argv[2:] or "--verify" in sys.argv[1:2]:
        # Reassemble: union of all lane logs must equal the full table exactly.
        seen = {}
        for lf in sorted(glob.glob(LOG + ".lane*")):
            for m in re.finditer(r"^\[([\w]+)\] rc=(-?\d+)", open(lf).read(), re.M):
                nm = m.group(1)
                if nm in seen:
                    sys.exit(f"MERGE-FAIL: {nm} in both {seen[nm]} and {lf}")
                seen[nm] = lf
        table = {n for n, _, _, _ in MUTATIONS}
        missing, extra = table - set(seen), set(seen) - table
        if missing or extra:
            sys.exit(f"MERGE-FAIL missing={sorted(missing)} extra={sorted(extra)}")
        print(f"MERGE OK: {len(seen)}/{len(MUTATIONS)} mutants, no dupes, lanes reassemble to full table")
        return
    killed = total = retired = 0
    log = LOG + (f".lane{lane}" if lanes > 1 else "")
    with open(log, "w") as logf:
        survivors = []
        for i, (name, rel, old, new) in enumerate(MUTATIONS):
            if name in SKIP or i % lanes != lane:
                continue
            if maxn and total >= maxn:
                break
            if name in RETIRED_SUPERSEDED and os.environ.get("Q10_TRUST_RETIRE") == "1":
                # Push-gate fast path: trust the panic-probe triage evidence
                # (NOTES disposition table) without rebuilding each retired
                # mutant. Nightly runs leave this unset and re-verify LIVE.
                total += 1
                retired += 1
                logf.write(f"[{name}] retired-superseded (trust-retire): "
                           f"{RETIRED_SUPERSEDED[name]}\n")
                continue
            total += 1
            rc = run_mutant(name, rel, old, new, logf)
            if rc is None:
                total -= 1
                continue
            if rc != 0:
                killed += 1
                if name in RETIRED_SUPERSEDED:
                    logf.write(f"[{name}] WARN retired-but-killed: site still LIVE "
                               f"(retire note stale — see NOTES) \u2192 counted as kill\n")
            elif name in RETIRED_SUPERSEDED:
                retired += 1
                logf.write(f"[{name}] retired-superseded: {RETIRED_SUPERSEDED[name]}\n")
            elif name in EXPECTED_SURVIVORS:
                logf.write(f"[{name}] expected-equivalent survivor (see NOTES.md)\n")
            else:
                survivors.append(name)
        logf.write(f"KILLED={killed}/{total} RETIRED={retired} "
                   f"UNEXPLAINED={len(survivors)} DONE\n")
        if survivors:
            logf.write(f"SURVIVORS: {' '.join(survivors)}\n")
    print(f"KILLED={killed}/{total} RETIRED={retired} UNEXPLAINED={len(survivors)}")
    if survivors:
        print("SURVIVORS:", " ".join(survivors))
        sys.exit(1)


if __name__ == "__main__":
    main()
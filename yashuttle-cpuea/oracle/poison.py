#!/usr/bin/env python3
"""Mutation sweep for yashuttle-cpuea (#48 row 13, sw-149; RAGC #48 P0
rebuild of oracle/poison.sh, same mutants, per the models-io2 house
template): scratch-copy isolation — the crate is copied to a mkdtemp
under SCRATCH_ROOT and mutants are written THERE; zero live-checkout
writes (was: cp-backup /tmp/poison_backup.$$ restored only on the happy
path).  Timeout+killpg per mutant (the shell had none); hang counts as
KILLED (house convention).  Baseline gate + len(selected)>0 guard: a
sweep that tested nothing exits 2, never 0.  Unique per-run default log
logs/sw155_poison_cpuea.<pid>.log (was: fixed shared logs/sw149_poison.log).

usage: python3 oracle/poison.py [name-substring]     (POISON_LOG= overrides log)
"""
import os, shutil, signal, subprocess, sys, tempfile

CRATE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
LOG = os.environ.get("POISON_LOG") or os.path.join(
    CRATE, "logs", f"sw155_poison_cpuea.{os.getpid()}.log")
TIMEOUT_S = 600

# (name, file, old, new) — old must occur EXACTLY ONCE (pre-flight below).
MUTANTS = [
    ("P01_ic16_sub", "src/cpu.rs",
     "self.psw.ic16().wrapping_sub(pea), OPTYPE_BRCH",
     "self.psw.ic16().wrapping_add(pea), OPTYPE_BRCH"),
    ("P02_b3_noexpand", "src/cpu.rs",
     "ea = self.g_expand(pea, v.op_type);", "ea = pea;"),
    ("P03_no_dse", "src/cpu.rs",
     "let has_dse = v.df_has(b'b') && b != 3;", "let has_dse = false;"),
    ("P04_xc_flip", "src/cpu.rs",
     "let ea16 = if xc == 0 { (address16 + regx) & 0xffff } else { address16 };",
     "let ea16 = if xc == 1 { (address16 + regx) & 0xffff } else { address16 };"),
    ("P05_effdsr", "src/cpu.rs",
     "let eff_dsr = if c == 0 { ptr_dsr } else { self.psw.dsr() };",
     "let eff_dsr = self.psw.dsr();"),
    # NB: bare `(self.r(idx) >> 16) << (v.index_width - 1);` occurs 8x (4 in
    # g_ea, 4 in g_ea_16) and the old shell's replace-first hit g_ea; anchor
    # pinned to the g_ea site (next line) so pre-flight can demand ==1.
    ("P06_regx_align", "src/cpu.rs",
     "let regx = (self.r(idx) >> 16) << (v.index_width - 1);\n"
     "                        ea = self.ea_expand(pea + regx, v.op_type, has_dse, dse_val);",
     "let regx = (self.r(idx) >> 16) << (v.addr_width - 1);\n"
     "                        ea = self.ea_expand(pea + regx, v.op_type, has_dse, dse_val);"),
    # NB: (ea+modifier)&0xffff already exists in g_ea_16 (2 sites total);
    # pinned to the g_ea site (comment above it) so pre-flight can demand ==1.
    ("P07_writeback_ea", "src/cpu.rs",
     "// field (raw MS-16 bits), not onto the EA.\n"
     "                        let modified_addr = ((self.r(idx) >> 16) + modifier) & 0xffff;",
     "// field (raw MS-16 bits), not onto the EA.\n"
     "                        let modified_addr = (ea + modifier) & 0xffff;"),
    ("P08_cc_lt_flip", "src/cpu.rs",
     "} else if s1 < s2 {", "} else if s1 > s2 {"),
    # NOTE: `<` -> `<=` is an EQUIVALENT mutant (unreachable: s1==s2 is
    # caught by the first branch) — it must NOT be expected to die.
    # Retargeted 2026-12-14.
    ("P09_expand_dsr_bsr", "src/cpu.rs",
     "return (self.psw.dsr() << 15) + (ea & 0x7fff);\n            } else {\n                return (self.psw.bsr() << 15) + (ea & 0x7fff);",
     "return (self.psw.bsr() << 15) + (ea & 0x7fff);\n            } else {\n                return (self.psw.dsr() << 15) + (ea & 0x7fff);"),
    ("P10_ea16_mask", "src/cpu.rs",
     "ea = (indirect_hw + regx) & 0xffff;", "ea = indirect_hw + regx;"),
    # NOTE: the g_ea_16 SRS-tail `& 0xffff` is DEAD vs this corpus (max
    # base+disp = 65405 across all 4000 ea16 fixtures) — dropping it
    # survives; P10 retargeted to the indexed-indirect sum where the mask
    # IS live (regx can reach 0x3fffc).
    ("P11_cclogical", "src/cpu.rs",
     "self.psw.set_cc(if result == 0 { 0 } else { 3 });",
     "self.psw.set_cc(if result == 0 { 3 } else { 0 });"),
    ("P12_shiftcnt", "src/cpu.rs", "if ins_bits > 55 {", "if ins_bits > 54 {"),
    ("P13_pb_shift_first", "src/pb.rs",
     "let shift = if last_idx == -1 { w1.len() as i32 } else { w1.len() as i32 - last_idx - 1 };",
     "let mut first_idx = -1i32; for (i2, &w) in w1.iter().enumerate() { if w == ci { first_idx = i2 as i32; break; } } let shift = if first_idx == -1 { w1.len() as i32 } else { w1.len() as i32 - first_idx - 1 };"),
    ("P14_get32_mask", "src/mem.rs",
     "let addr = (addr & 0x7_fffe) as u32;", "let addr = (addr & 0x7_ffff) as u32;"),
]


def run_tests(crate_dir, target_dir):
    env = dict(os.environ, CARGO_TARGET_DIR=target_dir, RUST_TEST_THREADS="1")
    p = subprocess.Popen(["cargo", "test", "-q", "-j2"], cwd=crate_dir,
                         env=env, stdout=subprocess.DEVNULL,
                         stderr=subprocess.DEVNULL, start_new_session=True)
    try:
        return p.wait(timeout=TIMEOUT_S)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return "TIMEOUT"


def main():
    filt = sys.argv[1] if len(sys.argv) > 1 else ""
    sel = [m for m in MUTANTS if not filt or filt in m[0]]
    if not sel:
        print(f"filter '{filt}' selected 0 mutants"); return 2
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    sc = tempfile.mkdtemp(prefix="cpuea-poison.", dir=SCRATCH)
    dst = os.path.join(sc, "crate")
    tgt = os.path.join(sc, "target")
    with open(LOG, "w") as log:
        try:
            shutil.copytree(CRATE, dst,
                            ignore=shutil.ignore_patterns("target", ".git", "logs"))
            # whole-table anchor pre-flight: each anchor occurs EXACTLY once
            # (==1, not >=1: a first-hit replace on a dup anchor silently
            # picks the wrong site — P06/P07 carry pinned multi-line anchors)
            for name, f, old, _new in sel:
                c = open(os.path.join(dst, f)).read().count(old)
                assert c == 1, f"{name}: anchor found {c}x in {f}"
            rc = run_tests(dst, tgt)
            line = f"[baseline] rc={rc}"
            print(line, flush=True); log.write(line + "\n"); log.flush()
            if rc != 0:
                log.write("baseline red; sweep aborted\n"); return 2
            killed = survived = 0
            for name, f, old, new in sel:
                path = os.path.join(dst, f)
                s = open(path).read()
                try:
                    open(path, "w").write(s.replace(old, new, 1))
                    rc = run_tests(dst, tgt)
                finally:
                    open(path, "w").write(s)  # belt-and-braces (scratch-local)
                if rc == 0:
                    line = f"[{name}] SURVIVED"; survived += 1
                else:
                    line = f"[{name}] rc={rc} KILLED"; killed += 1
                print(line, flush=True); log.write(line + "\n"); log.flush()
            rep = (f"{killed}/{killed + survived} killed "
                   f"(+0 proven-equivalent expected survivors)")
            print(rep); log.write(rep + "\n")
            log.write("DONE\n")
            return 1 if survived else 0
        finally:
            shutil.rmtree(sc, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())

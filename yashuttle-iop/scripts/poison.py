#!/usr/bin/env python3
"""Poison matrix for yashuttle-iop (fleet precedent: yashuttle-mdm/scripts/poison.py).
Each mutation must turn `cargo test` red (rc=101). Anchors implement the
NOTES.md P01-P13 recipes verbatim. P02/P06/P07 are proven-equivalent /
dead-arm survivors (see NOTES "Survivor proofs"); they do not count as
failures.

Concurrency-safe by construction: one UNIQUE scratch dir per invocation
(tempfile.mkdtemp), one CARGO_TARGET_DIR shared only across that run's
mutants, mutants run strictly sequentially with -j2, RUST_TEST_THREADS=1,
scratch removed only after the whole matrix finished. Each cargo run gets
its own process group (start_new_session) and is killpg'd on timeout so an
orphan cargo can never hold the build lock. Timeout counts as a kill.
Run AFTER any cargo test has finished — never concurrently.
"""
import os, os.path as P, shutil, signal, subprocess, sys, tempfile

SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()

MUTS = [
    ("P01_lbb_lbp_bucket", "src/msc.rs",
     "let at = e == 22 || e == 24; // @LBB@ / @LBP@",
     "let at = e % 2 == 1;"),
    ("P02_msc_long_gate", "src/msc.rs",
     "if hw1 >> 12 == 0xf {",
     "if true {"),
    ("P03_bce_errterm_silent", "src/bce.rs",
     "    iop_bce_error_terminate(iop, iop.cur_pe, BST_I);\n}",
     "}"),
    ("P04_rdli_incr", "src/bce.rs",
     "let count = df(v, b'c') + 1;\n            let base = t.ls32(p, 2, 3);\n            if iop_bce_receive(t, base, count) {\n                incr_nia(t, 2);",
     "let count = df(v, b'c') + 1;\n            let base = t.ls32(p, 2, 3);\n            if iop_bce_receive(t, base, count) {\n                incr_nia(t, 1);"),
    ("P05_mto_tick", "src/iop.rs",
     "const MTO_TICK_US: f64 = 16.5;",
     "const MTO_TICK_US: f64 = 33.0;"),
    ("P06_floor_ge", "src/iop.rs",
     "if t > iop.recv_timeout_floor_us {",
     "if t >= iop.recv_timeout_floor_us {"),
    ("P07_dma_protect", "src/iop.rs",
     "iop.cpu.main_storage.set16(req.addr, data, false); // bypasses protection",
     "iop.cpu.main_storage.set16(req.addr, data, true);"),
    ("P08_cmdi_iuar_gated", "src/bce.rs",
     "            t.set_ls32(p, 2, 5, df(v, b'u')); // IUAR loaded even when xmit disabled\n            if proc_get(&t.reg_xmit_ena, t.cur_pe) != 0 {",
     "            if proc_get(&t.reg_xmit_ena, t.cur_pe) != 0 {\n                t.set_ls32(p, 2, 5, df(v, b'u'));"),
    ("P09_wd_mask", "src/iop.rs",
     "const WD_COUNT_MASK: u32 = 0xfff;",
     "const WD_COUNT_MASK: u32 = 0x7ff;"),
    ("P10_master_reset_inta", "src/iop.rs",
     "iop.reg_interrupts.regs[0].set32(kept | INTA_CM_IDLE);",
     "iop.reg_interrupts.regs[0].set32(kept);"),
    ("P11_ltoi_cell", "src/bce.rs",
     "t.set_ls32(p, 1, 3, df(v, b'd')); // MTO (== ACC hi cell — stock collision)",
     "t.set_ls32(p, 1, 2, df(v, b'd'));"),
    ("P12_iohost_nopop", "src/iohost.rs",
     "        lines.pop(); // the JS's .pop()",
     "        /*poisoned*/"),
    ("P13_lh_nosignext", "src/msc.rs",
     "set_acc(t, sign_extend(v1, 16) as u32);",
     "set_acc(t, v1);"),
]

def cargo_test(dst, env, timeout=900):
    p = subprocess.Popen(["cargo", "test", "-q", "-j2"], cwd=dst,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         env=env, start_new_session=True)
    try:
        return p.wait(timeout)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)  # orphan cargo must not hold the lock
        p.wait()
        return "TIMEOUT"

def main():
    only = set(sys.argv[1:])  # optional: run a named subset (resume support)
    src = P.dirname(P.dirname(P.abspath(__file__)))
    scratch = tempfile.mkdtemp(prefix="iop-poison-", dir=SCRATCH)
    dst = P.join(scratch, "crate")
    shutil.copytree(src, dst, ignore=shutil.ignore_patterns("target"))
    with open(P.join(dst, "Cargo.toml"), "a") as f:
        f.write("\n[workspace]\n")  # detach from the ragc fleet workspace
    target = P.join(scratch, "target")  # shared by this run's mutants only
    env = {**os.environ,
           "PATH": os.path.expanduser("~/.cargo/bin:") + os.environ["PATH"],
           "CARGO_TARGET_DIR": target,
           "RUST_TEST_THREADS": "1"}
    log = os.path.expanduser("~/.hermes/cache/scratch/logs")
    os.makedirs(log, exist_ok=True)
    results = []
    try:
        with open(P.join(log, "sw149_iop_poison.log"), "w") as lg:
            for name, rel, old, new in MUTS:
                if only and name not in only:
                    continue
                p = P.join(dst, rel)
                s = open(p).read()
                if s.count(old) != 1:
                    line = f"[{name}] ANCHOR-MISS ({s.count(old)} hits)"
                else:
                    open(p, "w").write(s.replace(old, new, 1))
                    rc = cargo_test(dst, env)
                    line = f"[{name}] rc={rc} (test)"
                    open(p, "w").write(s)  # restore source; target dir stays warm
                results.append(line)
                lg.write(line + "\n"); lg.flush(); print(line, flush=True)
            lg.write("DONE\n")
    finally:
        shutil.rmtree(scratch, ignore_errors=True)
    proven = {"P02_msc_long_gate", "P06_floor_ge", "P07_dma_protect"}  # NOTES survivor proofs
    bad = [r for r in results
           if "rc=101" not in r and "rc=TIMEOUT" not in r
           and r[1:].split("]")[0] not in proven]
    kills = len(results) - len([r for r in results if "rc=101" not in r and "rc=TIMEOUT" not in r])
    print(f"kills {kills}/{len(results)}; proven survivors {sorted(proven)}; "
          f"UNPROVEN SURVIVORS/ERRORS:", bad if bad else "none")
    return 1 if bad else 0

if __name__ == "__main__":
    sys.exit(main())

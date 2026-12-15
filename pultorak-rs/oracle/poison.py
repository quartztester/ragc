#!/usr/bin/env python3
"""sw-155 pultorak-rs poison matrix (#48 row 12, harness hygiene) — extends
sw-148 (which replaced the dead-on-master oracle/poison.sh: every line was
prefixed `cd ... || exit 9`, so all 13 mutants silently ran zero) with the
write_shift transpose and runner co-run glue (p19–p21).

Rebuilt on the house python template (yashuttle-timing shape): one literal
mutation per run into pultorak-rs/src/*.rs; each MUST turn at least one
cargo test red. Whole-table anchor pre-flight requires each pattern
exactly once, then restores from a byte backup. Each mutant gets its own
CARGO_TARGET_DIR in a fresh mkdtemp under SCRATCH_ROOT; cargo runs in its
own session and a wall-timeout SIGKILLs the whole process group (killpg).
Silent-zero guards (none existed in poison.sh): empty mutant table, empty
name-filter selection, and a failing baseline suite all exit nonzero.
Log: <crate>/logs/sw155_poison_pultorak.log (unique name; the old
sw148_poison.log collided with universe-rs), `[NAME] rc=N ...` lines,
terminated by DONE. Not a fleet-wide tool — this crate only.

Usage:  poison.py [name-substring ...]   (no args = full table)
"""
import os, shutil, signal, subprocess, sys, tempfile

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CRATE = os.path.join(REPO, "pultorak-rs")
SRC = os.path.join(CRATE, "src")
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
LOG = os.path.join(CRATE, "logs", "sw155_poison_pultorak.log")
TIMEOUT_S = 900

REGS = "regs.rs"
SUBS = "subsystems.rs"
EPROM = "eprom.rs"
RUNNER = "runner.rs"

# (name, file, old, new) — every `old` must occur EXACTLY once (asserted).
MUTATIONS = [
    # --- regs.rs: bit-field / transpose core ---
    ("p01_reg_read_field_lsb_off", REGS,
     "(self.slave >> (lsb - 1)) & build_mask((msb - lsb) + 1)",
     "(self.slave >> lsb) & build_mask((msb - lsb) + 1)"),
    ("p02_reg_write_field_lsb_off", REGS,
     "let fmask = build_mask((msb - lsb) + 1) << (lsb - 1);",
     "let fmask = build_mask((msb - lsb) + 1) << lsb;"),
    # write_shift BX-keep and D0-force-zero are NEVER dynamically active on
    # this fixture corpus (instrumented probe: zero hits; written proof in
    # NOTES.md). Kept in the table as EXPECTED_EQUIV so a future deck that
    # exercises them will surface a real KILL.
    ("p03_writeshift_d0_forces_zero", REGS,
     "        let mut out = self.master;\n        for i in 0..16usize {\n            if ib[i] == line::BX {\n                continue;\n            }\n            let ob = 16 - i as u32;\n            let obmask = 1u32 << (ob - 1);\n            out &= !obmask;\n            if ib[i] == line::D0 {\n                continue;\n            }",
     "        let mut out = self.master;\n        for i in 0..16usize {\n            if ib[i] == line::BX {\n                continue;\n            }\n            let ob = 16 - i as u32;\n            let obmask = 1u32 << (ob - 1);\n            out &= !obmask;"),
    # --- subsystems.rs: CP pulse list ---
    ("p04_assert_skip_slot0", SUBS,
     "if m.cp[i] == NO_PULSE {",
     "if i >= 1 && m.cp[i] == NO_PULSE {"),
    ("p05_clear_keep_slot0", SUBS,
     "    for i in 0..MAXPULSES {\n        m.cp[i] = NO_PULSE;\n    }",
     "    for i in 1..MAXPULSES {\n        m.cp[i] = NO_PULSE;\n    }"),
    # --- subsystems.rs: TPG state machine ---
    ("p06_srlse_wait_swap", SUBS,
     "            SRLSE => {\n                if m.mon.step == 0 {\n                    WAIT\n                } else {\n                    SRLSE\n                }\n            }",
     "            SRLSE => {\n                if m.mon.step == 0 {\n                    SRLSE\n                } else {\n                    WAIT\n                }\n            }"),
    ("p07_wait_exit_conj", SUBS,
     "                if m.mon.step != 0 || m.mon.run != 0 {",
     "                if m.mon.step != 0 && m.mon.run != 0 {"),
    # --- subsystems.rs: CPM A/B/C matrix ---
    # stock quirk: TP1 falls through to TP5 (SBWG/INH/CLINH ride TP1).
    ("p08_tp1_fallthrough_removed", SUBS,
     "            assert_pulse(m, CLISQ);\n            cpm_tp5(m);",
     "            assert_pulse(m, CLISQ);"),
    # stock quirk: CLINH1 is NEVER asserted in TP12 (`instruction assert(CLINH1);`
    # parses as a declaration). "Fixing" it must break oracle parity.
    ("p09_clinh1_quirk_fixed", SUBS,
     "                // (Mirror of oracle patch 2 in oracle/build.sh; poison-tested.)",
     "                // (Mirror of oracle patch 2 in oracle/build.sh; poison-tested.)\n                assert_pulse(m, CLINH1);"),
    # --- subsystems.rs: dispatch constants / write pulses ---
    ("p13_wsq_shift11", SUBS,
     "m.regs[R_SQ].write(m.write_bus >> 12)",
     "m.regs[R_SQ].write(m.write_bus >> 11)"),
    # R2000 arm fires every PWRON (WB|R2000 -> B); unlike R1C it is
    # reachable under the agc deck opcode profile (R1C is NOT — see NOTES).
    ("p14_r2000_const", SUBS,
     "R2000 => 0o002000 | r,",
     "R2000 => 0o004000 | r,"),
    ("p15_wp_g15_gate_off", SUBS,
     "    if is_asserted(m, RG) {\n        let g15 = m.regs[R_G15].read();",
     "    if false && is_asserted(m, RG) {\n        let g15 = m.regs[R_G15].read();"),
    ("p16_sbwg_parity_zero", SUBS,
     "    let p = m.mem_parity_bus;\n    m.regs[R_G15].write(p);",
     "    let p = m.mem_parity_bus;\n    let _ = p;\n    m.regs[R_G15].write(0);"),
    ("p17_keypress_dsrupt", SUBS,
     "    m.rupt[KEYRUPT] = 1;",
     "    m.rupt[DSRUPT] = 1;"),
    ("p18_f10_pcell_time2", SUBS,
     "                m.pc_up[PC_TIME1] = 1;",
     "                m.pc_up[PC_TIME2] = 1;"),
    # --- eprom.rs: S-record loaders ---
    ("p10_eprom_poslogic", EPROM,
     "eprom[addr as usize] = (!data) & 0xff;",
     "eprom[addr as usize] = data;"),
    ("p11_eprom_addr_stride2", EPROM,
     "            eprom[addr as usize] = (!data) & 0xff;\n            addr += 1;",
     "            eprom[addr as usize] = (!data) & 0xff;\n            addr += 2;"),
    ("p12_hl_merge_swapped", EPROM,
     "    load_eprom(h, &mut load_buf, true)?;\n    load_eprom(l, &mut load_buf, false)?;",
     "    load_eprom(h, &mut load_buf, false)?;\n    load_eprom(l, &mut load_buf, true)?;"),
    # --- regs.rs: write_shift live transpose (p03's BX/D0 branches are
    # corpus-dead; the bit-order reverse here IS live on CONV_WLP/WP writes) ---
    ("p19_writeshift_reverse_transpose", REGS,
     "        let mut out = self.master;\n        for i in 0..16usize {\n            if ib[i] == line::BX {\n                continue;\n            }\n            let ob = 16 - i as u32;",
     "        let mut out = self.master;\n        for i in 0..16usize {\n            if ib[i] == line::BX {\n                continue;\n            }\n            let ob = 1 + i as u32;"),
    # --- runner.rs: co-run glue (event injection + stock pre-loop state) ---
    ("p20_runner_event_off_by_one", RUNNER,
     "            if e.cyc != cyc {",
     "            if e.cyc != cyc + 1 {"),
    ("p21_runner_preloop_state_skip", RUNNER,
     "    // stock main(): genAGCStates() once before the loop\n    gen_agc_states(&mut m);",
     "    // stock main(): genAGCStates() once before the loop"),
]

# Mutants proven behaviourally equivalent on the whole fixture corpus
# (written proof in NOTES.md); they log as SURVIVED-EQUIVALENT and do NOT
# fail the sweep. Any OTHER survivor fails it (silent-zero discipline).
EXPECTED_EQUIV = {"p03_writeshift_d0_forces_zero"}

def run_tests(target_dir):
    tmp = os.path.join(target_dir, "tmp")  # fresh TMPDIR: stale TMPDIR kills rustdoc
    os.makedirs(tmp, exist_ok=True)
    env = dict(os.environ, CARGO_TARGET_DIR=target_dir, TMPDIR=tmp,
               RUST_TEST_THREADS="1")
    p = subprocess.Popen(["cargo", "test", "-j2", "-p", "pultorak-rs", "--offline"],
                         cwd=REPO, env=env, stdout=subprocess.DEVNULL,
                         stderr=subprocess.DEVNULL, start_new_session=True)
    try:
        return p.wait(timeout=TIMEOUT_S)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)  # hang == killed; no orphan lock
        p.wait()
        return "TIMEOUT(hang)"

def main():
    assert len(MUTATIONS) > 0, "empty mutant table (silent-zero guard)"
    selected = MUTATIONS
    if len(sys.argv) > 1:
        selected = [m for m in MUTATIONS if any(s in m[0] for s in sys.argv[1:])]
        if not selected:  # 0-match filter must be loud, not a silent exit 0
            print(f"ERROR: name filter {sys.argv[1:]} matched 0 of "
                  f"{len(MUTATIONS)} mutants", file=sys.stderr)
            return 2
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    # whole-table anchor pre-flight: each pattern exactly once before anything runs
    for name, f, old, new in MUTATIONS:
        c = open(os.path.join(SRC, f)).read().count(old)
        assert c == 1, f"{name}: anchor found {c}x in {f}"
    backup = LOG + ".srcbak"
    shutil.rmtree(backup, ignore_errors=True)
    shutil.copytree(SRC, backup)
    results = []
    try:
        # baseline gate: the stock suite must be green before any mutant runs
        sc = tempfile.mkdtemp(prefix="pultorak-poison.baseline.", dir=SCRATCH)
        try:
            base_rc = run_tests(os.path.join(sc, "target"))
        finally:
            shutil.rmtree(sc, ignore_errors=True)
        if base_rc != 0:
            print(f"BASELINE FAILED rc={base_rc}; refusing mutant sweep",
                  file=sys.stderr)
            return 3
        for name, f, old, new in selected:
            path = os.path.join(SRC, f)
            s = open(path).read()
            open(path, "w").write(s.replace(old, new, 1))
            sc = tempfile.mkdtemp(prefix=f"pultorak-poison.{name}.", dir=SCRATCH)
            try:
                rc = run_tests(os.path.join(sc, "target"))
            finally:
                shutil.rmtree(sc, ignore_errors=True)
                shutil.rmtree(SRC); shutil.copytree(backup, SRC)
            results.append((name, rc))
    finally:
        shutil.rmtree(backup, ignore_errors=True)
    with open(LOG, "w") as fh:
        bad = 0
        for name, rc in results:
            line = f"[{name}] rc={rc}"
            if rc == 0:
                if name in EXPECTED_EQUIV:
                    line += "  SURVIVED-EQUIVALENT (proof: NOTES.md)"
                else:
                    line += "  SURVIVED-VISIBLE"
                    bad += 1
            print(line); fh.write(line + "\n")
        fh.write(f"{len(results) - bad}/{len(results)} killed\n")
        fh.write("DONE\n")
        print(f"{len(results) - bad}/{len(results)} killed")
        return 1 if bad else 0

if __name__ == "__main__":
    sys.exit(main())

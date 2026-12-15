#!/usr/bin/env python3
"""Mutation sweep for yashuttle-age (#48 row 13, batch sw-150, preamble v2).

Isolation: every mutant gets a fresh mkdtemp copy of the crate and its own
CARGO_TARGET_DIR; cargo runs with -j2 and RUST_TEST_THREADS=1, started in a
new session so a wall-timeout kills the WHOLE process group (killpg). A
timeout counts as KILLED (hang = a dead mutant). Sequential — never runs
concurrently with any other cargo test on a shared tree.

Run from anywhere:  python3 oracle/poison.py [logfile]
Exit 0 iff every mutant died.
"""
import os
import shutil
import signal
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # crate root
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
LOG = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "logs", "sw150_poison.log")
TIMEOUT_S = 420

# (name, file, old, new) — one semantic flip each; every one must turn
# cargo test (goldens + unit tests) red.
MUTATIONS = [
    # --- PSW bit layout (regmem.c descriptors) ---
    ("P01_regset_shift", "src/psw.rs",
     "((psw2 >> 19) & 1)", "((psw2 >> 18) & 1)"),
    ("P02_nia_expand_shift", "src/psw.rs",
     "(bsr << 15) | (nia16 & 0x7FFF)", "(bsr << 14) | (nia16 & 0x7FFF)"),
    ("P03_cc_shift", "src/psw.rs",
     "(psw1 >> 14) & 3", "(psw1 >> 13) & 3"),
    ("P04_wait_bit", "src/psw.rs",
     "*psw2 |= 1 << 17;", "*psw2 |= 1 << 16;"),
    ("P05_nia_sector", "src/psw.rs",
     "let sector = (v >> 15) & 0xF;", "let sector = (v >> 14) & 0xF;"),
    # --- protect bitmap packing (MSB-first) ---
    ("P06_protect_pack_lsb", "src/dump.rs",
     "byte = (byte << 1) | (v as u8);", "byte |= (v as u8) << (a & 7);"),
    ("P07_protect_unpack_lsb", "src/load.rs",
     "let v = byte & (0x80 >> (a & 7)) != 0;", "let v = byte & (0x01 << (a & 7)) != 0;"),
    # --- deadline rebasing (durations travel, absolutes don't) ---
    ("P08_delay_rebase_sign", "src/load.rs",
     "b.delay_until_us = m.elapsed_time_us + as_number(Some(t), 0.0);",
     "b.delay_until_us = m.elapsed_time_us - as_number(Some(t), 0.0);"),
    ("P09_recv_rebase_sign", "src/load.rs",
     "b.recv_since_us = m.elapsed_time_us - as_number(Some(t), 0.0);",
     "b.recv_since_us = m.elapsed_time_us + as_number(Some(t), 0.0);"),
    # --- load quirk arms ---
    ("P10_delayactive_quirk_boolonly", "src/load.rs",
     "b.delay_active = matches!(t, Value::Bool(true));",
     "if let Value::Bool(x) = t { b.delay_active = x; }"),
    ("P11_counter1_default_stopped", "src/load.rs",
     "Some(Value::Bool(b)) => *b,\n        _ => true,",
     "Some(Value::Bool(b)) => *b,\n        _ => false,"),
    ("P12_dma_bce_clamp_gone", "src/load.rs",
     "bce: if (1..=24).contains(&bce_num) { bce_num } else { -1 },",
     "bce: bce_num,"),
    ("P13_r_wrong_regset", "src/load.rs",
     "m.reg_files[gr_set][i] = state_word(arr_get(r, i), 0);",
     "m.reg_files[0][i] = state_word(arr_get(r, i), 0);"),
    ("P20_dma_order_reversed", "src/load.rs",
     "m.dma.push(crate::machine::DmaEntry {",
     "m.dma.insert(0, crate::machine::DmaEntry {"),
    # --- dump formats / extents ---
    ("P14_ls_pages_short", "src/dump.rs",
     "for pg in 0..26 {", "for pg in 0..25 {"),
    ("P15_hex_uppercase", "src/dump.rs",
     r'''w!(f, "    \"halt\": \"{:08x}\",\n", m.reg_halt);''',
     r'''w!(f, "    \"halt\": \"{:08X}\",\n", m.reg_halt);'''),
    ("P16_timer_precision", "src/dump.rs",
     r'''w!(f, "    \"timerAccumUs\": {:.6},\n", m.timer_accum_us);''',
     r'''w!(f, "    \"timerAccumUs\": {:.3},\n", m.timer_accum_us);'''),
    ("P17_recvelapsed_swap", "src/dump.rs",
     "m.elapsed_time_us - b.recv_since_us,", "b.recv_since_us - m.elapsed_time_us,"),
    ("P18_wdsince_swap", "src/dump.rs",
     "m.elapsed_time_us - m.wd_last_us", "m.wd_last_us - m.elapsed_time_us"),
    ("P19_busfree_norebase", "src/dump.rs",
     "m.bus_free_us[i] - m.elapsed_time_us", "m.bus_free_us[i]"),
    ("P22_int_flag_renamed", "src/dump.rs",
     '("age", ip.age),', '("ext1", ip.age),'),
    # --- snapshot ---
    ("P21_snapshot_regset_ignored", "src/regs.rs",
     "r: m.reg_files[gr],", "r: m.reg_files[0],"),
]


def run_mutant(name, rel, old, new, log):
    work = tempfile.mkdtemp(prefix="yage-poison.", dir=SCRATCH)
    crate = os.path.join(work, "crate")
    try:
        # per-directory basename patterns: "build" prunes oracle/build
        # (the 300 MB libyaGPC2.a), "target" any cargo target dir
        shutil.copytree(
            ROOT, crate,
            ignore=shutil.ignore_patterns("target", "logs", ".git", "build"),
        )
        path = os.path.join(crate, rel)
        with open(path) as f:
            src = f.read()
        if src.count(old) != 1:
            line = f"[{name}] ANCHOR-FAIL (count={src.count(old)}, want 1)"
            log.write(line + "\n"); log.flush()
            print(line)
            return False
        with open(path, "w") as f:
            f.write(src.replace(old, new, 1))
        env = dict(os.environ,
                   CARGO_TARGET_DIR=os.path.join(work, "target"),
                   RUST_TEST_THREADS="1")
        p = subprocess.Popen(
            ["cargo", "test", "-j2", "--quiet"],
            cwd=crate, env=env,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        try:
            rc = p.wait(timeout=TIMEOUT_S)
        except subprocess.TimeoutExpired:
            os.killpg(os.getpgid(p.pid), signal.SIGKILL)
            p.wait()
            line = f"[{name}] rc=timeout KILLED (killpg)"
            log.write(line + "\n"); log.flush()
            print(line, flush=True)
            return True
        status = "KILLED" if rc != 0 else "SURVIVED"
        line = f"[{name}] rc={rc} {status}"
        log.write(line + "\n"); log.flush()
        print(line, flush=True)
        return rc != 0
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main():
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    # whole-table anchor pre-flight: exactly one occurrence per anchor before
    # any mutant runs — a dup anchor is silent until it kills the wrong site.
    for name, rel, old, new in MUTATIONS:
        c = open(os.path.join(ROOT, rel)).read().count(old)
        assert c == 1, f"{name}: anchor found {c}x in {rel}"
    failures = 0
    with open(LOG, "w") as log:
        for name, rel, old, new in MUTATIONS:
            if not run_mutant(name, rel, old, new, log):
                failures += 1
        summary = f"poison: {len(MUTATIONS) - failures} killed, {failures} survived"
        log.write(summary + "\n")
        print(summary)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Mutation matrix for yashuttle-models-io (preamble v2 hard rule b).

Each mutant is ONE anchor edit to the Rust port; a mutant is KILLED when
the co_run suite diverges from a stock-C golden.  The crate is copied to
a unique mkdtemp scratch OUTSIDE the ragc workspace (the crate is not a
workspace member until merge, so cargo refuses to build it in-tree), with
its own CARGO_TARGET_DIR; every cargo run is a start_new_session process
group and a timeout KILLS THE WHOLE GROUP.  Mutants run sequentially and
the scratch is rebuilt from the pristine copy after each one.

Run from the crate dir:  python3 oracle/poison.py [name-substring]
"""
import os
import shutil
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

CRATE = Path(__file__).resolve().parent.parent
TIMEOUT_S = 300

# (name, file, old, new)
MUTANTS = [
    # eiumodel
    ("eiu_tailoff_tau", "src/eiu.rs", "(-tau / 0.958).exp()", "(-tau / 0.5).exp()"),
    ("eiu_start_ramp_phase", "src/eiu.rs",
     "3.14159265358979f64 * (tau - 0.5) / 3.0", "3.14159265358979f64 * (tau - 0.4) / 3.0"),
    ("eiu_throttle_floor", "src/eiu.rs", "} else if k < 67 {", "} else if k < 60 {"),
    ("eiu_status_lag_edge", "src/eiu.rs",
     "if s.pend[path] != 0 && t - s.pend_t >= lag_sec {",
     "if s.pend[path] != 0 && t - s.pend_t > lag_sec {"),
    ("eiu_cpress_swap", "src/eiu.rs", "0.0041474997, 0.0041537471, 0.0041524991",
     "0.0041537471, 0.0041474997, 0.0041524991"),
    # mecmodel
    ("mec_etsep_fire3", "src/mec.rs", "fire3: 0x0001", "fire3: 0x0002"),
    ("mec_mrst_partial_clear", "src/mec.rs",
     "st.armed = [false; MEC_NEVENTS];", "st.armed[0] = false;"),
    # iccmodel
    ("icc_queue_size", "src/icc.rs", "const ICC_QUEUE: usize = 2048;",
     "const ICC_QUEUE: usize = 1024;"),
    ("icc_cmd_sync_bit", "src/icc.rs",
     "(in_word & 0x00ff_ffff) | BUSWORD_CMD_SYNC", "(in_word & 0x00ff_ffff)"),
    ("icc_timegate_edge", "src/icc.rs", "        at <= now", "        at < now"),
    ("icc_dump_sentat_zero", "src/icc.rs",
     "if v > 0.0 { v - now_us } else { 0.0 }", "if v >= 0.0 { v - now_us } else { 0.0 }"),
    # deumodel
    ("deu_ipl_required_bit", "src/deu.rs",
     "if !self.ipled {\n            hdr |= HDR_IPL_REQUIRED;",
     "if self.ipled {\n            hdr |= HDR_IPL_REQUIRED;"),
    ("deu_last_fill_words", "src/deu.rs", "const LAST_FILL_WORDS: usize = 250;",
     "const LAST_FILL_WORDS: usize = 249;"),
    ("deu_key_shift", "src/deu.rs", "i % KEYS_PER_WORD) * 5 + 1", "i % KEYS_PER_WORD) * 5"),
    ("deu_listener_echo_sync", "src/deu.rs",
     "word: self.echo_cmd | BUSWORD_CMD_SYNC,", "word: self.echo_cmd,"),
    # lpsmodel
    ("lps_queue_bound", "src/lps.rs", "const MAXQ: usize = 16;", "const MAXQ: usize = 15;"),
    ("lps_gmtlo_hi_shift", "src/lps.rs",
     "let d = [(s >> 16) as u16, s as u16];", "let d = [(s >> 8) as u16, s as u16];"),
    # valvemodel
    ("valve_stroke", "src/valve.rs", "st.pos[i] += drive * dt / v.stroke;",
     "st.pos[i] += drive * dt / (v.stroke * 2.0);"),
    ("valve_ground_held", "src/valve.rs", "if v.ground_held && !auto {",
     "if !v.ground_held && !auto {"),
    ("valve_spring_open", "src/valve.rs", "&& v.spring_open {", "&& !v.spring_open {"),
    ("valve_closed_edge", "src/valve.rs",
     "put(&V[i].closed_ind, mdm, unit, w, st.pos[i] <= 0.0);",
     "put(&V[i].closed_ind, mdm, unit, w, st.pos[i] < 0.0);"),
]


def make_scratch() -> str:
    s = tempfile.mkdtemp(prefix="modelsio-poison-")
    subprocess.run(
        ["cp", "-r", str(CRATE / "src"), str(CRATE / "tests"),
         str(CRATE / "Cargo.toml"), s],
        check=True)
    return s


def run_tests(scratch: str) -> bool:
    """True = suite PASSED (survivor), False = failed (killed) or timed
    out (a hung mutant counts as killed)."""
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(scratch, "target"),
               RUST_TEST_THREADS="1")
    p = subprocess.Popen(
        ["cargo", "test", "--release", "--test", "co_run", "-j2"],
        cwd=scratch, env=env, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL, start_new_session=True)
    try:
        return p.wait(timeout=TIMEOUT_S) == 0
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return False


def main():
    filt = sys.argv[1] if len(sys.argv) > 1 else ""
    killed, survived = [], []
    for name, rel, old, new in MUTANTS:
        if filt and filt not in name:
            continue
        src = (CRATE / rel).read_text()
        n = src.count(old)
        assert n == 1, f"{name}: anchor found {n} times in {rel}"
        scratch = make_scratch()
        target = Path(scratch) / Path(rel)
        target.write_text(src.replace(old, new, 1))
        try:
            ok = run_tests(scratch)
        finally:
            shutil.rmtree(scratch, ignore_errors=True)
        (survived if ok else killed).append(name)
        print(f"{'SURVIVED' if ok else 'KILLED  '} {name}", flush=True)
    total = len(killed) + len(survived)
    print(f"\n{len(killed)}/{total} killed")
    if survived:
        print("survivors:", ", ".join(survived))
        sys.exit(1)


if __name__ == "__main__":
    main()

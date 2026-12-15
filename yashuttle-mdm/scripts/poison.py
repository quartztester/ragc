#!/usr/bin/env python3
"""Poison matrix for yashuttle-mdm (fleet precedent: yashuttle-halucp/scripts/poison.py).
Each mutation must turn `cargo test` red (rc=101).

Concurrency-safe by construction: one UNIQUE scratch dir per invocation
(tempfile.mkdtemp under SCRATCH_ROOT), one warm CARGO_TARGET_DIR shared
only across that run's mutants, mutants run strictly sequentially with
-j2, scratch removed only after the whole matrix finished. Each cargo
run gets its own process group (start_new_session) and is killpg'd on
timeout so an orphan cargo can never hold the build lock; timeout
counts as a kill. Run AFTER any cargo test has finished — never
concurrently.

usage: python3 poison.py [name ...]   # optional: run a named subset

Anchors follow NOTES.md's recipe; stale names remapped to the live port:
hyd_counts -> RCS_HE_P (=HYD_PRESS_COUNTS 24000), sat16 -> the lround
clamp guard, pc_pulse_edge -> the PC_OFF_LAG_US constant. nws_per_deg is
dropped: push_nws is vehdyn-tier, not ported (no anchor exists).
"""
import os, shutil, signal, subprocess, sys, tempfile

SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
BUDGET_S = 900

MUTS = [
    ("cmd_chan_mask",  "src/mdm.rs", "pub fn cmd_chan(c: u32) -> u32 { (c >> 5) & 0x1f }", "pub fn cmd_chan(c: u32) -> u32 { (c >> 5) & 0x0f }"),
    ("write_reset_or", "src/mdm.rs", "if set { *s |= bit; } else { *s &= !bit; }", "if set { *s |= bit; } else { *s |= bit; }"),
    ("ff_unit_off",    "src/mdm.rs", "pub fn ff_unit(bus_id: i32) -> i32 { if (20..=23).contains(&bus_id) { bus_id - 19 } else { 0 } }", "pub fn ff_unit(bus_id: i32) -> i32 { if (20..=23).contains(&bus_id) { bus_id - 18 } else { 0 } }"),
    ("imu_echo_swap",  "src/mdm.rs", "w[12] = self.imu[n].cmd1; // echoes: GMBIMU compares both every cycle\n        w[13] = cmd2;", "w[12] = cmd2;\n        w[13] = self.imu[n].cmd1;"),
    ("sat16_noclamp",  "src/mdm.rs", "b[32] = if pc < 0.0 { 0u16 } else { ((pc - k5) / 0.0313211).round() as u16 };", "b[32] = ((pc - k5) / 0.0313211).round() as u16;"),
    ("crew_dscrt_tbl", "src/mdm.rs", "const CARD: [usize; 13] = [4, 4, 4, 6,", "const CARD: [usize; 13] = [6, 4, 4, 6,"),
    ("aid_hfe_words",  "src/mdm.rs", "b[21 + c] = self.crew_aid[k][1][c] as u16;", "b[22 + c] = self.crew_aid[k][1][c] as u16;"),
    ("uplink_magic",   "src/mdm.rs", 'if r < 6 || &b[0..4] != b"UPL1" { continue; }', 'if r < 6 || &b[0..4] != b"UPL2" { continue; }'),
    ("dl_magic",       "src/mdm.rs", 'b[..4].copy_from_slice(b"DNL1");', 'b[..4].copy_from_slice(b"DNL2");'),
    ("dl_left_reset",  "src/mdm.rs", "} else if (op & 0xe) == 0xe {", "} else if op == 0xf {"),
    ("pc_pulse_edge",  "src/mdm.rs", "const PC_OFF_LAG_US: f64 = 40000.0;", "const PC_OFF_LAG_US: f64 = 39999.0;"),
    ("gps_mode_bits",  "src/mdm.rs", "self.gps[u].mode = ((w[1] >> 14) & 3) as u32;", "self.gps[u].mode = ((w[1] >> 14) & 7) as u32;"),
    ("gps_gate",       "src/mdm.rs", "if n < 2 || w[0] != 0xAAAA { return; }", "if n < 2 || w[0] == 0xAAAA { return; }"),
    ("fc_bit_gate",    "src/mdm.rs", "if (cmd & 0x40000) != 0", "if (cmd & 0x20000) != 0"),
    ("hyd_counts",     "src/mdm.rs", "const RCS_HE_P: u16 = 24000;", "const RCS_HE_P: u16 = 24001;"),
    ("driven_self",    "src/discretes.rs", "m & !self.self_driven[r]", "m"),
    ("localwired_off", "src/discretes.rs", "mask &= !self.local_wired[r]; // a neighbour in-process wires these directly", "/*poisoned*/"),
    ("value_apply",    "src/discretes.rs", "if op == OP_VALUE {\n            return; // only a GPC sends one, and this IS the GPC\n        }\n        if op != OP_SET && op != OP_RESET {\n            return;\n        }", "if op != OP_SET && op != OP_RESET && op != OP_VALUE {\n            return;\n        }"),
    ("gen_on_recv",    "src/discretes.rs", "self.apply(bus, &b, n);\n        self.generation = self.generation.wrapping_add(1);", "let gm = self.messages;\n        self.apply(bus, &b, n);\n        if self.messages != gm { self.generation = self.generation.wrapping_add(1); }"),
    ("stale_cmp",      "src/discretes.rs", "if t > 0.0 && (self.attentive - t) <= self.stale_sec {", "if t > 0.0 && (self.attentive - t) < self.stale_sec {"),
    ("rotate_k",       "src/discretes.rs", "inp |= 0x8000_0000u32 >> (in_base + (k as u32 - 1));", "inp |= 0x8000_0000u32 >> (in_base + k as u32);"),
    ("syncbit_AC",     "src/discretes.rs", "if reg & (0x8000_0000u32 >> (a_base + off)) != 0 {\n        code |= 4;\n    }", "if reg & (0x8000_0000u32 >> (a_base + off)) != 0 {\n        code |= 1;\n    }"),
    ("syncbit_CA",     "src/discretes.rs", "if reg & (0x8000_0000u32 >> (c_base + off)) != 0 {\n        code |= 1;\n    }", "if reg & (0x8000_0000u32 >> (c_base + off)) != 0 {\n        code |= 4;\n    }"),
    ("hist_svc_fmt",   "src/discretes.rs", "e.x >> 16, e.x & 0xffff", "e.x & 0xffff, e.x >> 16"),
    ("attentive_zero", "src/discretes.rs", "attentive: 1.0,", "attentive: 0.0,"),
]

def cargo_test(dst, env):
    """cargo rc, or 'TIMEOUT' after BUDGET_S (whole group SIGKILLed —
    an orphan cargo must never survive holding the build lock)."""
    p = subprocess.Popen(["cargo", "test", "-q", "-j2"], cwd=dst,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         env=env, start_new_session=True)
    try:
        return p.wait(BUDGET_S)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return "TIMEOUT"

def main():
    only = set(sys.argv[1:])  # optional: run a named subset (resume support)
    src = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    scratch = tempfile.mkdtemp(prefix="mdm-poison-", dir=SCRATCH)
    dst = os.path.join(scratch, "crate")
    shutil.copytree(src, dst, ignore=shutil.ignore_patterns("target"))
    with open(os.path.join(dst, "Cargo.toml"), "a") as f:
        f.write("\n[workspace]\n")
    target = os.path.join(scratch, "target")  # warm; shared by this run's sequential mutants only
    env = {**os.environ,
           "PATH": os.path.expanduser("~/.cargo/bin:") + os.environ["PATH"],
           "CARGO_TARGET_DIR": target,
           "RUST_TEST_THREADS": "1"}
    log = os.path.expanduser("~/.hermes/cache/scratch/logs")
    os.makedirs(log, exist_ok=True)
    results = []
    try:
        with open(os.path.join(log, "sw149_mdm_poison.log"), "w") as lg:
            for name, rel, old, new in MUTS:
                if only and name not in only:
                    continue
                p = os.path.join(dst, rel)
                s = open(p).read()
                if s.count(old) != 1:  # blind first-hit replace could pick the wrong site
                    line = f"[{name}] ANCHOR-NOT-UNIQUE ({s.count(old)} hits)"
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
    proven = {"sat16_noclamp", "gps_mode_bits", "gps_gate"}  # NOTES survivor proofs
    bad = [r for r in results  # timeout = hang detected = kill
           if "rc=101" not in r and "rc=TIMEOUT" not in r
           and r[1:].split("]")[0] not in proven]
    kills = len(results) - len([r for r in results if "rc=101" not in r and "rc=TIMEOUT" not in r])
    print(f"kills {kills}/{len(results)}; proven survivors {sorted(proven)}; "
          f"UNPROVEN SURVIVORS/ERRORS:", bad if bad else "none")
    return 1 if bad else 0

if __name__ == "__main__":
    sys.exit(main())

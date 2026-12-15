#!/usr/bin/env python3
"""Executable poison sweep for yashuttle-cpucore (#48 row 13, sw-150).

Each mutant is applied to a FRESH copy of the crate in a unique mkdtemp
scratch with its own CARGO_TARGET_DIR; cargo test runs in a new session and
is killpg'd on timeout (timeout == kill). Sequential. Every mutant must turn
the goldens red; a survivor is a gate failure unless it carries a written
reachability proof in NOTES.md.
"""
import os, shutil, signal, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
TIMEOUT = 600

MUTANTS = [
    ("P01_mc_vector", "src/cpu.rs", "self.swap_psw(0x0040, 0x0044);", "self.swap_psw(0x0040, 0x0046);"),
    ("P02_pgm_vector", "src/cpu.rs", "self.swap_psw(0x0048, 0x004c);", "self.swap_psw(0x0048, 0x004e);"),
    ("P03_svc_vector", "src/cpu.rs", "self.swap_psw(0x0058, 0x005c);", "self.swap_psw(0x005a, 0x005c);"),
    ("P04_clk1_vector", "src/cpu.rs", "self.swap_psw(0x0060, 0x0064);", "self.swap_psw(0x0060, 0x0066);"),
    ("P05_imon_vector", "src/cpu.rs", "self.swap_psw(0x0070, 0x0074);", "self.swap_psw(0x0070, 0x0076);"),
    ("P06_clk1_maskbit", "src/cpu.rs", "self.int_pending.clk1 && int_mask & 0x80 != 0", "self.int_pending.clk1 && int_mask & 0x40 != 0"),
    ("P07_imon_maskbit", "src/cpu.rs", "self.int_pending.instr_monitor && int_mask & 0x20 != 0", "self.int_pending.instr_monitor && int_mask & 0x10 != 0"),
    ("P08_imon_arm_prot", "src/cpu.rs", "let armed_imon = int_mask & 0x20 != 0 && !self.mem.get_store_protect(nia);", "let armed_imon = int_mask & 0x20 != 0;"),
    ("P09_mc_drop_rule", "src/cpu.rs", "if self.int_pending.machine_check && self.psw.mach_check_mask() == 0 {", "if false {"),
    ("P10_imon_drop_rule", "src/cpu.rs", "if self.int_pending.instr_monitor && int_mask & 0x20 == 0 {", "if false {"),
    ("P11_swap_plus2", "src/cpu.rs", "let p2 = self.mem.get32(new_addr + 2);", "let p2 = self.mem.get32(new_addr + 1);"),
    ("P12_mccode_reset", "src/cpu.rs", 'self.mc_code = 0x0008; // back to "BA Fault" for the next one', 'self.mc_code = 0x000a; // back to "BA Fault" for the next one'),
    ("P13_iu_window", "src/cpu.rs", "const IU_WINDOW_AHEAD: u32 = 23;", "const IU_WINDOW_AHEAD: u32 = 22;"),
    ("P14_iu_wrap", "src/cpu.rs", "if !(d <= IU_WINDOW_AHEAD || d == 0x7fff) {", "if !(d <= IU_WINDOW_AHEAD) {"),
    ("P15_counter_init", "src/cpu.rs", "counter1: 0xffff,", "counter1: 0x0000,"),
    ("P16_borrow_wrap", "src/cpu.rs", "self.mem.set16(hi_addr, 0xffff, false);", "self.mem.set16(hi_addr, 0x0000, false);"),
    ("P17_age_maskbit", "src/cpu.rs", "self.int_pending.age && int_mask & 0x08 != 0", "self.int_pending.age && int_mask & 0x04 != 0"),
    ("P18_ext3_maskbit", "src/cpu.rs", "self.int_pending.ext3 && int_mask & 0x02 != 0", "self.int_pending.ext3 && int_mask & 0x01 != 0"),
]

def scratch_copy():
    d = tempfile.mkdtemp(prefix="cpucore_poison_")
    dst = os.path.join(d, "crate")
    subprocess.run(["rsync", "-a", "--exclude", "target/", CRATE + "/", dst], check=True)
    return d

def run_cargo(crate):
    env = dict(os.environ, RUST_TEST_THREADS="1", CARGO_TARGET_DIR=os.path.join(crate, "..", "target"))
    p = subprocess.Popen(["cargo", "test", "-q", "-j2"], cwd=crate, env=env,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         start_new_session=True)
    try:
        return p.wait(timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return "TIMEOUT-KILLED"

def main():
    log = sys.argv[1] if len(sys.argv) > 1 else os.path.join(CRATE, "logs", "sw150_cpucore_poison.log")
    os.makedirs(os.path.dirname(log), exist_ok=True)
    lines, fail = [], 0
    # control: clean scratch copy must be green (guards against fixture rot)
    d = scratch_copy()
    try:
        rc = run_cargo(os.path.join(d, "crate"))
        base = f"[control] rc={rc} (must be 0)"
        lines.append(base)
        if rc != 0: fail = 1
    finally:
        shutil.rmtree(d, ignore_errors=True)
    for name, rel, old, new in MUTANTS:
        d = scratch_copy()
        try:
            f = os.path.join(d, "crate", rel)
            s = open(f).read()
            if old not in s:
                lines.append(f"[{name}] MISS"); fail = 1; continue
            open(f, "w").write(s.replace(old, new, 1))
            rc = run_cargo(os.path.join(d, "crate"))
            killed = rc != 0
            lines.append(f"[{name}] rc={rc} {'KILLED' if killed else 'SURVIVED'}")
            if not killed: fail = 1
        finally:
            shutil.rmtree(d, ignore_errors=True)
    out = "\n".join(lines) + "\n" + ("ALL MUTANTS KILLED\n" if fail == 0 else "SURVIVORS PRESENT\n")
    open(log, "w").write(out)
    print(out)
    sys.exit(fail)

if __name__ == "__main__":
    main()

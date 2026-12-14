#!/usr/bin/env python3
"""sw-142 poison matrix for yaagcb1-rs.

One mutation per run into yaagcb1-rs/src/lib.rs; each MUST turn at
least one cargo test red (rc=101). Proves each sed changed an
assignment (grep-count before/after), then restores via git checkout.

Log: ~/.hermes/cache/scratch/logs/sw142_poison.log, lines
`[NAME] rc=N (test)`, terminated by `DONE`.
"""
import os
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LIB = os.path.join(REPO, "yaagcb1-rs", "src", "lib.rs")
LOG = os.path.expanduser("~/.hermes/cache/scratch/logs/sw142_poison.log")
TESTS = "yaagcb1-rs"

# name, sed-old, sed-new  (python str.replace, first occurrence)
MUTATIONS = [
    # --- interrupt gate / vectors ---
    ("gate_inhint",     "if self.memory[REG_INHINT] == 0",
                        "if self.memory[REG_INHINT] != 0"),
    ("erupt_vec",       "vector = 0o2004;",
                        "vector = 0o2005;"),
    ("erupt_clear_add", "vector = 0o2004;",
                        "vector = 0o2004;\n                        self.memory[REG_IN2] = 0;"),
    ("keyrupt_vec",     "vector = 0o2014;",
                        "vector = 0o1000;"),
    ("keyrupt_noclear", "self.memory[REG_IN0] &= !0o40;",
                        "/*p*/"),
    ("downrupt_vec",    "vector = 0o2024;",
                        "vector = 0o2025;"),
    ("rupt_mct3",       "self.count_mct += 3;",
                        "self.count_mct += 4;"),
    ("rupt_zrupt",      "self.memory[REG_ZRUPT] = self.memory[REG_Z];",
                        "self.memory[REG_ZRUPT] = self.memory[REG_ZRUPT];"),
    # --- RESUME chain ---
    ("resume_z",        "self.memory[REG_Z] = self.memory[REG_ZRUPT];",
                        "self.memory[REG_Z] = self.memory[REG_BRUPT];"),
    ("resume_instr",    "instruction = self.memory[REG_BRUPT];",
                        "instruction = 0;"),
    ("resume_flag",     "self.last_z = self.rupt_last_z;\n                        self.interrupted = 0;",
                        "self.last_z = self.rupt_last_z;"),
    # --- fetch / Z arithmetic ---
    ("fetch_index",     "sign_extend(self.index),",
                        "0,"),
    ("fetch_bank",      "let fetched0 = if op < 0o6000 {",
                        "let fetched0 = if false {"),
    ("index_load",      "self.index = fetched;",
                        "self.index = 0;"),
    ("incr_z_wrap",     "(z & 0o6000) + (z.wrapping_add(increment) & 0o1777)",
                        "(z & 0o6000) + (z.wrapping_add(increment) & 0o3777)"),
    ("add_carry_mask",  "if sum & 0o200000 != 0 {",
                        "if sum & 0o400000 != 0 {"),
    # --- opcodes ---
    ("ccs_zero",        "if k == 0 {",
                        "if k == 0 && false {"),
    ("ccs_neg0",        "} else if k == 0o177777 {",
                        "} else if false {"),
    ("ccs_abs",         "k = (!k) & 0o177777; // absolute value",
                        "k = k & 0o77777; // absolute value"),
    ("ccs_diminish",    "k -= 1; // diminished absolute value",
                        "k += 1; // diminished absolute value"),
    ("ccs_impl_noskip", '"CCS accessing fixed memory.", out);',
                        '"CCS accessing fixed memory.", out);\n                        self.increment_z(1);'),
    ("ts_ovf_cond",     "if a_overflow == 0o100000 || a_overflow == 0o40000 {",
                        "if false {"),
    ("ts_pos1",         "self.memory[REG_A] = 1; // positive overflow",
                        "self.memory[REG_A] = 0; // positive overflow"),
    ("cs_not",          "self.memory[REG_A] = (!f_os) & 0o177777;",
                        "self.memory[REG_A] = f_os;"),
    ("xch_a_load",      "self.write_to_erasable_or_register(op, v, out);\n                        }\n                        self.memory[REG_A] = f_os;",
                        "self.write_to_erasable_or_register(op, v, out);\n                        }\n                        self.memory[REG_A] = fetched;"),
    ("mask_or",         "self.memory[REG_A] = a & f_os;",
                        "self.memory[REG_A] = a | f_os;"),
    ("dv_num_shift",    "let mut numerator: i32 = (fix_uc(self.memory[REG_A]) as i32) << 14;",
                        "let mut numerator: i32 = (fix_uc(self.memory[REG_A]) as i32) << 13;"),
    ("dv_rem",          "self.memory[REG_Q] = !(remainder as u16);",
                        "self.memory[REG_Q] = remainder as u16;"),
    ("dv_lp_sign",      "self.memory[REG_LP] = if sign > 0 {",
                        "self.memory[REG_LP] = if false {"),
    ("su_flip",         "f_os = !f_os;",
                        "/*p*/"),
    ("tc_target_xor",   "self.memory[REG_Z] = operand;",
                        "self.memory[REG_Z] = operand ^ 1;"),
    # --- AD overflow / OVCTR ---
    ("ad_ovf_pos",      "if sum & 0o140000 == 0o40000 {",
                        "if false {"),
    ("ovctr_pos_inc",   "let mut ov = (self.memory[REG_OVCTR] + 1) & 0o77777;",
                        "let mut ov = (self.memory[REG_OVCTR] + 2) & 0o77777;"),
    # --- implementationError ---
    ("impl_no_rollback", "self.memory[REG_Z] = self.last_z;",
                         "/*p*/"),
    ("impl_no_banner",  'let _ = write!(out, "*** Implementation error: {message} ***\\n");',
                        "let _ = message;"),
    # --- timers / downlink / MCT ---
    ("timer_thresh",    "self.count_mct.wrapping_mul(3) > self.next_timer_increment",
                        "self.count_mct.wrapping_mul(3) >= self.next_timer_increment"),
    ("timer_2560",      "self.next_timer_increment += 2560;",
                        "self.next_timer_increment += 2561;"),
    ("timer_initial",   "next_timer_increment: 1280,",
                        "next_timer_increment: 1281,"),
    ("t2_carry_always", "if self.inc_timer_check_overflow(REG_TIME1) != 0 {",
                        "if true {"),
    ("timer_mct",       "self.count_mct += 1;",
                        "self.count_mct += 2;"),
    ("dl_mod2",         "if (self.memory[REG_TIME1] % 4) == 0 && (self.memory[REG_OUT1] & 0o1000) == 0 {",
                        "if (self.memory[REG_TIME1] % 2) == 0 && (self.memory[REG_OUT1] & 0o1000) == 0 {"),
    ("num_mct_base",    "let mut num_mct: u32 = 2;",
                        "let mut num_mct: u32 = 3;"),
    # --- loaders ---
    ("yul_word_shift",  "self.memory[addr] = ((w[0] as u16) << 7) | ((w[1] as u16) >> 1);",
                        "self.memory[addr] = ((w[0] as u16) << 7) | ((w[1] as u16) >> 2);"),
    ("yul_erased_seed", "for i in 0o60..0o2000 {",
                        "for i in 0o61..0o2000 {"),
    ("yul_load_start",  "let mut addr = 0o2000usize;",
                        "let mut addr = 0o2001usize;"),
    ("pad_radix",       "u32::from_str_radix(&s[start..i], 8)",
                        "u32::from_str_radix(&s[start..i], 10)"),
    # --- channel output ---
    ("ch_fmt",          'let _ = write!(out, "CH{fa:02o}={value:06o}\\n");',
                        'let _ = write!(out, "CH{fa:02o}={value:04o}\\n");'),
    ("ch_range",        "if (0o10..=0o14).contains(&fa) {",
                        "if (0o11..=0o14).contains(&fa) {"),
]


def main():
    subset = set(sys.argv[1:])
    orig = open(LIB).read()
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    fails = []
    with open(LOG, "w") as log:
        for name, old, new in MUTATIONS:
            if subset and name not in subset:
                continue
            n = orig.count(old)
            if n == 0:
                line = f"[{name}] PATTERN-MISS (test)"
                fails.append(name)
            else:
                mutated = orig.replace(old, new, 1)  # first hit only
                assert mutated != orig, name
                open(LIB, "w").write(mutated)
                # prove the mutation changed assignments on disk
                on_disk = open(LIB).read()
                if on_disk.count(new) == 0:
                    line = f"[{name}] WRITE-UNVERIFIED (test)"
                    fails.append(name)
                else:
                    r = subprocess.run(
                        ["cargo", "test", "-p", TESTS, "--release"],
                        cwd=REPO, capture_output=True, text=True)
                    line = f"[{name}] rc={r.returncode} (test)"
                    if r.returncode != 101:
                        fails.append(name)
                subprocess.run(["git", "checkout", "--", LIB], cwd=REPO,
                               check=True)
                assert open(LIB).read() == orig, f"restore failed {name}"
            print(line, flush=True)
            log.write(line + "\n")
            log.flush()
        log.write("DONE\n")
    print("SURVIVORS:", fails if fails else "none")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()

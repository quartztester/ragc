#!/usr/bin/env python3
"""Poison matrix for sw147 (asm101s-rs + xcom-rs).
Each mutant = a unique substring swap in a ported parser/emitter/state
machine file; the golden suite must FAIL (KILLED). Proof-of-change is the
in-memory content assertion, not git. Restores file after each run.
"""
import subprocess, os, sys

ROOT = "/home/erik/.hermes/cache/scratch/ragc-sw147"
LOG = os.path.expanduser("~/.hermes/cache/scratch/logs/sw147_poison.log")

MUT = [
    # id, rel-file, old substring, new substring, crate
    # P01: round20 half-even tie, reachable via div16/mul chains; the four
    # tiesweep.py (seed 147) killers below are pinned in tests/fn goldens.
    ("P01", "asm101s-rs/src/ibmhex.rs",
     "r > half || (r == half && q % 2 == 1)", "r >= half", "asm101s-rs"),
    ("P02", "asm101s-rs/src/ibmhex.rs", "e += k as i64;", "e += 0;", "asm101s-rs"),
    ("P03", "asm101s-rs/src/ibmhex.rs", "rest_nonzero || hv % 2 == 1",
     "rest_nonzero || hv % 2 == 0", "asm101s-rs"),
    ("P04", "asm101s-rs/src/ibmhex.rs", "if 2 * r >= div {", "if 2 * r > div {",
     "asm101s-rs"),
    ("P05", "asm101s-rs/src/ibmhex.rs", "e > 127", "e > 128", "asm101s-rs"),
    ("P06", "asm101s-rs/src/ibmhex.rs", "f /= 16;", "f /= 32;", "asm101s-rs"),
    ("P07", "asm101s-rs/src/ibmhex.rs", "let sh = mb - 53;", "let sh = mb - 52;",
     "asm101s-rs"),
    ("P08", "asm101s-rs/src/ibmhex.rs",
     "if sticky > half || (sticky == half && keep & 1 == 1) {", "if sticky >= half {",
     "asm101s-rs"),
    ("P09", "asm101s-rs/src/ibmhex.rs", "(exp + 1023) as u64",
     "(exp + 1022) as u64", "asm101s-rs"),
    ("P10", "asm101s-rs/src/ibmhex.rs", "let mut e: i32 = 64;",
     "let mut e: i32 = 65;", "asm101s-rs"),
    ("P11", "asm101s-rs/src/ebcdic.rs", "0xE9, 0xAD, 0xFE, 0xBD",
     "0xE9, 0x40, 0xFE, 0xBD", "asm101s-rs"),
    ("P12", "asm101s-rs/src/ebcdic.rs", "} else if b > 127 {",
     "} else if b > 128 {", "asm101s-rs"),
    ("P13", "asm101s-rs/src/ebcdic.rs", "ba[i] = 0x20;", "ba[i] = 0x00;",
     "asm101s-rs"),
    ("P14", "asm101s-rs/src/ebcdic.rs", "} else if b == b'^' {",
     "} else if b == b'@' {", "asm101s-rs"),
    ("P15", "asm101s-rs/src/ebcdic.rs", "ba[2] == b'*' && ba[3] == b'@'",
     "ba[2] == b'*' && ba[3] == b'#'", "asm101s-rs"),
    ("P16", "asm101s-rs/src/bin/a2e.rs", 'let mut target = "EBCDIC"',
     'let mut target = "ASCII"', "asm101s-rs"),
    ("P17", "asm101s-rs/src/bin/ibmhex.rs",
     '" ".repeat(15 - n)', '" ".repeat(14 - n)', "asm101s-rs",
     [("{:>15}", "{:>14}")]),
    ("P18", "xcom-rs/src/lib.rs", '"0123456789ABCDEF"', '"0123456789abcdef"',
     "xcom-rs"),
    ("P19", "xcom-rs/src/lib.rs", 'identifier == "MOD"',
     'identifier == "MODX"', "xcom-rs"),
    ("P20", "xcom-rs/src/lib.rs", "let tok = if c == '^' { '~' } else { c };",
     "let tok = c;", "xcom-rs"),
]

def run(cmd):
    return subprocess.run(cmd, shell=True, cwd=ROOT, capture_output=True, text=True)

# Mutants proven unreachable (see NOTES): surviving is the expected verdict.
EXPECT_EQUIV = set()  # none: sweep + corpus retargets killed every mutant

lines, killed, survived, applied_fail, equiv = [], [], [], [], []
for mid in MUT:
    pid, f, old, new, crate = mid[:5]
    extra = mid[5] if len(mid) > 5 else []
    path = os.path.join(ROOT, f)
    orig = open(path).read()
    n = orig.count(old)
    if n == 0:
        applied_fail.append(pid)
        lines.append(f"{pid}: APPLY-FAIL (pattern absent) {f}")
        continue
    mutated = orig.replace(old, new)
    for eold, enew in extra:
        if mutated.count(eold) == 0:
            lines.append(f"{pid}: EXTRA-APPLY-FAIL [{eold}]")
            mutated = orig
            applied_fail.append(pid)
            break
        mutated = mutated.replace(eold, enew)
    else:
        open(path, "w").write(mutated)
        t = run(f"cargo test -p {crate} --release --test golden 2>&1; echo RC=$?")
        out = t.stdout
        if "0 failed" in out and "RC=0" in out:
            if pid in EXPECT_EQUIV:
                equiv.append(pid)
                verdict = "SURVIVED(expected-equivalent, proof in NOTES)"
            else:
                survived.append(pid)
                verdict = "SURVIVED"
        else:
            killed.append(pid)
            verdict = "KILLED"
            if "error[" in out.split("RC=")[0][:4000] and "FAILED" not in out:
                verdict = "KILLED-via-build-error(weak)"
        lines.append(f"{pid}: {verdict}  {f}: [{old}] -> [{new}]  ({n} site(s))")
        open(path, "w").write(orig)  # restore exact bytes

rep = (f"POISON MATRIX sw147 asm101s+xcom: {len(killed)}/{len(MUT)} killed; "
       f"equivalent={equiv or 'none'}; survived={survived or 'none'}; "
       f"apply-fail={applied_fail or 'none'}")
open(LOG, "w").write("\n".join(lines) + "\n" + rep + "\n")
print(rep)
for l in lines:
    print(l)
sys.exit(0 if not survived and not applied_fail else 1)

#!/usr/bin/env python3
"""Poison matrix for sw147 (asm101s-rs + xcom-rs).
Each mutant = a unique substring swap in a ported parser/emitter/state
machine file; the golden suite must FAIL (KILLED). Proof-of-change is the
in-memory content assertion, not git. Restores file after each run.
"""
import os, shutil, signal, subprocess, sys, tempfile
from pathlib import Path

ROOT = str(Path(__file__).resolve().parents[2])  # repo root; was a dead /home/erik path
LOG = os.path.join(ROOT, "logs", "sw147_poison.log")
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
TIMEOUT_S = 600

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
    ("P05", "asm101s-rs/src/ibmhex.rs",
     "if e > 127 {\n        return Some((0xff000000, 0));",
     "if e > 128 {\n        return Some((0xff000000, 0));", "asm101s-rs"),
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
    # P13/P14 anchors carry trailing context: the ASCII and EBCDIC arms share
    # the same NUL/^ handling lines; bare patterns hit BOTH (old replace-all bug).
    ("P13", "asm101s-rs/src/ebcdic.rs",
     "ba[i] = 0x20;\n                } else if b == b'^' {\n                    ba[i] = b'~';\n                } else if b > 127 {",
     "ba[i] = 0x00;\n                } else if b == b'^' {\n                    ba[i] = b'~';\n                } else if b > 127 {",
     "asm101s-rs"),
    ("P14", "asm101s-rs/src/ebcdic.rs",
     "} else if b == b'^' {\n                    ba[i] = b'~';\n                } else if b > 127 {",
     "} else if b == b'@' {\n                    ba[i] = b'~';\n                } else if b > 127 {",
     "asm101s-rs"),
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

def run_cargo(crate, target_dir):
    """(rc_or_'TIMEOUT', combined output). Timeout SIGKILLs the whole
    process group (killpg) so no orphan cargo survives holding the lock."""
    env = dict(os.environ, CARGO_TARGET_DIR=target_dir, RUST_TEST_THREADS="1")
    p = subprocess.Popen(
        ["cargo", "test", "-j2", "-p", crate, "--release", "--test", "golden"],
        cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, errors="replace", start_new_session=True)
    try:
        out, _ = p.communicate(timeout=TIMEOUT_S)
        return p.returncode, out
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        out, _ = p.communicate()
        return "TIMEOUT", out

# Mutants proven unreachable (see NOTES): surviving is the expected verdict.
EXPECT_EQUIV = set()  # none: sweep + corpus retargets killed every mutant

# Whole-table anchor pre-flight: every anchor occurs EXACTLY ONCE before any
# mutant runs (was: silent n>1 replace-all — one mutant mutated many sites).
for m in MUT:
    pid, f, old = m[0], m[1], m[2]
    s = open(os.path.join(ROOT, f)).read()
    assert s.count(old) == 1, f"{pid}: anchor found {s.count(old)}x in {f}"
    for eold, _ in (m[5] if len(m) > 5 else []):
        assert s.count(eold) == 1, f"{pid}: extra anchor found {s.count(eold)}x in {f}"

lines, killed, survived, equiv = [], [], [], []
for m in MUT:
    pid, f, old, new, crate = m[:5]
    extra = m[5] if len(m) > 5 else []
    path = os.path.join(ROOT, f)
    orig = open(path).read()
    mutated = orig.replace(old, new, 1)
    for eold, enew in extra:
        mutated = mutated.replace(eold, enew, 1)
    sc = tempfile.mkdtemp(prefix=f"asm101s-poison.{pid}.", dir=SCRATCH)
    try:
        open(path, "w").write(mutated)
        rc, out = run_cargo(crate, os.path.join(sc, "target"))
    finally:
        open(path, "w").write(orig)  # restore exact bytes even on crash
        shutil.rmtree(sc, ignore_errors=True)
    if rc == 0 and "0 failed" in out:
        if pid in EXPECT_EQUIV:
            equiv.append(pid)
            verdict = "SURVIVED(expected-equivalent, proof in NOTES)"
        else:
            survived.append(pid)
            verdict = "SURVIVED"
    else:
        killed.append(pid)
        verdict = "KILLED(timeout killpg)" if rc == "TIMEOUT" else "KILLED"
        if "error[" in out[:4000] and "FAILED" not in out:
            verdict = "KILLED-via-build-error(weak)"
    lines.append(f"{pid}: {verdict}  {f}: [{old}] -> [{new}]")

rep = (f"POISON MATRIX sw147 asm101s+xcom: {len(killed)}/{len(MUT)} killed; "
       f"equivalent={equiv or 'none'}; survived={survived or 'none'}")
os.makedirs(os.path.dirname(LOG), exist_ok=True)
open(LOG, "w").write("\n".join(lines) + "\n" + rep + "\n")
print(rep)
for l in lines:
    print(l)
sys.exit(0 if not survived else 1)

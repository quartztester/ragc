#!/usr/bin/env python3
"""Poison matrix for sw147 (asm101s-rs + xcom-rs).
Each mutant = a unique substring swap in a ported parser/emitter/state
machine file; the golden suite must FAIL (KILLED). Proof-of-change is the
in-memory content assertion, not git. Restores file after each run.
"""
import os, shutil, signal, subprocess, sys, tempfile
from pathlib import Path

ROOT = str(Path(__file__).resolve().parents[2])  # repo root; was a dead /home/erik path
LOG = os.path.join(ROOT, "asm101s-rs", "logs",
                   f"sw155_poison_asm101s.{os.getpid()}.log")  # unique: shared default got clobbered (#48 P2)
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
    # P05 retargeted 2026-12-15 (#48 P0 sweep): `>128` SURVIVED on master —
    # the corpus has no e==128 value (cold-run probe + the sw147 batch's own
    # end2-asm101s-final/rerun logs agree; "killed every mutant" was stale).
    # `>126` mis-saturates the corpus's e==127 values -> KILLED.
    ("P05", "asm101s-rs/src/ibmhex.rs",
     "if e > 127 {\n        return Some((0xff000000, 0));",
     "if e > 126 {\n        return Some((0xff000000, 0));", "asm101s-rs"),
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

def run_cargo(crate, target_dir, cwd):
    """(rc_or_'TIMEOUT', combined output). Timeout SIGKILLs the whole
    process group (killpg) so no orphan cargo survives holding the lock."""
    env = dict(os.environ, CARGO_TARGET_DIR=target_dir, RUST_TEST_THREADS="1")
    p = subprocess.Popen(
        ["cargo", "test", "-j2", "-p", crate, "--release", "--test", "golden"],
        cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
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

# RAGC #48 P0: mutate a scratch COPY, never the live checkout (the old
# in-place write + exact-bytes finally-restore was not concurrency-safe:
# a second run read the peer's mutant as its "original" and restored it).
filt = sys.argv[1] if len(sys.argv) > 1 else ""
selected = [m for m in MUT if not filt or filt in m[0]]
if not selected:
    print(f"filter '{filt}' selected 0 mutants"); sys.exit(2)
sc = tempfile.mkdtemp(prefix="asm101s-poison.", dir=SCRATCH)
tgt = os.path.join(sc, "target")  # one warm target dir, rebuilt per mutant
dst = {}
for c in sorted({m[4] for m in MUT}):
    dst[c] = os.path.join(sc, c)
    shutil.copytree(os.path.join(ROOT, c), dst[c],
                    ignore=shutil.ignore_patterns("target", ".git", "logs"))

def cargo(crate):
    return run_cargo(crate, tgt, dst[crate])

# baseline gate: unmutated scratch copy must be green or kills are meaningless
for crate in sorted(dst):
    rc, _out = cargo(crate)
    if rc != 0:
        shutil.rmtree(sc, ignore_errors=True)
        print(f"baseline {crate} red (rc={rc}); aborting sweep"); sys.exit(2)

lines, killed, survived, equiv = [], [], [], []
try:
    for m in selected:
        pid, f, old, new, crate = m[:5]
        extra = m[5] if len(m) > 5 else []
        path = os.path.join(sc, f)  # scratch copy path (f is repo-relative)
        orig = open(path).read()
        mutated = orig.replace(old, new, 1)
        for eold, enew in extra:
            mutated = mutated.replace(eold, enew, 1)
        try:
            open(path, "w").write(mutated)
            rc, out = cargo(crate)
        finally:
            open(path, "w").write(orig)  # belt-and-braces (scratch-local)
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
finally:
    shutil.rmtree(sc, ignore_errors=True)

rep = (f"POISON MATRIX sw147 asm101s+xcom: {len(killed)}/{len(selected)} killed; "
       f"equivalent={equiv or 'none'}; survived={survived or 'none'}")
os.makedirs(os.path.dirname(LOG), exist_ok=True)
open(LOG, "w").write("\n".join(lines) + "\n" + rep + "\n")
print(rep)
for l in lines:
    print(l)
sys.exit(0 if not survived else 1)

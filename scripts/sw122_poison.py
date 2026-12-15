#!/usr/bin/env python3
"""sw-122 mutation kills: one poison per batch-95 port, filtered run, exact
FAILED test name required (EXIT=101), restore after.

Mutates a scratch copy of the repo (never the checkout) under $SCRATCH_ROOT
when set; each mutant gets its own CARGO_TARGET_DIR, runs in its own
session (start_new_session) and the whole group is SIGKILLed via killpg on
the 900 s budget. Anchors are count==1 pre-flight-checked over the whole
table first. Exit code is nonzero unless every case is killed (bar those in
POISON_EXPECTED) and the restored tree is green.
"""
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import tempfile

REPO = pathlib.Path(__file__).resolve().parent.parent
BUDGET_S = 900
EXPECTED = set(os.environ.get("POISON_EXPECTED", "").split())

cases = [
    ("kresume2_diff", "Kresume2Out {\n        t5phase: wr15(a),",
     "Kresume2Out {\n        t5phase: wr15(a) ^ 1,"),
    ("setdesmd_diff", "q: 0o3157,", "q: 0o3156,"),
    ("rcsswit_diff", "let rcsflags = wr15(a_seed);", "let rcsflags = wr15(a_seed ^ 1);"),
    ("endjets_diff", "EndjetsOut {\n        rcsflags: wr15(a2),",
     "EndjetsOut {\n        rcsflags: wr15(a2 ^ 1),"),
    ("reinit_diff", "ReinitOut {\n        time5: wr15(a),",
     "ReinitOut {\n        time5: wr15(a) ^ 1,"),
    ("cmend_diff", "q: 0o3744,", "q: 0o3745,"),
    ("stbydump_diff", "pc: 0o5324,", "pc: 0o5325,"),
]

# whole-table anchor pre-flight on the pristine checkout
src0 = (REPO / "agc-sw-support/src/lib.rs").read_text()
_bad = [t for t, old, _ in cases if src0.count(old) != 1]
if _bad:
    sys.exit(f"anchor pre-flight FAILED (count != 1): {_bad}")

scratch = tempfile.mkdtemp(prefix="sw122-poison-",
                           dir=os.environ.get("SCRATCH_ROOT") or None)
repo = os.path.join(scratch, "ragc")
shutil.copytree(REPO, repo, ignore=shutil.ignore_patterns(".git", "target"))
LIB = os.path.join(repo, "agc-sw-support/src/lib.rs")


def run(argv, target):
    env = dict(os.environ, CARGO_TARGET_DIR=target, TMPDIR=scratch)
    p = subprocess.Popen(argv, cwd=repo, env=env, stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, start_new_session=True)
    try:
        out, _ = p.communicate(timeout=BUDGET_S)
        return p.returncode, out.decode(errors="replace")
    except subprocess.TimeoutExpired:
        try:
            os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        except OSError:
            pass
        out, _ = p.communicate()
        return "timeout", out.decode(errors="replace")


base = open(LIB).read()
survivors = []
for test, old, new in cases:
    open(LIB, "w").write(base.replace(old, new, 1))
    rc, out = run(["cargo", "test", "-j2", "--release", "-p", "comanche055-rs",
                   "--test", "c055_differential", test],
                  os.path.join(scratch, f"tgt-{test}"))
    ok = rc == 101 and f"test {test} ... FAILED" in out
    print(("KILLED " if ok else "SURVIVED/BROKEN ") + test + f" exit={rc}",
          flush=True)
    open(LIB, "w").write(base)
    if not ok and test not in EXPECTED:
        survivors.append(test)
rc, _ = run(["cargo", "test", "-j2", "--release", "-p", "comanche055-rs",
             "--test", "c055_differential"], os.path.join(scratch, "tgt-restore"))
print("RESTORED_GREEN" if rc == 0 else "RESTORED_NOT_GREEN")
shutil.rmtree(scratch, ignore_errors=True)
sys.exit(0 if not survivors and rc == 0 else 1)

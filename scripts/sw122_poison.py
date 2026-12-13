#!/usr/bin/env python3
"""sw-122 mutation kills: one poison per batch-95 port, filtered run, exact
FAILED test name required (EXIT=101), restore after. Run on the committed,
git-clean tree."""
import pathlib
import subprocess

REPO = pathlib.Path(__file__).resolve().parent.parent
LIB = REPO / "agc-sw-support/src/lib.rs"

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

src0 = LIB.read_text()
killed = 0
for test, old, new in cases:
    assert src0.count(old) == 1, f"anchor not unique for {test}"
    LIB.write_text(src0.replace(old, new))
    p = subprocess.run(
        ["cargo", "test", "-p", "comanche055-rs", "--release",
         "--test", "c055_differential", test],
        capture_output=True, text=True, cwd=REPO)
    out = p.stdout + p.stderr
    ok = p.returncode == 101 and f"test {test} ... FAILED" in out
    print(("KILLED " if ok else "SURVIVED/BROKEN ") + test + f" exit={p.returncode}",
          flush=True)
    LIB.write_text(src0)
    subprocess.run(["touch", str(LIB)], cwd=REPO)
    if ok:
        killed += 1
print(f"{killed}/{len(cases)} killed")
p = subprocess.run(["cargo", "test", "-p", "comanche055-rs", "--release",
                    "--test", "c055_differential"],
                   capture_output=True, text=True, cwd=REPO)
print("RESTORED_GREEN" if p.returncode == 0 else "RESTORED_NOT_GREEN")

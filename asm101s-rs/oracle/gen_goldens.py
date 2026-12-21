#!/usr/bin/env python3
"""Regenerate asm101s-rs goldens from the stock ASM101S python3 oracle.

Stock tree READ-ONLY: python only reads from it; all runs happen in a
scratch cwd.  Goldens are plain files so the Rust test needs no JSON/base64:

  golden/ibmhex/N.args     TAB-separated argv (empty file = no args)
  golden/ibmhex/N.stdout   raw stdout bytes of `python3 ibmHex.py ...`
  golden/ibmhex/N.rc       exit code
  golden/ibmhex/N.stderr1  first stderr line (informational, not diffed)
  golden/fn/N.args         probe calls: FN\targ\targ
  golden/fn/N.stdout
  golden/fn/N.rc
  golden/a2e/N.args        TAB-separated argv for asciiToEbcdic.py
  golden/a2e/N.stdout
  golden/a2e/N.rc
  golden/a2e/N.tree/       every file in the run cwd after the run
                           (relative paths with '__' for '/'), bytes
"""
import os
import shutil
import subprocess
import sys
import tempfile

RUNTMP = tempfile.gettempdir()  # TMPDIR -> scratch, never /tmp

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
STOCK = os.environ.get(
    "STOCK_ASM", "/home/erik/workspace/agc-tools-virtualagc/ASM101S"
)
SHUTTLE = os.path.join(
    os.path.dirname(STOCK), "yaShuttle", "Source Code"
)
# Fail fast: a missing/wrong tree would make stock_literals() return [] and
# silently wipe every literal golden (fresh() has already run by then).
for _d, _why in ((STOCK, "STOCK_ASM"), (SHUTTLE, "yaShuttle literals tree")):
    if not os.path.isdir(_d):
        sys.exit(f"gen_goldens: {_why} not found at {_d} "
                 f"(STOCK_ASM=$SCRATCH_ROOT/virtualagc/ASM101S)")
G = os.path.join(CRATE, "tests", "golden")

A2E_INPUTS = [
    "header.xpl", "plain.xpl", "crlf.xpl", "null.xpl",
    "single-high.xpl", "double-high.xpl", "utf8not.xpl",
    "badutf8.xpl", "caret.bal", "starbal.bal", "ebc.ebcdic",
    "SPACELIB.xpl", "brackets.xpl", "high128.xpl",
]
A2E_CASES = [
    ["--help"],
    ["--file=header.xpl"],
    ["--file=header.xpl", "--target=EBCDIC"],
    ["--file=SPACELIB.xpl", "--target=EBCDIC"],
    ["--file=plain.xpl", "--target=ASCII"],
    ["--file=plain.xpl", "--target=UTF-8"],
    ["--file=utf8not.xpl", "--source=UTF-8", "--target=ASCII"],
    ["--file=utf8not.xpl", "--source=UTF-8", "--target=UTF-8"],
    ["--file=caret.bal", "--target=EBCDIC"],
    ["--file=null.xpl", "--target=ASCII"],
    ["--file=double-high.xpl", "--target=ASCII"],
    ["--file=single-high.xpl", "--target=EBCDIC"],   # IndexError crash
    ["--file=badutf8.xpl", "--source=UTF-8"],        # TypeError crash
    ["--file=ebc.ebcdic", "--source=EBCDIC", "--target=ASCII"],
    ["--file=header.xpl", "--remove", "--target=ASCII"],
    ["--file=starbal.bal", "--remove", "--target=ASCII"],
    ["--file=plain.xpl", "--target=ASCII", "--columns=8"],
    ["--target=ASCII"],                               # folder mode
    ["--target=EBCDIC"],                              # folder mode
    ["--bogus"],
    ["--file=missing.xpl"],
    ["--file=brackets.xpl", "--target=EBCDIC"],
    ["--file=high128.xpl", "--target=ASCII"],
    ["--folder=/nonexistent-root-test/a2e", "--target=EBCDIC"],
]


def fresh(d):
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)


def stock_literals():
    """Every D'...'/E'...'-quoted literal shipped in the AP-101S/PASS/BFS
    RUNASM sources — the real DC literal corpus for the float converter."""
    import re
    out = {}
    for root, _, files in os.walk(SHUTTLE):
        for fn in files:
            if not fn.endswith(".asm"):
                continue
            try:
                text = open(os.path.join(root, fn), encoding="utf-8",
                            errors="replace").read()
            except OSError:
                continue
            for m in re.finditer(r"[DE]'([^']*)'", text):
                out[m.group(1)] = True
    return sorted(out)


def run_ibmhex(cases):
    d = os.path.join(G, "ibmhex")
    fresh(d)
    import json
    json.dump(cases, open(os.path.join(CRATE, "tests", "ibmhex_cases.json"), "w"))
    for i, argv in enumerate(cases):
        p = subprocess.run([sys.executable, os.path.join(STOCK, "ibmHex.py")] + argv,
                           capture_output=True, cwd=RUNTMP)
        open(os.path.join(d, "%d.args" % i), "w").write("\t".join(argv))
        open(os.path.join(d, "%d.stdout" % i), "wb").write(p.stdout)
        open(os.path.join(d, "%d.rc" % i), "w").write(str(p.returncode))
        first = p.stderr.split(b"\n", 1)[0] if p.stderr else b""
        open(os.path.join(d, "%d.stderr1" % i), "wb").write(first)


def run_fnprobe(cases):
    d = os.path.join(G, "fn")
    fresh(d)
    for i, argv in enumerate(cases):
        p = subprocess.run([sys.executable, os.path.join(HERE, "fnprobe.py")] + argv,
                           capture_output=True, cwd=RUNTMP,
                           env={**os.environ, "STOCK": STOCK})
        open(os.path.join(d, "%d.args" % i), "w").write("\t".join(argv))
        open(os.path.join(d, "%d.stdout" % i), "wb").write(p.stdout)
        open(os.path.join(d, "%d.rc" % i), "w").write(str(p.returncode))


def run_a2e(cases, inputs):
    d = os.path.join(G, "a2e")
    fresh(d)
    run = os.path.join(RUNTMP, "a2e-run")
    # Stock folder-mode iterates glob('**/*.ext') in raw readdir order,
    # which is machine/FS dependent.  The stock script stays READ-ONLY; we
    # bind sorted() over its glob so the oracle processes (and crashes at)
    # the exact per-extension sorted order a2e-rs uses (gate fix, sw-150).
    wrapper = (
        "import glob, runpy, sys\n"
        "_glob = glob.glob\n"
        "glob.glob = lambda p, **k: sorted(_glob(p, **k))\n"
        "sys.argv = ['asciiToEbcdic.py'] + sys.argv[2:]  # python -c shift\n"
        "runpy.run_path(%r, run_name='__main__')\n"
        % os.path.join(STOCK, "asciiToEbcdic.py")
    )
    for i, argv in enumerate(cases):
        # inputs live in run/in/ so a2e's default "../<TARGET>" folder-mode
        # output lands inside the snapshot root (run/) instead of TMPDIR
        fresh(run)
        os.makedirs(os.path.join(run, "in"))
        for name in inputs:
            shutil.copy(os.path.join(CRATE, "tests", "fixtures", "a2e_in", name),
                        os.path.join(run, "in", name))
        p = subprocess.run([sys.executable, "-c", wrapper,
                            os.path.join(STOCK, "asciiToEbcdic.py")] + argv,
                           capture_output=True, cwd=os.path.join(run, "in"))
        open(os.path.join(d, "%d.args" % i), "w").write("\t".join(argv))
        open(os.path.join(d, "%d.stdout" % i), "wb").write(p.stdout)
        open(os.path.join(d, "%d.rc" % i), "w").write(str(p.returncode))
        tree = os.path.join(d, "%d.tree" % i)
        os.makedirs(tree)
        for root, _, files in os.walk(run):
            for fn in sorted(files):
                full = os.path.join(root, fn)
                rel = os.path.relpath(full, run).replace("/", "__")
                shutil.copy(full, os.path.join(tree, rel))


def main():
    fresh(G)
    # ---- ibmHex CLI cases --------------------------------------------
    lit = stock_literals()
    crafted = [
        ["--help"], ["--test"],
        ["100"], ["-100"], ["0"], ["0.0"], ["-0.0"], ["007.500"],
        [".5"], ["+.5"], ["-.5e-1"], ["2.5"], ["1e2"], ["1E2"], [" 3.25 "],
        ["0.232830643653869628E-9"],          # carry-out-of-fraction renorm
        ["0.015"],                             # (short rounding at fn layer)
        ["1e-500"], ["1e500"], ["1e400"], ["-1e400"],
        ["9007199254740993"],                 # 2^53+1 exact-integer literal
        ["0.499999999999999999995"],           # half-even tie at prec 20
        ["0.499999999999999999994"],
        ["1.00000000000000000005e1"],          # tie -> carry to 21st digit
        ["42640000,00000000"], ["c2640000,00000000"], ["0,0"],
        ["80000000,00000000"], ["7f7fffff,ffffffff"], ["ff000000,00000000"],
        ["1,2,3"], ["100000000,2"],            # 9-hex-digit pair field
        ["ff_ff,0"], ["0xff,0x10"], [" 42640000 , 0 "], ["+1,-2"],
        ["zz,zz"], [",5"], ["5,"], ["abc"], ["1e5x"], ["--test", "100"],
        ["100", "abc", "200"],                 # partial output then crash
        ["0.015,2"],
        ["12345678901234"],                     # 14 chars: {:>15} pads once
        ["123456789012345"],                    # 15 chars: no pad
        # Characteristic is e = 64 + k with x = f*16^k, f in [1/16,1):
        # 2^64 -> e = 81, 2^63 -> e = 80, 2^96 -> e = 89 (all normal, no marker;
        # the old "e == 128 marker" comments here were wrong).  e == 128 (the
        # 0xff000000 sentinel, `e > 127` in to_f32) is ONLY reached for
        # x in [2^252, 2^256) — the three cases below straddle that boundary.
        ["18446744073709551616"],           # 2^64: e = 81, normal conversion
        ["9223372036854775808"],            # 2^63: e = 80, normal conversion
        ["79228162514264337593543950336"],  # 2^96: e = 89, normal conversion
        ["9e75"],                            # ~2^252.3: e = 128 -> sentinel
        ["1e76"],                            # ~2^252.5: e = 128 -> sentinel
        ["1e75"],                            # ~2^249.1: e = 127, last legal
    ]
    cases = [c for c in crafted]
    cases += [[l] for l in lit]
    run_ibmhex(cases)
    print("ibmhex cases:", len(cases))

    # ---- function-surface probe cases ---------------------------------
    fnc = [
        ["tof", "0.015", "1"],          # short round-off boundary
        ["rshort", "0x3F3D70A3", "0xD70A3D71"],
        ["rshort", "0x3F3D70A3", "0x00000000"],
        ["rshort", "0x00FFFFFF", "0xFFFFFFFF"],
        ["rshort", "0x7EFFFFFF", "0xFFFFFFFF"],
        ["rshort", "0x7FFFFFFF", "0xFFFFFFFF"],
        ["tof", "100", "2"], ["tof", "100", "0.5"], ["tof", "0.5", "2"],
        ["tof", "0.232830643653869628E-9", "1"],
        ["tof", "0.232830643653869628E-9", "16"],
        ["fromf", "0x42640000", "0x00000000"],
        ["fromf", "0xC2640000", "0x00000000"],
        ["fromf", "0x41100000", "0x00000000"],
        ["fromf", "0x00000000", "0x00000001"],
        ["fromf", "0x00FFFFFF", "0xFFFFFFFF"],
        ["fromf", "0xFF000000", "0x00000000"],
        ["tof", "1e39", "1"], ["tof", "-1e39", "1"],
        ["tof", ".499999999999999999999", "1"],
        ["tof", "99999999999999999997", "0.5"],  # half-even tie, even head
        ["tof", "14355534252214079455500", "1"],  # tie-kill (tiesweep seed 147)
        ["tof", "59919675033992450", "0.25"],
        ["tof", "46639112450253500", "2"],
        ["tof", "4017045674017071", "2.5"],
        ["tof", "9328373691038243", "0.5"],
        ["tof", "66666666666666666667", "1.5"],  # k=2 half-even tie
    ]
    run_fnprobe(fnc)
    print("fn cases:", len(fnc))

    # ---- a2e cases ------------------------------------------------------
    inputs = A2E_INPUTS
    acases = A2E_CASES
    run_a2e(acases, inputs)
    print("a2e cases:", len(acases))
    print("goldens written to", G)


if __name__ == "__main__":
    sys.exit(main())

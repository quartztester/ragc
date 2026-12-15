#!/usr/bin/env python3
"""H4 CLI co-run goldens.

One scenario table drives everything: it is serialized verbatim to
oracle/scenarios.json (the Rust replay test reads THAT file, so the Rust
side can never drift toward its own implementation), and each scenario is
executed with the rebuilt stock yaHALMAT2 to produce
tests/golden/cli_<id>.txt byte goldens.

Layout per scenario: a fresh temp dir seeded from tests/fixtures per the
`setup` ops; the stock binary is symlinked as ./yaHALMAT2 (stock echoes
argv[0] verbatim, so both sides must run under the identical name), and
every step's stdout/stderr/rc is captured under TZ=UTC.

Usage: python3 gen_cli_goldens.py --stock /path/to/yaHALMAT2 [--only id,..]
Requires the stock binary rebuilt from the authoritative tree (see NOTES:
the shipped halmat2-oracle binary predates --time-scale/--start-time).
"""
import argparse
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
CRATE = HERE.parent
FIX = CRATE / "tests" / "fixtures"
GOLD = CRATE / "tests" / "golden"

# setup ops: ["mkdir", rel] | ["copy", fixture_rel, dst_rel] | ["write", rel, text]
# steps: argv lists (relative paths; cwd = scenario root)
SCENARIOS = [
    {"id": "usage_noarg", "setup": [], "steps": [[]]},
    {"id": "help", "setup": [], "steps": [["--help"]]},
    {"id": "unknown_opt", "setup": [], "steps": [["--bogus"]]},
    {"id": "two_positionals", "setup": [], "steps": [["a", "b"]]},
    {"id": "opt_py", "setup": [], "steps": [["--opt", "--py", "x"]]},
    {"id": "timescale_zero", "setup": [], "steps": [["--time-scale", "0", "f"]]},
    {"id": "timescale_nan", "setup": [], "steps": [["--time-scale", "abc", "f"]]},
    {"id": "timescale_1e3_usage", "setup": [], "steps": [["--time-scale", "1e3"]]},
    {"id": "timescale_inf", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--time-scale", "inf", "--disasm", "test_repeat/halmat.bin"]]},
    {"id": "start_bad", "setup": [], "steps": [["--start-time", "garbage"]]},
    {"id": "start_disasm", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [
        ["--start-time", "2026-12-15T10:00:00", "--disasm", "test_repeat/halmat.bin"],
        ["--start-time", "2026-13-45", "--disasm", "test_repeat/halmat.bin"],
        ["--start-time", "1700000000", "--disasm", "test_repeat/halmat.bin"],
     ]},
    {"id": "pacing_bad", "setup": [], "steps": [["--pacing=bogus"]]},
    {"id": "pacing_ok", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--pacing=signal", "--disasm", "test_repeat/halmat.bin"]]},
    {"id": "ddi_nocolon", "setup": [], "steps": [["--ddi", "5", "f"]]},
    {"id": "ddi_too_many", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--disasm", "test_repeat/halmat.bin"] +
               sum([["--ddi", "5:/dev/null"] for _ in range(17)], [])]},
    {"id": "ddi_open_fail", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--ddi", "5:/nonexistent/ddi.txt", "test_repeat/halmat.bin"]]},
    {"id": "ddi_ok_disasm", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--ddi", "5:/dev/null", "--disasm", "test_repeat/halmat.bin"]]},
    {"id": "unpaged_high", "setup": [], "steps": [["--unpaged", "10", "f"]]},
    {"id": "unpaged_neg", "setup": [], "steps": [["--unpaged", "-1", "f"]]},
    {"id": "unpaged_multi", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--unpaged", "3", "--unpaged", "4", "--disasm",
                "test_repeat/halmat.bin"]]},
    {"id": "raf_bad", "setup": [], "steps": [["--raf=B,x,1,f"]]},
    {"id": "raf_emptyfile", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--raf=B,8,1,", "--disasm", "test_repeat/halmat.bin"]]},
    {"id": "raf_too_many", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--disasm", "test_repeat/halmat.bin"] +
               ["--raf=I,64,3,r.bin"] * 17]},
    {"id": "raf_ok_disasm", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--raf=I,64,3,raf.bin", "--unpaged", "7", "--disasm",
                "test_repeat/halmat.bin"]]},
    {"id": "color_bad", "setup": [], "steps": [["--color=bogus", "f"]]},
    {"id": "color_prompt_bad", "setup": [], "steps": [["--color-prompt=gray", "f"]]},
    {"id": "color_names_ok", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--color=never", "--color-prompt=BROWN", "--color-input=Magenta",
                "--color-stmt=CYAN", "--color-default=White", "--disasm",
                "test_repeat/halmat.bin"]]},
    {"id": "opt_disasm_conflict", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--opt", "test_repeat/halmat.bin", "--disasm"]]},
    {"id": "entry_ignored_plain", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--entry", "zzz", "--disasm", "test_repeat/halmat.bin"]]},
    {"id": "linkonly_plain", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--link-only", "out.yhla", "test_repeat/halmat.bin"]]},
    {"id": "linkonly_container", "setup": [
        ["copy", "container_c.yhla", "container_c.yhla"], ["write", "l", "."]],
     "steps": [["--link-only", "out.yhla", "@l"]]},
    {"id": "linkonly_list_missing", "setup": [],
     "steps": [["--link-only", "out.yhla", "@nolist"]]},
    {"id": "linkonly_list_empty", "setup": [["write", "l", "\n"]],
     "steps": [["--link-only", "out.yhla", "@l"]]},
    {"id": "linkonly_list17", "setup": [["write", "l", ("d\n" * 17)]],
     "steps": [["--link-only", "out.yhla", "@l"]]},
    {"id": "list_missing", "setup": [], "steps": [["@nolist"]]},
    {"id": "list_empty", "setup": [["write", "l", "\n"]], "steps": [["@l"]]},
    {"id": "list_load_fail", "setup": [["write", "l", "nosuchdir\n"]],
     "steps": [["@l"]]},
    {"id": "list_two_programs", "setup": [
        ["copy", "test_repeat/halmat.bin", "d1/halmat.bin"],
        ["copy", "test_bfnc_char/halmat.bin", "d2/halmat.bin"],
        ["write", "l", "d1\nd2\n"]],
     "steps": [["--disasm", "@l"]]},
    {"id": "list_entry_ok", "setup": [
        ["copy", "test_repeat/halmat.bin", "d1/halmat.bin"],
        ["copy", "test_bfnc_char/halmat.bin", "d2/halmat.bin"],
        ["copy", "test_bfnc_char/litfile0.bin", "d2/litfile2.bin"],
        ["copy", "test_bfnc_char/COMMON0.out", "d2/COMMON2.out"],
        ["copy", "test_bfnc_char/COMMON0.out.bin.gz", "d2/COMMON2.out.bin.gz"],
        ["write", "l", "d1\nd2\n"]],
     "steps": [["--entry", "d2", "--disasm", "@l"],
               ["--disasm", "@l"]]},
    {"id": "list_entry_missing", "setup": [
        ["copy", "test_repeat/halmat.bin", "d1/halmat.bin"],
        ["write", "l", "d1\n"]],
     "steps": [["--entry", "nope", "--disasm", "@l"]]},
    {"id": "list_1024_split", "setup": [
        ["mkdir", "a" * 200],
        ["mkdir", "/".join(["a" * 200, "b" * 200])],
        ["mkdir", "/".join(["a" * 200, "b" * 200, "c" * 200])],
        ["mkdir", "/".join(["a" * 200, "b" * 200, "c" * 200, "d" * 200])],
        ["mkdir", "/".join(["a" * 200, "b" * 200, "c" * 200, "d" * 200, "e" * 200])],
        ["mkdir", "/".join(["a" * 200, "b" * 200, "c" * 200, "d" * 200, "e" * 200, "f" * 200])],
        ["write", "l", "/".join(["a" * 200, "b" * 200, "c" * 200, "d" * 200, "e" * 200, "f" * 200]) + "\n"]],
     "steps": [["@l"]]},
    {"id": "ddi_two_colons", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--ddi", "5:a:b", "test_repeat/halmat.bin"]]},
    {"id": "list_trim_spaces", "setup": [
        ["copy", "test_repeat/halmat.bin", "d/halmat.bin"],
        ["write", "l", "d \n"]],
     "steps": [["--disasm", "@l"]]},
    {"id": "disasm_single", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--disasm", "test_repeat/halmat.bin"]]},
    {"id": "disasm_bfnc", "setup": [
        ["copy", "test_bfnc_char/halmat.bin", "test_bfnc_char/halmat.bin"],
        ["copy", "test_bfnc_char/litfile0.bin", "test_bfnc_char/litfile0.bin"],
        ["copy", "test_bfnc_char/COMMON0.out", "test_bfnc_char/COMMON0.out"],
        ["copy", "test_bfnc_char/COMMON0.out.bin.gz", "test_bfnc_char/COMMON0.out.bin.gz"]],
     "steps": [["--disasm", "test_bfnc_char/halmat.bin"]]},
    {"id": "disasm_container", "setup": [["copy", "container_c.yhla", "container_c.yhla"]],
     "steps": [["--disasm", "container_c.yhla"]]},
    {"id": "container_opt_conflict", "setup": [["copy", "container_c.yhla", "c.yhla"]],
     "steps": [["--opt", "c.yhla"]]},
    {"id": "container_py_conflict", "setup": [["copy", "container_r.yhla", "r.yhla"]],
     "steps": [["--py", "r.yhla"]]},
    {"id": "container_numblanks_ok", "setup": [["copy", "container_c.yhla", "c.yhla"]],
     "steps": [["--num-blanks", "2", "--disasm", "c.yhla"]]},
    {"id": "container_corrupt", "setup": [["copy", "c_corrupt.yhla", "c_corrupt.yhla"]],
     "steps": [["--disasm", "c_corrupt.yhla"]]},
    {"id": "badmagic_as_halmat", "setup": [["copy", "c_badmagic.yhla", "c_badmagic.yhla"]],
     "steps": [["--disasm", "c_badmagic.yhla"]]},
    {"id": "bad_halmat", "setup": [["copy", "bad_record.bin", "bad_record.bin"]],
     "steps": [["--disasm", "bad_record.bin"]]},
    {"id": "litfile_corrupt_autodisc", "setup": [
        ["copy", "test_repeat/halmat.bin", "d/halmat.bin"],
        ["copy", "bad_record.bin", "d/litfile0.bin"]],
     "steps": [["d/halmat.bin"]]},
    {"id": "litfile_preference", "setup": [
        ["copy", "test_repeat/halmat.bin", "d/halmat.bin"],
        ["copy", "test_repeat/litfile0.bin", "d/litfile.bin"],
        ["copy", "bad_record.bin", "d/litfile0.bin"]],
     "steps": [["d/halmat.bin"]]},
    # capture-only: companions load OK (corrupt gz memory degrades
    # gracefully in stock) and stock EXECUTES the program — the exec path
    # is the H3 seam, so the Rust replay asserts the documented seam
    # output instead of stock's execution result (H2 capture-only pattern).
    {"id": "litfile_fallback_corrupt_mem", "exec": True, "setup": [
        ["copy", "test_repeat/halmat.bin", "d/halmat.bin"],
        ["copy", "test_repeat/litfile0.bin", "d/litfile.bin"],
        ["copy", "corrupt.gz", "d/COMMON0.out.bin.gz"],
        ["copy", "test_repeat/COMMON0.out", "d/COMMON0.out"]],
     "steps": [["d/halmat.bin"]]},
    {"id": "memory_explicit_corrupt", "exec": True, "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"],
        ["copy", "test_repeat/litfile0.bin", "test_repeat/litfile0.bin"],
        ["copy", "corrupt.gz", "corrupt.gz"]],
     "steps": [["--memory", "corrupt.gz", "test_repeat/halmat.bin"]]},
    {"id": "litfile_explicit_missing", "setup": [
        ["copy", "test_repeat/halmat.bin", "test_repeat/halmat.bin"]],
     "steps": [["--litfile", "nope.bin", "test_repeat/halmat.bin"]]},
    {"id": "opt_mode_corrupt_lit2", "setup": [
        ["copy", "optmat.bin", "optdir/optmat.bin"],
        ["copy", "bad_record.bin", "optdir/litfile2.bin"]],
     "steps": [["--opt", "optdir/optmat.bin"]]},
    {"id": "py_mode_corrupt_file2", "setup": [
        ["copy", "test_repeat/halmat.bin", "pydir/FILE1.bin"],
        ["copy", "bad_record.bin", "pydir/FILE2.bin"]],
     "steps": [["--py", "pydir/FILE1.bin"]]},
    {"id": "link_roundtrip", "setup": [
        ["copy", "test_repeat/halmat.bin", "d1/halmat.bin"],
        ["copy", "test_repeat/litfile0.bin", "d1/litfile0.bin"],
        ["copy", "test_repeat/COMMON0.out", "d1/COMMON0.out"],
        ["copy", "test_bfnc_char/halmat.bin", "d2/halmat.bin"],
        ["copy", "test_bfnc_char/litfile0.bin", "d2/litfile2.bin"],
        ["copy", "test_bfnc_char/COMMON0.out", "d2/COMMON2.out"],
        ["write", "l", "d1\nd2\n"]],
     "steps": [["--link-only", "out.yhla", "--entry", "d1", "@l"],
               ["--disasm", "out.yhla"]]},
    {"id": "linkonly_disasm_conflict", "setup": [["write", "l", ".\n"]],
     "steps": [["--link-only", "out.yhla", "--disasm", "@l"]]},
]


def apply_setup(root: pathlib.Path, ops):
    for op in ops:
        if op[0] == "mkdir":
            (root / op[1]).mkdir(parents=True, exist_ok=True)
        elif op[0] == "copy":
            dst = root / op[2]
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(FIX / op[1], dst)
        elif op[0] == "write":
            (root / op[1]).write_text(op[2])
        else:
            raise SystemExit(f"bad op {op}")


def render_step(k, argv, out, err, rc):
    a = " ".join(argv) if argv else "(no args)"
    return (f"=== step {k} argv: {a}\n--- stdout ---\n{out.decode('utf-8','replace')}"
            f"--- stderr ---\n{err.decode('utf-8','replace')}"
            f"--- rc ---\n{rc}\n")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--stock", required=True)
    ap.add_argument("--only", default=None)
    args = ap.parse_args()
    GOLD.mkdir(parents=True, exist_ok=True)
    (HERE / "scenarios.json").write_text(json.dumps(SCENARIOS, indent=1) + "\n")
    tmp = pathlib.Path(os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()) / "h4-gencli"
    only = set(args.only.split(",")) if args.only else None
    n = 0
    for sc in SCENARIOS:
        if only and sc["id"] not in only:
            continue
        root = tmp / sc["id"]
        shutil.rmtree(root, ignore_errors=True)
        root.mkdir(parents=True)
        shutil.copyfile(args.stock, root / "yaHALMAT2")
        os.chmod(root / "yaHALMAT2", 0o755)
        apply_setup(root, sc["setup"])
        golden = ""
        for k, argv in enumerate(sc["steps"]):
            p = subprocess.run(["./yaHALMAT2"] + argv, cwd=root,
                               capture_output=True,
                               env={**os.environ, "TZ": "UTC"})
            golden += render_step(k, argv, p.stdout, p.stderr, p.returncode)
        (GOLD / f"cli_{sc['id']}.txt").write_text(golden)
        n += 1
    print(f"{n} cli goldens written (2 runs needed for stability; run twice and git-diff)")


if __name__ == "__main__":
    main()

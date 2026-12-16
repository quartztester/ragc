#!/usr/bin/env python3
"""Generate tests/fixtures/gemini_obc_manifest.tsv for the q12 L4 DATA row
(ragc #48): run the REAL stock yaASM (verbatim yaASM.c, gcc-built probe per
yaasm-rs/oracle/build.sh) over EVERY program source in
GeminiCatchUpandRendezvousProgram and record per-program assembly evidence.

Env (generation only; `cargo test` needs neither):
  GEMINI_SRC    stock virtualagc GeminiCatchUpandRendezvousProgram dir
                (read-only; pinned @ f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4)
  YAASM_ORACLE  built stock probe (yaasm-rs/oracle/build.sh output)

Ledger discipline (queue rule: generator exits nonzero on every FATAL /
not-compiled case BEFORE writing the manifest): each case is checked
against EXPECTED below. A case that deviates — unexpected clean assembly,
timeout, or a changed first error — is FATAL: nothing is written. So a
future source that DOES assemble cleanly aborts generation until its .obc
tape fixture + sha256 pin is added here and the manifest regenerated.
All 34 ledger rows are documented evidence-skips (NOTES.md table); that is
the sanctioned "does not compile" disposition, never a silent hole.

error-count metric (pinned): lines containing ": error:" over
stdout+stderr combined. (The earlier sw-152 memo quoted different counts
from an undocumented metric; this one is reproducible.)
"""
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
MANIFEST = os.path.join(CRATE, "tests", "fixtures", "gemini_obc_manifest.tsv")
SRC = os.environ.get("GEMINI_SRC")
PROBE = os.environ.get("YAASM_ORACLE")
PINNED_COMMIT = "f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4"

# file -> (expected rc, expected bin: "none" or sha256 of produced tape,
#          expected first ": error:" line, verbatim)
EXPECTED = {
    "AGE.f": (1, "none", "AGE.f:1: error: Unrecognized operator COPYRIGHT."),
    "ALIGNP.f": (1, "none", "ALIGNP.f:1: error: Unrecognized operator COPYRIGHT."),
    "ASCENT.f": (1, "none", "ASCENT.f:1: error: Unrecognized operator COPYRIGHT."),
    "ASM.c": (1, "none", "ASM.c:2: error: Unrecognized operator Copyright:."),
    "BENCH7.f": (1, "none", "BENCH7.f:1: error: Unrecognized operator COPYRIGHT."),
    "DSBENB.s": (1, "none", "DSBENB.s:1: error: Unrecognized operator COPYRIGHT."),
    "ERRANG.f": (1, "none", "ERRANG.f:1: error: Unrecognized operator COPYRIGHT."),
    "GANG.f": (1, "none", "GANG.f:1: error: Unrecognized operator COPYRIGHT."),
    "GEXEC.f": (1, "none", "GEXEC.f:1: error: Unrecognized operator COPYRIGHT."),
    "GEXECB.f": (1, "none", "GEXECB.f:1: error: Unrecognized operator COPYRIGHT."),
    "GONOGO.f": (1, "none", "GONOGO.f:1: error: Unrecognized operator COPYRIGHT."),
    "HDA7.s": (1, "none", "HDA7.s:1: error: Unrecognized operator COPYRIGHT."),
    "HDA9.s": (1, "none", "HDA9.s:1: error: Unrecognized operator COPYRIGHT."),
    "IDS.f": (1, "none", "IDS.f:1: error: Unrecognized operator COPYRIGHT."),
    "INSERT.f": (1, "none", "INSERT.f:1: error: Unrecognized operator COPYRIGHT."),
    "INTRINSIC.f": (1, "none", "INTRINSIC.f:1: error: Unrecognized operator COPYRIGHT:."),
    "ISZS.f": (1, "none", "ISZS.f:1: error: Unrecognized operator COPYRIGHT."),
    "KEYCN.s": (1, "none", "KEYCN.s:1: error: Unrecognized operator COPYRIGHT."),
    "KEYS.s": (1, "none", "KEYS.s:1: error: Unrecognized operator COPYRIGHT."),
    "LDB6.s": (1, "none", "LDB6.s:1: error: Unrecognized operator COPYRIGHT."),
    "MAIN7.f": (1, "none", "MAIN7.f:1: error: Unrecognized operator COPYRIGHT."),
    "MEDP3.c": (1, "none", "MEDP3.c:2: error: Unrecognized operator Copyright:."),
    "MEDP3.s": (1, "none", "MEDP3.s:1: error: Unrecognized operator COPYRIGHT."),
    "QUANT.f": (1, "none", "QUANT.f:1: error: Unrecognized operator COPYRIGHT."),
    "REENT.f": (1, "none", "REENT.f:1: error: Unrecognized operator COPYRIGHT."),
    "RNDZ.f": (1, "none", "RNDZ.f:1: error: Unrecognized operator COPYRIGHT."),
    "SELFLD.s": (1, "none", "SELFLD.s:1: error: Unrecognized operator COPYRIGHT."),
    "SENSE.c": (1, "none", "SENSE.c:2: error: Unrecognized operator Copyright:."),
    "SKIPN.s": (1, "none", "SKIPN.s:1: error: Unrecognized operator COPYRIGHT."),
    "STATE.f": (1, "none", "STATE.f:1: error: Unrecognized operator COPYRIGHT."),
    "TCTRL.c": (1, "none", "TCTRL.c:2: error: Unrecognized operator Copyright:."),
    "TCTRL.s": (1, "none", "TCTRL.s:1: error: Unrecognized operator COPYRIGHT."),
    "TDPRED.f": (1, "none", "TDPRED.f:1: error: Unrecognized operator COPYRIGHT."),
    "WAIT5.f": (1, "none", "WAIT5.f:1: error: Unrecognized operator COPYRIGHT."),
}


def sha256(b):
    return hashlib.sha256(b).hexdigest()


def main():
    if not SRC or not os.path.isdir(SRC):
        sys.exit("FATAL: set GEMINI_SRC to the stock GeminiCatchUp... dir")
    if not PROBE or not os.path.isfile(PROBE):
        sys.exit("FATAL: set YAASM_ORACLE to the built stock yaasm-probe "
                 "(yaasm-rs/oracle/build.sh)")
    files = sorted(f for f in os.listdir(SRC) if f != "Makefile")
    if set(files) != set(EXPECTED):
        sys.exit(f"FATAL: folder/ledger drift: {set(files) ^ set(EXPECTED)}")
    rows = []
    for f in files:
        work = tempfile.mkdtemp(prefix="q12l4.")
        try:
            shutil.copy(os.path.join(SRC, f), work)
            src = open(os.path.join(SRC, f), "rb").read()
            try:
                p = subprocess.run([PROBE, f"--input={f}"], cwd=work,
                                   capture_output=True, timeout=60)
                rc, out = p.returncode, p.stdout + p.stderr
            except subprocess.TimeoutExpired:
                sys.exit(f"FATAL: {f}: yaASM timed out (60 s)")
            binp = os.path.join(work, "yaASM.bin")
            tape = open(binp, "rb").read() if os.path.exists(binp) else None
            errs = [l for l in out.decode("latin-1").splitlines()
                    if ": error:" in l]
            exp_rc, exp_bin, exp_err = EXPECTED[f]
            got_bin = "none" if tape is None else sha256(tape)
            got_err = errs[0].strip() if errs else ""
            if (rc, got_bin, got_err) != (exp_rc, exp_bin, exp_err):
                sys.exit(f"FATAL: {f} deviates from ledger: got rc={rc} "
                         f"bin={got_bin} first_err={got_err!r}")
            status = "fixture" if tape is not None else "evidence-skip"
            if tape is not None:  # no fixtures today; live path if a source ever compiles
                fixdir = os.path.join(CRATE, "tests", "fixtures")
                open(os.path.join(fixdir, f"gemini_{f}.bin"), "wb").write(tape)
            rows.append([f, status, str(len(src)), sha256(src), str(rc),
                         got_bin, str(len(errs)), got_err])
        finally:
            shutil.rmtree(work, ignore_errors=True)
    with open(MANIFEST, "w") as m:
        m.write("# GeminiCatchUp .obc evidence manifest (ragc #48, q12 L4).\n")
        m.write(f"# stock virtualagc @ {PINNED_COMMIT}; probe = verbatim "
                "yaASM.c (sha256 33522f25cca7a64b56b5819908105afc499f612b0dd8b2fa306cf18bc8b7298e), "
                "gcc -O2 -w -Dmain=stock_main + probe.c\n")
        m.write("# regenerate: GEMINI_SRC=... YAASM_ORACLE=... python3 oracle/gen_gemini_obc.py\n")
        m.write("# tests/gemini_obc.rs guards this manifest; see NOTES.md for the per-program verdicts.\n")
        m.write("file\tstatus\tbytes\tsrc_sha256\trc\tbin_produced\tn_error_lines\tfirst_error\n")
        for r in rows:
            m.write("\t".join(r) + "\n")
    n_fix = sum(1 for r in rows if r[1] == "fixture")
    print(f"wrote {MANIFEST}: {len(rows)} programs, {n_fix} fixtures, "
          f"{len(rows) - n_fix} evidence-skip")


if __name__ == "__main__":
    main()

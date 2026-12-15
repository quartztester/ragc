#!/usr/bin/env python3
"""Generate tests/golden/* from REAL stock-C oracle runs (yaasm-probe).

The listing's second line embeds a ctime() timestamp (and its timezone),
the ONLY nondeterministic bytes in stock output: `processed <...>` is
normalized to `processed <CTIME>` in committed .lst goldens and in Rust
output at test time (tests/goldens.rs). Everything else — full listing,
stderr, yaASM.bin tape, exit code — is byte-golden.

If YAASM_RUST=<path> is set, the same cases are run through the Rust
binary and asserted byte-identical before anything is committed.

Run: python3 oracle/gen_goldens.sh-equivalent  (from anywhere)
"""
import os, re, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
DECKS = os.path.join(CRATE, "tests", "decks")
GOLD = os.path.join(CRATE, "tests", "golden")
PROBE = os.path.join(HERE, "yaasm-probe")
RUST = os.environ.get("YAASM_RUST")
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()

CTIME = re.compile(rb"( processed ).*?(\n)")


def norm(b: bytes) -> bytes:
    return CTIME.sub(rb"\1<CTIME>\2", b, count=1)


def run(binary, args, workdir):
    p = subprocess.run([binary] + args, cwd=workdir, capture_output=True)
    binfile = os.path.join(workdir, "yaASM.bin")
    tape = open(binfile, "rb").read() if os.path.exists(binfile) else None
    if os.path.exists(binfile):
        os.remove(binfile)
    return p.stdout, p.stderr, p.returncode, tape


def case(deck, out_prefix):
    work = tempfile.mkdtemp(prefix="yaasm-gen.", dir=SCRATCH)
    try:
        for f in os.listdir(DECKS):
            shutil.copy(os.path.join(DECKS, f), work)
        so, se, rc, tape = run(PROBE, [f"--input={deck}"], work)
        os.makedirs(GOLD, exist_ok=True)
        with open(os.path.join(GOLD, out_prefix + ".lst"), "wb") as f:
            f.write(norm(so))
        with open(os.path.join(GOLD, out_prefix + ".err"), "wb") as f:
            f.write(se)
        with open(os.path.join(GOLD, out_prefix + ".rc"), "w") as f:
            f.write(f"{rc}\n")
        if tape is not None:
            with open(os.path.join(GOLD, out_prefix + ".bin"), "wb") as f:
                f.write(tape)
        if RUST:
            rso, rse, rrc, rtape = run(RUST, [f"--input={deck}"], work)
            assert norm(rso) == norm(so), f"{deck}: rust stdout differs"
            assert rse == se, f"{deck}: rust stderr differs"
            assert rrc == rc, f"{deck}: rust rc {rrc} != {rc}"
            assert rtape == tape, f"{deck}: rust bin differs"
            print(f"{deck}: C==Rust ✓")
        else:
            print(f"{deck}: golden written (rc={rc})")
    finally:
        shutil.rmtree(work, ignore_errors=True)


INVOCATIONS = [
    ("help", ["--help"]),
    ("hwm", ["--hwm", "--input=Test.obc"]),
    ("bogus", ["--bogus"]),
    ("code-mrange", ["--code=9-0-0-0", "--input=Test.obc"]),
    ("code-srange", ["--code=0-20-3-0", "--input=Test.obc"]),
    ("missing-input", ["--input=nope.obc"]),
    ("no-args", []),
    ("code-start", ["--code=0-17-2-000", "--input=Test2.obc"]),
    ("hwm-code2", ["--hwm", "--code=0-00-2-000", "--input=edge-syn.obc"]),
]


def invocation(name, argv):
    work = tempfile.mkdtemp(prefix="yaasm-gen.", dir=SCRATCH)
    try:
        for f in os.listdir(DECKS):
            shutil.copy(os.path.join(DECKS, f), work)
        so, se, rc, _ = run(PROBE, argv, work)
        txt = ("rc=%d\n--stderr--\n" % rc).encode() + se + b"--stdout--\n" + norm(so)
        os.makedirs(GOLD, exist_ok=True)
        with open(os.path.join(GOLD, f"inv-{name}.txt"), "wb") as f:
            f.write(txt)
        if RUST:
            rso, rse, rrc, _ = run(RUST, argv, work)
            rtxt = ("rc=%d\n--stderr--\n" % rrc).encode() + rse + b"--stdout--\n" + norm(rso)
            assert rtxt == txt, f"invocation {name}: rust differs"
            print(f"invocation {name}: C==Rust ✓")
        else:
            print(f"invocation {name}: golden written (rc={rc})")
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main():
    if not os.path.exists(PROBE):
        sys.exit("run oracle/build.sh first")
    for deck in sorted(os.listdir(DECKS)):
        if deck.endswith(".obc"):
            case(deck, deck)
    for name, argv in INVOCATIONS:
        invocation(name, argv)
    print("goldens written to", GOLD)


if __name__ == "__main__":
    main()

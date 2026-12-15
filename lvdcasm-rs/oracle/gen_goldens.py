#!/usr/bin/env python3
# Generate byte-goldens for lvdcasm-rs from the STOCK yaASM.py oracle.
# Every case is run twice against the live python3 interpreter and must be
# byte-identical across runs (2-run stability gate) before it is committed.
# Usage: python3 oracle/gen_goldens.py [case ...]   (default: all)
import os, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
FIX = os.path.join(CRATE, "tests", "fixtures")
GOLD = os.path.join(CRATE, "tests", "golden")
STOCK = os.environ.get("STOCK_YAASM", os.path.join(HERE, "yaASM.py"))

# name, argv, stdin fixture (None = /dev/null), extra files copied into the run cwd
CASES = [
    ("s1967",     [], "s1967.lvdc", []),
    ("ptc",       ["--ptc", "PTC.tsv"], "PTC.lvdc8", ["PTC.tsv"]),
    ("past",      ["--ptc", "--past-bugs"], "PAST.lvdc", []),
    ("kitchen",   [], "kitchen.lvdc", []),
    ("ptcsmall",  ["--ptc"], "ptcsmall.lvdc", []),
    ("probe",     [], "probe.lvdc", []),
    ("help",      ["--help"], None, []),
    ("bogus",     ["--nope"], None, []),
]

def run(case):
    name, argv, stdin, extras = case
    d = tempfile.mkdtemp(prefix="lvdcasm-gold-")
    for e in extras:
        shutil.copy(os.path.join(FIX, e), os.path.join(d, e))
    si = subprocess.DEVNULL if stdin is None else open(os.path.join(FIX, stdin), "rb")
    p = subprocess.run([sys.executable, STOCK] + argv, stdin=si, cwd=d,
                       stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=600)
    if si is not subprocess.DEVNULL:
        si.close()
    tree = {}
    for f in sorted(os.listdir(d)):
        if f in extras or os.path.isdir(os.path.join(d, f)):
            continue
        tree[f] = open(os.path.join(d, f), "rb").read()
    shutil.rmtree(d)
    return p.returncode, p.stdout, p.stderr, tree

def main():
    wanted = sys.argv[1:] or [c[0] for c in CASES]
    for case in CASES:
        if case[0] not in wanted:
            continue
        a = run(case)
        b = run(case)
        if a != b:
            sys.exit("NOT 2-RUN STABLE: %s" % case[0])
        gdir = os.path.join(GOLD, case[0])
        if os.path.isdir(gdir):
            shutil.rmtree(gdir)
        os.makedirs(os.path.join(gdir, "1.tree"))
        open(os.path.join(gdir, "1.args"), "w").write("\t".join(case[1]) + "\n")
        open(os.path.join(gdir, "1.stdin"), "w").write(case[2] or "")
        open(os.path.join(gdir, "1.rc"), "w").write(str(a[0]) + "\n")
        open(os.path.join(gdir, "1.stdout"), "wb").write(a[1])
        open(os.path.join(gdir, "1.stderr"), "wb").write(a[2])
        for f, data in a[3].items():
            open(os.path.join(gdir, "1.tree", f), "wb").write(data)
        print("golden %-10s rc=%d stdout=%d tree=%s" % (case[0], a[0], len(a[1]), sorted(a[3])))

if __name__ == "__main__":
    main()

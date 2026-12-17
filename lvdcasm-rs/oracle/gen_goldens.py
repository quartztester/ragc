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
    ("macros",    [], "macros.lvdc", []),
    ("macroerr",  [], "macroerr.lvdc", []),
    ("ptcmac",    ["--ptc"], "ptcmac.lvdc", []),
    # wave-3a: --html goldens (yaASM.html rides the 1.tree/ byte-compare;
    # stock reads oracle/template.html from sys.path[0]).  Macro-free decks;
    # the wave-3b macro-anchor loop doesn't touch them (verified byte-stable).
    ("kitchenhtml", ["--html"], "kitchen.lvdc", []),
    ("probehtml", ["--html"], "probe.lvdc", []),
    ("ptcsmallhtml", ["--ptc", "--html"], "ptcsmall.lvdc", []),
    ("ptchtml",   ["--ptc", "--html", "PTC.tsv"], "PTC.lvdc8", ["PTC.tsv"]),
    ("pasthtml",  ["--ptc", "--past-bugs", "--html"], "PAST.lvdc", []),
    ("htmlquirk", ["--html", "--flowcharts=fc", "htmlquirk.tsv"], "htmlquirk.lvdc", ["htmlquirk.tsv"]),
    # wave-3b: macro-html sites (H5 anchor loop, H8/H10 macro branches).
    # s1967 is the dossier case: 6 MACRO defs, zero calls (9 `ma` spans);
    # macroshtml calls macros through html; macformhtml pins the
    # symbols->constants->macros->forms anchor interleave + operand `ma`.
    ("s1967html",   ["--html"], "s1967.lvdc", []),
    ("macroshtml",  ["--html"], "macros.lvdc", []),
    ("macformhtml", ["--html"], "macform.lvdc", []),
    ("help",      ["--help"], None, []),
    ("bogus",     ["--nope"], None, []),
    # wave-2 standalone dev tools (see NOTES.md); "shim" cases run the stock
    # script through oracle/eof_exit.py because stock REPL loops spin at EOF.
    ("unop",       [], "unop.in", []),
    ("unhop",      [], "unhop.in", []),
    ("checkdup",   [], "checkdup.tsv", []),
    ("checkdupbad",[], "checkdupbad.tsv", []),
    ("checkdupaddr",[], "checkdupaddr.tsv", []),
    ("leftseq",    ["50", "200", "250", "1000", "203XX"], "leftseq.tsv", []),
    ("leftseqbad", ["XX"], "leftseq.tsv", []),
    ("lvdcmult",   ["--test"], "lvdcmult.in", []),
    ("replexpr",   ["--test-expressions"], "replexpr.in", []),
    ("arith360",   ["--test"], "arith.in", []),
    ("arithibm",   ["--test"], "arith.in", []),
    ("arithibm360",["--system=360", "--test"], "arith.in", []),
    ("arithcheck", ["--check"], "arithcheck.lst", []),
    # wave-4: flowchart generators (yaASMflowchart.py / yaASMflowchart2.py).
    # Both are stdin-driven and write *.dot files into the cwd; the whole
    # emitted .dot set rides the 1.tree/ byte-compare (including the empty
    # title file literally named ".dot" in fc2e).  Stock emits python-version
    # SyntaxWarnings on fc2 (invalid escapes at :187-189), so fc2 cases run
    # under -W ignore (nowarn flag in TOOLS).
    ("fc1k",    [], "fckitchen.lvdc", []),
    ("fc1sdl",  ["--sdl"], "fckitchen.lvdc", []),
    ("fc1lj",   ["--left-justify"], "fckitchen.lvdc", []),
    ("fc1ljc",  ["--left-justify", "--inconsolata"], "fckitchen.lvdc", []),
    ("fc1jb",   [], "fcjblank.lvdc", []),
    ("fc1fx",   [], "fx-flowchart.lvdc", []),
    ("fc1je",   [], "fcjempty.lvdc", []),
    ("fc2k",    [], "fckitchen2.lvdc", []),
    ("fc2ns",   ["--no-sdl"], "fckitchen2.lvdc", []),
    ("fc2sim",  ["--simplified"], "fckitchen2.lvdc", []),
    ("fc2n",    ["--print-nodes"], "fc2nodes.lvdc", []),
    ("fc2d",    [], "fc2debug.lvdc", []),
    ("fc2e",    [], "fc2err.lvdc", []),
    ("fc2j",    [], "fc2jonly.lvdc", []),
    ("fc2fx",   [], "fx-flowchart.lvdc", []),
    ("fc2help", ["--help"], None, []),
]

# tool cases: name -> (rust bin, stock script, run through eof_exit shim,
# tb, nowarn).  tb=True means stock dies with a traceback whose text embeds
# the script path (unportable byte-for-byte); the golden then pins rc=1 and an
# empty stderr, and the Rust port exits 1 silently.  nowarn=True prepends
# -W ignore (stock flowchart2 has invalid escape sequences whose SyntaxWarning
# text embeds the script path).
TOOLS = {
    "unop":        ("unOP", "unOP.py", False, False, False),
    "unhop":       ("unHOP", "unHOP.py", False, True, False),
    "checkdup":    ("checkDuplex", "checkDuplex.py", False, False, False),
    "checkdupbad": ("checkDuplex", "checkDuplex.py", False, False, False),
    "checkdupaddr":("checkDuplex", "checkDuplex.py", False, False, False),
    "leftseq":     ("leftSequence", "leftSequence.py", False, False, False),
    "leftseqbad":  ("leftSequence", "leftSequence.py", False, True, False),
    "lvdcmult":    ("lvdcMultiply", "lvdcMultiply.py", True, False, False),
    "replexpr":    ("yaASMexpression", "yaASMexpression.py", True, False, False),
    "arith360":    ("arithmetic360", "arithmetic360.py", True, True, False),
    "arithibm":    ("arithmeticIBM", "arithmeticIBM.py", True, True, False),
    "arithibm360": ("arithmeticIBM", "arithmeticIBM.py", True, True, False),
    "arithcheck":  ("arithmeticIBM", "arithmeticIBM.py", False, False, False),
    "fc1k":        ("yaASMflowchart", "yaASMflowchart.py", False, False, False),
    "fc1sdl":      ("yaASMflowchart", "yaASMflowchart.py", False, False, False),
    "fc1lj":       ("yaASMflowchart", "yaASMflowchart.py", False, False, False),
    "fc1ljc":      ("yaASMflowchart", "yaASMflowchart.py", False, False, False),
    "fc1jb":       ("yaASMflowchart", "yaASMflowchart.py", False, False, False),
    "fc1fx":       ("yaASMflowchart", "yaASMflowchart.py", False, False, False),
    "fc1je":       ("yaASMflowchart", "yaASMflowchart.py", False, True, False),
    "fc2k":        ("yaASMflowchart2", "yaASMflowchart2.py", False, False, True),
    "fc2ns":       ("yaASMflowchart2", "yaASMflowchart2.py", False, False, True),
    "fc2sim":      ("yaASMflowchart2", "yaASMflowchart2.py", False, False, True),
    "fc2n":        ("yaASMflowchart2", "yaASMflowchart2.py", False, False, True),
    "fc2d":        ("yaASMflowchart2", "yaASMflowchart2.py", False, False, True),
    "fc2e":        ("yaASMflowchart2", "yaASMflowchart2.py", False, False, True),
    "fc2j":        ("yaASMflowchart2", "yaASMflowchart2.py", False, True, True),
    "fc2fx":       ("yaASMflowchart2", "yaASMflowchart2.py", False, False, True),
    "fc2help":     ("yaASMflowchart2", "yaASMflowchart2.py", False, False, True),
}

def run(case):
    name, argv, stdin, extras = case
    d = tempfile.mkdtemp(prefix="lvdcasm-gold-")
    for e in extras:
        shutil.copy(os.path.join(FIX, e), os.path.join(d, e))
    si = subprocess.DEVNULL if stdin is None else open(os.path.join(FIX, stdin), "rb")
    if name in TOOLS:
        _, script, shim, _tb, nowarn = TOOLS[name]
        script = os.path.join(HERE, script)
        pre = ["-W", "ignore"] if nowarn else []
        if shim:
            cmd = [sys.executable] + pre + [os.path.join(HERE, "eof_exit.py"), script] + argv
        else:
            cmd = [sys.executable] + pre + [script] + argv
    else:
        cmd = [sys.executable, STOCK] + argv
    p = subprocess.run(cmd, stdin=si, cwd=d,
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
        if case[0] in TOOLS:
            open(os.path.join(gdir, "1.bin"), "w").write(TOOLS[case[0]][0] + "\n")
        open(os.path.join(gdir, "1.rc"), "w").write(str(a[0]) + "\n")
        open(os.path.join(gdir, "1.stdout"), "wb").write(a[1])
        tb = case[0] in TOOLS and TOOLS[case[0]][3]
        open(os.path.join(gdir, "1.stderr"), "wb").write(b"" if tb else a[2])
        for f, data in a[3].items():
            open(os.path.join(gdir, "1.tree", f), "wb").write(data)
        print("golden %-10s rc=%d stdout=%d tree=%s" % (case[0], a[0], len(a[1]), sorted(a[3])))

if __name__ == "__main__":
    main()

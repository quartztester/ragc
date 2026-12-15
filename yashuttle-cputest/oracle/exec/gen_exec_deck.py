#!/usr/bin/env python3
"""Generate the cpu-instr-exec deck (tests/fixtures/instr_stream.txt) and its
golden (tests/golden/instr_stream.golden) — ragc #48 row 13, batch sw-150.

Provenance is cpucore's stock probe: the fixture is one probe transcript and
the golden is that same run's `T ` lines (stock output by construction, the
house pattern). Real fixture (hw1,hw2) pairs are planted by the probe's own
`HARVEST <SEC> <base> <skip> 2` directive compiled from the verbatim header
`oracle/stock/cpu_instr_exec_fixtures.h` (skip=idx, take=2 plants fixture[0]
at base and fixture[idx] at base+2; NIA=base+2 fetches fixture[idx]).

Per-fixture isolation mirrors the stock driver's per-fixture load_baseline:
REG/DSE/PSW re-plant the full EXEC_BASELINE (the ExecBaseline struct's five
fields — intPending/counters are NOT part of it and drift in stock too; the
transcript T-line adoption keeps the Rust side on stock truth for those),
and memory reverts via a SPARSE revert line: only the halfwords that fixture
actually wrote, captured in phase 1 by running every sampled fixture in its
own fresh probe machine (true stock isolation, one process per fixture).
Words 4100/4101 are zeroed per fixture: PB-prefixed fetches read up to
nia+3 and stock saw the zeroed page beyond the planted pair.

Deck size: SAMPLE_N sampled fixtures per harvestable set (stride len//n,
always incl. fixture 0). SAMPLE_N=0 means the FULL header (all 39,700
fixtures). Set list = probe.c FIXLIST (125 of 135 sets; DIAG/ISPB/PC/DED/
DEDR/LECR/LED/MED/MEDR/SEDR are excluded by the probe — opaque CPU-field
writes, see probe.c comment).

Env: CPUCORE_ORACLE = path to yashuttle-cpucore/oracle (default
../../yashuttle-cpucore/oracle, the merged layout).
"""
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(os.path.dirname(HERE))          # .../yashuttle-cputest
ORACLE = os.environ.get("CPUCORE_ORACLE",
                        os.path.join(CRATE, "..", "yashuttle-cpucore", "oracle"))
HEADER = os.path.join(ORACLE, "stock", "cpu_instr_exec_fixtures.h")
PROBE = os.path.join(ORACLE, "probe")
PLANT, FETCH = 4096, 4098        # harvest plant addr, fetch NIA
SAMPLE_N = int(os.environ.get("SAMPLE_N", "8"))
OUT_FIX = os.path.join(CRATE, "tests", "fixtures", "instr_stream.txt")
OUT_GOLD = os.path.join(CRATE, "tests", "golden", "instr_stream.golden")
SCRATCH = os.environ.get("EXEC_DECK_SCRATCH", "/tmp/exec-deck-gen")


def split_top(body):
    """Split a C brace-init body on top-level commas."""
    parts, depth, cur = [], 0, ""
    for ch in body:
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append(cur)
            cur = ""
        else:
            cur += ch
    parts.append(cur)
    return [p.strip() for p in parts]


def nums(s):
    return [int(t.strip().rstrip("u")) for t in s.split(",") if t.strip()]


def main():
    os.makedirs(SCRATCH, exist_ok=True)
    txt = open(HEADER).read()
    # FIXLIST (probe-harvestable set order)
    fix = re.search(r"#define FIXLIST(.*?)\n\n", open(os.path.join(ORACLE, "probe.c")).read(), re.S).group(1)
    sets = re.findall(r"HV\(([A-Z0-9]+)\)", fix)
    # EXEC_BASELINE: regs[3][9], dse[3][4], mem[4096], psw1, psw2
    m = re.search(r"EXEC_BASELINE\s*=\s*\{(.*?)\};", txt, re.S)
    parts = split_top(m.group(1))
    regs = [nums(g.strip("{}")) for g in split_top(parts[0].strip()[1:-1])]
    dse = [nums(g.strip("{}")) for g in split_top(parts[1].strip()[1:-1])]
    mem = nums(parts[2].strip("{}"))
    psw1, psw2 = int(parts[3].rstrip("u")), int(parts[4].rstrip("u"))
    assert all(len(g) == 9 for g in regs) and all(len(g) == 4 for g in dse) and len(mem) == 4096

    # set lengths
    lens = dict(re.findall(r"EXEC_FIXTURES_([A-Z0-9]+)\[(\d+)\]", txt))
    # provenance self-check: header intact — stock driver's declared totals
    tot = sum(int(v) for v in lens.values())
    checks = 0
    for line in txt.splitlines():
        m = re.match(r"\s*\{\s*\d+\s*\w*,\s*\d+\s*\w*,\s*(\d+),\s*\{\{.*?\}\},\s*(\d+),", line)
        if m:
            checks += int(m.group(1)) + int(m.group(2)) + 2
    assert tot == 39700 and checks == 111441, \
        f"header totals wrong: {tot} cases (want 39700), {checks} checks (want 111441)"
    picks = []                                    # (sec, idx) in deck order
    for s in sets:
        n = int(lens[s])
        k = n if SAMPLE_N == 0 else SAMPLE_N
        stride = max(n // k, 1) if SAMPLE_N else 1
        picks += [(s, i * stride) for i in range(min(k, n))]
    print(f"{len(sets)} sets, {len(picks)} fixtures"
          f"{' (FULL header)' if SAMPLE_N == 0 else ' (SAMPLE_N=%d)' % SAMPLE_N}")

    reg_line = "REG " + " ".join(f"{b} {i} {v}" for b, g in enumerate(regs) for i, v in enumerate(g))
    dse_line = "DSE " + " ".join(f"{b} {i} {v}" for b, g in enumerate(dse) for i, v in enumerate(g))
    psw_line = f"PSW {psw1} {psw2}"
    # probe fgets buffer is 8192: chunk long MEM directives (grammar is per-line)
    def mem_lines(pairs):
        toks = [f"{a} {v}" for a, v in pairs]
        return [f"MEM {' '.join(toks[i:i + 350])}" for i in range(0, len(toks), 350)]
    mem_lines_all = mem_lines(enumerate(mem))

    def run_probe(scn_path):
        r = subprocess.run(["env", "-i", PROBE, "run", scn_path],
                           capture_output=True, text=True)
        if r.returncode != 0:
            sys.exit(f"probe failed on {scn_path}: {r.stderr[:400]}")
        return r.stdout

    # phase 1: isolated dirty capture — one fresh machine per fixture
    mini = os.path.join(SCRATCH, "mini.scn")
    dirty = {}
    for j, (s, i) in enumerate(picks):
        with open(mini, "w") as f:
            f.write("\n".join([reg_line, dse_line, psw_line] + mem_lines_all +
                              [f"HARVEST {s} {PLANT} {i} 2",
                               f"NIA {FETCH}", "STEP"]) + "\n")
        e = [l for l in run_probe(mini).splitlines() if l.startswith("E step")]
        if not e:
            sys.exit(f"fixture {s}[{i}]: no E step line")
        dirty[j] = sorted(int(a) for a in re.findall(r"\bM(\d+)=", e[0]))
        if j % 2000 == 0:
            print(f"phase1 {j}/{len(picks)}", flush=True)

    # phase 2: final deck — sparse revert of exactly the words the fixture wrote
    scn = os.path.join(SCRATCH, "instr_stream.scn")
    with open(scn, "w") as f:
        f.write(f"# cpu-instr-exec deck scenario — generated by oracle/exec/gen_exec_deck.py\n"
                f"# (SAMPLE_N={SAMPLE_N}); do not edit, regenerate.\n")
        f.write("\n".join([reg_line, dse_line, psw_line] + mem_lines_all) + "\n")
        for j, (s, i) in enumerate(picks):
            rv = [(a, mem[a] if a < len(mem) else 0)
                  for a in dirty[j] if not PLANT <= a <= 4101]
            f.write("\n".join(mem_lines(rv)) + ("\n" if rv else ""))
            f.write(f"MEM {FETCH + 2} 0 {FETCH + 3} 0\n")   # PB zero-fill beyond the pair
            f.write(f"HARVEST {s} {PLANT} {i} 2\n")
            f.write("\n".join([reg_line, dse_line, psw_line,
                               f"NIA {FETCH}", "STEP"]) + "\n")

    # final run: fixture = the probe transcript, golden = its T lines
    out = run_probe(scn)
    with open(OUT_FIX, "w") as f:
        f.write(out)
    lines = [l for l in out.splitlines() if l.startswith("T ")]
    with open(OUT_GOLD, "w") as f:
        f.write("\n".join(lines) + "\n")
    assert len(lines) == 4 * len(picks) + 1, (len(lines), len(picks))
    print(f"fixture {os.path.getsize(OUT_FIX)} bytes; golden {len(lines)} T lines")


if __name__ == "__main__":
    main()

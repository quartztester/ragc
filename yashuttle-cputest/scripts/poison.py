#!/usr/bin/env python3
"""Poison matrix for yashuttle-cputest (ragc #48 row 13, batch sw-150, preamble v2).

The poisonable code here is the HARNESS itself (deck sequencing, seam
dispatch, golden comparison, report arithmetic) — the seams are verified
by their own crates. Strictly sequential. Each mutant runs in its own
tempfile.mkdtemp scratch copy (crate + its three held-dep sibling crates,
which the path deps resolve to) with its own CARGO_TARGET_DIR, in its own
process group; on timeout the whole group is SIGKILLed and the mutant
counts as KILLED (hang/timeout = kill, per v2). `cargo test -j2` +
RUST_TEST_THREADS=1 (host cgroup is 12 cores/32GiB).

Pre-flight (v2): every anchor is asserted unique in the live tree before
the first mutant runs.

Survivor gate: every mutant must end KILLED or carry a written
UNOBSERVABILITY proof in NOTES.md. Exit 1 if any survivor appears.
"""
import os
import shutil
import signal
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)          # .../yashuttle-cputest
ROOT = os.path.dirname(CRATE)          # workspace root holding the 4 crates
DEPS = ["yashuttle-decode", "yashuttle-cpuea", "yashuttle-cpucore"]
TIMEOUT = 600
LOG = os.path.join(CRATE, "logs", "sw150_poison.log")

# (file, anchor(s) [each exact old string, must occur exactly once], new
#  string(s) parallel to the anchors, what it breaks)
MUTANTS = [
    # ---------------- seam dispatch ----------------
    ("src/lib.rs", "yashuttle_decode::decode_line(hw1, hw2)",
     "yashuttle_decode::decode_line(hw2, hw1)",
     "decode deck feeds the seam swapped halfwords"),
    ("src/lib.rs",
     '"ea16" => split(trace::trace_ea16(&baseline(fixtures_dir), &lines)),',
     '"ea16" => split(trace::trace_ea(&baseline(fixtures_dir), &lines)),',
     "ea16 deck silently replayed through the ea seam"),
    ("src/lib.rs",
     'let hw1 = it.next().unwrap_or_default().parse::<u32>().expect("hw1");\n'
     '    let hw2 = it.next().unwrap_or_default().parse::<u32>().expect("hw2");\n'
     '    (hw1, hw2)',
     'let hw2 = it.next().unwrap_or_default().parse::<u32>().expect("hw1");\n'
     '    let hw1 = it.next().unwrap_or_default().parse::<u32>().expect("hw2");\n'
     '    (hw1, hw2)',
     "deck line parser assigns hw2 to hw1 (parse order swap)"),
    # ---------------- golden comparison ----------------
    ("src/lib.rs", "if g != w {", "if g == w {",
     "per-line golden diff condition inverted"),
    ("src/lib.rs", "if got.len() != want.len() {", "if got.len() == want.len() {",
     "length guard only fires on equal lengths"),
    ("src/lib.rs", "diffs.push(LineDiff { line: i, got: g.clone(), want: w.clone() });",
     "diffs.push(LineDiff { line: i + 1, got: g.clone(), want: w.clone() });",
     "diff line index off by one"),
    ("src/lib.rs", "golden_dir.join(file)", 'golden_dir.join(format!("{file}.txt"))',
     "golden filename mapping wrong (read panics)"),
    # ---------------- report sequencing / arithmetic ----------------
    ("src/lib.rs", "passed += 1;", "passed += 2;",
     "deck pass count over-counts"),
    # re-anchored per DECK-PLAN §4 checklist: with no stub deck in the live
    # table the `stubs` arm is dead; inject a synthetic stub Deck and
    # suppress its report line so the kill can only come from the summary
    # counter arithmetic (10/11, 1 failed vs golden 10/10, 0 failed).
    ("src/lib.rs",
     ['Deck { name: "cclogical", input: "cclogical.in", golden: "cclogical.golden", stub: None },',
      "stubs += 1;",
      'report.push_str(&format!("{:<12} STUB  {msg}\\n", deck.name));'],
     ['Deck { name: "cclogical", input: "cclogical.in", golden: "cclogical.golden", stub: None },\n'
      '    Deck { name: "synthstub", input: "", golden: "", stub: Some("poison-injected") },',
      "stubs += 0;",
      "let _ = msg;"],
     "stub deck goes uncounted in the summary (synthetic stub injected)"),
    ("src/lib.rs", "for deck in DECKS {", "for deck in &DECKS[1..] {",
     "first deck skipped in run_all (sequencing)"),
    ("src/lib.rs",
     'Deck { name: "decode", input: "decode_pairs.txt", golden: "decode.golden", stub: None },',
     'Deck { name: "decode", input: "decode.in", golden: "decode.golden", stub: None },',
     "deck input filename mapping wrong"),
    # ---------------- exec deck (cpucore seam) ----------------
    ("src/lib.rs", '            .filter(|l| l.starts_with("T "))',
     '            .filter(|l| !l.starts_with("T "))',
     "cpu-instr-exec arm keeps non-T lines instead of the T state lines"),
    # ---------------- tostr deck (decode to_str seam, sw-153) ----------------
    ("src/lib.rs", "yashuttle_decode::to_str(hw1 as u16, hw2 as u16)",
     "yashuttle_decode::to_str(hw2 as u16, hw1 as u16)",
     "tostr deck feeds the seam swapped halfwords"),
    ("src/lib.rs",
     'Deck { name: "tostr", input: "tostr_pairs.txt", golden: "tostr.golden", stub: None },',
     'Deck { name: "tostr", input: "tostr.in", golden: "tostr.golden", stub: None },',
     "tostr deck input filename mapping wrong"),
    ("src/lib.rs",
     "                yashuttle_decode::to_str(hw1 as u16, hw2 as u16)",
     "                yashuttle_decode::decode_line(hw1, hw2)",
     "tostr arm silently replayed through the decode grammar instead of toStr"),
]


def run_cargo(scratch_crate, target_dir):
    env = dict(os.environ, RUST_TEST_THREADS="1", CARGO_TARGET_DIR=target_dir)
    proc = subprocess.Popen(
        ["cargo", "test", "-j2"],
        cwd=scratch_crate, env=env,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, start_new_session=True)
    try:
        out, _ = proc.communicate(timeout=TIMEOUT)
        return proc.returncode, out
    except subprocess.TimeoutExpired:
        try:
            os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
        except ProcessLookupError:
            pass
        proc.communicate()
        return None, "TIMEOUT (killed process group)"


def main():
    only = set(int(a) for a in sys.argv[1:])  # optional: mutant indexes
    # v2 pre-flight: every anchor must be unique in the live tree.
    live = {}
    for idx, (rel, old, _new, _why) in enumerate(MUTANTS):
        src = live.get(rel) or open(os.path.join(CRATE, rel)).read()
        live[rel] = src
        for a in ([old] if isinstance(old, str) else old):
            n = src.count(a)
            assert n == 1, f"pre-flight: anchor not unique ({n}) for mutant {idx}: {a[:60]!r}"
    print(f"pre-flight: all {sum(len(m[1]) if isinstance(m[1], list) else 1 for m in MUTANTS)} anchors unique")
    log = open(LOG, "w")
    survivors = []
    killed = 0
    for idx, (rel, old, new, why) in enumerate(MUTANTS):
        if only and idx not in only:
            continue
        log.write(f"\n===== mutant {idx}: {rel}: {why}\n")
        log.flush()
        scratch = tempfile.mkdtemp(prefix="cputest-poison-")
        try:
            for name in [os.path.basename(CRATE)] + DEPS:
                shutil.copytree(os.path.join(ROOT, name), os.path.join(scratch, name),
                                symlinks=True,
                                ignore=shutil.ignore_patterns("target", "logs"))
            target = os.path.join(scratch, "yashuttle-cputest")
            path = os.path.join(target, rel)
            src = open(path).read()
            olds = [old] if isinstance(old, str) else old
            news = [new] if isinstance(new, str) else new
            for a, b in zip(olds, news):
                assert src.count(a) == 1, f"anchor not unique for mutant {idx}"
                src = src.replace(a, b)
            open(path, "w").write(src)
            rc, out = run_cargo(target, os.path.join(scratch, "target"))
            if rc is None or rc != 0:
                killed += 1
                status = "KILLED" if rc is None else f"KILLED (rc={rc})"
                tail = [l for l in out.splitlines() if "FAILED" in l or "panicked" in l]
                log.write(f"{status}: {tail[:3]}\n")
            else:
                survivors.append(idx)
                log.write("SURVIVED\n")
                log.write(out[-4000:] + "\n")
        finally:
            shutil.rmtree(scratch, ignore_errors=True)
        log.flush()
        print(f"mutant {idx:2d}: {'KILLED' if idx not in survivors else 'SURVIVED'}  {why}")
    summary = f"\n{LOG}: {killed} killed, {len(survivors)} survivors: {survivors}\n"
    log.write(summary)
    log.close()
    print(summary)
    sys.exit(1 if survivors else 0)


if __name__ == "__main__":
    main()

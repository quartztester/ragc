#!/usr/bin/env python3
"""poison.py — mutation harness for yashuttle-models-io2 (RAGC #48 row 13,
batch sw-150 follow-up).  Each mutant is a single-anchor edit to the Rust
port; the co_run goldens must diverge (nonzero test exit) for the mutant
to count as KILLED.  Mutants run SEQUENTIALLY in their own mkdtemp scratch
(own CARGO_TARGET_DIR, outside the repo) with their own process group;
timeout kills the whole group and counts as killed (a hang IS a caught
behavior change).  Do not run concurrently with cargo test on this tree.

  python3 oracle/poison.py [filter-substring]
"""
import os
import shutil
import subprocess
import sys
import tempfile

CRATE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# (name, file, old, new) — old must occur EXACTLY once in the file.
MUTANTS = [
    ("icc_hist_bucket", "src/icc.rs",
     "while bk < 7 && lag >= EDGE[bk]", "while bk < 7 && lag > EDGE[bk]"),
    ("icc_stalewords_overwrite", "src/icc.rs",
     "self.stale_words[b][g as usize] += self.q[qi].count as u64;",
     "self.stale_words[b][g as usize] = self.q[qi].count as u64;"),
    ("icc_tracecap_off_by_one", "src/icc.rs",
     "if (self.traced as i64) < icctrace_max()",
     "if (self.traced as i64) <= icctrace_max()"),
    ("icc_firstfull_stamp_gate", "src/icc.rs",
     "&& stamp >= 0.0\n                    {",
     "&& stamp <= 0.0\n                    {"),
    ("icc_headage_mean", "src/icc.rs",
     "/ self.full_head_age_n[bus as usize][g] as f64,",
     "/ (self.full_head_age_n[bus as usize][g] + 1) as f64,"),
    ("icc_expiry_blocked_continues", "src/icc.rs",
     "self.expiry_blocked[b][gi] += 1;\n                        break;",
     "self.expiry_blocked[b][gi] += 1;\n                        continue;"),
    ("icc_msg_len_clamp", "src/icc.rs",
     "let n = if self.msg_len[b] > 50 { 50 } else { self.msg_len[b] };",
     "let n = if self.msg_len[b] > 49 { 49 } else { self.msg_len[b] };"),
    ("icc_msg_change_len_only", "src/icc.rs",
     "|| self.msg_buf[b][..n as usize] != self.msg_last[b][..n as usize]",
     "|| false"),
    ("icc_seq_shown_cap", "src/icc.rs",
     "self.seq_shown < 60", "self.seq_shown < 1"),
    ("icc_lag_shown_cap", "src/icc.rs",
     "self.lag_shown < 60", "self.lag_shown < 2"),
    ("icc_lagneg_gate", "src/icc.rs",
     "if lag < 0.0 {\n                            self.lag_neg[b][gi] += 1;",
     "if lag > 0.0 {\n                            self.lag_neg[b][gi] += 1;"),
    ("icc_xmitcmds_counter", "src/icc.rs",
     "Svc::XmitCmd => {\n                self.xmit_cmds += 1;",
     "Svc::XmitCmd => {\n                self.xmit_cmds += 0;"),
    ("icc_clear_no_count", "src/icc.rs",
     "n += q.count;", "n += 0;"),
    ("icc_msgread_gates", "src/icc.rs",
     "&& self.have_want[b][(seq & 63) as usize]\n                        && self.want_seq[b][(seq & 63) as usize] == seq",
     "&& true\n                        && true"),
    ("deu_img_fillpat", "src/deu.rs",
     "} else if v == 0xc9fb || v == 0xc6c6 {", "} else if v == 0xc9fb {"),
    ("deu_img_distinct_nonzero", "src/deu.rs",
     "if !seen[v as usize] {", "if v != 0 && !seen[v as usize] {"),
    ("deu_timefill_thin", "src/deu.rs",
     "if !(old < 4 || self.timefill_nt % 20 == 0) {",
     "if !(old < 3 || self.timefill_nt % 20 == 0) {"),
    ("deu_report_200_phase", "src/deu.rs",
     "if self.commands % 200 == 0 {", "if self.commands % 200 == 1 {"),
    ("deu_render_textgate", "src/deu.rs",
     "if w & 0xc000 != 0xc000 {", "if w & 0xc000 == 0xc000 {"),
    ("deu_render_lowmask", "src/deu.rs",
     "s.push_str(LOW[g & 0x1f]);", "s.push_str(LOW[g & 0xf]);"),
    ("deu_dump_little_endian", "src/deu.rs",
     "bytes.push((v >> 8) as u8);\n                bytes.push((v & 0xff) as u8);",
     "bytes.push((v & 0xff) as u8);\n                bytes.push((v >> 8) as u8);"),
    ("deu_img_run_wordcap", "src/deu.rs",
     "while k < j && k < i + 8 {", "while k < j && k < i + 7 {"),
    ("deu_listener_line_gate", "src/deu.rs",
     "if self.listener_words > 0 {", "if self.listener_words > 6 {"),
    ("deu_wordsout_counter", "src/deu.rs",
     "self.words_out += n as i64;", "self.words_out += 0;"),
    ("deu_mode_status_gate", "src/deu.rs",
     "if self.ipl_running {\n                    let hdr = self.header();\n                    self.mode_status += 1;",
     "if self.ipled {\n                    let hdr = self.header();\n                    self.mode_status += 1;"),
]


def build_scratch():
    """Copy the crate OUT of the repo (a scratch tree of its own, so the
    poisoned build never shares a target dir or races the repo)."""
    d = tempfile.mkdtemp(prefix="io2-poison-")
    dst = os.path.join(d, "crate")
    shutil.copytree(
        CRATE, dst,
        ignore=shutil.ignore_patterns("target", ".git"), symlinks=False)
    return d, dst


def run_mutant(name, old, new, log):
    d, crate = build_scratch()
    path = os.path.join(crate, MUT_FILE[name])
    with open(path, encoding="utf-8") as f:
        src = f.read()
    assert src.count(old) == 1, f"{name}: anchor occurs {src.count(old)} times"
    with open(path, "w", encoding="utf-8") as f:
        f.write(src.replace(old, new))
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(d, "target"),
               RUST_TEST_THREADS="1")
    killed = False
    try:
        with open(log, "wb") as lf:
            p = subprocess.Popen(
                ["cargo", "test", "--release", "--test", "co_run", "-j2"],
                cwd=crate, env=env, stdout=lf, stderr=subprocess.STDOUT,
                start_new_session=True)
            try:
                rc = p.wait(timeout=300)
                killed = rc != 0
            except subprocess.TimeoutExpired:
                killed = True  # hang = behavior caught
                os.killpg(os.getpgid(p.pid), 9)
                p.wait()
    finally:
        shutil.rmtree(d, ignore_errors=True)
    return killed


MUT_FILE = {}
for (n, f, _o, _n2) in MUTANTS:
    MUT_FILE[n] = f


def main():
    filt = sys.argv[1] if len(sys.argv) > 1 else ""
    log_dir = tempfile.mkdtemp(prefix="io2-poison-log-")
    survivors = []
    ran = 0
    for (name, _f, old, new) in MUTANTS:
        if filt and filt not in name:
            continue
        ran += 1
        log = os.path.join(log_dir, name + ".log")
        open(log, "w").close()
        killed = run_mutant(name, old, new, log)
        print(f"{name}: {'KILLED' if killed else 'SURVIVED'}", flush=True)
        if not killed:
            survivors.append(name)
    print(f"ran {ran}/{len(MUTANTS)} mutants, survivors: {survivors or 'none'}")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())

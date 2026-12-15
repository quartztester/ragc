#!/usr/bin/env python3
"""sw-150 poison matrix for yashuttle-support (yaGPC2 support tier).

One mutation per run into the crate's src/*.rs; each MUST turn `cargo test`
red (rc=101) or HANG (killed at budget — a hang counts as detected, the
mutation-testing convention per the fp batch). Every mutant runs in a
FRESH scratch copy of the crate (the repo checkout is never mutated, and
the root Cargo workspace can never see these builds), with its own
CARGO_TARGET_DIR under that scratch, sequential, one process group per
mutant (start_new_session; on the 300 s budget the whole cargo/test tree
is SIGKILLed via killpg; orphans referencing the scratch are swept first).

Whole-table anchor count==1 pre-flight runs before any build; exit code
is nonzero unless killed == total - skipped - POISON_EXPECTED survivors.

usage: python3 poison.py <path-to-yashuttle-support-crate> [skip-name ...]
Log: ~/.hermes/cache/scratch/logs/sw150_poison_support.log, lines
`[NAME] rc=N (test|timeout)`, terminated by `KILLED=x/y DONE`.
"""
import glob
import os
import shutil
import signal
import subprocess
import sys
import tempfile

CRATE = os.path.abspath(sys.argv[1])
SKIP = set(sys.argv[2:])
EXPECTED = set(os.environ.get("POISON_EXPECTED", "").split())
BUDGET_S = 300
LOG = os.path.expanduser("~/.hermes/cache/scratch/logs/sw150_poison_support.log")
os.makedirs(os.path.dirname(LOG), exist_ok=True)

# name, file, old, new  (str.replace, first occurrence; old must be unique)
MUTATIONS = [
    # --- ebcdic tables ---
    ("e_dot_4a",       "src/ebcdic.rs", "46, 46, 60", "46, 44, 60"),
    ("a_pipe_4f",      "src/ebcdic.rs", "106, -1, -1, -1,", "79, -1, -1, -1,"),
    ("a_dot_4a",       "src/ebcdic.rs", "96, 75, 97", "96, 74, 97"),
    # --- strfmt ---
    ("lpad_cond",      "src/strfmt.rs", "while cur_len < length", "while cur_len <= length"),
    ("ashex_sign",     "src/strfmt.rs", 'format!("-{:x}", (v as u64).wrapping_neg())',
                                        'format!("{:x}", (v as u64).wrapping_neg())'),
    ("ashex_pad7",     "src/strfmt.rs", 'padded = format!("00000000{hex_part}")',
                                        'padded = format!("0000000{hex_part}")'),
    # --- pb (util.c) ---
    ("pb_no_upper_field", "src/pb.rs", "let is_field = c.is_ascii_alphabetic() || c == b'_';",
                                    "let is_field = c.is_ascii_lowercase() || c == b'_';"),
    ("pb_shift_off",   "src/pb.rs", "w1len - last_idx - 1", "w1len - last_idx"),
    ("pb_strip0only",  "src/pb.rs", "if c != b'0' && c != b'1' {", "if c != b'0' {"),
    ("pb_x_is_si",     "src/pb.rs", "Some(b'X') => PbType::RS,", "Some(b'X') => PbType::SI,"),
    ("pb_set_full",    "src/pb.rs", "let tv = t & (full ^ f.mask);", "let tv = t & full;"),
    ("pb_mask_bit2",   "src/pb.rs", "            mask |= 1;", "            mask |= 2;"),
    # --- json ---
    ("json_no_slash_esc", "src/json.rs", "b'/' => Some(b'/'),", "")
    ,
    ("json_no_pair",   "src/json.rs", "if (0xDC00..=0xDFFF).contains(&lo) {", "if false {"),
    ("json_2byte_shift","src/json.rs", "buf.push(0xC0 | (cp >> 6) as u8);", "buf.push(0xC0 | (cp >> 7) as u8);"),
    ("json_lastkey",   "src/json.rs", "m.iter().find(|(k, _)| k == key)", "m.iter().rev().find(|(k, _)| k == key)"),
    ("json_reverse_obj","src/json.rs", "members.push((key, val));", "members.insert(0, (key, val));"),
    ("json_no_trailing_ok", "src/json.rs", "    if !ps.ok {\n        return None;\n    }\n    Some(v)",
                                "    if !ps.ok || ps.p < text.len() {\n        return None;\n    }\n    Some(v)"),
    ("json_pair_detect","src/json.rs", "&& ps.d.get(ps.p + 1) == Some(&b'u')", "&& ps.d.get(ps.p + 1) == Some(&b'X')"),
    ("json_strlen_view","src/json.rs", "Some(i) => &s[..i],\n        None => s,", "Some(i) => &s[i..],\n        None => s,"),
    ("json_hex_upper", "src/json.rs", "} else if c.is_ascii_hexdigit() {\n            10 + (c - b'A') as u32",
                                   "} else if c.is_ascii_uppercase() && c < b'A' {\n            10 + (c - b'A') as u32"),
    # --- envcache ---
    ("env_no_negcache","src/envcache.rs", "m.insert(name.to_string(), v.clone());",
                        "if v.is_some() { m.insert(name.to_string(), v.clone()); }"),
    ("env_no_cache",   "src/envcache.rs", "if let Some(v) = m.get(name) {\n            return v.clone();\n        }", ""),
    # --- compat ---
    ("cmp_no_lower",   "src/compat.rs", "let da = c_tolower(ca) as i32;", "let da = ca as i32;"),
    ("cmp_swap",       "src/compat.rs", "return da - db;", "return db - da;"),
    ("sleep_guard",    "src/compat.rs", "if !(seconds > 0.0) {", "if !(seconds < 0.0) {"),
    # --- opts ---
    ("opts_hex_base10","src/opts.rs", "strtol(s.as_bytes(), 16)", "strtol(s.as_bytes(), 10)"),
    ("opts_timing_default", "src/opts.rs", 'timing: "poo".into(),', 'timing: "pass2".into(),'),
    ("opts_halcpsvc",  "src/opts.rs", "o.halucp_svc = false;", "o.halucp_svc = true;"),
    ("opts_rt_lt",     "src/opts.rs", "strtod(o.rt_factor.as_bytes()) <= 0.0", "strtod(o.rt_factor.as_bytes()) < 0.0"),
    ("opts_dash_always_unknown", "src/opts.rs", "tb.first() == Some(&b'-') && tb.len() > 1", "tb.first() == Some(&b'-')"),
    ("opts_timescale_default", "src/opts.rs", 'time_scale: "1.0".into(),', 'time_scale: "1".into(),'),
    ("opts_maxsteps_default",  "src/opts.rs", 'max_steps: "100000".into(),', 'max_steps: "1000000".into(),'),
    ("opts_too_many_3","src/opts.rs", "if positional_count > 1 {", "if positional_count > 2 {"),
    ("opts_no_eq_form","src/opts.rs", "if rest.is_empty() || rest.starts_with('=')", "if rest.is_empty()"),
    ("opts_help_code1","src/opts.rs", "return OptsOutcome::Exit { code: 0 };", "return OptsOutcome::Exit { code: 1 };"),
    ("opts_no_runskip","src/opts.rs", 'if start < argv.len() && argv[start] == "run" {', "if false {"),
    ("opts_no_bce_warn","src/opts.rs", "if o.bce_network && !o.real_time {", "if false {"),
    # --- strnum (shared C-lexical prefix parsers) ---
    ("sn_sign_flip",   "src/strnum.rs", "neg = s[i] == b'-';", "neg = s[i] == b'+';"),
    ("sn_hex_a_11",    "src/strnum.rs", "b'a'..=b'f' => 10 + (c - b'a') as u32,", "b'a'..=b'f' => 11 + (c - b'a') as u32,"),
    ("sn_no_exp",      "src/strnum.rs", "if j < s.len() && (s[j] == b'e' || s[j] == b'E') {", "if false {"),
]


def sweep_orphans(scratch):
    """SIGKILL cargo/test orphans referencing this scratch dir (lock hazard)."""
    me, parent = os.getpid(), os.getppid()
    for d in glob.glob("/proc/[0-9]*/cmdline"):
        pid = int(d.split("/")[2])
        if pid in (me, parent):
            continue
        try:
            cmd = open(d, "rb").read().replace(b"\0", b" ").decode(errors="replace")
        except OSError:
            continue
        if scratch in cmd and ("cargo" in cmd or "target" in cmd):
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass


def fresh_scratch():
    scratch = tempfile.mkdtemp(prefix="sw150-poison-",
                               dir=os.environ.get("SCRATCH_ROOT") or None)
    dst = os.path.join(scratch, "yashuttle-support")
    shutil.copytree(CRATE, dst, ignore=shutil.ignore_patterns("target", "oracle/probe"))
    return scratch, dst


def run_tests(dst):
    """Return cargo rc, or 'timeout' after BUDGET_S (killing the group)."""
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(os.path.dirname(dst), "target"),
               RUST_TEST_THREADS="1")
    p = subprocess.Popen(
        ["cargo", "test", "-j2", "--", "--test-threads=1"], cwd=dst, env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True)
    try:
        return p.wait(timeout=BUDGET_S)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        except OSError:
            pass
        p.wait()
        return "timeout"


# whole-table anchor pre-flight: every anchor must match exactly once
_bad = [f"{n}={open(os.path.join(CRATE, rel)).read().count(old)}"
        for n, rel, old, _ in MUTATIONS]
_bad = [b for b in _bad if not b.endswith("=1")]
if _bad:
    sys.exit(f"anchor pre-flight FAILED (count != 1): {' '.join(_bad)}")

killed = total = skipped = exp_ok = 0
with open(LOG, "w") as log:
    # warm the shared scratch target dir once (baseline build), then per-mutant
    scratch, dst = fresh_scratch()
    rc = run_tests(dst)  # baseline sanity + build cache warm
    log.write(f"[BASELINE] rc={rc}\n"); log.flush()
    if rc != 0:
        sys.exit(f"baseline test run failed (rc={rc}) — refusing to poison")
    for name, rel, old, new in MUTATIONS:
        total += 1
        if name in SKIP:
            skipped += 1
            log.write(f"[{name}] rc=SKIP\n"); log.flush()
            continue
        src = os.path.join(dst, rel)
        text = open(src).read()
        if text.count(old) != 1:
            log.write(f"[{name}] rc=BADPATCH (matches={text.count(old)})\n"); log.flush()
            print(f"{name}: BADPATCH matches={text.count(old)}", flush=True)
            continue
        open(src, "w").write(text.replace(old, new, 1))
        sweep_orphans(scratch)
        rc = run_tests(dst)
        open(src, "w").write(text)  # restore pristine for the next mutant
        det = (rc == 101) or (rc == "timeout")
        killed += det
        exp_ok += (not det) and (name in EXPECTED)
        log.write(f"[{name}] rc={rc} ({'timeout' if rc == 'timeout' else 'test'})\n")
        log.flush()
        print(f"{name}: {'KILLED' if det else 'SURVIVED'} (rc={rc})", flush=True)
    shutil.rmtree(scratch, ignore_errors=True)
    log.write(f"KILLED={killed}/{total} DONE\n")
print(f"KILLED={killed}/{total}")
sys.exit(0 if killed + skipped + exp_ok == total else 1)

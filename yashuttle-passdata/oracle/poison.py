#!/usr/bin/env python3
"""Mutation matrix for yashuttle-passdata (preamble v2b shape).

Each mutant is one literal/anchor edit to the validator/parser; KILLED if any
test (unit + pinned/golden) fails.  Every mutant runs in a unique mkdtemp COPY
of the crate with its own CARGO_TARGET_DIR, in its own session
(start_new_session), and a timeout SIGKILLs the whole process group (killpg)
— a killed-by-timeout mutant counts as killed.  Mutants run sequentially.

Run from anywhere:  python3 oracle/poison.py [name-substring]
"""
import os
import shutil
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

CRATE = Path(__file__).resolve().parent.parent

# (name, file, old, new)
MUTANTS = [
    # --- sha256 core: killed by manifest test + FIPS vectors + dump headers ---
    ("sha_k0", "src/lib.rs", "0x428a2f98, 0x71374491", "0x428a2f99, 0x71374491"),
    ("sha_h0", "src/lib.rs", "0x6a09e667, 0xbb67ae85", "0x6a09e668, 0xbb67ae85"),
    ("sha_pad_byte", "src/lib.rs", "msg.push(0x80);", "msg.push(0x00);"),
    ("sha_len_bits", "src/lib.rs", "as u64) * 8;", "as u64) * 9;"),
    ("sha_s1_rotrs", "src/lib.rs", "e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25)",
     "e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(24)"),
    ("sha_ss0_rotr13", "src/lib.rs", "a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)",
     "a.rotate_right(2) ^ a.rotate_right(14) ^ a.rotate_right(22)"),
    ("sha_sched_s0", "src/lib.rs", "rotate_right(7) ^ w[i - 15].rotate_right(18)",
     "rotate_right(7) ^ w[i - 15].rotate_right(17)"),
    ("sha_len_be", "src/lib.rs", "&bitlen.to_be_bytes()", "&bitlen.to_le_bytes()"),
    # --- parser contract arms: killed by unit reject/accept tests ---
    ("dup_key_check", "src/lib.rs", "if map.insert(key.clone(), val).is_some()",
     "if false && map.insert(key.clone(), val).is_some()"),
    ("empty_key_check", "src/lib.rs", "if key.is_empty()", "if false && key.is_empty()"),
    ("empty_array_check", "src/lib.rs", 'return Err("empty value array".to_string()); // contract: 1+ strings',
     'return Ok(v); // contract: 1+ strings'),
    ("trailing_data_check", "src/lib.rs", "if p.i != p.s.len()", "if false && p.i != p.s.len()"),
    ("control_char_check", "src/lib.rs", "c if c < 0x20 =>", "c if c < 0x00 =>"),
    ("esc_n", "src/lib.rs", "b'n' => bytes.push(b'\\n'),", "b'n' => bytes.push(b'\\t'),"),
    ("surrogate_base", "src/lib.rs", "0x10000 + ((cp - 0xD800)", "0x10001 + ((cp - 0xD800)"),
    ("surrogate_shift", "src/lib.rs", "(cp - 0xD800) << 10)", "(cp - 0xD800) << 9)"),
    # --- lookup + dump: killed by lookup tests + byte goldens ---
    ("code_fold", "src/lib.rs", "let want = code.trim().to_ascii_uppercase();",
     "let want = code.trim().to_ascii_lowercase();"),
    ("key_fold", "src/lib.rs", ".find(|(k, _)| k.trim().to_ascii_uppercase() == want)",
     ".find(|(k, _)| k.trim().to_ascii_lowercase() == want)"),
    ("key_trim", "src/lib.rs", ".find(|(k, _)| k.trim().to_ascii_uppercase() == want)",
     ".find(|(k, _)| k.to_ascii_uppercase() == want)"),
    ("dump_separator", "src/lib.rs", "out.push('\\t');", "out.push(',');"),
    ("dump_header_sha", "src/lib.rs", "sha256={src_sha256}", "sha256=0"),
    ("dump_header_count", "src/lib.rs", "entries={}\\n\", self.name, self.entries.len());",
     "entries={}\\n\", self.name, self.entries.len() + 1);"),
]


def run_suite(scratch: Path) -> bool:
    """Return True if the suite PASSES (mutant survived), False if killed."""
    env = dict(os.environ, CARGO_TARGET_DIR=str(scratch / "target"),
               RUST_TEST_THREADS="1")
    try:
        p = subprocess.Popen(
            ["cargo", "test", "-j2", "--release"],
            cwd=scratch / "crate", env=env,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            start_new_session=True)
    except OSError as e:
        print(f"  spawn failed: {e}")
        return False  # cannot run -> treat as killed (v2b: timeout=kill)
    try:
        return p.wait(timeout=600) == 0
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return False  # hang == killed per preamble v2


def main():
    filt = sys.argv[1] if len(sys.argv) > 1 else ""
    killed, survived = [], []
    for name, rel, old, new in MUTANTS:
        if filt and filt not in name:
            continue
        src = (CRATE / rel).read_text()
        n = src.count(old)
        assert n == 1, f"{name}: anchor found {n} times in {rel}"
        sc = Path(tempfile.mkdtemp(prefix=f"passdata-poison-{name}-"))
        try:
            shutil.copytree(CRATE, sc / "crate",
                            ignore=shutil.ignore_patterns("target"))
            (sc / "crate" / "Cargo.toml").write_text(
                (sc / "crate" / "Cargo.toml").read_text() + "\n[workspace]\n")
            (sc / "crate" / rel).write_text(src.replace(old, new, 1))
            ok = run_suite(sc)
        finally:
            shutil.rmtree(sc, ignore_errors=True)
        (survived if ok else killed).append(name)
        print(f"{'SURVIVED' if ok else 'KILLED  '} {name}")
    print(f"\n{len(killed)}/{len(killed) + len(survived)} killed")
    if survived:
        print("survivors:", ", ".join(survived))
        sys.exit(1)


if __name__ == "__main__":
    main()

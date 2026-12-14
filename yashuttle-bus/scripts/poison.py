#!/usr/bin/env python3
"""Poison matrix for yashuttle-bus (ragc #48 row 13, batch sw-150, preamble v2).

Strictly sequential. Each mutant runs in its own tempfile.mkdtemp scratch
copy with its own CARGO_TARGET_DIR, in its own process group; on timeout
the whole group is SIGKILLed (an orphaned cargo would otherwise hold the
build lock) and the mutant counts as KILLED (timeout = kill, per v2).
`cargo test -j2` + RUST_TEST_THREADS=1 (host cgroup is 12 cores/32GiB).
The scratch Cargo.toml gets an empty [workspace] stanza so the pre-merge
crate builds outside the root workspace — never committed (rule d).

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
CRATE = os.path.dirname(HERE)
TIMEOUT = 180

# (file, exact old string [must occur exactly once], new string, what it breaks)
MUTANTS = [
    # ---------------- pb.rs (util.c) ----------------
    ("src/pb.rs", "w1len as i32 - last_idx - 1", "w1len as i32 - last_idx",
     "field shift off by one (getFieldShft rightmost-match rule)"),
    ("src/pb.rs", "if cb == b'0' || cb == b'1' {", "if cb == b'2' || cb == b'3' {",
     "literal bits enter the field table as fields"),
    ("src/pb.rs", "desc.mask = js_parse_binary_prefix(&mask_str[..w1len]);",
     "desc.mask = js_parse_binary_prefix(&masked_str[..w1len]);",
     "opcode mask replaced by maskedVal"),
    ("src/pb.rs", "mask_str[i] = if c == b'0' || c == b'1' {\n            b'1'",
     "mask_str[i] = if c == b'0' || c == b'1' {\n            b'0'",
     "mask bit polarity inverted"),
    ("src/pb.rs", "Some(b'X') => PbType::Rs,", "Some(b'x') => PbType::Rs,",
     "/X second-halfword marker unrecognized (MSC/BCE forms)"),
    ("src/pb.rs", "desc.ptype = if has_d { PbType::Srs } else { PbType::Rr };",
     "desc.ptype = if has_d { PbType::Rr } else { PbType::Srs };",
     "SRS/RR classification swapped"),
    ("src/pb.rs", "bitlen += 1;", "bitlen = 1;",
     "multi-run field bitlen collapsed to 1"),
    ("src/pb.rs", "if c != b'0' && c != b'1' {\n            break;",
     "if c != b'0' && c != b'1' {\n            continue;",
     "js parseInt(str,2) stops-on-nonbinary removed (space-descriptor truncation)"),
    # ---------------- mcm.rs ----------------
    ("src/mcm.rs", "let addr = (addr & 0x7_ffff) as usize;", "let addr = (addr & 0x7_fffe) as usize;",
     "get16 19-bit mask loses odd addresses"),
    ("src/mcm.rs", "let addr = addr & 0x7_fffe;", "let addr = addr & 0x7_ffff;",
     "get32 stops rounding odd addresses down"),
    ("src/mcm.rs", "if check_protect && self.halfword_protected(addr) {",
     "if self.halfword_protected(addr) {",
     "checkProtect=false no longer bypasses store-protect"),
    ("src/mcm.rs", "self.data[bi + 1] = (v & 0xff) as u8;\n        }\n        true",
     "self.data[bi + 1] = (v & 0xff) as u8;\n        }\n        bi < total",
     "silent-drop write stops returning true (stock JS-TypedArray contract)"),
    ("src/mcm.rs", "self.halfword_protected(addr) || self.halfword_protected(addr + 1)",
     "self.halfword_protected(addr)",
     "set32 all-or-nothing: second halfword protect bit unchecked"),
    ("src/mcm.rs", "(self.get16(addr) << 16) | self.get16(addr + 1)",
     "(self.get16(addr + 1) << 16) | self.get16(addr)",
     "get32 halfword order swapped"),
    ("src/mcm.rs", "self.data[bi] = ((v >> 8) & 0xff) as u8;", "self.data[bi] = (v & 0xff) as u8;",
     "big-endian high byte written wrong"),
    ("src/mcm.rs", "if bi < total {\n            self.data[bi] = ((v >> 8) & 0xff) as u8;",
     "if bi <= total {\n            self.data[bi] = ((v >> 8) & 0xff) as u8;",
     "bounds check off-by-one at array end"),
    ("src/mcm.rs", "let hw_count = bytes.len() / 2;", "let hw_count = (bytes.len() + 1) / 2;",
     "load16 odd-byteLen floor removed"),
    ("src/mcm.rs", "self.set16(base + i as u32, v, false);", "self.set16(base + 2 * i as u32, v, false);",
     "load16 stride doubled"),
    ("src/mcm.rs", "if (addr as usize) < self.word_count * 2 {\n            self.prot",
     "if (addr as usize) <= self.word_count * 2 {\n            self.prot",
     "protect-array bound off-by-one (index panic)"),
    # ---------------- membus.rs ----------------
    ("src/membus.rs", "addr_mask: total.wrapping_sub(1),", "addr_mask: 0x7_ffff,",
     "bus addrMask ignores actual MCM size"),
    ("src/membus.rs", "self.mcm.get16(addr & self.addr_mask)", "self.mcm.get16(addr)",
     "bus get16 drops addrMask before MCM (non-power-of-2 bus breaks)"),
    ("src/membus.rs", "if hw <= 0x0007 {", "if hw <= 0x0008 {",
     "PSA power-off-PSW range one hw too wide"),
    ("src/membus.rs", "0x00a4..=0x00a5", "0x00a4..=0x00a6", "PSA BCE-25 range one hw too wide"),
    ("src/membus.rs", "0x00b0..=0x00b1", "0x00b0..=0x00b0", "PSA counter-2-high half dropped"),
    ("src/membus.rs", "0x00c0..=0x0102", "0x00c0..=0x0101", "PSA putaway end boundary shrunk"),
    ("src/membus.rs", "0x0104..=0x013f", "0x0104..=0x0140", "PSA diagnostics end boundary widened"),
    ("src/membus.rs", "hw >= b && hw < b + 4", "hw >= b && hw < b + 3",
     "old-PSW four-halfword blocks shrunk to three"),
    # ---------------- regmem.rs ----------------
    ("src/regmem.rs", "self.0 = ((v & 0xffff) << 16) | (self.0 & 0xffff);",
     "self.0 = (v & 0xffff) << 16;",
     "set16 clobbers the low halfword"),
    ("src/regmem.rs", "(self.0 >> 16) & 0xffff", "self.0 & 0xffff",
     "get16 reads the low instead of the high halfword"),
    ("src/regmem.rs", "let mask = 0xffff_ffffu32 ^ (1u32 << b);", "let mask = 0xffff_ffffu32;",
     "setbit32 can never clear a bit"),
    ("src/regmem.rs", "self.set32((v1 & mask) | (v << b));", "self.set32((v1 & mask) | ((v & 1) << b));",
     "setbit32 unmasked-v quirk 'fixed' (stock ORs v raw)"),
    ("src/regmem.rs", "self.dse[(base_reg & 7) as usize] = (value & 0xf) as u8;",
     "self.dse[(base_reg & 3) as usize] = (value & 0xf) as u8;",
     "dse index masked to 2 bits (the historical 4-register bug)"),
    ("src/regmem.rs", "] = (value & 0xf) as u8;", "] = (value & 0x1f) as u8;",
     "dse 4-bit truncation widened"),
    ("src/regmem.rs", "vec![Register::new(); num + 1]", "vec![Register::new(); num]",
     "inclusive [0..num] RegisterFile count quirk 'fixed'"),
    ("src/regmem.rs", "if v >= 0x8000 {", "if v > 0x8000 {",
     "set_nia sector rule misses exactly 0x8000"),
    ("src/regmem.rs", "if nia16 & 0x8000 != 0 {", "if nia16 & 0x4000 != 0 {",
     "get_nia expansion tests bit 14 instead of 15"),
    ("src/regmem.rs", "(self.bsr() << 15) | (nia16 & 0x7FFF)", "(self.bsr() << 16) | (nia16 & 0x7FFF)",
     "get_nia sector shift wrong"),
    ("src/regmem.rs", "self.g2(b'w') as i32", "(1 - self.g2(b'w')) as i32",
     "wait_state re-inverted (the gpc defect stock fixed)"),
    ("src/regmem.rs", "(self.get16() & (1u32 << b)) >> b", "(self.get32() & (1u32 << b)) >> b",
     "getbit16 reads the 32-bit cell"),
    ("src/regmem.rs", "(self.get32() & (1u32 << b)) >> b\n    }\n    pub fn getbit16",
     "(self.get32() >> b)\n    }\n    pub fn getbit16",
     "getbit32 returns the bit suffix, not one bit"),
]

SECTIONS = ["mcm", "prot", "load", "bus", "busprot", "busload", "reg", "psw", "pb", "edge"]


def run_scratest():
    """Fresh scratch copy of the crate -> cargo test; returns exit status str."""
    scratch = tempfile.mkdtemp(prefix="bus-poison-")
    dst = os.path.join(scratch, "crate")
    shutil.copytree(CRATE, dst, ignore=shutil.ignore_patterns("target", ".git", "logs"))
    with open(os.path.join(dst, "Cargo.toml"), "a") as f:
        f.write("\n[workspace]\n")  # scratch-only; rule (d): never committed
    env = dict(os.environ,
               CARGO_TARGET_DIR=os.path.join(scratch, "target"),
               RUST_TEST_THREADS="1")
    p = subprocess.Popen(
        ["cargo", "test", "-j2"], cwd=dst, env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True)
    try:
        rc = p.wait(timeout=TIMEOUT)
        status = "KILLED" if rc != 0 else "SURVIVED"
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        status = "KILLED"  # timeout == kill per preamble v2
    shutil.rmtree(scratch, ignore_errors=True)
    return status


def main():
    # sanity: baseline scratch must PASS (exit 0) before poisoning
    print("baseline scratch run ...", flush=True)
    if run_scratest() != "SURVIVED":  # unmutated crate must pass
        print("BASELINE FAILED — fix before poisoning"); return 2

    results = []
    for i, (rel, old, new, why) in enumerate(MUTANTS, 1):
        src_path = os.path.relpath(os.path.join(CRATE, rel), CRATE)
        src = open(os.path.join(CRATE, rel)).read()
        cnt = src.count(old)
        if cnt != 1:
            results.append((i, src_path, why, f"ERROR pattern x{cnt}"))
            print(f"M{i:02d} ERROR {src_path}: pattern occurs {cnt}x — {why}", flush=True)
            continue
        # apply in a scratch copy
        scratch = tempfile.mkdtemp(prefix="bus-poison-apply-")
        dst = os.path.join(scratch, "crate")
        shutil.copytree(CRATE, dst, ignore=shutil.ignore_patterns("target", ".git", "logs"))
        tgt = os.path.join(dst, rel)
        open(tgt, "w").write(src.replace(old, new, 1))
        with open(os.path.join(dst, "Cargo.toml"), "a") as f:
            f.write("\n[workspace]\n")
        env = dict(os.environ,
                   CARGO_TARGET_DIR=os.path.join(scratch, "target"),
                   RUST_TEST_THREADS="1")
        p = subprocess.Popen(["cargo", "test", "-j2"], cwd=dst, env=env,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                             start_new_session=True)
        try:
            rc = p.wait(timeout=TIMEOUT)
            status = "KILLED" if rc != 0 else "SURVIVED"
        except subprocess.TimeoutExpired:
            os.killpg(os.getpgid(p.pid), signal.SIGKILL)
            p.wait()
            status = "KILLED"
        shutil.rmtree(scratch, ignore_errors=True)
        results.append((i, src_path, why, status))
        print(f"M{i:02d} {status:8s} {src_path}: {why}", flush=True)

    killed = sum(1 for r in results if r[3] == "KILLED")
    bad = [r for r in results if r[3] != "KILLED"]
    print(f"\n==== poison matrix: {killed}/{len(results)} killed, "
          f"{len(bad)} survivor/error ====")
    for r in bad:
        print(f"  NOT KILLED: M{r[0]:02d} {r[1]}: {r[2]} — needs UNOBSERVABILITY proof in NOTES.md")
    return 0 if not bad else 1


if __name__ == "__main__":
    sys.exit(main())

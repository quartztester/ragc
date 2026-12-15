#!/usr/bin/env python3
"""H4 poison matrix: mutate the PORTED Rust CLI semantics, one at a time,
and prove the golden suite kills every mutant (H2 v2b preamble rules:
anchor pre-flight over the whole table first; scratch COPY of the crates
(never the real tree); own CARGO_TARGET_DIR under SCRATCH_ROOT;
start_new_session + killpg on timeout; sequential; a hang counts as
killed only via killpg; survivors must be justified by domain-sweep
proof, and this table currently expects ZERO survivors).

Usage:  python3 oracle/poison.py [--smoke] [--only id,..] [--list]
  --smoke  anchor + build + first 3 mutants (run this before the full pass)
"""
import argparse
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
CRATE = HERE.parent
LOADER = CRATE.parent / "yashuttle-halmat-loader"
SCRATCH = pathlib.Path(os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir())
SCRATCH.mkdir(parents=True, exist_ok=True)

M = []


def m(mid, file, old, new):
    M.append({"id": mid, "file": file, "old": old, "new": new})


# ---- start_time.civl math / scan order / saturation (probe corpus) ----
m("st_era_base", "src/start_time.rs", "era * 146097 + doe - 719468", "era * 146097 + doe - 719467")
m("st_yoe", "src/start_time.rs", "yoe * 365 + yoe / 4 - yoe / 100", "yoe * 365 + yoe / 4 + yoe / 100")
m("st_daysecs", "src/start_time.rs", "days_from_civil(y, m, d as i64) * 86400", "days_from_civil(y, m, d as i64) * 86399")
m("st_hoursecs", "src/start_time.rs", "(h as i64) * 3600", "(h as i64) * 3599")
m("st_minsecs", "src/start_time.rs", "(mi as i64) * 60 + se as i64", "(mi as i64) * 61 + se as i64")
m("st_retry", "src/start_time.rs", "if space.0 < 3", "if space.0 < 4")
m("st_neg1", "src/start_time.rs", "if secs == -1", "if secs == 0")
m("st_sat", "src/start_time.rs", "return Some(if neg { i64::MIN } else { i64::MAX });",
  "return Some(if neg { i64::MAX } else { i64::MIN });")
m("st_wrapneg", "src/start_time.rs", "(v as i64).wrapping_neg()", "(v as i64).wrapping_neg() - 1")
m("st_fmtfirst", "src/start_time.rs", "let space = sscanf_datetime(s, b' ');", "let space = sscanf_datetime(s, b'T');")
m("st_epoch", "src/start_time.rs", "strtoll_full(s)", "None")
# ---- unescape_c_string ----
m("ces_nl", "src/ces.rs", "b'n' => Some(b'\\n'),", "b'n' => Some(b'\\r'),")
m("ces_bs", "src/ces.rs", "b'\\\\' => Some(b'\\\\'),", "b'\\\\' => None,")
m("ces_skip", "src/ces.rs", "        out.push(b[i]);\n        i += 1;", "        out.push(b[i]);\n        i += 2;")
# ---- debug_color_by_name ----
m("color_black", "src/color.rs", '("black", 30),', '("black", 31),')
m("color_brown", "src/color.rs", '("brown", 33),', '("brown", 36),')
m("color_case", "src/color.rs", "a.to_ascii_lowercase() == b.to_ascii_lowercase()", "a == b")
m("color_len", "src/color.rs", "n.len() == name.len()", "n.len() <= name.len()")
# ---- argv parsing semantics ----
m("ts_ge", "src/args.rs", "Some(ts) if ts > 0.0", "Some(ts) if ts >= 0.0")
m("unpaged_gt", "src/args.rs", "device < 0 || device >= HALMAT_DEVICE_MAX as i32",
  "device < 0 || device > HALMAT_DEVICE_MAX as i32")
m("ddi_rfind", "src/args.rs", "let colon = match v.find(':')", "let colon = match v.rfind(':')")
m("ddi_cap", "src/args.rs", "if a.maps.len() >= MAX_DEVICE_MAPS", "if a.maps.len() > MAX_DEVICE_MAPS")
m("raf_cap", "src/args.rs", "if a.raf_maps.len() >= MAX_DEVICE_MAPS", "if a.raf_maps.len() > MAX_DEVICE_MAPS")
m("raf_name", "src/args.rs", "if name.is_empty() {", "if name.len() > 1024 {")
m("optpy_or", "src/args.rs", "if a.use_opt && a.use_py {", "if a.use_opt || a.use_py {")
m("help_off", "src/args.rs", 'arg == "--help"', 'arg == "--help2"')
m("disasm_off", "src/args.rs", 'arg == "--disasm"', 'arg == "--disasm2"')
# ---- @list reader ----
m("list_trunc", "src/listfile.rs", "line.truncate(899);", "line.truncate(900);")
m("list_trim", "src/listfile.rs", "Some(b'\\n') | Some(b'\\r') | Some(b' ')", "Some(b'\\n') | Some(b'\\r')")
m("chunk1023", "src/listfile.rs", ".min(pos + 1023);", ".min(pos + 128);")
# ---- companion discovery / CLI layer ----
m("lit_swap", "src/companion.rs", '&["litfile0.bin", "litfile.bin"]', '&["litfile.bin", "litfile0.bin"]')
m("errbuf512", "src/cli.rs", "let mut n = 511;", "let mut n = 512;")
m("linkonly_req", "src/cli.rs", "        if !a.path.starts_with('@') {", "        if false {")
# ---- sw-154 executor wiring (main.rs Interp hand-off; killed by the
# exec:true golden scenarios that byte-compare stock stdout) ----
m("h4_exec_run", "src/main.rs", "let rc = it.run();", "let rc = it.run() + 1;")
m("h4_exec_out", "src/main.rs", "let _ = out.write_all(&it.out);", "let _ = &it.out;")
# dispatch routing: exec-bearing plans must take the executor arm, not the seam
m("h4_exec_route", "src/main.rs", "(Some(prog), false) => {", "(Some(prog), true) => {")

EXPECTED_SURVIVORS = set()


def preflight():
    bad = []
    for mu in M:
        text = (CRATE / mu["file"]).read_text()
        n = text.count(mu["old"])
        if n != 1:
            bad.append(f"{mu['id']}: anchor count {n} in {mu['file']}")
    if bad:
        print("ANCHOR PREFLIGHT FAILED:\n" + "\n".join(bad))
        sys.exit(2)
    print(f"anchor preflight: {len(M)} mutants, all unique")


def make_ws(root: pathlib.Path):
    (root / "Cargo.toml").write_text(
        '[workspace]\nresolver = "2"\nmembers = ["yashuttle-halmat-cli", "yashuttle-halmat-loader"]\n')
    shutil.copytree(CRATE, root / "yashuttle-halmat-cli",
                    ignore=shutil.ignore_patterns("oracle/stock", "oracle/probe"))
    shutil.copytree(LOADER, root / "yashuttle-halmat-loader")


def run_suite(ws: pathlib.Path, target: pathlib.Path, timeout=600):
    env = {**os.environ,
           "CARGO_HOME": os.environ.get("CARGO_HOME", "/home/coder/.cargo"),
           "CARGO_TARGET_DIR": str(target),
           "RUST_TEST_THREADS": "1",
           "TZ": "UTC",
           "PATH": os.environ["PATH"]}
    p = subprocess.Popen(["cargo", "test", "-j2", "-p", "yashuttle-halmat-cli", "--test", "golden"],
                         cwd=ws, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         start_new_session=True)
    try:
        rc = p.wait(timeout=timeout)
        return rc == 0, False
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return False, True


def build_ok(ws: pathlib.Path, target: pathlib.Path, timeout=600):
    """Build gate: a compile failure is NOT a kill (run_suite's nonzero
    rc covers build errors too) -- confirm the mutated tree still
    compiles before counting the nonzero rc as a test kill."""
    env = {**os.environ,
           "CARGO_HOME": os.environ.get("CARGO_HOME", "/home/coder/.cargo"),
           "CARGO_TARGET_DIR": str(target),
           "RUST_TEST_THREADS": "1", "TZ": "UTC", "PATH": os.environ["PATH"]}
    p = subprocess.run(
        ["cargo", "test", "-j2", "-p", "yashuttle-halmat-cli", "--test", "golden", "--no-run"],
        cwd=ws, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        timeout=timeout)
    return p.returncode == 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--smoke", action="store_true")
    ap.add_argument("--only", default=None)
    ap.add_argument("--list", action="store_true")
    args = ap.parse_args()
    if args.list:
        for mu in M:
            print(mu["id"])
        return
    preflight()
    muts = M[:3] if args.smoke else M
    if args.only:
        ids = set(args.only.split(","))
        muts = [x for x in M if x["id"] in ids]
    root = pathlib.Path(tempfile.mkdtemp(prefix="poison-h4-", dir=SCRATCH))
    ws, target = root / "ws", root / "target"
    ws.mkdir()
    make_ws(ws)
    print("anchor run (unmutated suite must pass)...")
    ok, hung = run_suite(ws, target)
    if not ok:
        print("ANCHOR FAILED — suite not green before poisoning"); sys.exit(2)
    killed, survivors, skips = 0, [], []
    for mu in muts:
        f = ws / "yashuttle-halmat-cli" / mu["file"]
        orig = f.read_text()
        assert orig.count(mu["old"]) == 1
        f.write_text(orig.replace(mu["old"], mu["new"]))
        ok, hung = run_suite(ws, target)
        build_good = build_ok(ws, target) if not ok else True
        f.write_text(orig)
        if not ok and not build_good:
            skips.append(mu["id"])
            print(f"{mu['id']:<14} SKIP (build-fail — not a kill)", flush=True)
            continue
        status = "killed" if not ok else "SURVIVED"
        if not ok:
            killed += 1
        else:
            survivors.append(mu["id"])
        print(f"{mu['id']:<14} {status}{'  (timeout/killpg)' if hung else ''}", flush=True)
    unexp = [s for s in survivors if s not in EXPECTED_SURVIVORS]
    print(f"\nkilled {killed}/{len(muts)}; survivors {survivors}; unexpected {unexp}; skips {skips}")
    shutil.rmtree(root, ignore_errors=True)
    sys.exit(1 if unexp or skips else 0)


if __name__ == "__main__":
    main()

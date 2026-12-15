#!/usr/bin/env python3
"""Executable mutation poison for yashuttle-env (ragc #48 row 13, sw-150).

Each mutant is one small semantic edit to src/ applied to a FRESH mkdtemp
copy of the crate; `cargo test -j2 -- --test-threads=1` runs there with
its OWN CARGO_TARGET_DIR (never the repo tree, never concurrently with
anything else). Each cargo runs in its own session (start_new_session);
on the 300 s budget the whole group is SIGKILLed (killpg + orphan sweep)
and a timeout counts as KILLED. The repo checkout is never modified.

Whole-table anchor count==1 pre-flight runs before any build; exit code
is nonzero if any mutant survives outside POISON_EXPECTED (space-separated
env var) or any mutant build-fails.

Usage: python3 oracle/poison.py [logfile]
"""
import os, shutil, signal, subprocess, sys, tempfile, time

CRATE = os.path.abspath(os.path.join(os.path.dirname(__file__), '..'))
BUDGET_S = 300
EXPECTED = set(os.environ.get('POISON_EXPECTED', '').split())

M = [
 ("P01", "minSleepMs 2.0 -> 0.5 (1 ms lead sleeps)", [("src/rtpacer.rs", "self.min_sleep_ms = 2.0;", "self.min_sleep_ms = 0.5;")]),
 ("P02", "pace lead threshold doubled (4 ms lead sleeps off)", [("src/rtpacer.rs", "if ahead > self.min_sleep_ms {", "if ahead > self.min_sleep_ms * 2.0 {")]),
 ("P03", "rate-file throttle 0.5 -> 0.65 s", [("src/rtpacer.rs", "if now - self.rate_check_seconds < 0.5 {", "if now - self.rate_check_seconds < 0.65 {")]),
 ("P04", "report gate 2.0 -> 1.0 s", [("src/rtpacer.rs", "if now - self.stat_last_report_seconds < 2.0 {", "if now - self.stat_last_report_seconds < 1.0 {")]),
 ("P05", "idle cap default 5 ms -> 4 ms", [("src/rtpacer.rs", "const IDLE_CATCHUP_MAX_NS: f64 = 5_000_000.0;", "const IDLE_CATCHUP_MAX_NS: f64 = 4_000_000.0;")]),
 ("P06", "cap compare > -> >= (owed==cap counted capped)", [("src/rtpacer.rs", "if owed_ns > cap {", "if owed_ns >= cap {")]),
 ("P07", "advance guard dropped (zero advance still called)", [("src/rtpacer.rs", "if owed_ns > 0.0 {\n                cpu.advance_idle_ns(owed_ns);\n            }", "cpu.advance_idle_ns(owed_ns);")]),
 ("P08", "CATCHUP trace gate 1e6 -> 1e9", [("src/rtpacer.rs", "if owed_ns > 1e6 && trace {", "if owed_ns > 1e9 && trace {")]),
 ("P09", "ahead_ms ignores paused", [("src/rtpacer.rs", "if self.paused || !(self.factor > 0.0) {", "if !(self.factor > 0.0) {")]),
 ("P10", "masked check dropped", [("src/rtpacer.rs", "if !cpu.can_wake() {", "if !cpu.can_wake() && false {")]),
 ("P11", "idle timeout threshold doubled", [("src/rtpacer.rs", "if idle_ms > self.idle_timeout_ms {", "if idle_ms > self.idle_timeout_ms * 2.0 {")]),
 ("P12", "rebase behind gate > -> >= (counts -0.0)", [("src/rtpacer.rs", "if behind_ms > 0.0 {", "if behind_ms >= 0.0 {")]),
 ("P13", "same-factor resume gate drops paused", [("src/rtpacer.rs", "if v == self.factor && !self.paused {", "if v == self.factor {")]),
 ("P14", "init clears paused (quirk fixup)", [("src/rtpacer.rs", "self.rate_check_seconds = 0.0;\n        self.idle_timeout_ms", "self.rate_check_seconds = 0.0;\n        self.paused = false;\n        self.idle_timeout_ms")]),
 ("P16", "override wins even with env set", [("src/rtpacer.rs", "if self.idle_cap_override_ns > 0.0 && !self.catchup_env_set {", "if self.idle_cap_override_ns > 0.0 {")]),
 ("P17", "catchup env v > 0 -> v >= 0 (MS=0 accepted)", [("src/rtpacer.rs", "if v > 0.0 {\n                        self.catchup_ns = v * 1e6;", "if v >= 0.0 {\n                        self.catchup_ns = v * 1e6;")]),
 ("P19", "paused advance drops idle-start re-anchor", [("src/rtpacer.rs", "// held: no time passes, and a long pause is not an idle timeout\n            self.idle_start_wall_seconds = host.now_seconds();", "// held: no re-anchor (mutant)")]),
 ("P20", "stat_idle_calls increment dropped", [("src/rtpacer.rs", "self.stat_idle_calls += 1;\n", "")]),
 ("P22", "%g e-form threshold exp>=6 -> exp>=7", [("src/cfmt.rs", "if exp < -4 || exp >= 6 {", "if exp < -4 || exp >= 7 {")]),
 ("P23", "%g e-form low threshold -4 -> -5", [("src/cfmt.rs", "if exp < -4 || exp >= 6 {", "if exp < -5 || exp >= 6 {")]),
 ("P24", "%g exponent padding 3 -> 2 digits", [("src/cfmt.rs", "e{:+03}\"", "e{:+02}\"")]),
 ("P25", "%g prints 0 for -0.0", [("src/cfmt.rs", 'return if v.is_sign_negative() { "-0".into() } else { "0".into() };', 'return "0".into();')]),
 ("P27", "catchup knob takes lexical prefix, not full string", [("src/rtpacer.rs", "if let Some(v) = cparse::strtod_full(&e) {", "if let Some(v) = cparse::scan_f64(e.as_bytes(), 0).map(|(v, _)| v) {")]),
 ("P28", "dangling exponent not backtracked", [("src/cparse.rs", "if ed > 0 { end = k; }", "end = k;")]),
 ("P29", "infinity length 8 -> 7", [("src/cparse.rs", "{ 8 } else { 3 }", "{ 7 } else { 3 }")]),
 ("P30", "hex float form dropped", [("src/cparse.rs", "if starts_ci(rest, b\"0x\") {", "if false && starts_ci(rest, b\"0x\") {")]),
 ("P31", "ahead_ms multiplies by factor", [("src/rtpacer.rs", "/ 1000.0 / self.factor;", "/ 1000.0 * self.factor;")]),
 ("P32", "owed_ns loses factor scale", [("src/rtpacer.rs", "let mut owed_ns = -self.ahead_ms(host, cpu) * 1e6 * self.factor;", "let mut owed_ns = -self.ahead_ms(host, cpu) * 1e6;")]),
 ("P33", "sleep time not accounted", [("src/rtpacer.rs", "self.stat_sleep_seconds += host.now_seconds() - t0;", "let _ = t0;")]),
 ("P34", "rate resume drops idle anchor", [("src/rtpacer.rs", "self.idle_start_wall_seconds = now;", "let _ = now;")]),
 ("P35", "wall_ms divides instead of multiplies", [("src/rtpacer.rs", "(host.now_seconds() - self.wall_birth_seconds) * 1000.0", "(host.now_seconds() - self.wall_birth_seconds) / 1000.0")]),
 ("P36", "result name typo", [("src/rtpacer.rs", '=> "resumed",', '=> "resume",')]),
 ("P37", "rebase why index collapsed to 0", [("src/rtpacer.rs", "self.stat_rebase_why_calls[why.idx()] += 1;\n            self.stat_rebase_why_ms[why.idx()] += behind_ms;", "self.stat_rebase_why_calls[0] += 1;\n            self.stat_rebase_why_ms[0] += behind_ms;")]),
 ("P38", "peer hold counts got always", [("src/rtpacer.rs", "if got {\n            self.stat_hold_got += 1;", "if true {\n            self.stat_hold_got += 1;")]),
 ("P39", "ahead_ms adds sim origin", [("src/rtpacer.rs", "let sim_ms = (cpu.elapsed_time_us() - self.sim_start_us)", "let sim_ms = (cpu.elapsed_time_us() + self.sim_start_us)")]),
 ("P40", "capped-call counter dropped", [("src/rtpacer.rs", "self.stat_capped_calls += 1;\n", "")]),
]

def run(cmd, env, log):
    p = subprocess.Popen(cmd, cwd=env['cwd'], env=env['env'], stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, start_new_session=True)
    t0 = time.time()
    try:
        out, _ = p.communicate(timeout=BUDGET_S)
        return p.returncode, out.decode(errors='replace')
    except subprocess.TimeoutExpired:
        try:
            os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        except ProcessLookupError:
            pass
        out, _ = p.communicate()
        return 'TIMEOUT', out.decode(errors='replace')
    finally:
        log.write(f"  [{time.time()-t0:.1f}s]\n")

def main():
    logfile = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
        os.path.expanduser('~/.hermes/cache/scratch/logs'), 'sw150_poison_env.log')
    os.makedirs(os.path.dirname(logfile), exist_ok=True)
    # whole-table anchor pre-flight: every anchor must match exactly once
    for mid, _, edits in M:
        for rel, old, _ in edits:
            n = open(os.path.join(CRATE, rel)).read().count(old)
            if n != 1:
                return sys.exit(f'anchor pre-flight FAILED: {mid} {rel} count={n}')
    killed = survived = broken = 0
    survivors = []
    with open(logfile, 'w') as log:
        for mid, desc, edits in M:
            scratch = tempfile.mkdtemp(prefix=f'poison-env-{mid}-',
                                       dir=os.environ.get('SCRATCH_ROOT') or None)
            try:
                dst = os.path.join(scratch, 'yashuttle-env')
                shutil.copytree(CRATE, dst, ignore=shutil.ignore_patterns('target'))
                for rel, old, new in edits:
                    path = os.path.join(dst, rel)
                    text = open(path).read()
                    if text.count(old) != 1:
                        raise RuntimeError(f'{mid}: anchor not unique in {rel} ({text.count(old)}x)')
                    open(path, 'w').write(text.replace(old, new, 1))
                env = dict(os.environ)
                env['CARGO_TARGET_DIR'] = os.path.join(scratch, 'tgt')
                env['RUST_TEST_THREADS'] = '1'
                log.write(f'=== {mid}: {desc}\n')
                rc, out = run(['cargo', 'test', '-j2', '--offline', '--', '--test-threads=1'],
                              {'cwd': dst, 'env': env}, log)
                if rc == 'TIMEOUT':
                    killed += 1; verdict = 'KILLED (timeout)'
                elif rc == 0:
                    survived += 1; survivors.append(mid); verdict = 'SURVIVED'
                else:
                    killed += 1; verdict = f'KILLED (rc={rc})'
                    if rc not in (101,):
                        # compile failure of the mutant also counts as a
                        # kill only if it was a semantic edit; flag loudly
                        broken += 1; verdict = f'KILLED-BUILD (rc={rc})'
                log.write(f'{mid}: {verdict}\n{out[-1500:]}\n')
                print(f'{mid}: {verdict}  ({desc})', flush=True)
            finally:
                # orphan sweep + scratch removal AFTER cargo is gone
                subprocess.run(['pkill', '-TERM', '-f', scratch],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                time.sleep(0.2)
                shutil.rmtree(scratch, ignore_errors=True)
        log.write(f'\nTOTAL {len(M)}  KILLED {killed}  SURVIVED {survived}  BUILD-FAIL {broken}\n')
        print(f'TOTAL {len(M)} KILLED {killed} SURVIVED {survived} BUILD-FAIL {broken}')
    return 1 if (broken or [s for s in survivors if s not in EXPECTED]) else 0

if __name__ == '__main__':
    sys.exit(main())

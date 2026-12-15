# Harness Audit — RAGC #48 hygiene (master @ 13d831c)

Read-only sweep of ALL 34 poison harnesses on `origin/master` (`*poison*.py|.sh`).
Machine-readable table: `SCRATCH_ROOT/harness-audit.tsv`. Nothing implemented, nothing pushed.

## Log-safety classification (this batch's incident class: two runs → one log)

- **UNIQUE (safe):** models-io2 (mkdtemp log_dir, per-mutant file — the model to copy), plus 11 stdout-only harnesses with no log file at all (sw122, adta, bus, entryaero, halmat-cli, halmat-math, models-io, passdata, sensors, vehdyn, sw133).
- **CRATE-LOCAL-SHARED (10):** asm101s→REPO/logs/sw147, yaasm→crate/logs/sw152, age→REPO/logs/sw150, ap101→crate/logs/sw150, cpucore→crate/logs/sw150_cpucore, cputest→crate/logs/sw150, decode→crate/logs/sw149, timing→crate/logs/sw149_timing, cpuea.sh→logs/sw149. All `open(...,"w")`/`:>` truncate → concurrent run clobbers. Several take an argv log override, but the *default* is the shared path — that's what got hit this batch.
- **HOME-FIXED-SHARED (11):** sw142, universe (name collides with pultorak's `sw148_poison.log`), env, fp (append→interleave), halmat-loader, halucp, iop, mdm, models-mem (append, name collides with ap101/cputest filenames), support, symtab — all fixed `~/.hermes/cache/scratch/logs/*.log`. Same race, just outside the checkout.

## Checkout-mutation matrix

Mutate the live checkout in place: **asm101s, enet.sh, cpuea.sh, decode, fp, timing, vehdyn, sw133** (8). All have some restore (cp-backup, exact-bytes finally, `git checkout`, or move-back) but:
- `git checkout`-restore (enet L18/23, decode L110) restores **HEAD, not bytes** — silently eats any uncommitted work in the touched file.
- Exact-bytes finally-restore (asm101s, fp, vehdyn, timing) is **not** concurrency-safe: a second run reads the peer's mutant as its own "original" and then restores *that* — permanent corruption of the checkout after both runs finish.
- **timing** is worst: `shutil.rmtree(SRC); copytree(backup, SRC)` (L136) over the live `src/` — a concurrent run (or kill mid-window) leaves the crate with the other run's mutant or a half-restored tree.
- **sw133** uses a fixed `path+".bak"` on a hard-coded `~/.hermes/.../ragc-sw133` checkout — concurrent runs cross-restore mutants; kill between poison and move-back leaves poisoned src.

Scratch-copy isolation (never touch checkout): 24 harnesses — these are safe under concurrency except for the shared-log issue.

## SIGKILL/timeout handling

All 31 python harnesses use `start_new_session=True` + `os.killpg(SIGKILL)` on wall-timeout. None install a trap/atexit for *their own* death — in-place mutators leave the checkout poisoned on SIGKILL (the scratch-copy ones leak only scratch dirs). The 3 shell harnesses have **no** timeout/killpg at all; cpuea restores from `/tmp/poison_backup.$$` only on the happy path.

## Silent-zero audit (reports success having tested nothing)

- **pultorak-rs/oracle/poison.sh is BROKEN-ON-MASTER**: verified by raw-byte dump — *every* line of the file is prefixed with `cd "$(dirname "$0")/../.." || exit 9`, so every statement sits right of `||` and never executes. Running it = 57 no-op cds, no output, exit 0. Its 13 mutants are all silently zero on master. (Also `/home/erik` paths, fixed shared `poison_bak.tmp`.)
- **enet.sh never exits nonzero** — survivors only visible by reading the log by eye.
- **Filter/skip zero:** adta, entryaero, halmat-math, passdata, models-io, models-io2, vehdyn all `sys.exit(0)` after running **0 mutants** when a name filter matches nothing (`all([])`/empty-list semantics). sw133 likewise all-SKIP→exit 0. None of the 34 asserts `len(sel) > 0`.
- Baseline/anchor-run gates (good practice, present): ap101, cpucore, bus, halmat-cli, models-mem, support, symtab. Missing: age, yaasm, env, halucp, iop, mdm, universe, sw133, decode.

## Prioritized fix list (worst first; file:line = origin/master 13d831c)

**P0 — can corrupt the checkout**
1. `yashuttle-timing/oracle/poison.py:124,136` — stop `rmtree(SRC)+copytree(backup)` on the live `src/`. Per-mutant, write the mutated file into a per-mutant scratch **copy** of the crate (the file already mkdtemp's a scratch at L131 for target — copytree crate into it, mutate `scratch/crate/src/…`, point cargo there). Delete backup dance (L122-124,136).
2. `yaags-rs/scripts/sw133_poison_dbg_sock.py:7,57-62` — hard-coded `R` + fixed `path+".bak"`. Copy crate to `mkdtemp(dir=SCRATCH_ROOT)` once per run, mutate there, drop `.bak`; add `if not res: sys.exit(2)`.
3. `yashuttle-decode/oracle/poison.py:104,110` — replace `open(path,"w").write(mutated)` + `git checkout --` restore with scratch-copy run (mkdtemp already exists at L105 — copytree crate into it instead of sharing `path`). Restores-from-HEAD silently revert uncommitted user edits today.
4. `yashuttle-vehdyn/oracle/poison.py:96` — mutate `scratch/crate/<rel>` (copytree into the mkdtemp already at L94) instead of `CRATE/rel`; drop the L99 byte-restore.
5. `asm101s-rs/oracle/poison.py:107` + `yashuttle-fp/oracle/poison.py:138` — same one-line class: write the mutant into the per-mutant scratch copy (asm101s already mkdtemps `sc` L105) rather than `ROOT/f`. fp additionally: `sweep_orphans` (L40-56) SIGKILLs *any* process whose cmdline contains CRATE — it murders a peer sweep's cargo mid-run; scope the kill to the run's own `start_new_session` pgroup (already killpg'd) and gate on scratch path, not CRATE.

**P1 — silent zero**
6. `pultorak-rs/oracle/poison.sh` (whole file) — strip the `cd … || exit 9` line-prefix corruption (keep one `cd` at top), replace fixed `/home/erik/.../poison_bak.tmp` with `mktemp` per run, add `trap 'restore' EXIT INT TERM`, exit nonzero when any mutant survives outside an expected set.
7. `enet-rs/oracle/poison.sh:4,18-23` — remove hard-coded `/home/erik/...ragc-sw141` path (`cd "$(dirname "$0")/../.."`); accumulate `fail=1` on `rc!=101` and `exit $fail` (today: always exit 0); replace `git checkout --` restore with `cp`-backup + `trap … EXIT`.
8. Add to every filtered harness (adta:85, entryaero:146, halmat-math:141, passdata:85, models-io:103, models-io2:138, vehdyn:89, sw133:69, cpuea.sh): `if not selected: sys.exit(2)` after filter — 0 mutants run is an error, never success.
9. No-baseline-gate harnesses (age, yaasm, env, halucp, iop, mdm, universe, decode): run the unmutated suite once first and abort nonzero (copy ap101's pattern, ap101/oracle/poison.py:130-140) — otherwise "all killed" over a red baseline is meaningless.

**P2 — log race (this batch's incident)**
10. Give every CRATE-LOCAL-SHARED / HOME-FIXED-SHARED default log a unique suffix in the *default*, e.g. `LOG = os.path.join(logdir, f"swNNN_poison.{os.getpid()}.log")` or `mkdtemp(prefix="poison-log-")` like models-io2/oracle/poison.py:135 — one line each at: asm101s:11, yaasm:23, age:22, ap101:21, cpucore:56, cputest:31, decode:23, timing:20, cpuea.sh:8, sw142:28, universe:23, env:81, fp:36, halmat-loader:26, halucp:74, iop:90, mdm:84, models-mem:17, support:32, symtab:32. (Keep the argv/POISON_LOG overrides; callers pass explicit paths already.)
11. `universe-rs/oracle/poison.py:23` + `pultorak…:4` — rename so two crates stop sharing `sw148_poison.log`; models-mem:17 rename off `sw150_poison.log`.
12. Append-mode harnesses (fp:126, universe:63, models-mem:96) — with unique names from (10) this stops interleaving too.

**P3 — hygiene (cheap, do in passing)**
13. Scratch leak on kill: wrap `shutil.rmtree(scratch)` in `finally` at sw122:82, universe:94, ap101:158, bus:147/187, halmat-loader:169/191, halmat-cli:158, support:178, symtab:260.
14. mkdtemp without `dir=SCRATCH_ROOT` (NFS/quota rule 1): adta:90, ap101:115, bus:128/167, cpucore:38, cputest:129, entryaero:152, halmat-loader:161, halmat-math:144, models-io:75, models-io2:91/135, passdata:91, sensors:38/63.
15. Shell harnesses lack timeout/killpg: cpuea.sh:21 (run under `timeout 600` + killpg), pultorak/enet same on rebuild.
16. Dead `/home/erik` paths: enet.sh:4, pultorak.sh:4-8, sw133:7.

## Notes on method / not checked
- Static read of origin/master only (git grep + git show, incl. raw-byte dump for pultorak); no harness executed, so the pultorak no-op claim is from bytes, not a live run (verifiable in 2 s with `bash -x`).
- Concurrency verdicts are code-level race analysis, not hammered runs (sw147/sw149 sweeps already proved the log race empirically this batch).
- `logs/*.log` and fixtures checked into master (e.g. `yaasm-rs/logs/sw152_poison_yaasm.log`) were treated as evidence of the shared-path default, not audited as harnesses.

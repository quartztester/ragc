# H5 EVIDENCE-SKIP dossier — Halmat/data repo reachability + the 9 skipped run_fixture cases (#48 row 15, batch sw-151)

All claims below verified 2026-12-15 on this machine (stock tree
`$SCRATCH_ROOT/virtualagc/yaShuttle/yaHALMAT2` READ-ONLY; oracle
`$SCRATCH_ROOT/halmat2-oracle`; scratch `$SCRATCH_ROOT/h5-scratch`).
Companion to NOTES.md (H5 line, §5 recipe, closing fixture caveat).

## 0. Verdicts

| item | verdict |
|---|---|
| External dataset (Halmat/data) | **FETCHABLE** — public GitHub, MIT, pinned subset 1,958 B; URLs + hashes below; NOT vendored |
| 7 of 9 run_fixture cases (ifelse, while, discrete_for, case, nested, array, matrix) | **reachable-with-data** — rerun end-to-end here, output == run_all.sh expected, 7/7 |
| 2 of 9 (simple_do, proc) | **reachable-with-data, caveat** — data fetches and fixtures run, but `derive_expected()`'s reference binary is not reproducible from the public repo (see §3) |
| needs-hardware | none of the 9 |
| dead | none of the 9 |
| H5 glue itself (yaGpcOps.c + yaGpcEngineStatus.c, 450 LoC) | EVIDENCE-SKIP **stands** — receipt unchanged (`gpc_smoke_test` PASS, callsA=102 callsB=204 virtual_time=1808, NOTES §5); the Rust crate exposes a native API, status-string contract kept as doc. The data-repo finding below affects the *ref-emulator chain* row, not H5. |

## 1. Every stock-tree file referencing the external repo

The `/mnt/STORAGE/home/rburkey/git/Halmat` path is Zane Hambly's
**https://github.com/Zaneham/Halmat** ("Halmat resurrection and emulator
project"), named as the origin in README.md:1 and Plan.md:81. Stock-tree
grep of `Halmat|/mnt/STORAGE` under yaHALMAT2:

Functional (hardcoded path — breaks without the repo):

| file:line | reference |
|---|---|
| `src/tests/run_fixture.sh:12` | `HAL_SRC_DIR="/mnt/STORAGE/home/rburkey/git/Halmat/data"` (consumed :19) |
| `src/tests/run_py_fixture.sh:11` | same `HAL_SRC_DIR` (same 9 `test_*.hal`; also `HAL_S_FC.py` from in-tree `ported/`) |
| `src/tests/run_all.sh:18` | `REF_YAHALMAT="/mnt/STORAGE/home/rburkey/git/Halmat/emu/yaHALMAT"` (repo's `emu/` dir, built binary) |
| `src/tests/run_all.sh:23` | `derive_expected()`: `cp .../Halmat/data/test_$name.hal` |
| `src/tests/run_all.sh:1277` | inline `cp .../Halmat/data/test_simple_do.hal` (the `--py` section) |

Comment/citation only (no runtime dependency): `src/main.c:212`,
`src/Makefile:23` (`../Halmat/emu/Makefile` zlib note),
`src/tests/run_local_fixture.sh:3`, `README.md:1`, `Plan.md:27,81`,
`YERRORS.md:44,71`, and the `reengineered-documentation/` corpus
(181 md files cite `Halmat.pdf` as a secondary source — docs DATA tier,
already ruled pinned-files-present). No other stock file in yaShuttle
references the repo; the many `/home/rburkey/git/virtualagc/...HALSFC`
lines in the other run_*.sh point at the IN-TREE compiler (in the oracle),
not the external repo.

## 2. Reachability — PROVEN (HEAD fetches; no vendoring)

Repo facts (GitHub API, 2026-12-15): `Zaneham/Halmat`, public, **MIT**
(LICENSE blob 1,068 B), default branch `main`, not archived, last push
2026-08-26. Full HEAD tree = 115 blobs ≈ **1.9 MB**; pinned subset needed
by the 9 cases = `data/test_*.hal` only = **1,958 B** (the
`data/out_*/` prebaked dirs are the reference toolchain's compile output —
run_fixture.sh recompiles instead, so we don't need them).

- Pinned commit: `e601cc9df86792c5f9e921abcf26f523846cda7b` (2026-08-26)
- Source archive (whole repo, 1.9 MB): `https://github.com/Zaneham/Halmat/archive/e601cc9df86792c5f9e921abcf26f523846cda7b.tar.gz`
  sha256 `417ed5b63b101d809c1995e3471a28569b6461221872d59b87912dc37f98e2c1`
- Per-file URL template (HEAD 200 on all 9; content downloaded to
  h5-scratch, verified = git blob SHA from the tree API, NOT committed):
  `https://raw.githubusercontent.com/Zaneham/Halmat/e601cc9df86792c5f9e921abcf26f523846cda7b/data/test_<NAME>.hal`

| NAME | bytes | git blob SHA1 | sha256 (first 16) |
|---|---|---|---|
| simple_do | 202 | `3bb7d24cf08c67d2f97d7da33d0c60f2ea5c7e32` | `0df7fb26d8ad2a8b` |
| ifelse | 231 | `81fd843e3ce57a89984438c8e593cee6df63c5f3` | `a3dd304ced4d8a11` |
| while | 274 | `63868678f83d617035b2331d798e74192879fbb5` | `efacb2babc2f2f39` |
| discrete_for | 189 | `c2365695ba445c2563329098284cf0c75bc15fa9` | `10607c6e11e5c167` |
| case | 214 | `c30ab87190ed3f7be2cbdab937660af11d0a8cc1` | `47cddba3c4bbbea0` |
| nested | 294 | `c09c2229fbd316683be6ebea1c156dbc15375078` | `d608d410637c0056` |
| proc | 240 | `4813648c295248f6c71a3815de8cb383a5188352` | `04ae2430138632d5` |
| array | 160 | `ab8e98b05d91447959e44fb5ed687b9f3d46ac0a` | `2917219f80552ea8` |
| matrix | 154 | `117f82e636c7899251ebb607a8e675f352f6f13f` | `f3feaa986978e4a4` |

Full sha256 (of fetched pinned-commit files):
```
2917219f80552ea89ef986dd84ebb3217624e895a012091e07a584efc771e8ca  test_array.hal
47cddba3c4bbbea0812e50d9af2b71ab26f7cc075b91fc34fb57419d521eefb8  test_case.hal
10607c6e11e5c16784dbc00607bbda85c1e597ef4988a62a70fb0ec2055d26bf  test_discrete_for.hal
a3dd304ced4d8a1116cab41a4bbffa715b62c94af62e73405ea6041d595c36ef  test_ifelse.hal
f3feaa986978e4a4c787c7aae2dd0364f1c7efbeafbf20e4c247c51df5db1e72  test_matrix.hal
d608d410637c0056ce8a41277439b6ce915547aee088f3b1424050e1715eb6e0  test_nested.hal
04ae2430138632d51dbb62f813fbc46018ae91f770601f6eae6c8be00cc99831  test_proc.hal
0df7fb26d8ad2a8bca933e6daffcfc8c4f95f1ee03a02b809a1efc53adb769e8  test_simple_do.hal
efacb2babc2f2f39c9a50daec693169407f46d9f8c25239c3f5023280056a4ba  test_while.hal
```
License check: MIT — vendoring would be *permitted*, deliberately not done
(this dossier records URLs + hashes only; fetch-at-use, pinned by
commit + sha256).

## 3. The 9 cases — classification with receipts

Recipe per case (all local): copy `test_<name>.hal` → workdir → oracle
`HALSFC` (7 PASS passes, NOTES §5) → oracle `yaHALMAT2 halmat.bin` → diff.
Run 2026-12-15 (h5-scratch), PATH per NOTES recipe:

| run_all.sh:line | case | expected (in-suite) | rerun output | class |
|---|---|---|---|---|
| :31 | ifelse | `C IS FIVE\nDONE` | match | reachable-with-data |
| :32 | while | `TOTAL=              45` | match | reachable-with-data |
| :47 | discrete_for | `RESULT=              63` | match | reachable-with-data |
| :48 | case | `RESULT=              20` | match | reachable-with-data |
| :49 | nested | `K=             150` | match | reachable-with-data |
| :90 | array | `` (silent) | empty | reachable-with-data |
| :91 | matrix | `` (silent) | empty | reachable-with-data |
| :30 | simple_do | `derive_expected simple_do` | runs; ours `X=               2      Y=               1` | reachable-with-data (caveat ↓) |
| :89 | proc | `derive_expected proc` | runs; ours `Y=               6` | reachable-with-data (caveat ↓) |

Caveat (simple_do, proc only): the expected string comes from
`derive_expected()`, which runs `REF_YAHALMAT` (the reference emulator,
repo `emu/`). That emulator's **source is fetchable and builds clean**
(`make` at the pinned commit, 0 errors), but the pinned public build
**ABENDs S0C4 at PC=2 on every HALSFC-compiled image AND on the repo's own
prebaked `data/out_*/halmat.bin`** — rburkey's `/mnt/STORAGE` binary must
postdate the 2026-08-26 snapshot. So the derive step is not reproducible
publicly; the *data* is. The two expected strings are plain INTEGER-format
(11-char right-justified, 5-blank separator — same rule the 7 hardcoded
cases above pin independently), and yaHALMAT2's rerun outputs obey it.
Recommended action when these are enabled: hardcode
`X=               2      Y=               1` / `Y=               6` with a
comment citing this dossier, or regenerate via a working reference build
if one ever appears. No hardware needed anywhere; nothing dead.

Adjacent consumers reachable with the same data: `run_py_fixture.sh`
(needs `HAL_S_FC.py`, in-tree `ported/PASS1.PROCS`, present in the oracle)
and the inline `--py` simple_do section, `run_all.sh:1275-1277`.

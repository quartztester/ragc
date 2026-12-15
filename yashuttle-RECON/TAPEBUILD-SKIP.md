# TAPEBUILD-SKIP — `yaShuttle/yaGPC2/tapebuild/` EVIDENCE-SKIP receipts (#48, sw-153)

**STATUS 2026-12-15 (`fix/tapebuild-evidence`): skip narrowed, not silent.** The
4 pipeline cases that CAN run on this host (toolchain tree pins, dfg pin+patch,
OI-30 patch pair, derive.py RUN/C9FB rule) are converted to real 2-run-stable
stock-oracle byte goldens — §6, receipts `TAPEBUILD-EVIDENCE.tsv`, rerunnable
capture `oracle/tapebuild-evidence.sh`. The remaining cases stay skipped solely
because the private `PFS` repo and Don's `DPS` checkout are absent on this host
(both verified absent); per-case blockers in §7. No case is silently skipped.

Classification: **EVIDENCE-SKIP**. Build-time tape/card *production* pipeline for
the stock OI340700 build. It produces the mass-memory volume *data*; the row-13
(yaShuttle/yaGPC2) parity scope ends at compiled behavior, the volume-consuming
tier (volsource / 7z tape-data) is already ruled skip on both sides, and no
artifact the pipeline emits is pinned or embedded anywhere in this repo.
Origin of the classification: `yashuttle-RECON/NEXT-BATCH-2.md` (sw-153-recon @
f745ea0) row L2. All commands below run 2026-12-15 against
`$SCRATCH_ROOT/virtualagc` (stock tree) and `origin/master` @ 13d831c (ragc).

## 1. Inventory (11 files, 116 KB; 658 script LoC + 704 patch lines + 48 input lines)

```
$ cd $SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2/tapebuild
$ find . -type f -exec sha256sum {} + | sort -k2
6274ee384077b073bace07d54c0ba6c88450d644369422384de34d982c9d8d4f  ./build-oi30.sh
315f0bb7c8535c8331a881f9118c9571e67038a9a95825a0479c4bf803e8a3c8  ./build.sh
78e834cd4ae96dba7ea5f75af52d4c4b34142c4963c4994c431f451d4574be92  ./derive.py
f98305643ad98f3fc489961c036691e36c7231ecbb8126297ed4b3a5e2a5e443  ./inputs/extsyms-13.json
567b36867535ed08a031ee833deae7f24eea19ad2bea4fa6335f676cdb9fcfce  ./inputs/zcon-pool-unlinked.json
ece56df777008fae83584e08bdb7935f583761f2da4c32ef61ac3b41ef3046d1  ./link-and-cut.sh
e3608de0c377399e3babc130bc2bedff9f2f273dfccea59fc5b84a8ea36decdf  ./source-patches/OI340700-APPLSRC-CSPCLB-qualification.patch
3293d300465168517ba0ee095c29411a6ce3bff6d6ff1b6f9b20eba14ac3195c  ./toolchain-patches/dfg-7d90b05-to-OI340700.patch
057ec4a4137ede9df30b45235aab0aa321de6b282ec84b663f29435ae4045915  ./toolchain-patches/lnk101-first-definition-and-zcon-pool.patch
0082656f00bc5d8910c75741efa378e3ecb88d39a5e164112d77e257f2e2a0e9  ./toolchain-patches/lnk101-oi30-placement.patch
856fd2099f0af065601f4e8346c3d2e34ab5175030658de0bccd89459fa54dbb  ./toolchain-patches/mmbstamp-gpt-size-env.patch

$ find . -type f \( -name '*.sh' -o -name '*.py' \) -exec wc -l {} +
  212 ./build.sh
  151 ./derive.py
  110 ./build-oi30.sh
  185 ./link-and-cut.sh
  658 total

$ cat source-patches/* toolchain-patches/* | wc -l
704
```

Matches the NEXT-BATCH-2 row L2 measurements exactly (658 LoC, 704 patch lines,
116 KB on disk via `du -sh .`). Inputs are data-only: `extsyms-13.json` (21 L),
`zcon-pool-unlinked.json` (27 L).

## 2. What the pipeline does (read of all four scripts)

A from-source **reproduction pipeline for the Space Shuttle GPC mass-memory
tape volume** — build-time card/tape *production*, not runtime behavior:

- **`build.sh` (212 L)** — header: "Build the OI340700 mass-memory volume from
  SOURCE, end to end." Stages: (0) clone+pin the nsts-sdl-dps linker toolchain
  at tree `0dce2b7f` and dfg at `7d90b05`+patch; (1) assemble the source tree
  from PFS rev `24af1848` (OI340600 overlaid with OI340700) + PASS.REL32V0 +
  the CSPCLB source patch; (2) `compilePASS --sdl --release=OI340700`;
  (3) derive.py; (4–7) link-and-cut.sh; optional `REF=` byte-identity check;
  (8/9) `abridge_volume.py` cuts. **Outputs:**
  `OI340700-v44boot.mmv`, `OI340700-v44boot-noOPS136.mmv`,
  `OI340700-v44boot-noOPS16.mmv` (mass-memory volumes = the flight software on
  tape).
- **`derive.py` (151 L)** — the stated rules between objects and link:
  SYSLIBL1 section-index lib, RUN/ZCON runtime libs (C9FB fill), SDF padding,
  patch-source staging, per-phase csect tables from `PFS/mafgen`.
- **`link-and-cut.sh` (185 L)** — links 18 phases with `con80build`,
  cross-phase resolution (4b), pool-word splice (4c), FCMSSLPT/mmustamp
  stamping (5a/5b), **`mmu2mmv` "cut the tape"** (6), DEU critical-format decks
  via dfg + SSL checksum close (7) → `OI340700-v44boot.mmv`.
- **`build-oi30.sh` (110 L)** — same pipeline for the OI-30.17 release
  (self-declared WORK IN PROGRESS; volume IPLs, OPS 9 doesn't run yet).
- **`source-patches/`, `toolchain-patches/` (704 lines)** — the one source
  qualification patch + the four linker/dfg patches that make the reproduction
  byte-exact.

**Inputs:** PFS git repo @ rev, `Source Code/PASS.REL32V0`, `ASM101S`,
nsts-sdl-dps GitHub forks, Don's DPS checkout/venv, `inputs/*.json`,
`../tools/` helpers. **Outputs:** the three `.mmv` volumes (plus per-build
scratch logs/libs). Nothing here executes at GPC runtime; it is the factory
that mints the tape the runtime *reads*.

## 3. Why it is irrelevant to parity (all greps on ragc master @ 13d831c)

1. **No consumer of its outputs exists in the repo.**
   `git ls-files | grep -Ei '\.(mmv|tape|card|lib|rom)$'` → the only pinned
   binaries are the six ragc-ropes `.ROM` validation images (Block I/Luminary,
   unrelated to OI340700). **No `.mmv` volume, `.7z` archive, or `DEUCFLM.bin`
   is tracked** (`git ls-files | grep -Ei '7z$|v44boot|DEUCFLM|\.mmv'` → NONE).
   `git grep -n -E 'link-and-cut|build-oi30|tapebuild/build|derive\.py'` →
   NONE: no master file invokes the pipeline.
2. **Artifact-name sweep across all of master** —
   `git grep -c -E 'v44boot|noOPS136|noOPS16|DEUCFLM|extsyms-ph|PHASE[0-9]+\.lib|zcon-pool'`
   → exactly one hit: `yashuttle-support/oracle/stock/volsource.h:7`
   (`--mmu-model 1:OI340700-v44boot.7z` in a comment). That is the *volsource*
   tier — already EVIDENCE-SKIP in its own right:
   `yashuttle-support/NOTES.md` l.29–31 ("`volsource` (402 L, 7z subprocess
   pipe → **EVIDENCE-SKIP** per recon") and `yashuttle-RECON/NOTES.md` l.78
   ("yashuttle-models-mem (model logic only; **the 7z tape-data pipeline stays
   skipped**)"), reinforced by `yashuttle-models-mem/NOTES.md` l.95–97
   (encrypted-volume I/O tier skipped; only the plain-file branch of
   `load_volume` ported and pinned). The tapebuild directory is the *build
   side* of that same already-ruled data tier; ruling it skips nothing new.
3. **Row 13 parity ends at compiled behavior.** The #48 row-13 verdict is
   "every poison matrix parent-reproduced-exact" — per-crate oracle co-runs of
   compiled stock C functions/streams (support 41/41 … mdm 22/25+3 proofs). No
   crate consumes tape *data*; the only `.mmv` strings on the Rust side are
   CLI-parse fixtures (`yashuttle-support/tests/fixtures/opts_cases.txt`
   `A.mmv`/`B.mmv`/`x.mmv` filenames, `tests/golden/opts.out` help/error text)
   — filename *strings*, not volumes. `yashuttle-iop/oracle/support/opts.h`
   l.200 likewise only comments on `--mmu-model` composition.
4. **No yashuttle-* fixture embeds a pipeline output.** The artifact-name grep
   in (2) is the receipt: zero fixture files contain `v44boot`, `noOPS*`,
   `DEUCFLM`, `extsyms-ph*`, `PHASE*.lib` or `zcon-pool` content. The two
   committed `inputs/*.json` are inputs the pipeline *consumes*, referenced
   only from `link-and-cut.sh` and the stock-tree prose (`CAUSES.md`,
   `HANDOFF-OPS9.md`) — no Rust-side reader.
5. **External-input wall (secondary).** The pipeline cannot even run from repo
   content alone: `PFS` (private source overlays at rev `24af1848`) and
   `DPS` (Don's checkout + venv) live outside every tree; it reproduces a
   byte-exactness claim about *the stock build*, not about any Rust crate.

## 4. Paste-ready #48 row (mirrors LM_Simulator/WireLister house style)

- yaShuttle/yaGPC2/tapebuild (658 sh/py LoC: build.sh 212 + link-and-cut.sh 185 + derive.py 151 + build-oi30.sh 110; + 704 patch lines in source-patches/ + toolchain-patches/, + 2 inputs/*.json) — EVIDENCE-SKIP: build-time tape/card production pipeline that mints the OI340700 mass-memory .mmv volumes; the repo pins none of its outputs and no yashuttle-* fixture embeds one (artifact-name grep: 1 hit, volsource.h comment), row-13 parity ends at compiled behavior, and the consuming tape-data tier is already ruled skip (yashuttle-RECON/NOTES.md l.78, yashuttle-support/NOTES.md l.29). Receipts yashuttle-RECON/TAPEBUILD-SKIP.md. (added sw-153 recon)

## 5. Revival conditions

Revisit **only** if the scope changes in one of these ways:

1. **A crate gains a real volume consumer**: if any Rust tier is ever asked to
   *parse* a mass-memory volume (mmu2mmv card layout, SSL checksum, boot-block
   extraction) with real `.mmv` goldens — i.e. the models-mem/support ruling on
   the tape-data tier is reversed — then `link-and-cut.sh` stages 5–7 become
   oracle scripts for that parser.
2. **Byte-reproducible-build parity enters the ledger**: if #48 ever adds a
   row requiring reproduction of the stock OI340700 volume bit-for-bit (the
   `REF=` stage), the pipeline is that row's implementation, and its pinned
   toolchain trees (`0dce2b7f`, `7d90b05`) plus the four patches become
   port-or-pin scope.
3. **OI-30 completion becomes a deliverable**: `build-oi30.sh` is declared
   WIP (OPS 9 doesn't run); if flown-OI-30 reproduction is ever requested, its
   two toolchain placement patches carry real linkage logic worth porting.
4. **The inputs become fixtures**: if `extsyms-13.json` /
   `zcon-pool-unlinked.json` are ever adopted as csect-table/pool-word test
   data by yashuttle-* tests, they move to the DATA-row pattern (pin + sha256
   ledger) rather than staying skip.

## 6. Converted cases — real stock-oracle goldens (`fix/tapebuild-evidence`, 2026-12-15)

Captured by `yashuttle-RECON/oracle/tapebuild-evidence.sh` (read-only stock tree
at `$SCRATCH_ROOT/virtualagc`, live git clones of the pinned toolchains, gcc-built
ASM101Sa; every case run twice and asserted byte-equal across runs; full receipts
in `TAPEBUILD-EVIDENCE.tsv`). The §3 relevance verdicts stand — nothing here is
consumed by Rust — but these cases now carry byte evidence instead of prose:

| id | case (pipeline location) | byte goldens (2-run stable) |
|---|---|---|
| E1 | build.sh stage 0 — toolchain repro: FORK@`db9d34b` + merge `lib-inserts-and-stacks`/`mmustamp-skip-phase`/`mmu2mmv-unstamped-guard`, then `lnk101-first-definition-and-zcon-pool.patch` | merged tree `a68da6e6…` and final tree `0dce2b7f…` — **both equal build.sh's own hard pins**, reproduced from 2 fresh clones |
| E2 | build.sh stage 0b — dfg pin: UPSTREAM@`7d90b05` + `dfg-7d90b05-to-OI340700.patch` | pre-patch tree `0bee69d6…`, post-patch tree `2068da22…` (2 fresh clones equal); the stage's import gate `import dfg` passes under a local venv (typer/rich/lark) standing in for Don's DPS venv |
| E3 | build-oi30.sh stage 0 — OI-30 patch pair on the E1 tree | `mmbstamp-gpt-size-env` + `lnk101-oi30-placement` both `git apply --check` clean on `0dce2b7f`, applied tree `2c995e1d…` (2 runs equal), reverse-apply clean (idempotence per the script's own guard) |
| E4 | derive.py RUN rule — "every RUNASM/*.asm assembled with `--fill=C9FB`" | ASM101Sa built from stock `ASM101S/ASM101Sa-src` (host binary `12a90d72…`, 459136 B) assembles **all 205** stock `PASS.REL32V0/RUNASM` modules, 0 failures (matches derive.py's "205 modules"); per-object sha256 manifest `44233b66…` (205 entries, 83,280 B of objects) byte-identical across 2 runs, committed at `oracle/goldens/run-c9fb.sha256` |

## 7. Still-blocked cases — per-case blocker (no tooling on this host, not a judgment)

Verified absent on this host: `~/workspace/PFS` (private source-overlay git repo,
`ls` → No such file) and `~/donschmidt/nsts-sdl-dps` (Don's checkout + venv, same).
Every blocked case chains from those two inputs; the blocker column names the
exact missing input, so each converts the day either tree is provisioned.

| id | case | blocker (why it cannot run here) |
|---|---|---|
| B1 | build.sh stage 1 — assemble source tree | `git -C $PFS archive 24af1848` needs the **private PFS repo** (OI340600+OI340700 overlays + `mafgen`); not on GitHub (build.sh header says private overlay), absent here |
| B2 | `source-patches/OI340700-APPLSRC-CSPCLB-qualification.patch` | its target files (`APPLSRC` sources) exist only inside the B1 tree; `patch -p1` has no input to hit |
| B3 | build.sh stage 2 — `compilePASS --sdl --release=OI340700` | runs on the B1 tree only (needs PFS `APPLSRC/SSSRC/MLIB80/INCL80/CON80`); the compilePASS driver itself is in stock `PASS.REL32V0` but has no input |
| B4 | derive.py remaining rules — SYSLIBL1 first-definer, ZCON copy, sdfpad, pchsrc, per-phase extsyms | each needs B3 output (`objects/`, `SDFLIB/`) or PFS content (`SSSRC/PCH*.asm`, `mafgen/csects-<CFG>.json`); only the RUN/C9FB rule (E4) is input-independent |
| B5 | link-and-cut.sh stages 4–7 — con80build link, cross-phase resolve, mmustamp, `mmu2mmv` cut, dfg DEU decks | needs B3/B4 artifacts (`objects/`, `SYSLIBL1/`, `sdfpad/`, `extsyms/`) plus the DPS venv for the dfg runs; toolchain itself is proven present+exact (E1) |
| B6 | `REF=` byte-identity + stages 8/9 abridge cuts | needs a built `OI340700-v44boot.mmv` (B5) and/or the reference volume `~/workspace/pass-run/*.mmv` (absent; volume tier already ruled skip, §3.2) |
| B7 | build-oi30.sh end-to-end (OI-30.17 volume) | needs PFS `OI301700/` (B1's sibling, absent) and is stock-declared WORK IN PROGRESS; its toolchain-patch layer is nevertheless evidenced in E3 |

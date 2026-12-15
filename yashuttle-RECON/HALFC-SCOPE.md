# HAL/S-FC compiler — scope dossier + owner decision brief (#48 row K)

Recon only, no Rust. Branch `sw-152-halfc-scope`, 2026-12-15. Stock (READ-ONLY):
`$SCRATCH_ROOT/virtualagc/yaShuttle/` + `XCOM-I/`. Build receipts:
`$SCRATCH_ROOT/halfc-build/` (build.log + e2e run dirs).

**Crux answer up front: NO row-15 consumer needs the compiler ported. Every
test on master replays committed HALSFC *outputs* (halmat.bin / pass1.rpt /
symtab / goldens); nothing on master ever executes HALSFC, and CI is bare
`cargo build/test --workspace --release`. The compiler port is OPTIONAL for
parity — and its outputs are proven reproducible from stock (receipt §1.4),
so an EVIDENCE-SKIP carries evidence, not just a claim.**

## 1. Inventory (live `wc -l` / `du`, 2026-12-15)

### 1.1 Folders

| path (under `yaShuttle/` unless noted) | what | size |
|---|---|---|
| `Source Code/PASS.REL32V0/` | the compiler: 7 passes XPL+BAL, C patches, stock test suite | 25 MB, 2,536 files |
| `ported/PASS1.PROCS/` + `ported/*.py` | upstream **Python re-port of PASS1** (151 procs) + XPL→PDS tooling | 38,677 py LoC, 2.3 MB |
| `../XCOM-I/` (top-level) | bootstrap: XPL→C transpiler (Python driver) + its own XPL sources | 73,124 xpl LoC, 10 MB |
| `Source Code/XPL-TWS-1969-03/` | 1969-era original XCOM (museum + reference) | small |

### 1.2 LoC by language

| language | where | LoC |
|---|---|---|
| XPL (.xpl) | all of yaShuttle | **147,107** (667 files) — matches NEXT-BATCH row K |
| XPL | PASS.REL32V0 alone | 124,809 (659 files) |
| asm (.asm) / BAL (.bal) | PASS.REL32V0 (MONITOR.ASM, DIAGNSTC, XMON, …) | 18,177 / 11,829 |
| C patches (`patch*.c`) | inside PASS.*.PROCS dirs | **11,629** (245 files) — 360→C splice patches, auto-gen + inspected |
| generated C (XCOM-I output, checked in) | yaShuttle-wide `.c` | 128,653 (367 files… plus patch files) |
| Python | PASS.REL32V0 drivers (compilePASSm.py, HALSFC wrapper, ibmFloat/Hex, ascii↔EBCDIC) | 5,062 |
| Python | `ported/` PASS1 re-port | 38,677 |

Per-pass XPL inside PASS.REL32V0 (the porting tier table if a port is ever
ordered): PASS1.PROCS 31,276 · OPT.PROCS 30,249 · PASS2.PROCS 23,136 ·
HALINCL 12,530 (shared incl) · PASS3.PROCS 7,305 · FLO.PROCS 6,603 ·
AUX_PROCS 6,250 · PASS4.PROCS 4,113.

### 1.3 Build chain

`.xpl`/`.bal` (IBM/360 dialect) → **XCOM-I.py** (public-domain Python XPL→C
transpiler, stdlib-only) → `patch*.c` splices hand-written fixes into the
emitted C → **gcc** (+ zlib: `-lz`, `zlib.h` hard-wired) → binaries
`HALSFC-{PASS1,FLO,OPT,AUXP,PASS2,PASS3,PASS4}`. One GNU Makefile, no
configure. The `HALSFC` compile driver additionally wants `python` on PATH
(shebang). The `compile` target runs PASS1 twice (C version and upstream
Python version) and diffs — an oracle pair already built into stock.

### 1.4 Build truth — PROVEN here 2026-12-15 (fresh copy receipts)

Copy of `Source Code/` + `ported/` + `XCOM-I/` into `$SCRATCH_ROOT/halfc-build`:

1. `make CC="gcc -I$SCRATCH_ROOT/zlibroot/include -L$SCRATCH_ROOT/zlibroot/lib"
   PASS1 FLO OPT AUXP PASS2 PASS3 PASS4` → **rc=2**, `XCOM-I.py: command not
   found` — PATH prereq, exactly the halmat2-recon §5 trap.
2. Same command with `PATH` incl. `<root>/XCOM-I`, `<root>/Source Code/
   PASS.REL32V0`, `<root>/ported/PASS1.PROCS` → **rc=0, 0 warnings**, all
   seven `HALSFC-*` binaries produced.
3. End-to-end: stock `tests/hal/test_repeat.hal` through freshly-built `HALSFC`
   → `halmat.bin` **byte-identical** to the committed fixture
   `yashuttle-halmat-loader/tests/fixtures/test_repeat/halmat.bin` (`cmp` clean);
   stock `yaHALMAT2 halmat.bin` printed `          6               5`, rc=0.
   → committed fixtures are reproducible from stock on this machine.

### 1.5 XPL bootstrap availability

- **Upstream: yes.** `virtualagc/XCOM-I/` ships the working Python transpiler
  (used in §1.4), its 73k-LoC XPL self-host sources, and the 1969 original in
  `Source Code/XPL-TWS-1969-03/`. Nothing missing; no license issue (public
  domain).
- **On master: partial.** `xcom-rs` (#48 row 10) is the XCOM-I **tokenizer
  only** — it cannot emit C. No Rust XPL→C path exists. None is needed for
  any strategy below.

## 2. Port-strategy options (LoC tiers)

| # | option | size | batches | what it buys |
|---|---|---|---|---|
| A | **Full compiler port** (all 7 passes) | 124.8k XPL + 11.6k C patches + BAL glue | **15+** (row-15 whole interp = 17k C took 3 tiers; PASS1 alone ≈ 2× that) | only thing parity does *not* need: the compiler as a Rust artifact |
| B | **Front-end only** (parse→SYT: PASS1 + HALINCL) | 31,276 + 12,530 XPL | ~4–6 | Rust `pass1.rpt`/symtab generation. Consumers parse the committed *outputs* (srcmap.rs), so zero pull; upstream Python PASS1 port already is the second reference. Rust-generated fixtures would be circular for Rust-side parsing tests. |
| C | **Interpreter-hosted / DATA row** | 0 new Rust | 0–0.5 | compiler stays an oracle-only fixture generator; every compiler output used by tests is committed + sha-pinned (pattern exists: `halmat2-fixtures/extension/manifest.tsv`, yashuttle-goldens) |
| D | **EVIDENCE-SKIP with receipts** | 0 | 0 | row K closed; CI asserts what it already asserts: `cargo build/test --workspace --release` green with **no compiler, no oracle, no network**. Optional assert upgrade: sha256 manifest test over committed compiler-output fixtures (~0.5 agent). Regeneration stays a dev capability via the env-gated oracle scripts + proven recipe §1.4. |

## 3. Dependency map (the crux, verified by grep)

- Grepped `yashuttle-halmat-{cli,loader,math}`, `yashuttle-halucp`,
  `halmat2-fixtures`, `.github/workflows/ci.yml` for HALSFC / PASS.REL /
  compiler invocation: **zero** test-time or build-time uses. The strings
  "HALSFC" in the crates are usage-text goldens and provenance doc-comments.
- Every HALSFC invocation lives in **dev-time golden regenerators**
  (`*/oracle/gen_*.{py,sh}`, `halmat2-fixtures/extension/scripts/run_{one,pair}.sh`),
  all gated on `$ORACLE`/rewritten PATH at `$SCRATCH_ROOT/halmat2-oracle`,
  none referenced by cargo or CI.
- `ci.yml` = checkout + `cargo build/test --workspace --release`. Nothing else.
- Master crates consume compiler **artifacts**: `halmat.bin`/`litfile0.bin`/
  `pass1.rpt`/`symtab*` fixtures + byte goldens — all committed, and
  §1.4.3 proves they regenerate bit-exact from stock.

⇒ Committed HALSFC outputs suffice for row-15 forever. The compiler port is
OPTIONAL for parity. It becomes a *product* decision only (owning
retro-compile capability in Rust), never a parity prerequisite — and no queue
row (13, 15 remaining tiers A–D, E–J) depends on it.

## 4. Recommendation

**D + C-lite: EVIDENCE-SKIP with receipts now.** Close row K citing this
dossier + `$SCRATCH_ROOT/halfc-build` receipts; add the optional sha256
manifest pin over committed compiler-output fixtures (~0.5 agent, same tier
as rope-dump pinning). Log full port A in the backlog as a product decision
(15+ batches, no parity dependency); decline B (worst size/value ratio —
bigger than all of row 15, buys fixtures nobody needs generated in Rust).

Open owner questions: (1) accept EVIDENCE-SKIP for row K? (2) want the
sha256 fixture-manifest assert? (3) retro-compile as a product goal at all?

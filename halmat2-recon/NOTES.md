# yaHALMAT2 — recon for the next ledger row (#48, batch sw-150, row-15 candidate)

Recon only, no Rust. Source: stock tree `~/workspace/virtualagc/yaShuttle/yaHALMAT2`
(READ-ONLY). Precedent: yaGPC2 recon (yashuttle-RECON/NOTES.md, row 13) — verdicts
PORT / EVIDENCE-SKIP / DATA, stock binary as oracle.

Headline: **yaHALMAT2 is a HALMAT *interpreter/emulator*, not a math-library
toolkit.** It executes the HAL/S compiler's "intermediate language" (halmat.bin +
litfile0.bin + COMMONx.out.bin.gz memory images) — a re-engineering of Zane
Hambly's reference `Halmat/emu/yaHALMAT` emulator with regenerated opcode docs.
The hal_* files are just the interpreter's BFNC builtin math (matrix/transcendent
al/random), a subset, not the project's identity. src/ = 26,911 LoC C
(22 .c + 16 .h), of which interp.c alone is 15,054 (56%).

## 1. Module map (src/, wc -l; tests + fixtures inventoried under each tier)

| module | LoC | what |
|---|---|---|
| interp.c/h + state.h + halmat.h | 15,235+1,982 | HALMAT interpreter: fetch/decode/exec, VAC stack, scheduler, SCHEDULE/WAIT, pacing (burst + --pacing=signal), WRITE/READ channels, label precompute (REPEAT/DCAS synthesis) |
| hal_transcendental.c/h | 2,155 | BFNC trig/hyperbolic/log/exp/sqrt, angle-mode handling |
| main.c | 1,447 | CLI: option parse, auto-discovery of companion files, --disasm, --link-only, --py |
| debug.c/h | 1,088 | interactive debugger REPL + --debug-link |
| hal_matrix.c/h | 738 | BFNC matrix/vector ops (MATLIT, det, inverse…) |
| container.c/h | 649 | self-contained linked-archive format (zlib blob w/ members), --link-only producer |
| value.c/h | 609 | HALMAT value cells: FIXED/FLOAT/CHARACTER/DERIVED, precision model |
| symtab.c/h | 525 | symbol table from COMMON dumps (-lnk-style names), srcmap hookup |
| hal_random.c/h | 496 | BFNC RANDOM/RAN1 generator (seeded, reproducible) |
| yaGpcOps.c | 364 | GpcOps vtable adapter to shared yaGpcIntegration.h contract |
| literal.c/h | 400 | litfile records + CHARACTER text extraction from COMMONx.out.bin.gz (zlib or popen-gzip) |
| loader.c | 217 | halmat.bin image load/validate |
| srcmap.c/h | 234 | HAL source-line ↔ HALMAT offset mapping |
| opcode_table.c/h + opcode_lookup.c + disasm.c/h | 316 | opcode names/args table, perfect-hash lookup, disassembler |
| ebcdic.c/h | 44 | EBCDIC↔ASCII tables |
| hal_fpu.c/h | 53 | float display/rounding helpers |
| yaGpcEngineStatus.c | 86 | status-string formatter (contract-shared with yaGPC2) |
| **total src .c+.h** | **26,911** | |

Stock C unit tests / fixtures inventory (all in src/tests/ unless noted):
- `test_gpc_smoke.c` (177) — two-instance GpcOps independence (callsA/callsB/virtual_time).
- `test_gpc_textio.c` (124) — WRITE/READ via GpcOutputFn/GpcInputFn content check.
- `example_gpcops_paced_run.c` (102) — embed smoke; consumes `tests/fixtures/hello/optmat.bin`.
- 16 shell runners, 4,453 lines; `run_all.sh` = the suite: 261 fixture invocations
  (206×run_local_fixture [local tests/hal], 25×run_read_fixture, 9×run_fixture
  [external Halmat/data sources], + realtime/walltime/link/raf/py/textio/smoke one-offs).
- `tests/hal/` 243 .hal sources, 4,289 LoC — the LOCAL golden corpus (expected
  strings embedded verbatim in run_all.sh).
- `tests/fixtures/hello/` 4 files (HELLO.hal, COMMON2.out.bin.gz, litfile2.bin,
  optmat.bin) — prebaked, only example_gpcops_paced_run.c reads it.
- Doc corpus (DATA, cited below): reengineered-documentation/ 1.4 MB —
  HALMAT.md + 179 per-opcode .md in class-0..class-8 + USA0030xx.txt specs;
  source-documentation/ 2.7 MB; 192 .md total in yaHALMAT2.

## 2. What it IS + verdicts per tier

| tier | files | LoC | verdict | receipt |
|---|---|---|---|---|
| H1 loader/format | ebcdic, opcode_*, disasm, loader, srcmap, symtab, literal, container | 2,355 | PORT | pure data/format layer; container format = portable-golden vehicle; fixtures exist (fixtures/hello, litfile paths in every test) |
| H2 values + builtin math | value, hal_fpu, hal_matrix, hal_random, hal_transcendental | 4,051 | PORT | deterministic; bfnc/matrix/trig/array .hal fixtures in tests/hal (test_bfnc*, test_arctan, test_adlp…) |
| H3 interpreter core | interp, state.h, halmat.h | 17,117 | PORT — the product itself | 206 local .hal goldens; split by opcode class, docs class-0..8 |
| H4 CLI + debugger | main, debug | 2,535 | PORT-late (CLI) / DOCUMENT-SKIP the REPL (jWiz precedent); co-run drives stock binary | §5 recipe proves headless CLI |
| H5 embed glue | yaGpcOps, yaGpcEngineStatus | 450 | EVIDENCE-SKIP — same ruling as yaGPC2 gpcops: Rust crate exposes native API; keep status-string contract as doc | gpc_smoke proves contract, not port |
| ref-emulator/Halmat chain | /mnt/STORAGE Halmat/data fixtures, derive_expected() | — | EVIDENCE-SKIP — external repo, not in stock tree; stock yaHALMAT2 binary IS our oracle | run_all.sh:18 hardcodes it |
| compiler toolchain | ../Source Code/PASS.REL32V0 (XPL+XCOM-I), ../XCOM-I/XCOM-I.py, ../ported/PASS1.PROCS | ~40k+ | EVIDENCE-SKIP/DATA — build as fixture-generator only (recipe §5); the actual PASS-port ledger work is its own row, not this one | passes built + ran here |
| docs | reengineered-documentation, source-documentation, 192 md | DATA | parity = pinned files present | #48 "not module rewrites" |

## 3. Coupling

- **Needs from yaGPC2 tiers: NOTHING at build or link time.** Every `#include "…"`
  in src/ resolves inside src/; the only foreign header is the shared
  `yaGpcIntegration/yaGpcIntegration.h` (sibling of BOTH engines, same -I
  contract as yaGPC2). The two engines are interchangeable behind one
  `const GpcOps*` — example_gpcops_paced_run.c is a near-verbatim mirror of
  yaGPC2's own example (Makefile comment says so; both link + run here).
- **What future PASS/HLIP work consumes from it:**
  1. the HALMAT executor as back-end: a ported PASS pipeline emits halmat.bin +
     litfile + COMMON images; yaHALMAT2's opcode semantics (interp + value +
     builtin tiers) are what "ran the compiled program" means;
  2. the regenerated class-0..8 opcode specs (179 md) — the normative
     HALMAT reference the PASS port must match;
  3. container.c linked-archive format (--link-only) — self-contained,
     position-independent golden bundles, ideal co-run packaging (zlib blob);
  4. yaGpcIntegration embed seam — PASS/HLIP co-run harness drives both engines
     in one process via GpcOps (proven by gpc_smoke two-instance test).
- No coupling to yaGPC2's floatIBM/IOP/MDM tiers; HALMAT floats are its own
  value.c representation.

## 4. Proposed tier breakdown for row 15 (small-first)

| # | tier | LoC | notes |
|---|---|---|---|
| 1 | H1 loader/format | 2,355 | no clock, no I/O beyond files; container needs zlib seam (flate2) |
| 2 | H2 values + builtin math | 4,051 | 40+ bfnc/array/matrix fixtures pin it |
| 3 | H3a interp: labels/loader-adjacent + class-0 ops (control flow, BRA/DTST/ETST/DCAS/loops) | ~6,000 est | interp.c split by class; class-0 docs = 74 opcode md |
| 4 | H3b interp: class-1..6 (arith, logic, I/O WRITE/READ, procedures) | ~7,000 est | largest fixture coverage; WRITE field-width formatting is fixture-pinned |
| 5 | H3c interp: class-7/8 (INT, SCHEDULE/WAIT/scheduler, TERM) + VAC + pacing | ~4,000 est | needs clock-injection seam (virtual_time already the contract currency); realtime/walltime fixtures use --time-scale |
| 6 | H4 CLI + --disasm + --link-only | 2,535 incl debug | debugger REPL document-skipped |

EVIDENCE-SKIP throughout: H5 glue, debugger REPL, derive_expected()/Halmat chain,
compiler passes (own future row), docs as DATA.

## 5. Build truth — PROVEN on this machine (2026-12-14, gcc 13, Ubuntu)

Layout: `cp -r yaHALMAT2 yaGpcIntegration <root>/` as SIBLINGS (`-I../../yaGpcIntegration`
from src/ demands it). One GNU Makefile (+Makefile.win nmake). No configure.
CFLAGS default `-std=c99 -Wall -Wextra -g -O0` (note: no -Werror/format gate like
yaGPC2); probes: HAVE_POSIX_TIMERS (yes here, no -lrt needed), HAVE_ZLIB
(no → popen("gzip -dc") fallback documented in literal.c/container.c).
Targets: yaHALMAT2, libyaHALMAT2.a (all but main.o = embed surface; consumers must
replicate -lz/-lrt probes themselves — Makefile comment), gpc_smoke_test,
gpc_textio_test, example_gpcops_paced_run.

### PITFALL (found here, reproduce ×4): the no-zlib build SEGFAULTS

zlib1g-dev is absent on this host and sudo is unavailable, so plain `make CC=gcc`
succeeds but the binary then SIGSEGVs on any run that auto-loads a COMMONx.out.bin.gz
memory image (`yaHALMAT2 halmat.bin` → 139, repeatable). Same binary with
`--memory <decompressed>` runs fine → crash is in the .gz path (literal.c
read_memory_image fallback region); root cause NOT chased (recon scope) — file
upstream. **Recipe therefore forces HAVE_ZLIB:** built zlib 1.3.1 from source to
/tmp/zlibroot (apt has no zlib1g-dev here).

### Exact proven recipe (everything left in /tmp/halmat2-oracle)

```
# 1. zlib (only because zlib1g-dev missing + no sudo)
curl -sL https://zlib.net/fossils/zlib-1.3.1.tar.gz | tar xz && cd zlib-1.3.1
./configure --prefix=/tmp/zlibroot && make -j8 && make install

# 2. interpreter (sibling layout: yaHALMAT2/ + yaGpcIntegration/ under one root)
cd <root>/yaHALMAT2/src
make CC=gcc CFLAGS="-std=c99 -Wall -Wextra -g -O0 -I../../yaGpcIntegration \
  -DHAVE_ZLIB -DHAVE_POSIX_TIMERS -I/tmp/zlibroot/include" \
  LDFLAGS="-lm -L/tmp/zlibroot/lib -Wl,-rpath,/tmp/zlibroot/lib -lz" -j8   # 0 warn

# 3. HAL/S-FC compiler passes (fixture generator; -lz + zlib.h are hard-wired)
cp -r <yaShuttle>/ported <yaShuttle>/"Source Code" <root>/ ; clone XCOM-I too
export PATH="<root>/XCOM-I:<root>/Source Code/PASS.REL32V0:<root>/ported/PASS1.PROCS:$PATH"
cd "<root>/Source Code/PASS.REL32V0"
make CC="gcc -I/tmp/zlibroot/include -L/tmp/zlibroot/lib" \
     PASS1 FLO OPT AUXP PASS2 PASS3 PASS4      # -> HALSFC-{PASS1,FLO,OPT,AUXP,PASS2,PASS3,PASS4}

# 4. stock tests: run_*.sh hardcode /home/rburkey paths — rewrite the 2 vars
#    (HALSFC=…, HAL_SRC_DIR=…) in the /tmp copies. Then:
./run_local_fixture.sh repeat "          6               5"    # PASS
./run_gpc_smoke.sh                                            # PASS
```

Result (PROOF.txt in /tmp/halmat2-oracle): `PASS: repeat`,
`PASS: gpc_smoke_test (callsA=102 callsB=204 virtual_time=1808, halted: clean)`,
plus first-6 run_all.sh local fixtures 6/6 PASS (repeat, case_else, multi_assign,
multi_assign_mixed, sched_high, sched_low). Oracle kept at **/tmp/halmat2-oracle**:
built yaHALMAT2 + libyaHALMAT2.a + all 3 stock test binaries in yaHALMAT2/src/,
7 compiler passes in "Source Code/PASS.REL32V0/", XCOM-I/, ported/, PROOF.txt.
Note zlib is rpath-linked to /tmp/zlibroot — don't delete that dir while the
oracle lives.

Fixture-generation caveat for the co-run harness: 9 run_fixture.sh cases +
derive_expected() need the EXTERNAL Halmat/data repo (not in stock tree) —
drive the golden tier off the 243 tests/hal .hal sources instead (206 of the
261 run_all.sh cases already do). HALSFC also wants `python` on PATH (shebang
`#!/usr/bin/env python`; present here via venv).

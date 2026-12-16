# L4 (QUEUE12) — GeminiCatchUp `.obc` program fixtures: evidence-skip, 0/35 assemblable

Task (QUEUE12-PLAN line 74 / row GeminiCatchUpandRendezvousProgram): optional DATA
completion — assemble the GeminiCatchUp programs named in `gemini-audit/NOTES.md` to
`.obc` fixtures with stock yaASM (yaasm-rs oracle precedent), sha256-pin, add
round-trip coverage — **"or documented non-assemblable evidence-skip"**. Branch
`sw-170-obcfix` (master e59f9b1). Result: **every named program source is
provably not Gemini OBC assembler source; stock yaASM rejects all 35 with exit 1
and writes no tape. Per-program evidence-skip below; no fixtures, no test
changes** — a fixture would require inventing OBC source, which the task forbids.

## 1. Inventory retrieval receipts (no phantom: sources exist)

- NOTES.md §1 names exactly 35 files. All 35 present in the stock tree at
  `f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4`
  (`GeminiCatchUpandRendezvousProgram/`, verified via a stock-tree clone under
  `$SCRATCH_ROOT`; `ls` = NOTES §1, 35 entries).
- sha256 of all 35 files recomputed from the stock tree: **35/35 match the
  NOTES.md §1 pins exactly, 0 mismatches** (per-file hashes pinned in
  `l4-obc-evidence.log` block headers).
- NOTES.md §1/§3 receipts stand: no `.yul`/`.bsc`/`.cards`/`.obc` in the folder;
  the `.s` files are IBM 7090/7094 BAL, `.f` FORTRAN II, `.c` C (Makefile +
  SELFLD.s headers) — nothing else was ever a candidate OBC deck.

## 2. Tool: stock yaASM, verbatim precedent build

`yaasm-rs/oracle/build.sh` recipe, sources verbatim from `yaasm-rs/oracle/stock/`:

```
gcc -O2 -w -Dmain=stock_main -o yaasm-probe yaASM.c probe.c -lm
```

`yaasm-probe` sha256 `f2274c1a1d9ed0c714e2d3a4332f8146346d5d1fd5e1abb2966fba244165da23`.
Per program, in a clean dir: `./yaasm-probe --input=<FILE> >stdout 2>stderr; echo $?`.

## 3. Run matrix — per-program evidence-skip (all 35)

Stock yaASM emits per-line diagnostics into the **listing (stdout)**; stderr is
empty except `Makefile` (`{COMPILER}:0: error: Include-file {COMPILER} not found
or too many files open.`). Full per-program error lines + verbatim stderr are
committed in `l4-obc-evidence.log` (sha256
`1e8c35f2103bb5c3a61db95383739dd4d922f2ba647db18017d6a55fd92334d9`).

| file | language | exit rc | diag lines | `.obc`/tape produced | disposition |
|---|---|---|---|---|---|
AGE.f | FORTRAN II | 1 | 28 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
ALIGNP.f | FORTRAN II | 1 | 35 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
ASCENT.f | FORTRAN II | 1 | 29 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
ASM.c | C | 1 | 65 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
BENCH7.f | FORTRAN II | 1 | 427 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
DSBENB.s | IBM 7090/7094 BAL | 1 | 36 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
ERRANG.f | FORTRAN II | 1 | 55 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
GANG.f | FORTRAN II | 1 | 70 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
GEXEC.f | FORTRAN II | 1 | 117 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
GEXECB.f | FORTRAN II | 1 | 112 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
GONOGO.f | FORTRAN II | 1 | 28 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
HDA7.s | IBM 7090/7094 BAL | 1 | 29 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
HDA9.s | IBM 7090/7094 BAL | 1 | 29 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
IDS.f | FORTRAN II | 1 | 71 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
INSERT.f | FORTRAN II | 1 | 32 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
INTRINSIC.f | FORTRAN II | 1 | 87 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
ISZS.f | FORTRAN II | 1 | 50 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
KEYCN.s | IBM 7090/7094 BAL | 1 | 30 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
KEYS.s | IBM 7090/7094 BAL | 1 | 37 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
LDB6.s | IBM 7090/7094 BAL | 1 | 29 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
MAIN7.f | FORTRAN II | 1 | 1366 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
MEDP3.c | C | 1 | 728 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
MEDP3.s | IBM 7090/7094 BAL | 1 | 126 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
Makefile | make | 1 | 19 | no | evidence-skip: not Gemini OBC assembler source; `--code=`/flags lines `Unrecognized operator`, `$()` var expands to include-request `{COMPILER}` → stderr `Include-file {COMPILER} not found`
QUANT.f | FORTRAN II | 1 | 38 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
REENT.f | FORTRAN II | 1 | 29 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
RNDZ.f | FORTRAN II | 1 | 471 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
SELFLD.s | IBM 7090/7094 BAL | 1 | 335 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
SENSE.c | C | 1 | 87 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
SKIPN.s | IBM 7090/7094 BAL | 1 | 58 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
STATE.f | FORTRAN II | 1 | 122 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
TCTRL.c | C | 1 | 54 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
TCTRL.s | IBM 7090/7094 BAL | 1 | 125 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
TDPRED.f | FORTRAN II | 1 | 29 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`
WAIT5.f | FORTRAN II | 1 | 28 | no | evidence-skip: not Gemini OBC assembler source; every substantive line `Unrecognized operator`, no `yaASM.bin`

Exit code mirrors stock `ErrorFlag` (yaasm-rs/NOTES.md); `yaASM.bin` is written
only by a clean pass, so rc=1 + absent tape is the non-assemblable proof per
program. The stock decks that DO assemble (7 stock `.obc` files under
`yaASM/`/`yaPanel/`) are already byte-goldened in `yaasm-rs/tests/golden/` —
this run adds no golden because no run produced a tape.

## 4. Round-trip coverage: none added (gate's documented-evidence-skip clause)

No `.obc` fixture exists or can exist for this folder (NOTES.md §3: 1965 IBM
7090/7094 ground simulation, not an OBC program; this run re-proves it with the
stock tool itself). `yaobc-rs/` and `yaasm-rs/tests/` are therefore untouched;
`yaobc-rs` already loads no program deck (NOTES.md §3, `Obc` has no deck
loader), so there is no consumer to pin fixtures to.

## 5. Verification

- `cd yaobc-rs && RUST_TEST_THREADS=1 cargo test -j2 -p yaobc-rs`:
  `test result: ok. 2 passed; 0 failed` (+ 0-test lib and doc targets ok),
  exit 0 — unchanged from master (no Rust touched).

## 6. Repro

```
gcc -O2 -w -Dmain=stock_main -o yaasm-probe yaasm-rs/oracle/stock/yaASM.c yaasm-rs/oracle/probe.c -lm
for f in <GeminiCatchUpandRendezvousProgram/*>; do mkdir t && cd t \
  && ../yaasm-probe --input=$f >out 2>err; echo $?; ls yaASM.bin; cd ..; done   # every: rc=1, no tape
```

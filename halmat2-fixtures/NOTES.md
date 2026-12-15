# yaHALMAT2 — full stock corpus baseline + golden subset (#48 row 15, batch sw-151)

Oracle: relocated fleet copy of the original `/tmp/halmat2-oracle` build, now at
`$SCRATCH_ROOT/halmat2-oracle` (stock build per sw-150 recon §5 recipe, HAVE_ZLIB
+ rpath `/tmp/zlibroot`; see §Oracle relocation for the binary md5 receipt).
Stock tree READ-ONLY. Headless CLI runner throughout;
no debugger/REPL. baseline.tsv = one row per run (`block A` = the 258 run_all.sh
invocations in call order; `block B` = direct compile+run of each of the 243
tests/hal sources from pre-built `halmat.bin` images).

## 1. Harness fixes applied inside the /tmp oracle copies (stock tree untouched)

1. recon rewrote only `run_local_fixture.sh`; **13 other run_*.sh + run_all.sh
   still hardcoded `/home/rburkey/git/virtualagc/yaShuttle`** → rewritten in
   the oracle copies (originally to `/tmp/halmat2-oracle`, now relocated to
   `$SCRATCH_ROOT/halmat2-oracle`; first suite attempt: 39× rc=127).
2. `HALSFC` refuses to run unless the compiler dirs are on PATH ("Directory
   containing the compiler is not in the PATH", exit 242) → the timed
   run_all copy exports
   `PATH=$ORACLE/XCOM-I:$ORACLE/Source Code/PASS.REL32V0:$ORACLE/ported/PASS1.PROCS:$PATH`
   with `ORACLE` = the stock oracle dir (convention: `$SCRATCH_ROOT/halmat2-oracle`;
   originally the literal `/tmp/halmat2-oracle`).
   (recon's PROOF run must have had this in its shell; the runners do not set it.)
3. Per-invocation `timeout -k 10 300` wrapper added in the /tmp run_all copy
   (no stock timeout; suite stayed far below it).

## 2. Counts (sum = baseline.tsv rows)

Block A — stock suite `run_all.sh`, 258 invocations, full headless run ~13 min:

| result | n | breakdown |
|---|---|---|
| PASS | 247 | 206 local + 24 read + 16 other runners (ext/link/container/debug/raf/realtime×2/walltime/textio/smoke/read_bytes) |
| FAIL | 11 | 9× run_fixture.sh + 1× run_py_fixture.sh (external `/mnt/STORAGE/.../Halmat/data` repo absent on this host — cp fails; rerun ×1 each: 10/10 identical FAIL → deterministic, environment) + 1× run_local_fixture.sh **dots** (§3) |
| TIMEOUT | 0 | — |

Block A runner mix (258 = 9+206+2+4+3+1+24+1+2+1+1+1+1+1+1): matches stock
run_all.sh; recon's "261" counted the inline py-fixture build steps separately.

Block B — every `tests/hal/test_*.hal` source (243), compiled once (236/243
compile standalone), each run `timeout 60`:

| result | n | breakdown |
|---|---|---|
| PASS | 209 | ran clean standalone (goldens pinned at run_all layer, golden_match n/a here) |
| FAIL | 27 | context-only, all explained: 21 READ/READALL fixtures need stdin (run_read_fixture PASSes them in A), 5 ext_* library units have no CLOS standalone (ext runners PASS in A), 1 `file` needs `--raf` (raf runner PASS in A) |
| SKIP | 7 | multi-unit sources (ext_*_prog, ext_mytable, p176_prog/readacc, fcal_boolean_return) — no standalone compile; covered by ext/link runners in A |

**No flakes: every FAIL rerun once (dots 3×) reproduced byte-identically.
100% deterministic across 2 suite runs + 20× per-artifact interpreter runs.**

## 3. Stock-side finding: `dots` FAIL is filesystem-sensitive (the only real FAIL)

`run_local_fixture.sh dots` FAILs with an all-zero 10×10 result matrix (golden
wants 1..10). Characterization:

* deterministic: 3/3 runner reruns + 20/20 interpreter runs per artifact.
* **byte-identical artifacts** (cmp: halmat.bin, litfile*, icfile, optmat same;
  COMMON*.out.bin.gz differ only in 23 compile-clock bytes): run from
  `/tmp/…` (overlay fs) → correct golden output; run from any path under
  `/home/coder` (NFS pvc mount, incl. TMPDIR scratch where mktemp -d lands) →
  all zeros. `cp -a` of the same dir across mounts flips the result. Not argv
  path length (108-char /tmp path fine), not TMPDIR/HOME env.
* interpreter behavior is companion-set sensitive (minimal
  {halmat.bin,litfile0.bin,COMMON0.out.bin.gz} set → hard error
  `DSUB: asterisk subscript with 2 indices not yet implemented at word #56`
  on a program that runs with the full companion set) — the zero-value flip on
  NFS points at an environment-sensitive companion/symtab load path in
  literal.c/main.c (no mmap; plain fread/gzread, gzread verified full 16MB on
  both FS). Root cause not chased further (baseline scope) — file upstream.
* Consequence for CI: run the suite with TMPDIR on local disk, else `dots`
  fails (this run used TMPDIR=NFS scratch, hence the FAIL; all 233 other
  local fixtures are insensitive).
* Pinned repro:

      export ORACLE=$SCRATCH_ROOT/halmat2-oracle   # stock oracle dir (relocated fleet copy)
      export PATH="$ORACLE/XCOM-I:$ORACLE/Source Code/PASS.REL32V0:$ORACLE/ported/PASS1.PROCS:$PATH"
      mkdir -p /tmp/sw151repro && cd /tmp/sw151repro
      cp "$ORACLE/yaHALMAT2/src/tests/hal/test_dots.hal" .
      HALSFC test_dots.hal >/dev/null
      "$ORACLE/yaHALMAT2/src/yaHALMAT2" halmat.bin        # correct: 1.0E+00 row
      cp -a /tmp/sw151repro /home/coder/sw151repro_nfs
      "$ORACLE/yaHALMAT2/src/yaHALMAT2" /home/coder/sw151repro_nfs/halmat.bin  # all zeros

* Compiler-side nondet noted in passing: fresh HALSFC compiles of the same
  source differ in ~23 bytes of COMMON*.out.bin.gz (monotonic clock-like field
  at payload offset 0x8ca + EBCDIC card-header text); does NOT affect any
  fixture except via the FS interaction above (all rerun fixtures matched
  their goldens on recompile).

## 4. Segfault-without-zlib path (from sw-150 recon; not re-hit — oracle built HAVE_ZLIB)

`make CC=gcc` without `-DHAVE_ZLIB` builds clean but SIGSEGVs (exit 139,
repeatable ×4) on any run that auto-loads `COMMONx.out.bin.gz`; same binary
with `--memory <decompressed>` runs fine → crash in the literal.c/container.c
popen fallback region. Pin: `make CC=gcc CFLAGS="-std=c99 -Wall -Wextra -g -O0
-I../../yaGpcIntegration" LDFLAGS=-lm` in `yaHALMAT2/src`, then run
`./yaHALMAT2 halmat.bin` beside a `COMMON0.out.bin.gz`.

## 5. Recommended golden SUBSET for the port: 30 fixtures

Selection = greedy set cover over per-fixture opcode sets extracted from
`yaHALMAT2 --disasm` of all 236 standalone compiles, mapped to the recon's
class-0..8 docs (179 opcode md). One swap: `bfnc` (full BFNC selector sweep,
USA003087 App. B) in, `cfor` out — selector semantics beat one opcode.

    array_of_vector  better222      bfnc             bit              bit_array_dsub
    bit_conv         bitconcat257   char             char_conv        demo_users_manual
    eint             errfix_matrix  file             idef             int_arith2
    matvec           mshp           mtom             name             outer164
    prio             reformat_csz   sched_self_on    send_error       scalar_cmp
    stri             struct         subbit           vec              vsum

Coverage: **140/152 opcodes used by any local fixture (92%), all 9 opcode
classes**, plus behavioral diversity: scheduler/SCHEDULE/WAIT/CANC/SGNL/PRIO
(sched_self_on, prio), error traps ERON/ERSE (send_error), procedures
FCAL/FDEF/RTRN (reformat_csz), DCAS/CLBL/ECAS (demo_users_manual), READ+READALL
with stdin (outer164), FILE channel (file), matrix inverse/det (errfix_matrix),
BFNC selector sweep (bfnc), bit/char/scalar/integer/type compare+convert
classes, STRUCT ops. All 30 PASS in block A on this host.
Full-opcode extension tier (optional, 12 single-gain fixtures adding the last
12 opcodes TINT MINT CDEF ISHP SEXP BTOQ STOQ STOS VSPR VTOV CFOR + MVPR):
tint, init8, link_pool, sshp_ishp, scalar_exp, subbit_assign, subbit_scalar,
matrix_col_assign, unit_vcrs_fpu_leak, stos, vtov, cfor.
27 documented opcodes are exercised by NO local fixture
(AFOR BNEQ CGT CNEQ CNGT CNLT CTOQ INEQ INGT ITOI MEQU MNEG MNEQ MSPR MSUB
MTRA NINT PMAR PMHD PMIN SNLT TERM VEQU VMPR VNEG VNEQ VVPR) — notably TERM:
port goldens for those need new fixtures or the external Halmat set.

## Extension corpus (extension/, same batch)

Hand-written `test_ext*` HAL/S sources (14 files, 13 fixtures) closing the
opcode gap left by the 30-fixture subset. Each source was compiled fresh with
stock `HALSFC` under the §1.2 PATH export and run via the same headless
invocation as the `dots` repro (`timeout 60 yaHALMAT2 halmat.bin` from the
compile dir; the `ext11_pair` fixture links two units through `@list` per
run_link_fixture.sh). Per fixture, goldens = byte-exact stdout+stderr of a
run, asserted identical across TWO independent fresh compile+run cycles
(zero flakes: all 13 byte-stable, including the FAIL case). Opcode coverage
read from `yaHALMAT2 --disasm` of the same compiled images. `manifest.tsv` =
one row per fixture (sources, argv schema, result, rc, sha256 of goldens,
contributed opcodes).

### Opcode coverage arithmetic

Locally-used opcode universe (per §5 extraction): **152**. Documented set:
179 = 152 + 27 untouched (§5).

- subset (§5, 30 fixtures): 140/152 = 92.1%
- extension tier (§5): +12 (TINT MINT CDEF ISHP SEXP BTOQ STOQ STOS VSPR
  VTOV CFOR MVPR) → 152/152 = **100% ≥ 95% target**
- all 27 §5-untouched opcodes proved reachable from hand-written sources and
  are additionally covered here: AFOR BNEQ CGT CNEQ CNGT CNLT CTOQ INEQ INGT
  ITOI MEQU MNEG MNEQ MSPR MSUB MTRA NINT PMAR PMHD PMIN SNLT TERM VEQU VMPR
  VNEG VNEQ VVPR → combined corpus 179/179 documented opcodes (100%),
  incl. TERM (ext08: `TERMINATE;` in a TASK body).

Set-cover: extension contributes exactly those 39 opcodes, disjoint from the
subset's 140 (152 + 27 = 179; |subset| = 140; |extension| = 39; union = 179).

### Notes on individual fixtures

- `test_ext10_percent` (PMHD/PMAR/PMIN via `%SVC(5);`): FAIL by design —
  compile succeeds, interpreter refuses `%macro` at HALMAT word #16 (deterministic
  rc=1 across reruns, message pinned as golden). Coverage stands at the
  HALMAT level; portable-semantics support is the open item.
- Trigger syntax pinned empirically (docs were silent/wrong): not-equal is
  `~=` (NOT `<>`/`/=`); matrix-scalar / vector-scalar / outer product are
  juxtaposition (`M1 K`, `V1 K`, `V1 V2` — `K * M1` is a syntax error);
  matrix transpose is `M1**T` (postfix `M1*` and `TRANSPOSE(M1)` do NOT emit
  MTRA); integer `<=` emits INGT (INGT = "not greater"); `TERMINATE;` inside
  a scheduled TASK emits TERM.
- Everything ran under `/tmp` (overlay fs) per §3 — the dots NFS flip does
  not affect these fixtures.

## H5 enabled

The 9 `run_fixture.sh` cases skipped as EVIDENCE-SKIP (external
`/mnt/STORAGE/home/rburkey/git/Halmat/data`, per H5-EVIDENCE.md) are now
enabled. Vendored the pinned subset — `data/test_*.hal` at
`Zaneham/Halmat@e601cc9df86792c5f9e921abcf26f523846cda7b`, MIT, 1,958 B
total — into `halmat2-fixtures/h5/` with per-file URL + recomputed sha256
in `provenance.tsv` (recomputed here; matches the dossier's pinned values
9/9). Goldens = byte-exact stdout+stderr of a stock-oracle run
(`HALSFC` compile → `yaHALMAT2 halmat.bin`, the dossier §3 recipe),
asserted identical across two fresh compile+run cycles: **9/9 byte-stable,
9/9 rc=0, stderr empty in all**; `manifest.tsv` carries expected strings +
hashes; `scripts/run.sh NAME` reruns one case and diffs vs golden;
`scripts/check_all.py` asserts golden == manifest expected;
`scripts/check_provenance.py` recomputes each corpus `.hal` sha256+size vs
`provenance.tsv` (exit 1 on mismatch; corruption-red proven on a scratch
byte-flip, never on the checkout). HALSFC skip-with-receipts manifest:
`../yashuttle-RECON/HALSFC-RECEIPTS.tsv`.

All 9 stdout goldens match the dossier's expected strings — zero
divergences, including the two caveat cases: `simple_do`
(`X=               2      Y=               1`) and `proc`
(`Y=               6`) are hardcoded, flagged "reference-emulator-ABEND
fallback" in `manifest.tsv` (their derive_expected source, the repo `emu/`
binary, ABENDs S0C4 in every public build — H5-EVIDENCE.md §3).
`array`/`matrix` are silent-by-design (empty stdout, pinned).
## READ-stdin deck

`readstdin/` — the H3b "READ-stdin deck" named in `halmat2-recon/H3-PLAN.md` §4
(#48 row 15, batch sw-151): 25 stdin-provisioned cases over 23 stock
`tests/hal` sources, one row per block-A `run_read_fixture(.sh|_bytes.sh)`
invocation in `run_all.sh` (call order; `bit_index` and `ctoi_invalid_digit`
run twice with different transcripts → `__b` suffixed).

- Scope check: the 21 block-B `hal-direct` FAILs ("needs stdin") are a strict
  subset of these 23 sources, so this deck closes the block-B stdin gap too.
  `test_paged_inference` mentions READ(6) but the statement is guarded off and
  never executes — correctly excluded (PASSes standalone, block A row 49).
- Layout: `src/` stock `.hal` copies (verbatim), `stdin/<case>.txt` transcripts,
  `goldens/<case>.{stdout,stderr}` byte pins, `manifest.tsv` (case, source,
  argv-with-stdin-file, rc, stdout/stderr sha256, IO-family opcodes from
  `--disasm`), `scripts/cases.tsv` (case→source→stdin map).
- Runner: `scripts/run_deck.sh` (compile via HALSFC-on-PATH from the relocated
  `Source Code/PASS.REL32V0` dir; run `timeout 60 yaHALMAT2 halmat.bin
  <stdin/<case>.txt`; two runs per case must be byte-identical before pinning).
  Per-case: `scripts/run_one.sh CASE OUTDIR`.
- Oracle relocation (updated 2026-12-15 — the old "H4-era STUB" note is stale):
  `halmat2-oracle/yaHALMAT2/src/yaHALMAT2` IS the working stock build again —
  694,304 B, md5 `0a5c46e5c5bc2ca5dbd0594eca7b88ac`, byte-identical to
  `h4-oracle-build/yaHALMAT2/src/yaHALMAT2` (md5sum verified). Runner scripts
  (`readstdin/scripts/run_one.sh`, `h5/scripts/run.sh`, extension scripts) now
  require env `ORACLE` (stock oracle dir, convention `$SCRATCH_ROOT/halmat2-oracle`)
  per the merged `fix/reloc-paths` convention — no host-absolute defaults;
  `YAHALMAT2` remains an optional override defaulting to
  `$ORACLE/yaHALMAT2/src/yaHALMAT2`.
- Pinned results: 24× rc=0, 1× rc=1 (`read_eof_no_trailing_blank` — the
  documented unhandled-READ-EOF `fail()` convention; stderr pin carries the
  `READALL(5): end of input for CHARACTER` line). All 25 stdout goldens match
  the block-A expected strings byte-for-byte (modulo the `$(...)`-trailing-
  newline artifact of the stock harness, which this deck does not inherit —
  goldens are raw redirects).
- Opcode coverage: READ 18/18 and RDAL 8/8 executable stdin sources pinned;
  FILE/IDEF/ICLS (1/2/2 fixtures: `test_file`, `test_idef`,
  `test_inline_vector_return`) stay with the H3b 25-stock min-cover, not this
  deck; PMHD/PMAR/PMIN remain ext10 FAIL-trio landmines per H3-PLAN §4.

## H5 enabled

The 9 `run_fixture.sh` cases skipped as EVIDENCE-SKIP (external
`/mnt/STORAGE/home/rburkey/git/Halmat/data`, per H5-EVIDENCE.md) are now
enabled. Vendored the pinned subset — `data/test_*.hal` at
`Zaneham/Halmat@e601cc9df86792c5f9e921abcf26f523846cda7b`, MIT, 1,958 B
total — into `halmat2-fixtures/h5/` with per-file URL + recomputed sha256
in `provenance.tsv` (recomputed here; matches the dossier's pinned values
9/9). Goldens = byte-exact stdout+stderr of a stock-oracle run
(`HALSFC` compile → `yaHALMAT2 halmat.bin`, the dossier §3 recipe),
asserted identical across two fresh compile+run cycles: **9/9 byte-stable,
9/9 rc=0, stderr empty in all**; `manifest.tsv` carries expected strings +
hashes; `scripts/run.sh NAME` reruns one case and diffs vs golden;
`scripts/check_all.sh` asserts golden == manifest expected.

All 9 stdout goldens match the dossier's expected strings — zero
divergences, including the two caveat cases: `simple_do`
(`X=               2      Y=               1`) and `proc`
(`Y=               6`) are hardcoded, flagged "reference-emulator-ABEND
fallback" in `manifest.tsv` (their derive_expected source, the repo `emu/`
binary, ABENDs S0C4 in every public build — H5-EVIDENCE.md §3).
`array`/`matrix` are silent-by-design (empty stdout, pinned).

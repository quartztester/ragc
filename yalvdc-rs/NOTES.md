# yalvdc-rs NOTES

## Done — increment 1 (engine golden co-run on PAST, PTC mode)

- Oracle: `oracle/lvdc_probe.c` + `oracle/build.sh` — links stock
  `runOneInstruction.c` + `readAssemblies.c` verbatim (`-O0
  -ftrivial-auto-var-init=zero`), socket/telemetry tier stubbed
  (`pendingVirtualWireActivity` -> 0), `ptc=1`. Golden: 92 steps of
  PAST.tsv (PTC-ADAPT Self-Test), ending in the stock empty-fetch HALT
  at `5-10-214`. `tests/golden/past_ptc_s92.txt` is byte-deterministic
  across reruns.
- `golden_sample.rs`: 0-diff byte match vs golden. PASS.
- Loader port (`loader::load_tsv` = `readOctalListing` verbatim mirror):
  SECTOR headers, space->'@' sscanf trick, 11-char vals fields,
  4-pattern classifier (pd/pi10/pi01/pi11), duplex `module ^ 1` mirror,
  conflict/duplex-conflict prints, `%05o/%05o/%09o` formats.
- Engine port (`Lvdc`, ptc=1): fetch/exec chain incl. timing counters,
  PIO/PRS/CIO state mutations, HOP/TRA/TNZ/TMI/STO/ADD/CLA/SHF/CDS/CIO
  arms (9 opcodes exercised by PAST out of the full decode table —
  remaining arms ported but unexercised by the golden window).
- Dump pinning: per-step HOP/ACC/PQ/SAV/INS/CU/CY/PD/MPC/IIC +
  core fold `CK` + pio fold `PK`. **Fold mask is `& 0777777777` (9
  octal digits, probe-local), NOT the 30-bit dataWordMask** — gotcha.
- Mutation kills 6/6: loader duplex-mirror drop, pd shift 1->2, pi10
  shift 2->1, engine ADD->SUB, SHF left->right, fold mask widening.

### Loader bug hunt (increment-1 postmortem)
Three loader divergences found by cell-level diff vs C:
1. Classifier `k > 5` octal branch must `pd++` as well as `pi01++/pi11++`
   (dropping it misclassified every `" %09o "` data field as pattern B).
2. `parse_oct` must trim BOTH ends: pi10 fields `"%05o      "` have
   trailing spaces; left-trim-only made `from_str_radix` fail -> silent
   `unwrap_or(0)` zeros.
3. Per-sector fold sums: probe folds mask `0777777777`, engine word mask
   is `03777777777` — do not conflate.

## Next — increment 2
- Exercised-opcode census: PAST hits 9 arms; add targeted micro-program
  golden windows (oracle accepts any .tsv) for the unexercised arms
  (MPY/DIV, CDS variants, TCA/TS loops, interrupt entry, PRS parity
  delay chain, CIO 154/174 edge cases).
- Interrupts: `checkForInterrupts` + `processInterruptsAndIO` PTC
  branch exercised only incidentally; pin with an interrupting oracle
  window.
- Loader fidelity gaps (unreachable by PAST, verbatim later): C aborts
  load on wrong-length field/unknown type/pattern A-B; port fatal-abort
  semantics; checkAddress bounds per line (C indexes rows >255 UB —
  replicate consciously or guard).
- Then aux tiers per plan: .sym/.src readers, gdbInterface, telemetry,
  virtual wires.


## Increment 2 record (batch 108)
- Micro-fixture goldens (stock-oracle windows, 0-diff, in
  `tests/golden/g_micro_*.txt`, fixtures `fixtures/micro_*.tsv`):
  - `micro_lvdc` (LVDC, 31 steps): CLA/MPY/MPH/DIV/SUB/XOR/RSU/STO/
    SHF+CDS variants/PIO + DIV at program END with 8 CLA spins —
    DIV `pqPend2` lands 8 cycles later and is CLOBBERED by any MPY
    re-arm before it, so keep DIV last or the quotient never pins
    (original fixture order made DIV loop mutants survive).
  - `micro_exm` (LVDC): EXM with nonzero modBits (operand 0o203)
    splicing a sector-017 CLA; splice shift + dsIndex mutants now
    killable. Note: stock computes `dsIndex` from the PRE-splice
    instruction, and A9 is always cleared by the splice (residual 0).
  - `micro_ptc` (PTC): CIO-154 interrupt entry -> PRS chain ->
    pending-instruction reentry; golden carries `PR=` PR-fold column
    (probe `LVDC_PROBE_PR=1`; Rust `dump_pr`), same-line format.
- Mutation kills 10/10: MPY delta1, MPY loop bound, DIV loop bound,
  DIV final xor mask, EXM splice shift, EXM dsIndex post-splice,
  sign-extend bit, word mask, PRS store value, LVDC SHF asr1.
  TCA/TS: not in stock decode table at all (verified grep) — nothing
  to wake.
- Loader fatal-abort differential (`tests/cli_diff.rs`, goldens
  `tests/golden/cli/` captured from stock build, scratch copy, clean
  cwd): 13 cases byte-identical stdout+stderr+rc — wrong length,
  unknown type (no trailing \n in stock), pattern A/B via @-sub,
  corrupt line, sector-out-of-range, missing file, bad flag, `--help`,
  too-many-assembly (first missing file aborts before any "Too many"
  check), missing .sym is FATAL in stock (`good_cold` rc=1).
- sscanf mirror gotchas found by these goldens:
  1. literal `\t` in C format = whitespace directive = matches
     ZERO-or-more ws and never fails; a scanset stop mid-field lets
     the following `%c` eat the stray char as the type char.
  2. `%[@0-7]` zero-width match is a scan FAILURE: sscanf returns
     early, `i != 17`, line goes corrupt. Rust `MiniScan::set` must
     return None on empty.
- CLI tier (`src/bin/yalvdc-cli.rs`): flags --assembly (x N), --core,
  --cold-start, --ptc, --help, unknown-arg path; help text verbatim
  via `oracle/helpMessage.txt` include_str. Documented-skip (named):
  EstablishSocket/connectCheck (virtual wiring), dPrintouts (empty),
  wall-clock loop + panel-pause + kbhit REPL, .src content parse
  (existence only), sortTables (debugger-only). On success stock
  enters the REPL loop; this binary prints `reached-emulation-loop`
  and exits 0 (success cases compared by stdout-prefix + core bytes,
  not full stdout/rc). Core files: `pack_state`/`unpack_state` mirror
  stock `fwrite(&state, sizeof(state))` exactly (399556 bytes,
  little-endian int32 fields, zero padding; offsets pinned by C
  offsetof probe).

## Increment 2 gap closure (batch 135, sw-135-lvdc2 @53f2d3c+)
Three previously UNPROVEN shipped paths closed; kills appended to
`sw135_poison2.log` (8/8 KILLED this batch):
- **CDS (LVDC) arm**: the micro_lvdc CDS instruction (loc 020) had operand
  0, so dm/ds/dupdn extracts were all invisible. Fixture now carries CDS
  operand 0o27 (ins 01356, TSV field 02734): dm=3, ds=1, dupdn=1; new
  `SECTOR 3 01` section backs the post-CDS fetches (MPH 044, STO 046,
  DIV 041, HOP 047 — TSV fields are 2x native). Golden regenerated from
  the oracle probe (ACC/HOP/SAV/PQ/CK/PK all move from step 17); kills:
  dm `>>1->>>2`, ds mask `17->16`, dupdn `1->0`.
- **MiniScan loader mirrors**: cli matrix +3 cases (goldens captured from
  the live stock binary `lvdc-build/yaLVDC`, still newer than every .c):
  `asm_crlf_corrupt` (CRLF tsv, 8th type char missing → fatal message
  echoes buffer0, kills CR-trim removal @244; NOTE the fixture line must
  end with CRLF, a bare final line has no CR and poisons survive),
  `asm_crlf_sym` (CRLF .tsv+.sym reach `check_sym`, abort at missing .src),
  `asm_off700` (offset `700`: stock %o accepts it → "Location out of
  range: 0700"; kills o() digit-class `7->6` @192 via zero-width failover).
- **CLI --ptc wiring**: stock global `ptc` only feeds the engine + free-run
  panel tier (grep-verified + live A/B: abort-path output byte-identical
  with/without --ptc; PAST free-run panel dumps differ `P-Q` vs
  `PRT/PR1...` from ~line 2514). CLI now boots the engine through a
  documented test seam `YALVDC_CORUN=<steps>`; goldens `cli_corun_{lvdc,
  ptc}.out` = oracle probe streams (PTC arg off/on) with the load prefix +
  marker spliced. Kills: `ptc = true->false` parse poison, `boot(st,
  false)` hardwire, and the op-011 guard removal.
- **Port fix found en route**: Rust XOR arm was unguarded, but stock's is
  `(!ptc && op==011) || (ptc && op==015)` — PTC-mode op 011 must fall to
  the Implementation-error halt (probe shows the halt at micro_lvdc step
  15 under PTC). Arm now `0o011 if !self.ptc`. PTC-decode census against
  the remaining stock arm conditions is still open for increment 3.

## Next — increment 3 (what "done" means)
- gdbInterface REPL tier: `--run`/interactive banner, backtrace,
  disassembly printouts (`printInstruction`), symbol lookup
  (`-sym=`-style queries), snapshot save/restore print stream —
  goldens vs live stock binary (yaags `debugger_diff.rs` template).
- .sym/.src full fidelity: sortTables + symbol source-line join for
  disassembly annotations (currently existence-checked only).
- Wall-clock pacing + panel-pause + virtual-wire socket tier:
  decide port-vs-drop; if port, needs deterministic test hooks.
- `whimper_diff` in luminary099-rs fails on this host at pristine
  6aee18a (pre-existing, unrelated; investigate separately).

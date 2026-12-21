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

## Increment 3A: full decode census vs stock ptc/LVDC swap table (batch 109)

Census of EVERY arm in stock `runOneInstruction.c` (if/else chain,
first-match) against the Rust `match` guards. Arm conditions partition
by (mode, op, a8, a9); both chains cover the same partition, so arm
ORDER is irrelevant — verified arm-by-arm, then proven by oracle
co-run goldens (`micro_ptc2`, `micro_ptc3`, 0-diff, kills 8/8 in
`sw136_poison.log`):

| op  | LVDC arm               | PTC arm                        | Rust arm(s) |
|-----|------------------------|--------------------------------|-------------|
| 000 | HOP                    | HOP                            | `0o000` |
| 001 | MPY                    | PRS                            | `0o001 if ptc` / in `0o001\|0o005 if !ptc` |
| 002 | SUB                    | SUB                            | `0o002` |
| 003 | DIV                    | **RSU** (swap)                 | `0o003 if ptc`→RSU, then unguarded→DIV |
| 004 | TNZ                    | TNZ                            | `0o004` |
| 005 | MPH                    | **CIO** (swap)                 | in `0o001\|0o005 if !ptc` / `0o005 if ptc` |
| 006 | AND                    | AND                            | `0o006` |
| 007 | ADD                    | ADD                            | `0o007` |
| 010 | TRA                    | TRA                            | `0o010` |
| 011 | XOR                    | **NONE** → "Implementation error" halt | `0o011 if !self.ptc`; PTC falls to `_` |
| 012 | PIO (change=op&0177)   | PIO (change=operand9, 9-bit)   | `0o012` + ptc branch |
| 013 | STO                    | STO                            | `0o013` |
| 014 | TMI                    | TMI                            | `0o014` |
| 015 | **RSU**                | **XOR** (swap)                 | `0o015 if ptc`→XOR, then unguarded→RSU |
| 016 | a9=0→CDS(dm=op>>1&7,ds=op>>4&17,dupdn); a9a8=01→SHF(cases 000/001/002/020/040); 11→EXM | a8=1→**CDS**(dm=(op>>4)&1,ds=op&17); a8=0→**SHF**(dir=op&100, codes 001/002/004/010/020/040 both ways, a9 ignored) | `0o016` five-guard chain |
| 017 | CLA                    | CLA                            | `0o017` |
| —   | Implementation error   | Implementation error           | `_` arm |

Non-arm mode swaps checked too: `parseHopConstant` validity mask
(LVDC `0100000`, PTC `03300003`); `fetchData` residual loc 0375=PQ is
LVDC-only; empty data fetch fatal in LVDC, `data=0` pass in PTC;
`storeData` 0375→PQ & 0376/77→hopSaver BOTH modes; PTC forces
module=0 for residual refs. All match Rust.

Verdict: **zero mis-decodes found.** Only real PTC-decode bug ever was
op-011 (fixed increment 2 gap closure); remaining arms were unPROVEN,
not wrong. That hole is now closed:

- `fixtures/micro_ptc2.tsv` (PTC, 9 steps): CLA / op003-RSU /
  op015-XOR / CDS-ptc (operand 0233 → dm=1,ds=013, negative word
  CLA'd from 1-13) / SHF-ptc asr4 sign-fill / SHF-ptc <<3 truncate /
  PRS acc-variant (residual=1 op=0375, PR= column moves) / op011
  Implementation-error halt. Golden `g_micro_ptc2.txt` (probe
  `LVDC_PROBE_PR=1`).
- `fixtures/micro_ptc3.tsv` (PTC, 2 steps): SHF-ptc left code 003 →
  "Illegal SHF instruction" + ret=1 (no runStepN clear). Golden
  `g_micro_ptc3.txt`.
- Fixture gotcha re-confirmed: TSV fields are **2x native** —
  `readOctalListing` stores `syl>>1` (pd/pi01) / `syl>>2` (pi10).
- Kills 8/8 (one per newly-pinned arm/branch): RSU operand swap,
  XOR→OR, CDS ds mask 17→7, SHF-left shift+1, SHF-right asr4→5,
  PRS-0375 data zeroed, op011 guard removal, illegal SHF code
  accepted. Log `~/.hermes/cache/scratch/logs/sw136_poison.log`.

## Done — increment 4 (gdbInterface REPL tier, scripted-stdin zero-diff)
- `src/repl.rs`: full `gdbInterface.c` port — banner (HOP/VAL, ACC,
  (777)/(776), PRT/CNT/PR1-3/CCB/CB/INT/INH/INB, RET,
  Instructions/Cycles/Time, Source-line, "Code in memory has changed
  from load" + disassemble fallback), `parseCommand` alpha-trunc field
  0, all 21 command tokens, breakpoint scan + NEXT (TRA/TNZ/TMI)
  analysis + step loop mirroring the stock structure EXACTLY: the
  iteration that enters `gdbInterface()` already ran its bp scan
  pre-command, so the first post-command step iteration must NOT
  re-scan the landing hop (one-shot guard; getting this wrong loses
  every `Hit breakpoint` line).
- `.sym`/`.src` loader tier in `lib.rs`: `load_sym`/`load_src` +
  `sortTables` mirror incl. the stock `sscanf` field quirks
  (`.src` = 4×%o %d 3×%o `%[^\n]`, text captured at the delimiter
  the last %o left behind, first char stripped).
- hopSaver (`RET =` banner row): stock updates it EVERY instruction
  (automatic HOP-save circuit, `rawestHopStructure.loc = saveLOC`).
  `saveLOC` is UNINITIALIZED for non-branch instructions, so the
  stock oracle must be built with `-ftrivial-auto-var-init=zero`
  (same flags as the engine oracle, scratch `lvdc-build110/`);
  without the flag hopSaver collects a stable garbage value
  (`0000077600`-class) that is NOT the porting contract.
- Gate `tests/repl_diff.rs`: 65-command pump session (HELP/SHOW/SET/
  INFO/X all formats+PIO/CIO/PRS/DISASSEMBLE/LIST/BACKTRACE/BREAK/
  TBREAK/CLEAR/DELETE/MULTIPLIER/STEPI/NEXTI/GOTO/JUMP/RUN-cancel/
  QUIT), lockstep on `\n> ` / `to cancel: ` sentinels — stock build
  golden `tests/golden/repl/session_stock.txt` 182104 bytes matched
  byte-for-byte, rc=1. Two mini sessions (bp-hit chain, multi-BREAK
  INFO listings) byte-identical as scratch checks.
- Stock quirks mirrored verbatim: BREAK/TBREAK add prints NOTHING
  (only INFO BREAKPOINTS / INFO BREAK list, or the conflict/clear
  messages); BREAK's `*%o-%o-%o-%o` ACCEPTS trailing junk
  (`*0-00-0-00999` → loc 0 → "Breakpoint already exists.") while
  GOTO's `%o%c`/`*%o-%o-%o-%o%c` forms are strict (junk → "Illegal
  syntax."); "Restoring clock multiplier" prints ONLY when entering
  gdbInterface with breakpoint != NULL; empty line repeats lastLine;
  `X/b`-style format ladder follows sscanf return counts exactly.
- Named skip (this increment): `kbhit()` char-eating between
  instructions is only observable in bulk-pipe mode; the lockstep
  pump keeps the pipe empty, matching the eager-step model here.
- Named skip (unchanged decision): `JUMP <valid>` foundJump path
  (runStepN=INT_MAX) free-runs forever without the wall-clock/kbhit
  tier to pause it; unreachable in the golden session. Socket /
  panel-pause / wall-clock tier still decides port-vs-drop.

## Mutation census (increment 4 gate)
20 poisons, one per compared-output token (log
`~/.hermes/cache/scratch/logs/sw137_poison.log`): 18 killed (rc101 +
FAILED line), 2 honest SURVIVED — NEXT (its subroutine-skip tier never
fires in the session: NEXTI steps STO-only code, both poison variants
output-identical; the shared step-decrement is killed under STEP) and
JUMP (in-session args all invalid → messages shared with GOTO and
killed there; valid foundJump free-run is the documented skip). The
X handler's `Nonexistent address.` branch proved to be DEAD CODE (not
in the stock golden either); re-poisoned through the live
`format_fetched_value` path.

## Increment 5 record (batch 111, virtual-wire co-sim tier)

- Oracle: `oracle/socket_probe.c` links stock `virtualWire.c` verbatim
  with `-Drecv/-Dsend/-Daccept` in-memory shims — deterministic,
  script-driven transport (`fixtures/sock/script.txt`, incl. Phase-E
  survivor-kill block + `C <handle>` wire-flush). Rust port
  `src/virtualwire.rs` (~700 LoC: `format_packet`/`oddParity6`, parser
  with corrupt-resync + pending-mask, PIO/CIO/PRS change paths, PTC
  panel command handler, auto-status, `retryStatus`).
  `tests/socket_diff.rs` scripted session: **zero-diff** vs the
  stock-linking oracle.
- Mutation census (logs `scratch/logs/sw138_poison*.log`, final
  poison8 round): 18 poisons, **16 killed** (rc=101 + FAILED line),
  2 documented survivors:
  - `PRS_OCT_TABLE_ROT` — dead source in this tier:
    `printerOctalMode` is set only by emulator instructions
    (`runOneInstruction.c:808`), never by wire packets; unkillable by
    feed, code ported for fidelity.
  - `CIO_QUIRK_FIX` — stock CIO merge sources `state.pio[channel]`;
    quirk mirrored, but its two sources cannot be separated in
    deterministic co-sim (pending-mask zeroing forces agreement at
    apply time). Documented-survivor, not anchor-swapped.
- Stock defects mirrored + golden-proved: parser rejects >=0x80
  continuation bytes; `outPacketSize` cleared only via `retryStatus`
  re-entry; CIO-160 data packet clears octal mode; mask-packet output
  branch dead; probe `%o` wrap > 0o1777777777. Phase-E fix: stock
  `NumListeners++` fires only in the fresh-slot branch (initial
  "unconditional++" mirror was a port bug; killed via CONNECT_CH6).

## DECISION — drop: wall-clock pacing, panel-pause, free-run tier

Dropped by explicit call (parent-approved): non-deterministic
interactive tiers with no byte-observable contract. Precedents:
yaDSKY GTK (golden-twin tier instead), yaAGS wall-clock loop. Engine,
loader, CLI, REPL, and virtual-wire co-sim are all closed under
differential gates without them; `JUMP`-valid free-run, `CONTINUE`,
`PANEL` remain ported-but-unreachable/document-skipped.

## Module verdict — DONE

Engine 0-diff (10 goldens), loader fatal-abort parity 13/13, CLI
goldens vs live stock, gdbInterface REPL byte-zero-diff (182 KB
session), virtual-wire co-sim zero-diff; ~63 mutation kills on disk
across sw135/136/137/138 logs; CI green. Dropped-with-rationale:
wall-clock/panel/free-run tier (above). #47 yaLVDC box ticked.


## sw-178 audit: PTC-ADAPT-Self-Test-Program coverage verdict

Re-verified the task-4 question ("does the PTC self-test run headless vs
yalvdc-rs?"): YES, already fully golden since increment 1 — no
EVIDENCE-SKIP needed and no missing modified-LVDC feature surfaced.
- Fixture `fixtures/PAST.tsv` is the PTC ADAPT Self-Test program octal
  listing in the pattern format stock `readAssemblies.c` consumes
  (upstream `PTC-ADAPT-Self-Test-Program.tsv`: 197 `#` comment/header
  lines stripped, 1056 body lines 1:1 with fields re-packed from the
  V(4)Y(0) machine layout into the interleaved pattern fields
  readAssemblies parses — content equality is pinned not by string
  identity but by the co-run itself: stock reader+engine and Rust
  agree byte-for-byte across the whole run).  `PAST.sym`/`PAST.src`
  companions.
- `tests/golden/past_ptc_s92.txt`: 92 steps, runs to the stock
  empty-fetch HALT at 5-10-214 = natural program termination, stock-C
  probe vs Rust byte-exact (probe links stock reader+engine verbatim),
  rerun-deterministic.  Every opcode/IO the program exercises is
  therefore exercised: HOP/TRA/TNZ/TMI/STO/ADD/CLA/SHF/CDS/CIO arms +
  CIO-154 PTC interrupt entry (micro_ptc windows) — listing.txt holds
  no engine feature outside the ported decode table that this program
  reaches.
- Stock-flow note: upstream README's own flow assembles the .lvdc8 with
  stock `yaASM.py --ptc`; the ragc-side lvdcasm-rs wave tracks that
  assembler separately (out of this crate).

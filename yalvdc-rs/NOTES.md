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

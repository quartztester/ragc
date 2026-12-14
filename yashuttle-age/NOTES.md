# yashuttle-age — yaGPC2 `ageharness.c` snapshot codec in Rust

ragc #48 row 13, batch sw-150, tier=ageharness. Stock:
`~/workspace/virtualagc/yaShuttle/yaGPC2/src/ageharness.{c,h}` (READ-ONLY).

## Stock pins (verbatim copies in `oracle/stock/`, diff-verified)

```
e0ef0d52f643686cc2160be43cb612362d2f8e6636d2348331e59d1d3b1942fa  ageharness.c
0d61db6d0c8bff3d008b602e25083ef89be1c72470aa9741712e6514f19582a2  ageharness.h
```

## Recon verdict

PORT (deterministic leaf subset). RECON ranked ageharness "last, once
state layouts are pinned"; the CPU/IOP/halUCP branches of sw-149 pinned
those layouts, so the codec is buildable now. The tier splits cleanly:

* **Ported (this crate):** `ageharness_dump_state` (+ the `.protect.bin`
  companion writer), `load_state` (the whole legacy-key cascade),
  `ageharness_snapshot_regs`, `ageharness_diff_regs`,
  `ageharness_set_entry_point`, and the JSON accessor semantics of
  `json.c` that the loader actually touches.
* **Deferred (orchestration, not snapshot-codec):** `ageharness_init`,
  `ageharness_configure_from_opts`, `ageharness_firmware_ipl`, `reset`,
  `mem_pattern_fill`, `ipl_fill`. These compose the CPU/IOP/halUCP/symtab
  tiers behind a bus+clock seam and belong with them, not with the codec.
  `Machine::default()` reproduces what `ap101_init` leaves on a fresh
  machine (pinned by the `fresh.json` golden against the real stock
  init), which is the only orchestration fact the codec observes.
* **Out of scope by design:** debugger/REPL hooks, bcenet, FCM file
  loading (`configure_from_opts` merely forwards the path; the probe's
  load-apply case exercises the real stock `configure_from_opts` →
  `load_state` order, the file read itself is `membus_load16`'s tier).

## Port map

| stock (ageharness.c unless noted) | Rust |
|---|---|
| `json.c` accessors + parser | `src/json.rs` |
| `load_state` L499-849 | `src/load.rs::load_state` |
| `ageharness_dump_state` L874-1222 | `src/dump.rs::dump_state` |
| protect companion `.protect.bin` L1180-1217 | `src/dump.rs` (writer) + `src/load.rs` (reader) |
| `ageharness_snapshot_regs` / `diff_regs` / `set_entry_point` | `src/regs.rs` |
| PSW bit layout (`regmem.c:75-235`) | `src/psw.rs` |
| `ap101_init` fresh state + `membus_set_store_protect` | `src/machine.rs` |
| rich fixture pokes | `src/scenario.rs` (probe-side, not stock) |

`src/bin/probe.rs` and `oracle/probe.c` are argv twins: `dump-fresh`,
`dump-rich`, `load-apply <state> <fcm> <out>`, `diff-snap`.

## Quirks found (all pinned by goldens or unit tests)

1. **JSON parser tolerates trailing garbage** — `json_parse` in stock
   stops after the top-level value and never validates the remainder
   ("this parser only needs to successfully read well-formed linker
   output"). Rust matches: `parse(r#"{"a":1} junk"#).is_some()`.
2. **`json_arr_count` returns −1 for missing/non-array**, but every
   `load_state` loop guard is `count > i`-style, so Rust's `arr_count`
   returns 0 — equivalent at every call site (documented at the fn).
3. **PSA store-protect refuse (the big one).** `membus_set_store_protect`
   (membus.c:79-104) silently drops `protect=true` for PSA-reserved
   halfwords — `0x0-0x7`, `0xa4-0xa5`, `0xb0-0xb1`, `0xc0-0x102`,
   `0x104-0x13f`, and the 11 old-PSW slots (HANDOFF-OPS9: FIOSVC1 stores
   and the Clock-2 re-arm). The dump counts/prints what the *bus* holds,
   and `load_state` applies bits via the bus too, so a snapshot
   containing PSA bits comes back with them cleared, while the
   `--state: N halfword(s) store-protected` verbose count tallies the
   *file* bits. `machine.rs::psa_must_not_protect` mirrors it; the
   `legacy.json` golden pins both halves (fixture sets bits 0x0/0x5/0xa4
   — refused — plus 0x1000/0x1001 — applied).
4. **Durations travel, absolutes don't.** The state file stores
   `delayRemainUs`/`recvElapsedUs`/`wireHoldRemainUs`/`rxNextRemainUs`/
   `wdSinceLastUs`/`busFreeRemainUs` relative to `capturedAtUs`; on load
   they are rebased onto the *new* machine's `elapsedTimeUs` (which stays
   0 — `elapsed_time_us` is deliberately not restored, stock rebases
   deadlines onto this run's clock). Round-trip golden pins both signs.
5. **Legacy-key quirks in `load_state`:** `counter1` absent-or-non-bool
   ⇒ counter-1 RUNNING (resumed machine had its timer going);
   `bce.delayActive` (and siblings) read as "nonzero ⇒ true" so JSON
   numbers like `5` latch true while `false` sticks false; `dma.bce`
   outside 1..24 is stored as −1 ("none") exactly like
   `iop_dma_queue_restore`; short arrays just stop early, surplus
   elements are ignored — old captures stay loadable.
6. **Protect bitmap is MSB-first** (`0x80 >> (a & 7)`, ageharness.c:827
   and :1196) — the whole 64 KiB map, tail bits zero-filled.
7. **PSW field positions** are hardcoded by descriptor bit position
   (`regmem.c:93,109`): `regSet` = PSW2 bit 19, `cc` = PSW1 bits 14-15,
   NIA expansion `(bsr << 15) | (nia16 & 0x7FFF)` exactly as
   `psw_get_nia`/`psw_set_nia` (halucp NOTES agrees). The snapshot
   order is `R00..R07 FP0..FP7 NIA CC PSW1 PSW2` (R from the set the
   PSW selects), capped at `REG_SNAPSHOT_MAX_CHANGES=20`; the cap is a
   stock `for` bound and is pinned unit-wise (21 changes ⇒ only 20 fit,
   20th entry is the last listed).
8. **Fresh `ram` totals:** `totalHWCount = 0x80000` halfwords — pinned by
   `fresh.json` (`protectHalfwords`), not assumed: the C oracle dumped
   its own `ap101_init` result.
9. **`--dump-state` create-failure line** is exactly
   `--dump-state: cannot write <path>` on stderr, return false; load
   failure leaves the machine untouched and the dump still runs (pinned
   by `errors.txt` + the out-bad==fresh assertion in both generators).
10. **Protect-map missing = hard exit(1)** with the all-caps
    "CANNOT OPEN THE PROTECT MAP" sermon (ageharness.c:806-816) — not a
    warning: a half-restored machine "runs, answers nothing".

## Oracle

`oracle/build.sh` runs `make CC=gcc -j2 libyaGPC2.a` in a **copy** of
yaGPC2 (build truth from RECON; nothing in the stock tree is written),
then compiles `oracle/stock/ageharness.c` verbatim + `oracle/probe.c`
with `-O0 -g -w -std=c11 -DHAVE_POSIX_TIMERS -DHAVE_PTHREADS` and links
our objects AHEAD of the archive so goldens pin the committed copy.
`-pthread -lm` complete the link.

`oracle/gen_goldens.sh` regenerates `tests/golden/` and then requires the
Rust twin (`oracle/run_goldens.sh` → `cargo test`) to reproduce every
byte. Goldens: fresh, rich, rich→load→roundtrip, legacy-capture,
diff-snap, and the three error paths (badjson / missing state / missing
protect map, rc recorded).

## Poison

`python3 oracle/poison.py [logfile]` — preamble-v2 isolation: each mutant
gets a fresh `mkdtemp` crate copy, own `CARGO_TARGET_DIR`, cargo in a new
session, 420 s wall timeout ⇒ `killpg` ⇒ counts as killed; sequential.
22 mutants across PSW bit math, protect packing both directions, the two
rebase signs, the legacy-key quirk arms, the dma clamp, dump formats and
extents, and the snapshot reg-set. Dead-by-construction arms (the
protect tail-bit path needs a non-word-multiple `hw`, impossible on
stock hardware) are NOT mutated — no fake kills.

Results (2026-12-14, `python3 oracle/poison.py`, exit 0):

| mutant | kills | mutant | kills |
|---|---|---|---|
| P01 regset shift 19→18 | KILLED | P12 dma bce clamp gone | KILLED |
| P02 nia expand 15→14 | KILLED | P13 r wrong reg-set | KILLED |
| P03 cc shift 14→13 | KILLED† | P14 ls pages 26→25 | KILLED |
| P04 wait bit 17→16 | KILLED | P15 hex lowercase→upper | KILLED |
| P05 nia sector 15→14 | KILLED | P16 timerAccum %.6→%.3 | KILLED |
| P06 protect pack MSB→LSB | KILLED | P17 recvElapsed operands | KILLED |
| P07 protect unpack MSB→LSB | KILLED | P18 wdSince operands | KILLED |
| P08 delay rebase sign | KILLED | P19 busFree no-rebase | KILLED |
| P09 recv rebase sign | KILLED | P20 dma order reversed | KILLED |
| P10 delayActive bool-only | KILLED | P21 snapshot reg-set | KILLED |
| P11 counter1 default flipped | KILLED | P22 int flag renamed | KILLED |

**22/22 killed, 0 survived.** † P03 initially SURVIVED: the original
diff fixture PSW1 (0x9AAA1111) has bits 13 and 15 equal, so the
equivalent-until-observed mutant was invisible. Fixed by coverage, not
by dropping the mutant: fixture PSW1 is now 0x9AAAB111 (CC=2, mutant
reads 1) and `diff.txt` carries the CC line — a real coverage miss,
extended per the survivor gate.

## Verify recipe (parent)

```
git fetch origin sw-150-age   # touches only yashuttle-age/
cd yashuttle-age              # after trial-merge + strip [workspace]
RUST_TEST_THREADS=1 cargo test -j2
python3 oracle/poison.py /tmp/sw150_poison.log
```

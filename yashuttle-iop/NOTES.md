# yashuttle-iop — yaGPC2 I/O Processor tier (MSC + 24 BCE + I/O host)

Tracker: #48 row 13 · batch sw-149 (redo) · branch `sw-149-iop`.

## Recon verdict

**PORT** — stock C tier (`yaShuttle/yaGPC2/src/iop.c/h`, `iop_bce_instr.c`,
`iop_msc_instr.c`, `iohost.c/h`, 5925 lines) compiles standalone at
`-O0 -g` with only `-I<stock src> -I<yaGpcIntegration>` and runs headless:
its out-of-tier calls (`discretes_*`, `vehicle_*`, `halucp_init_from_symbols`,
`pb_*`, `yagpc_getenv`, `cpu_signal_dma_protect_violation`) are either inert
when the peer is absent (which is exactly how the goldens run) or trivially
portable. No interactive/GUI residue in the tier.

## Port map

| stock | rust | notes |
|---|---|---|
| `iop.c` engine/wheel | `src/iop.rs` | Iop struct, local store (26 pages × 17 cells), MIA latch, DMA queue, RM/watchdog, PCO switch (`iop_recv_from_cpu`) |
| `iop.c` `iop_exec_processors` | `iop_exec_processors` | 33-slice major cycle, per-page both-bits gate, wire-hold gate |
| `iop_bce_instr.c` | `src/bce.rs` | 27 descriptors, long-bucket-first dispatch, unknown-opcode stderr line + `error_terminate(BST_I)` |
| `iop_msc_instr.c` | `src/msc.rs` | 49 descriptors, `0xF`-nibble long gate, unknown-opcode silent `+1` (stock asymmetry) |
| `iohost.c/h` | `src/iohost.rs` | line-split/verbose/exhausted semantics only; HalUCP/Options wiring is out-of-tier |
| `regmem.c` (subset) | `src/regmem.rs` | BE 4-byte cell + `num+1` file quirk |
| `mcm.c` | `src/mcm.rs` | halfword store, OOR reads 0, store-protect |
| `util.c` PackedBits + `msc_parse_desc` | `src/pb.rs` | one descriptor builder serves both (identical geometry for every IOP pattern) |
| `cpu.h` surface + `cpu.c` dma-protect leaf | `src/cpu.rs` | privately in-crate per self-containment rule; PSW via pb fields |
| `oracle/probe.c` (ours) | `src/runner.rs` + `src/bin/probe.rs` | same scenario tables + dump formats |

Sibling modules intentionally NOT ported: bcenet/DEU models, schedule/vehicle,
discretes peer, halucp. Their stock call sites are guarded on peer==NULL and
run inert in the oracle (shim.c) and the port alike. `iop_exec_channel_control`
is an empty stub in stock and stays one.

## Oracle

`oracle/build.sh` compiles `oracle/stock/*.c` verbatim + `oracle/support/`
copies of `regmem.c mcm.c util.c envcache.c` + `shim.c` + `probe.c`.
Headers resolve via `-I$YAGPC2_SRC/src -I$YAGPC2_SRC/../yaGpcIntegration`
(default `$HOME/workspace/virtualagc/yaShuttle/yaGPC2`; override `YAGPC2_SRC`).
`cargo test` needs no gcc: the goldens below are committed.

## Goldens (7 tests, all pass; stdout+stderr byte-compared)

| scenario | fixture | covers |
|---|---|---|
| `msc1` (436 ln) | synthesized program @0x0010 | @CALL/@SEC/@REC/@BU@/@LI/@LXI/@LF/@LH(@0xF402 is @LF w/ addr bit17 — see poison notes)/@STF/@STH/@L/@A/@N/@X/@BC/@CI/@TAX/@TXI/@XAX/@SAI/@TXA/@NIX/@TSZ/@STP/@LAR/@SFD/@RFD/@LMS/@SIO/@INT/@RAW/@RNW/@RAI/@C/@TM/@WAT |
| `bce1` (1223 ln) | BCE3 @0x0300 | #LBR/#CMDI/#TDS/#MOUT(+companion cmd)/#DLYI/#WIX listen path/#RDLI starve→ITO/#SIB/#RIB/#SST/#STP/#LTOI/#SSC/#BU@/#LBR@, unknown-opcode error-terminate ×2 |
| `mscbce` (620 ln) | MSC @0x0200 + BCE18 @0x0320 | @LBP/@LBB load + @SIO conflict (MST mbits, NO-GO), MTO-timeout floor=0 |
| `mscbce2` (437 ln) | MSC @0x0010 + BCE18 phases @0x0320/0x0330/0x0340 | poison-matrix fixtures: starved #RDLI MTO-timed ITO at 33-slice granularity, completed #RDLI (incr 2 + BASE-window stores), #CMDI with xmit disabled (IUAR quirk #138), @LH negative-halfword sign extension |
| `cpulink` (271 ln) | PCO command stream C00–C43 | every read/write PCO, discrete-A MM-ready overlay, RM/watchdog/voter, TEST INTERRUPTS destructive reads, MASTER RESET, parity force (H-BUS/QUEUE/DMA), system reset |
| `dmaprot` (236 ln) | @STF into protected cell | protect-violation → ext1=4, psw cc=2, second store lands |
| `iohost` | `tests/fixtures/iohost_input.txt` (CRLF + empty line + no-trailing-NL) | line split, `.pop()`, exhausted×2, handle_output |

`tests/golden/SHA256SUMS` pins the 14 files (3236 lines total).

## Stock quirks pinned (port keeps them; each is golden-exercised or commented)

1. Local-store cells are shared: MTO≡ACC-high (1,3), BASE≡ACC-low (2,3),
   ECR≡BST-high (2,6), MST≡BST-low (2,7), ID≡X (0,3). The mscbce fixture
   writes BCE18 MTO through `ls_write(18,1,3,3)` — the same cell @LI clobbers.
2. `registerfile_create(16)` gives **17** cells (`num+1` CoffeeScript quirk);
   the P## dump reads cell (4,0) = index 16.
3. Register `get16` sees only bytes 0–1; 16/32-bit accessors disagree by
   design (kept).
4. Unknown MSC opcode: silent `+1`. Unknown BCE opcode: stderr line +
   `error_terminate(BST_I)` and PC untouched — asymmetric on purpose.
5. Long-format @LBB@/@LBP@ advance 2 (the historical 1-advance made the
   operand word execute as `@INT`); @BU/@#BU do **not** auto-advance.
6. `#WIX` never touches NIA on the listen path; its table pointer lives in
   cell (0,0) and is forced to even; xmit-enabled clears it.
7. `#CMDI`/`#CMD` load IUAR even when the transmitter is disabled (#138).
8. `#MIN` issues its companion command **before** arming the receive
   (`armingWords`), once, on the first execution of the instruction
   (a waiting receive re-executes every slice).
9. Command echo overwrites the MIA adapter latch and is marked command-sync
   so a listening receive discards/awaits it (ledger #139).
10. A waiting receive re-fetches its own instruction each slice: DMA stores
    bypass store-protect (`mcm_set16(...,false)`) while `@STF` enforces it.
11. `regHalt` bit means *Processor Enabled* — HALT clears it (0x86200000
    clears, 0x87200000 sets).
12. 0x081C0000 READ DISCRETE B bug: reads register B (comment says the
    original read A — the C model pins the fixed reading; mirrored here).
13. `iop_exec_rm` = watchdog tick only. Watchdog: 768 µs ticks, 12-bit
    count, zero ⇒ GO/NOGO (INTA bit 0) + stop.
14. DMA queue is a flat FIFO with `dmaBurst` recursion; the free-wire pacing
    (`YAGPC_BUS_WORD_US`) defaults 0 = no pacing (the goldens' regime).
15. `iop_system_reset` does NOT reset the discrete-input registers or
    `wdLastUs`; MASTER RESET PCO keeps GO/NOGO+IOP_FAIL bits in INT A.
16. LOAD MSC BUSY (0x92040000) sets busy AND MST bit 0; enabling the MSC
    via 0x87200000 from stopped→enabled clears both again.
17. `@STH` stores the **high** half of the shared (2,3) cell — it is really
    "store ACC-high".
18. MIA without a servicer: transmits vanish, `mia_xmit_cmd` still echoes
    into the adapter latch (the #139 path is servicer-independent).
19. `#DLY` re-latches (does not drain) unread MIA words while timing out —
    the tail survives the delay in this model.
20. BCE wire-hold (`YAGPC_WIRE_HOLD_BUSES`) defaults off; gate is
    `elapsed < wireHoldUntilUs` per page 1–24 only.
21. `@LBP` sets MST bit `17-12`, `@LBB` bit `17-13`; both NO-GO the MSC on
    guard failure (busy || not enabled).
22. MSC dispatch long-bucket is gated on `(hw1>>12)==0xf` before trying the
    32-bit patterns; BCE tries them unconditionally first.

## Poison matrix (executable — `scripts/poison.py`)

`python3 scripts/poison.py [name ...]` runs the matrix end-to-end: unique
`tempfile.mkdtemp` scratch, own `CARGO_TARGET_DIR`, `-j2`,
`RUST_TEST_THREADS=1`, strictly sequential, each cargo run in its own
process group (`start_new_session`) and `killpg`'d on timeout so an orphan
cargo cannot hold the build lock; scratch removed only at the end; timeout
counts as a kill. Cargo must not be running elsewhere when launched.
Log: `~/.hermes/cache/scratch/logs/sw149_iop_poison.log`. Anchor hygiene:
every recipe anchors on a string that must occur exactly once; the runner
refuses with ANCHOR-MISS otherwise. Run result (this commit): kills 10/13;
the three survivors carry written proofs below.

| # | mutation (file) | kill site | evidence |
|---|---|---|---|
| P01 | `@LBB@/@LBP@` bucket gate `e==22\|\|e==24` → `e%2==1` (msc.rs) | golden_mscbce | rc=101 |
| P02 | long gate `(hw1>>12)==0xf` removed (msc.rs) | **survives — equivalent mutant (proof 1)** | rc=0 |
| P03 | BCE unknown-opcode `error_terminate` → silent (bce.rs) | golden_bce1 | rc=101 |
| P04 | `#RDLI` incr 2→1 (bce.rs) | golden_mscbce2 | rc=101 (phase B: completed #RDLI re-executes the low operand word → unknown-opcode stderr line + terminate) |
| P05 | MTO tick 16.5→33.0 (iop.rs `MTO_TICK_US`) | golden_mscbce2 | rc=101 (phase A: ITO moves to the next 33-slice visit) |
| P06 | floor compare `>` → `>=` in `iop_recv_timeout_us` (iop.rs) | **survives — equivalent mutant (proof 2)** | rc=0 |
| P07 | DMA-write `set16(...,false)` → `true` (iop.rs dma queue) | **survives — dead arm (proof 3)** | rc=0 |
| P08 | `#CMDI` IUAR store moved inside xmit-enabled branch (bce.rs) | golden_mscbce2 | rc=101 (phase C: P18 IUAR cell 0x0a vs 0) |
| P09 | watchdog `WD_COUNT_MASK` 0xfff→0x7ff (iop.rs) | golden_cpulink | rc=101 |
| P10 | MASTER RESET drops the `INTA_CM_IDLE` OR (iop.rs) | golden_cpulink | rc=101 |
| P11 | `#LTOI` cell (1,3)→(1,2) (bce.rs) | golden_bce1 | rc=101 |
| P12 | iohost: don't drop trailing empty line (iohost.rs) | golden_iohost | rc=101 |
| P13 | `@LH` drop `sign_extend` (msc.rs) | golden_mscbce2 | rc=101 (phase D: acc + H 0x0120/0x0121 words) |

### Survivor proofs (no legal input can distinguish)

1. **P02 (MSC long-gate removal).** Every 32-bit MSC descriptor in the
   stock `OPS[]` table begins with the literal nibble `1111`
   (`@BU/@BU@/@CALL/@CALL@/@CI/@C/@TMI/@TM/@LBB/@LBB@/@LBP/@LBP@/@LF/@LH/@STF/@STH`),
   so `pb.masked_val & 0xF000_0000 == 0xF000_0000` and the mask covers
   bits 31–28 for all of them. The s32 scan matches only when
   `(fullword & mask) == masked_val`, which therefore already implies
   `hw1 >> 12 == 0xf`. When the gate is false no s32 entry can match with
   or without the gate, and the mutant falls through to the identical
   s16 path: the mutation is semantically equivalent on every input.
   (In the stock C the same redundancy holds — the gate is a speed
   pre-filter, not a semantic condition.)
2. **P06 (`>` → `>=` in `iop_recv_timeout_us`).** The function is
   `if t > f { t } else { f }`, i.e. `max(t, f)`. The mutant
   `if t >= f { t } else { f }` returns `t` when `t == f` — and `t == f`
   means `t` and `f` are the same value — so both branches yield the same
   result for every input; the two functions are extensionally identical
   regardless of `MTO_TICK_US`, the floor constant, or any cell contents.
3. **P07 (DMA-queue write bypass).** The mutated line is inside
   `iop_exec_dma_queue`'s `DmaDir::Write` arm. No caller in the ported
   tier ever enqueues a write: `iop_queue_dma(DmaDir::Write, …)` has zero
   call sites (grep: only `DmaDir::Read` in `bce.rs` TDS/TDLI/TDL/MOUT/MIN
   paths). The stock tier is identical — `iop_queue_dma(…, DMA_WRITE, …)`
   appears nowhere in `iop.c`/`iop_bce_instr.c`/`iop_msc_instr.c`; the
   only `DMA_WRITE` reference in the whole yaGPC2 tree outside the enum
   declaration is `test/test_gpcops.c`, a unit test calling the queue API
   directly — not an input the model can construct. The arm is stock dead
   code kept for structural fidelity; per fleet rule a dead-code arm gets
   this reachability argument, not a kill. (The reachable store-protect
   path — `@STF` through `iop_write_main16` with `check=true` — is killed
   by golden_dmaprot's asserted `ext1=0004` / `psw cc=2`, and the
   `@STF`-vs-DMA asymmetry stays pinned there.)

### Fixture gaps found by the matrix (fixed by adding golden `mscbce2`)

- P04/P05/P13 originally survived: no existing scenario (a) completes a
  `#RDLI` receive (`bce1`/`mscbce` only starve theirs), (b) makes an
  MTO-timed receive timeout land observably — a waiting `#RDLI` is only
  revisited every 33 slices, so the timeout must *straddle* the 544.5 µs
  revisit period (`mscbce2` uses MTO=21 → 346.5 µs vs the mutant's
  693 µs), or (c) feeds `@LH` a negative halfword (`msc1`'s `0xF402x`
  words are bit18=0 → they are `@LF`, the NOTES `@LH` claim was wrong).
- P08 survived: no scenario executed `#CMDI` with the transmitter
  disabled (`mscbce2` phase C).
- Scenario-encoding facts pinned while building `mscbce2`: `@LH` is
  `0xF408…` (bits 26–18 = `100000010`; `0xF404` is unknown → silent +1);
  BCE `#WAT` is `0x0800` (`0xE800` is `#SIB`); the XMIT ENA/DIS arm
  compares the *full* command word (`0x8504_0000`/`0x8404_0000`), so the
  bce1 comments' `…_1000` forms always take the clear branch;
  `@LBP` without a preceding `@SIO` sets the target's NIA but does not
  dispatch it (phases dispatch with `ls_write` PC + busy like bce1).

## Repro

```sh
sh oracle/build.sh                     # needs read-only stock at $YAGPC2_SRC
for s in msc1 bce1 mscbce mscbce2 cpulink dmaprot; do ./oracle/build/probe $s >/tmp/$s.out 2>/tmp/$s.err; done
./oracle/build/probe iohost tests/fixtures/iohost_input.txt >/tmp/iohost.out 2>/tmp/iohost.err
cmp each /tmp pair against tests/golden/          # all byte-0
source ~/.cargo/env && cargo test                 # 8 passed
```

Note: cargo bin renamed to `iop_probe` (path stays `src/bin/probe.rs`) to avoid a workspace-wide `CARGO_BIN_EXE_probe` collision — yashuttle-age owns bin name `probe`.

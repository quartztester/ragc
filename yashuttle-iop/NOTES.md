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
| `msc1` (436 ln) | synthesized program @0x0010 | @CALL/@SEC/@REC/@BU@/@LI/@LXI/@LF/@LH(sign-ext)/@STF/@STH/@L/@A/@N/@X/@BC/@CI/@TAX/@TXI/@XAX/@SAI/@TXA/@NIX/@TSZ/@STP/@LAR/@SFD/@RFD/@LMS/@SIO/@INT/@RAW/@RNW/@RAI/@C/@TM/@WAT |
| `bce1` (1223 ln) | BCE3 @0x0300 | #LBR/#CMDI/#TDS/#MOUT(+companion cmd)/#DLYI/#WIX listen path/#RDLI starve→ITO/#SIB/#RIB/#SST/#STP/#LTOI/#SSC/#BU@/#LBR@, unknown-opcode error-terminate ×2 |
| `mscbce` (620 ln) | MSC @0x0200 + BCE18 @0x0320 | @LBP/@LBB load + @SIO conflict (MST mbits, NO-GO), MTO-timeout floor=0 |
| `cpulink` (271 ln) | PCO command stream C00–C43 | every read/write PCO, discrete-A MM-ready overlay, RM/watchdog/voter, TEST INTERRUPTS destructive reads, MASTER RESET, parity force (H-BUS/QUEUE/DMA), system reset |
| `dmaprot` (236 ln) | @STF into protected cell | protect-violation → ext1=4, psw cc=2, second store lands |
| `iohost` | `tests/fixtures/iohost_input.txt` (CRLF + empty line + no-trailing-NL) | line split, `.pop()`, exhausted×2, handle_output |

`tests/golden/SHA256SUMS` pins the 12 files (2797 lines total).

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

## Poison recipe (per `scripts/sw142_poison.py`; run per-crate, not fleet-wide)

Mutate one constant, rebuild, expect the named golden test to FAIL, revert:

| # | mutation (file) | expected kill |
|---|---|---|
| P01 | `@LBB@/@LBP@` bucket gate `e==22||e==24` → `e%2==1` (msc.rs) | golden_mscbce (proven: FAILED at the S0022 line) |
| P02 | long gate `(hw1>>12)==0xf` removed (msc.rs) | golden_msc1 |
| P03 | BCE unknown-opcode `error_terminate` → silent (bce.rs) | golden_bce1 |
| P04 | `#RDLI` incr 2→1 (bce.rs) | golden_bce1 |
| P05 | MTO tick 16.5→33.0 (iop.rs `MTO_TICK_US`) | golden_bce1 + golden_mscbce (ITO timing) |
| P06 | `RECV_TIMEOUT_FLOOR_US` applied even at floor=0 path — change `>` to `>=` in `iop_recv_timeout_us` | golden_bce1 |
| P07 | DMA-write `set16(...,false)` → `true` (protection enforced) | golden_bce1 (transmit path) + golden_dmaprot |
| P08 | `#CMDI` IUAR store moved inside xmit-enabled branch | golden_bce1 |
| P09 | watchdog `WD_COUNT_MASK` 0xfff→0x7ff (iop.rs) | golden_cpulink (RM count read) |
| P10 | MASTER RESET keeps INT A without `INTA_CM_IDLE` OR | golden_cpulink |
| P11 | `iopls` cell (1,3)→(1,2) for MTO (bce.rs `LTOI`) | golden_bce1 |
| P12 | iohost: don't drop trailing empty line (iohost.rs) | golden_iohost |
| P13 | `@LH` drop `sign_extend` (msc.rs) | golden_msc1 |

## Repro

```sh
sh oracle/build.sh                     # needs read-only stock at $YAGPC2_SRC
for s in msc1 bce1 mscbce cpulink dmaprot; do ./oracle/build/probe $s >/tmp/$s.out 2>/tmp/$s.err; done
./oracle/build/probe iohost tests/fixtures/iohost_input.txt >/tmp/iohost.out 2>/tmp/iohost.err
cmp each /tmp pair against tests/golden/          # all byte-0
source ~/.cargo/env && cargo test                 # 7 passed
```

# sw-116 scripted-input oracle harness (batch 89, issue #21)

`script_dump.c` — stock yaAGC retire-dump with a retire-indexed channel
campaign (same line contract as ../golden + l131_oracle_dump.rs). Build:

    gcc -O1 -I<virtualagc>/yaAGC -o script_dump script_dump.c \
        <virtualagc>/yaAGC/agc_engine.c <virtualagc>/yaAGC/Backtrace.c \
        <virtualagc>/yaAGC/NullAPI.c

Run (rope = ragc-ropes/res/LUMINARY131.ROM, vb.bin-order, BE>>1):

    ./script_dump <rope> 200000 ../golden/sw116_campaign.txt > dump.txt

Golden: `../golden/sw116_l131_scripted_yaagc_200k.txt` was produced by this
exact binary against pinned virtualagc HEAD (agc_engine.c 0-diff baseline),
stock tree UNMODIFIED. Oracle scratch copy of everything:
~/.hermes/cache/scratch/sw116_oracle/.

## sw-117 campaign #2 (batch 90)

Same binary (with the added `D ch val` action = CpuWriteIO). Schedule:
`../golden/sw117_campaign2.txt` (batch-89 events kept byte-identical so the
539-retire GOJAM grid after 91000 stays valid), golden:
`../golden/sw117_campaign2_yaagc_200k.txt`. ragc twin:
`../l131_scripted_dump2.rs`. Coverage: TC uplink ingest landing mid
KEYRUPT→PTC→INTPRET execution (back-to-back U pulses → UPLINK-TOO-FAST
path), Night-Watchman windows under dense ch-traffic bursts, RUPT-lock
arm/check windows with software ch11 RESTART-lamp clears (D 11 1000,
agc_engine.c:649-655). RNRAD shift-in NOT covered: SocketAPI socket path
only, no socket in either harness.

## sw-118 campaign #3 (batch 91): precision trip-timing tier

Same binary, schedule `../golden/sw118_campaign3.txt`, golden
`../golden/sw118_campaign3_yaagc_200k.txt`, ragc twin
`../l131_scripted_dump3.rs` (0-diff @200k retires, no engine change).
Placements were derived by E-probing a scratch instrumented engine copy
(scaler tick / alarm / DOWNRUPT-latch / NEWJOB-access lines on stderr;
stock tree untouched). Key contract facts:

- Scaler ticks are absolute (event-independent); retire-index tick maps must
  be re-derived per schedule (any event shifts the retire→cycle map).
- GOJAM (TC-trap) grid runs 1706/1707 cycles — ~equal to the DOWNRUPT
  one-shot (`AGC_PER_SECOND/50` = 1706): arms after a trip fire 0–2 cycles
  before the next trip; only key-load-induced 3413-cycle gaps let DOWNRUPT
  survive at all (batch-89 gap rule, refined).
- DOWNRUPT latch (:1894) runs at CALL ENTRY, before the tick block and GOJAM
  block: DT == trip-entry cycle → latch IRW[8] then GOJAM clears it (:2264)
  = trip-on-tick, silent. Latch 1 earlier = same visible stream.
- Sub-tick margins (latch 2+ cycles before a trip) are structurally
  unreachable on the tight grid: the trip call replaces the retiring
  instruction, blanking retire boundaries near prev_trip−2.
- Forced Night-Watchman / Rupt-Lock TRIPS are unreachable on this fixture:
  NEWJOB (0o67) is polled every ≤999 cycles (NW arm→check window = 54613),
  and the storm's ISR chain enters an ISR every ≤1707 cycles (RuptLock
  arm→check window = 12053). Boundary races are exercised instead.
- Requests raised at `trip_retire` land strictly AFTER the GOJAM request
  clears (:2264); requests raised at earlier boundaries survive or are
  cleared depending on service-chain latency and INHINT windows (DAP
  chains delay KEYRUPT service ~130 retires — long enough for a trip to
  interpose). Service-vector presence/absence in the golden pins each
  outcome; both appear and both engines match on every one.

## Campaign #4 (sw119): HANDRUPT traps + STANDBY trip (batch 92)

Schedule reuses campaign #3 verbatim for its first 36 events (through
retire 83550), so the golden's retire stream is byte-identical to #3 up
to the first new event; new events add 0-diff from 83601 on. Measured
contract facts:

- HANDRUPT (`InterruptRequests[10]`, vector 04050) is tick-quantized end
  to end: `D 13 4000/10000/20000` arms Trap31A/31B/32 (CpuWriteIO,
  agc_engine.c:603-617); `B 31`/`B 32` edges are only *seen* by the
  Trap31A/31B level checks and the Trap32 edge check inside the scaler
  tick block (:2202-2216). Edge-then-arm inside one inter-tick gap = no
  fire (level check reads the post-edge value); armed-before-edge fires
  exactly once per tick-observed edge.
- HANDRUPT vs trip swallow: a request raised on a tick inside instruction
  k's window dispatches at stock's per-call check on the call AFTER the
  fire tick (:2489), i.e. it REPLACES instruction k+1 before it executes
  (golden @83602: retiring wait-TC at 00002 still prints, then 04050).
  Same window, no delivery gap: the next tick's GOJAM clears IRW[10] at
  :2264 first = service swallowed (both engines agree).
- STANDBY: ch32 bit-15-low is sampled at the `sc1 & 7777 == 00000` tick
  (SbyPressed latch, :2061 region; the latch survives re-trip during
  standby); trip fires at the `sc1 & 7777 == 04000` tick while
  ch13 bit-13 (02000) is held (:2030-2046) as a GOJAM; alarm monitors are
  gated off for the whole standby interval (:2107) — retires keep
  streaming (INTPRET wait loop), DOWNRUPT/RuptLock/NW latches freeze.
  PRO-release wake runs the normal monitors again: a DOWNRUPT latched on
  the wake tick survives and services normally (no wake-trip).
- Channel-register rawness (engine fixes, this batch): ReadIO returns the
  raw InputChannel words with no special cases (:557-565) and WriteIO
  writes ch31/ch32 whole (:570-599). ragc had ch31 reads hard-wired to
  0o77777 and ch32 reads OR-ed with the dsky mirror, and dropped program
  writes to ch32 — all three silently hid every trap edge and the SBY
  discrete. Raw single-register semantics restored; 5 idle + 3 prior
  scripted goldens unaffected.

## Gap 2 (sw120): output-stream twin contract (batch 93)

`outapi.c` = byte-copy of stock `NullAPI.c` with ChannelOutput() routed
to the recorder in `script_dump.c`. Building `script_dump.c` with
`outapi.c` instead of `NullAPI.c` extends the dump: after every
retired-instruction line the harness emits `O %05o %05o`
(channel, post-adjustment value) for each stock `ChannelOutput()` call
since the previous retire line, in emission order, flushed after the
retire-indexed campaign actions for that boundary. Retire lines are
untouched (verified byte-0 via `grep -v '^O '` against every existing
scripted golden). Goldens `sw119_campaign4_yaagc_200k_ext.txt` and
`sw120_campaign5_yaagc_200k_ext.txt` carry the extended contract
(200000 retire + 8313 `O` lines each); the twins
(`l131_scripted_dump4.rs`, `l131_scripted_dump5.rs`) compare the FULL
stream and are 0-diff byte-for-byte. The parked "NullAPI discards
content" gap is closed: every engine output byte is now twin-compared.

Event sources reproduced on the ragc side (all stock `ChannelOutput`
sites reachable on this rope+fixture):
- `CpuWriteIO` tail (:678) with POST-adjustment values: ch13 &043777,
  ch33 = re-read register, ch77 = latch-reset (+NW-forced) word, all
  others raw. Emitted at `AgcMemoryMap::write_io` (the CpuWriteIO twin);
  `inject_input_channel` (raw WriteIO, SocketAPI bus side) emits
  nothing, matching stock.
- GOJAM: the nine `CpuWriteIO` clears (5,6,10,11,12,13,14,34,35) each
  emit; the direct `InputChannel[033] |= 002000` (:2277) and the ch13
  radar-completion clear (:2232) emit nothing.
- ch77 "push to the outside world" at the end of every TriggeredAlarm
  block (:2303).
- DSKY ch163: `update_dsky` in `mem/timer.rs` is a full port of stock
  `UpdateDSKY` (:1689-1748) — RESTART lamp flip-flop (set by alarm
  GOJAM :2296 and boot cycle 0 :1901, cleared by ch11 bit 01000
  :651-656 or RSET(022) on ch15/16 :587-591 — the RSET hard line runs
  inside raw WriteIO, so harness B-injects clear it too), STBY, TEMP
  (ch11 bit 010 OR ch30 bit 15), KEY REL, OPER ERR, AGC WARNING
  (filter > 20000), the 27307-MCT/4-phase flash suppressor, and the
  standby entry/wake direct emissions (:2044/:2053) with sticky
  EL_OFF bit 01000. `DskyTimer` is C `unsigned` (agc_engine.h:430),
  32-bit wrapping, not a 15-bit word. Sampled per real machine cycle
  from a window-start ch11/ch30 snapshot (inputs only change at
  retire/inject boundaries). The ragc ch163 READ is now the raw
  InputChannel word like stock ReadIO (:557-565); the old lamp
  overlay on restart() is gone.
Not exercised by these campaigns (no stock events observed, none
emitted by ragc): ch10 relay rows beyond plain stores, gyro/DINC
BurstOutput channels, RadarUpt socket ingest (see campaign #5 verdict).

Engine corrections found BY the extended contract / GOJAM re-read
(retire streams of all 5 idle + 4 scripted goldens still byte-0):
- GOJAM's ch13 clear IS `CpuWriteIO(State,013,0)` (:2273, listed in
  the clear block), not a direct store: the TIME6 enable is the STORED
  ch13 bit 040000 read live at increment time (:2188), so a restart
  DOES disable TIME6. The old `gojam_ch13()` preserved it. ch13
  software writes now store `&043777` (stock mask :613) keeping the
  enable bit readable, and T6RUPT's self-disable (:2196) replays as a
  full CpuWriteIO (store + event).
- GOJAM's ch33 restore is a direct OR of bit 11 only (:2277); the old
  `write_io(0o33, val & 0o75777)` form ran the ch33 write rule,
  re-asserting ALL flip-flop bits 15-11 and emitting a spurious
  event.
- ch11 write bit 01000 / RSET-022 on ch15/16 clear the RESTART lamp
  flip-flop (new state, previously unmodeled).

## Campaign #5 (sw120): Overflow flag + RNRAD staging (batch 93)

Schedule `../golden/sw120_campaign5.txt` (all 64 campaign-#4 events kept
byte-identical, so the retire stream is prefix-identical up to the first
new event), golden `../golden/sw120_campaign5_yaagc_200k.txt`, ragc twin
`../l131_scripted_dump5.rs` (0-diff @200k; retire-stream parity needed
no engine change — the engine fixes in this batch touch output-side
semantics only). New
actions: `S cell val` (Erasable staging) and `I cell cnt` (counted CDU
burst). Measured facts:

- Overflow flag (accumulator `ValueOverflowed`, agc_engine.c:1026-1037,
  gates dispatch at :2452-2453 + :2489 `!Overflow`): the stock gate IS
  exercised incidentally in every campaign — the boot DTV DOWNRUPT
  request is blocked at boot cycles 7585 & 7587 (retire idx 3959/3960,
  A=40000 in boot INTPRET, pc 07274/07275: the block shifts the DOWNRUPT
  vector's replaced instruction by two retires — visible in the #4
  golden; instrumented-probe proof). Four further boot suppressions at
  idx 4001-4005 carry only the phantom IRW[0] (never serviceable,
  delivery scans 1..10). ragc's twin gate (cpu.rs is_overflow/
  rupt_disabled) already matches.
  Mid-stream gate-open suppression was NEVER reachable naturally: the
  only main-stream A-overflow windows are in boot (InIsr=0) and the
  telemetry ISR chain (pc 0503x/0504x, InIsr=1 -> `!State->InIsr` kills
  the gate anyway). Designed induction: at idle boundary retire 199831
  (A=37777, INTPRET wait loop, GATEOPEN probe shows the wait's every
  call passes the gate) `I 0 21` lands A=40020 (bits 15/14 differ) and
  `N 5` raises KEYRUPT: 698 consecutive SUPPRESS cycles (624793-625493,
  A=40020 pc 00002) — delivery blocked for the entire wait window, then
  swallowed by the GOJAM request-clear (:2263-2265). The overflowed A is
  directly visible in the golden's retire lines (A=40020 on the
  GOJAM-replaced wait word @199832) and twin-identical.
- ch11/RNRAD socket ingest adjudicated CLOSED: the stock engine's
  radar-completion path (:2223-2234) calls RequestRadarData(), which is
  an integrator STUB even in SocketAPI.c:513-516 (`//
  Erasable[0][RegRNRAD] = 012345;`). The ONLY engine-visible effect of a
  radar shift-in is `Erasable[0][RegRNRAD] = word` (RegRNRAD = 046,
  agc_engine.h:256) + IRW[9] — both reproduced by `S 46 12345` +
  `N 11` (octal 11 = 9). Consumers of RNRAD are P20-P25 program code
  (P20-P25.agc:2840 CA, :2882/:2953 MASK) — out of idle-rope scope,
  per-program port work, not engine parity.
- Overflow band arithmetic gotcha: the band is bits 15 XOR 14
  ([40000,57777] ∪ [100000,137777]); 020000-037777 is NOT overflowed
  (bit15/bit14 = 00/11 patterns are clean). A first arm with miscalced
  A=30000 silently did nothing.
- Harness `I` burst semantics: repeated CounterPCDU (plain
  (v+1)&077777 per pulse, stock agc_engine.c:1540s); ragc twin must use
  the RAW cpu.read/cpu.write path (the single-increment arm from
  campaign #4 already did; a duplicate burst arm silently shadows
  behind Rust match-arm order — keep ONE `b'I'` arm).

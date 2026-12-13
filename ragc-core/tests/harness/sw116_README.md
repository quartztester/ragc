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

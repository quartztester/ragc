// sw-109 / issue #43: event-driven RUPT semantics for the timer module,
// verified against yaAGC (agc_engine.c line cites throughout).
//
// Semantic contract fixed by these tests:
//   * InterruptRequests[8] (DOWNRUPT) is ONLY raised by an armed 20 ms
//     one-shot. Arming = one CH34 write + one CH35 write
//     (agc_engine.c:665-676); the request itself fires 1706 MCT later and
//     the one-shot disarms (agc_engine.c:1894-1898). The old ragc model
//     raised RUPT8 every 1706 MCT regardless of arm state (periodic
//     approximator) — killed in this batch.
//   * TIME3 (RUPT3) is a count-UP register that interrupts when the
//     increment lands on 0o40000 (agc_engine.c:2156-2164 CounterINC), and
//     it only increments on scaler ticks where (tick mod 32) == 16.
//   * Scaler ticks bill yaAGC ExtraDelay stall cycles: TIME5 +1
//     (agc_engine.c:2171), TIME4 +1 (:2183), TIME1+TIME3 +2 (:2158,:2164),
//     TIME2 carry +1 (:2160-2162), TIME6 +1 (:2191). Stalls are REAL
//     machine cycles: ScalerCounter += SCALER_DIVIDER (:1933) and
//     CycleCounter++ (:1906) run before the stall early-out (:1964-1967).
//
// Remaining known divergence vs the oracle (next batch lead, @2900 of the
// Retread50 co-run): both engines agree instruction-for-instruction to
// step 2899; at 2900 yaAGC replaces Z=0o1043 (TC) with the RUPT4 vector on
// real cycle 4482 while ragc replaces Z=0o4226 (CCS 1050) on cycle 4480 —
// a ~2-cycle instruction-phase drift accumulated in the boot/handler
// stage, not a timer-event-semantics error (the @238 case, same event
// model, is exact). Suspect remaining ExtraDelay sites not yet modeled
// (e.g. the delivery-side `ExtraDelay++` after vector write,
// agc_engine.c:2539; empirically charging RUPT delivery as 3 MCT instead
// regressed first_diff to 237, so the missing cycles sit elsewhere).

use heapless::Deque;
use ragc_core::cpu::AgcUnprogSeq;
use ragc_core::mem::timer::AgcTimers;
use ragc_core::mem::timer::TimerType;

const RUPT_TIME3: u16 = 1 << 3;
const RUPT_DOWNRUPT: u16 = 1 << 8;

fn dq() -> Deque<AgcUnprogSeq, 8> {
    Deque::new()
}

#[test]
fn downrupt_unarmed_never_requests() {
    // yaAGC: an engine that never saw a CH34+CH35 pair can NEVER request
    // DOWNRUPT (InterruptRequests[8] only written at agc_engine.c:1896
    // behind DownruptTimeValid, which only :670-675 sets). Pins the death
    // of the 1706-MCT periodic approximator AND the issue #42 finding
    // that the golden-corpus boot setups never arm the stock init
    // one-shot (agc_engine_init.c:285-286) — that is the CLI power-on
    // hook below, not a core default.
    let mut t = AgcTimers::new();
    let mut unprog = dq();
    for _ in 0..20_000 {
        let r = t.pump_mcts(1, &mut unprog, (true, true));
        assert_eq!(r & RUPT_DOWNRUPT, 0, "phantom un-armed DOWNRUPT request");
    }
}

#[test]
fn downrupt_power_on_hook_requests_exactly_once() {
    // The CLI power-up hook reproduces stock init (agc_engine_init.c:
    // 285-286: `DownruptTimeValid = 1; DownruptTime = 0`): the first
    // engine cycle requests DOWNRUPT (agc_engine.c:1894-1898), the valid
    // bit is then consumed — one-shot, GOJAM-cancelable (:2282).
    let mut t = AgcTimers::new();
    let mut unprog = dq();
    t.power_on_boot_downrupt();
    assert_ne!(
        t.pump_mcts(1, &mut unprog, (true, true)) & RUPT_DOWNRUPT,
        0,
        "hook must request DOWNRUPT on the first cycle"
    );
    for _ in 0..4000 {
        assert_eq!(t.pump_mcts(1, &mut unprog, (true, true)) & RUPT_DOWNRUPT, 0);
    }
    // And a GOJAM after a re-arm cancels the pending one-shot (:2282).
    t.set_downrupt_flags(0x3);
    t.clear_downrupt_one_shot();
    for _ in 0..4000 {
        assert_eq!(t.pump_mcts(1, &mut unprog, (true, true)) & RUPT_DOWNRUPT, 0);
    }
}

#[test]
fn downrupt_pair_arm_fires_exactly_once_per_pair() {
    // CH34 (flags 0x1) + CH35 (flags 0x2) arms ONE 1706-MCT one-shot
    // (agc_engine.c:665-676). It must fire exactly once, then stay silent
    // until re-armed — even across two more full 20 ms periods.
    let mut t = AgcTimers::new();
    let mut unprog = dq();
    t.set_downrupt_flags(0x1);
    t.set_downrupt_flags(0x2);
    let mut fires = 0;
    let mut fire_at = 0;
    // Count REAL cycles (deadline ledger is mct_total, which includes
    // ExtraDelay stall cycles, agc_engine.c:1906 CycleCounter++).
    let mut real = 0u32;
    while real < 1712 {
        real += 1 + t.take_stall() as u32; // this call + stalls it drained
        if t.pump_mcts(1, &mut unprog, (true, true)) & RUPT_DOWNRUPT != 0 {
            fires += 1;
            fire_at = real;
        }
    }
    assert_eq!(fires, 1, "armed pair must request DOWNRUPT exactly once");
    assert!(
        (1700..=1712).contains(&fire_at),
        "one-shot deadline is AGC_PER_SECOND/50 = 1706 MCT (agc_engine.c:673, agc_engine.h:207), fired at {fire_at}"
    );
    // Two more periods without re-arming: zero further requests.
    for _ in 0..3412 {
        assert_eq!(t.pump_mcts(1, &mut unprog, (true, true)) & RUPT_DOWNRUPT, 0);
    }
}

#[test]
fn downrupt_half_pair_never_arms() {
    // CH34 writes alone (or CH35 alone) latch but never arm: yaAGC arms
    // only on the FULL pair (agc_engine.c:670 `if (Downlink == 3)`).
    let mut t = AgcTimers::new();
    let mut unprog = dq();
    for _ in 0..8 {
        t.set_downrupt_flags(0x1);
    }
    for _ in 0..5000 {
        assert_eq!(t.pump_mcts(1, &mut unprog, (true, true)) & RUPT_DOWNRUPT, 0);
    }
}

#[test]
fn downrupt_rearm_pushes_deadline() {
    // Re-arm before expiry moves the deadline out, it does not queue a
    // second request (DownruptTime is overwritten at agc_engine.c:673).
    let mut t = AgcTimers::new();
    let mut unprog = dq();
    t.set_downrupt_flags(0x3);
    for _ in 0..1000 {
        assert_eq!(t.pump_mcts(1, &mut unprog, (true, true)) & RUPT_DOWNRUPT, 0);
    }
    t.set_downrupt_flags(0x3); // re-arm at cycle 1000
    for _ in 0..700 {
        // Original deadline (1706) already passed; must still be silent
        // because re-arm reset DownruptTime to 1000+1706.
        assert_eq!(t.pump_mcts(1, &mut unprog, (true, true)) & RUPT_DOWNRUPT, 0);
    }
    let mut fires = 0;
    for _ in 0..1100 {
        fires += u32::from(t.pump_mcts(1, &mut unprog, (true, true)) & RUPT_DOWNRUPT != 0);
    }
    assert_eq!(fires, 1, "re-armed one-shot fires exactly once at new deadline");
}

#[test]
fn scaler_tick_stalls_match_yaagc() {
    // 960 pumped real cycles = 3*960/80 = 36 scaler ticks (SCALER_DIVIDER=3,
    // SCALER_OVERFLOW=80, agc_engine.c:1850-1851). In a full 32-tick scaler
    // revolution from reset the billed stalls are: tick%32==0 TIME5 +1
    // (:2171), tick%32==8 TIME4 +1 (:2183), tick%32==16 TIME1+TIME3 +2
    // (:2158,:2164) = 4 total; the 4 extra ticks (33..36) bill nothing.
    // No timer wraps (registers start far from 0o40000), so no requests.
    let mut t = AgcTimers::new();
    let mut unprog = dq();
    let mut stall = 0u32;
    let mut rupt = 0u16;
    for _ in 0..960 {
        // A program executing TCs/interrupts clears the alarm latches
        // every cycle (agc_engine.c:3511, :2100-2103), so the raw
        // monitors never reach their check ticks armed (which would
        // GOJAM and bill the handler's ExtraDelay += 2 on top).
        t.set_alarm_latches(false, false, false);
        rupt |= t.pump_mcts(1, &mut unprog, (true, true));
        stall += t.take_stall() as u32;
        t.take_alarm_phases();
        t.take_gojam();
    }
    assert_eq!(rupt, 0, "no timer wraps within 36 ticks of reset");
    assert_eq!(stall, 4, "stall billing per 32-tick revolution");
}

#[test]
fn time3_wrap_raises_rupt3_on_ch16_tick_phase() {
    // TIME3 counts UP on ch7==16 ticks and requests RUPT3 when the
    // increment lands on 0o40000 (agc_engine.c:2156-2164). Seed 0o37777:
    // the FIRST ch16 tick must fire, and it must land at tick 16 of the
    // scaler revolution (channel phase), i.e. after 16*80/3 = 426.67 ->
    // 427 real cycles of accumulation.
    let mut t = AgcTimers::new();
    t.set_time_value(TimerType::TIME3, 0o37777);
    let mut unprog = dq();
    let mut fired_at = 0u32;
    let mut real = 0u32;
    while real < 2000 {
        real += 1 + t.take_stall() as u32;
        if t.pump_mcts(1, &mut unprog, (true, true)) & RUPT_TIME3 != 0 {
            fired_at = real;
            break;
        }
    }
    // 16 ticks x 80 accumulator / 3 per real cycle = 426.67 -> completes
    // during real cycle 427. (The TIME4 tick at 8 drained one stall, so
    // this is served-call 426 + 1 stall = 427 real.)
    assert_eq!(fired_at, 427, "RUPT3 real-cycle from reset phase");
    assert_eq!(t.scaler_ticks % 32, 16, "RUPT3 must land on ch7==16 tick");
}

#[test]
fn event_due_within_window_matches_tick_phase() {
    // The CPU prescan oracle (issue #43 @238 `CCS 1010` replacement): a
    // window strictly shorter than the cycles-to-next-tick must be false,
    // a window covering the tick true.
    let mut t = AgcTimers::new();
    t.set_time_value(TimerType::TIME3, 0o37777);
    // TIME3=0o37777: the ch16 tick completes at 427 REAL cycles. sw-110
    // contract change: event_due_within(N) now simulates exactly N REAL
    // cycles (pump_cycles), not N instruction slots plus stall extension —
    // the CPU prescan charges/pumps real cycles one-for-one (agc_engine.c
    // :1933 accumulation and the check :2489 both run per real call).
    assert!(!t.event_due_within(426), "window misses the ch16 tick");
    assert!(t.event_due_within(427), "window covers the ch16 tick");
    // Window probing must not perturb hardware state.
    assert_eq!(t.scaler_ticks, 0, "event_due_within must be side-effect free");
    // DOWNRUPT due-window checks on a fresh timer (no pending TIME3):
    // unarmed is never due; an armed pair is due within 1706 MCT.
    let mut u = AgcTimers::new();
    assert!(!u.event_due_within(4000), "unarmed DOWNRUPT is never due");
    u.set_downrupt_flags(0x3);
    // 1650 instruction cycles + the ~8 ExtraDelay stalls drained en route
    // still precede the 1706 real-cycle deadline.
    assert!(!u.event_due_within(1650), "armed DOWNRUPT not due before deadline");
    assert!(u.event_due_within(1712), "armed DOWNRUPT due within 1706 MCT");
}

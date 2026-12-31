use alloc::vec::Vec;
use crate::cpu::AgcUnprogSeq;
use crate::mem::AgcMemType;
use crate::consts;

use heapless::Deque;

use log::{debug, error};

/// DOWNRUPT one-shot delay in MCT: AGC_PER_SECOND/50 where
/// AGC_PER_SECOND = (1024000+6)/12 = 85333 (agc_engine.h:207) and the
/// division is yaAGC's integer C division (agc_engine.c:673), giving
/// 1706 MCT = 20 ms.
const DOWNRUPT_DELAY_MCT: u32 = 85333 / 50;

#[derive(Clone)]
pub struct AgcTimers {
    time6_enable: bool,
    // sw-120 output-event contract (gap 2): DSKY model + ordered
    // ChannelOutput digests (channel, post-adjustment value) mirroring
    // every stock ChannelOutput() call reachable by the CPU
    // (agc_engine.c CpuWriteIO :678, UpdateDSKY :1747, standby :2044/
    // :2053, ch77 push :2303). The Vec lives here because the timer
    // pump is the earliest producer; AgcMemoryMap::write_io pushes into
    // it too so a single drain preserves stock call order.
    pub out_ev: Vec<(u16, u16)>,
    // DSKY hardware model (agc_engine.c UpdateDSKY :1689-1748):
    // DskyTimer is C `unsigned` (agc_engine.h:430) = 32-bit, wrapping
    // at 2^32, NOT a 15-bit AGC word.
    dsky_163: u16,
    restart_light: bool,
    dsky_mcts: u32,
    dsky_flash: u32,
    dsky_ch11: u16,
    dsky_ch30: u16,
    t6_clear: bool,

    // Scaler
    scaler: u32,
    pub scaler_mcts: u16,
    pub scaler_ticks: u32,

    // yaAGC `ExtraDelay` (agc_engine.c:1964-1967): a scaler tick bills
    // the CPU extra machine cycles during which hardware (ScalerCounter,
    // DownruptTime) keeps advancing but no instruction work happens.
    // `stall` is the outstanding count; `last_stall` is drained by the
    // CPU through `take_stall()` so it can charge them to total_cycles.
    stall: u16,
    last_stall: u16,

    // yaAGC GOJAM trigger (agc_engine.c:2240-2261): the scaler block
    // evaluates the alarm latches INSIDE the tick call and on a trip
    // charges two extra single-MCT sequences (`ExtraDelay += 2`, :2261)
    // before the tick call's :2321 self-drain. The mirrors carry the
    // CPU-side latch state (RuptLock||NoRupt, TCTrap||NoTC,
    // NightWatchman) into that evaluation; `gojam` is the sticky trip
    // consumed by the CPU through `take_gojam()`.
    al_rl_mirror: bool,
    al_tc_mirror: bool,
    al_nw_mirror: bool,
    gojam: bool,

    // yaAGC alarm-monitor scaler-phase hits (agc_engine.c:2006-2144).
    // The TC-trap / Rupt-lock / Night-watchman monitors arm and check on
    // FIXED phases of the 15-bit scaler-1 tick counter, never on
    // instruction counts. increment_scaler raises these latches; the CPU
    // consumes them through take_alarm_phases() after pumping.
    al_tc_arm: bool,
    al_tc_chk: bool,
    al_rl_arm: bool,
    al_rl_chk: bool,
    al_nw_arm: bool,
    al_nw_chk: bool,

    // yaAGC AGC-warning filter (agc_engine.c:2084-2103): evaluated at
    // every scaler-1 tick with (sc1 & 7)==0. Charges +15000 when
    // sc1&0400 is set AND (GeneratedWarning || ch13&01000 light-test),
    // otherwise decays -15. Above 20000 threshold the warning light is
    // lit and ch33 loses bits 13/11 (:1718-1724).
    al_warn_charge: bool,
    al_warn_decay: bool,
    pub warning_filter: u32,
    pub generated_warning: bool,

    // DOWNRUPT one-shot timer (yaAGC event-driven model):
    //   - `downlink` mirrors agc_t Downlink: CH34 write sets bit 0, CH35
    //     write sets bit 1 (agc_engine.c:665-669).
    //   - When both latches are set, yaAGC does NOT interrupt now: it arms
    //     the one-shot `DownruptTime = CycleCounter + AGC_PER_SECOND/50`
    //     (agc_engine.c:670-675; the immediate `InterruptRequests[8] = 1`
    //     is commented out at :671). AGC_PER_SECOND = (1024000+6)/12 =
    //     85333 MCT/s, /50 = 1706 MCT (integer division) = 20 ms.
    //   - Each engine cycle, `DownruptTimeValid && CycleCounter >=
    //     DownruptTime` sets InterruptRequests[8] and clears the valid bit
    //     (agc_engine.c:1894-1898): one request per CH34+CH35 pair, never
    //     periodic. An un-armed engine can never request DOWNRUPT.
    mct_total: u32,
    downlink: u8,
    downrupt_valid: bool,
    downrupt_time: u32,
    exec_window: bool,
    pending_arm: bool,
    // CDU pulse FIFOs (see CduFifo above). `cdu_pending` accumulates the
    // two's-complement ±1 counter edits drained since the last retire
    // boundary (stock CounterPCDU/MCDU are plain cell writes :1249-1276;
    // the overflow-interrupt arm at :1618-1623 is an empty stock stub, so
    // no interrupt arises); the CPU applies them through
    // `take_cdu_pending` and bills `take_cdu_cycles` like stalls.
    cdu: [CduFifo; CDU_FIFOS],
    cdu_checker: usize,
    cdu_pending: [i16; CDU_FIFOS],
    last_cdu_cycles: u16,
    /// True when the LAST accumulated call served by a pump ran the
    /// full engine-call preamble (ED/PD early-outs passed, SBY + CDU +
    /// tick block, agc_engine.c:1990-2020). rag's window tiling charges
    /// each stock instruction's SETUP call as the PREVIOUS window's last
    /// served call (dbg8 CALL-label alignment, issue #61): when that
    /// call was an edge, a scaler tick at the next setup call's acc
    /// level is already processed there and delivery flows through the
    /// CPU's pending-request check -- the phasing prescan must NOT fire
    /// again (its `event_due_within(1)` simulates one accumulator
    /// LATER, the stock AllDone call, where a tick cannot replace:
    /// PendFlag blocks the delivery gate at :2503-2505). Windows whose
    /// last call was a drain or a PendDelay-middle (adv=(false,false)
    /// unprog, RUPT fill, GOJ drains) leave this false and keep the
    /// prescan.
    last_call_edge: bool,
    /// Stock defers a dispatch/retire when a CDU serve (:2001) or a billed
    /// tick's ExtraDelay return (:2321) ends the call before :2565; the
    /// NEXT real call re-runs the whole preamble (SBY, CDU, tick block)
    /// before the deferred work. That retry is not bounded by ragc's pump
    /// windows: a deferring setup call at the end of one pump must retry
    /// as the first call of the next. Sticky across `pump_mcts` calls.
    pending_edge: bool,
    /// Cumulative real engine calls served (stock CycleCounter analogue,
    /// agc_engine.c:1920). Issue #61 verification probe ledger.
    pub total_calls: u64,
    /// Calls the most recent `pump_mcts` window was cut short by (GOJAM
    /// break). The CPU subtracts them from the billed MCTs: stock never
    /// makes those calls (the restart overwrote the pending dispatch).
    ch13_mirror: u16,
    radar_gate: u16,
    al_radar_done: bool,

    // HANDRUPT traps (yaAGC Trap31A/Trap31B/Trap32): armed by software
    // CpuWriteIO to ch13 bits 004000/010000/020000 (agc_engine.c:603-617,
    // enable bits masked out of the stored value), edge-checked on EVERY
    // scaler tick: a trap whose masked channel bits are not all-1s
    // self-disarms and raises InterruptRequests[10] (:2202-2216).
    // `trap_pending` defers arms made by a software write inside an
    // instruction window: stock's tick block runs BEFORE the dispatch
    // that performs the write (:2006 vs :2590), so a tick inside the
    // same window cannot see the new arm (same deferral as the DOWNRUPT
    // `pending_arm`).
    trap31a: bool,
    trap31b: bool,
    trap32: bool,
    trap_pending: u8,
    // A live scaler tick occurred since the CPU last consumed them.
    al_tick: bool,

    // STANDBY (yaAGC Standby/SbyPressed/SbyStillPressed, agc_engine.c:
    // 1990-1993, 2030-2055): SbyPressed latches at an sc1&7777==0 tick
    // when ch32 bit 15 is clear (:2061); at an sc1&7777==4000 tick,
    // SbyPressed && (ch13 standby-enable bit 2000 || Standby) enters
    // standby with a GOJAM (:2030-2046) or silently wakes when
    // SbyStillPressed was cleared by any cycle seeing ch32 bit 15 set
    // (:1990-1993, :2047-2055 — wake raises NO alarm). During standby
    // every monitor, timer increment and the HANDRUPT check are gated
    // off (:2107) and the engine does nothing else (:2318-2320).
    standby: bool,
    sby_pressed: bool,
    sby_still: bool,
    ch32_mirror: u16,
    // a tick with sc1&7777==0 occurred (SbyPressed sample + NW check)
    al_sby_sample: bool,
    // the standby machine entered standby at a tick (-> TriggeredAlarm)
    al_sby_entry: bool,
    // NightWatchmanTripped: forces the ch77 NW bit back on every
    // CpuWriteIO(ch77) for one 1.28 s window after a trip (:645-648).
    nw_tripped: bool,

    // Timer Values
    timer1: u32,
    timer3: u16,
    timer4: u16,
    timer5: u16,
    timer6: u16,
}

#[allow(dead_code)]
pub enum TimerType {
    TIME1,
    TIME2,
    TIME3,
    TIME4,
    TIME5,
    TIME6,
}

// =============================================================================
// CDU pulse FIFO (stock agc_engine.c CduFifo_t :1387-1565)
// =============================================================================
// Mechanical CDU pulse scheduling for the CM IMU environment. The engine
// side never originates pulses: the environment calls
// `AgcMem::unprogrammed_increment` (stock `UnprogrammedIncrement`), PCDU/
// MCDU requests for cells 0o32-0o34 enter one FIFO per axis, and
// `cdu_service` drains them at the hardware cadence — slow mode ~400 pps
// (intervals 213,213,214 MCT per three pulses), fast mode ~6400 pps
// (13,13,14), one axis checked per real cycle round-robin (stock
// ServiceCduFifo comment :1484-1488). A serviced pulse consumes that real
// cycle (stock returns before instruction dispatch, :1997-2002), which the
// CPU charges through `take_cdu_cycles` exactly like ExtraDelay stalls.
const CDU_FIFO_CAP: usize = 128; // stock MAX_CDU_FIFO_ENTRIES :1387
pub(crate) const CDU_FIFOS: usize = 3; // stock NUM_CDU_FIFOS :1388 (cells 032-034)
pub(crate) const CDU_FIRST_CELL: usize = 0o32; // stock FIRST_CDU :1389

/// One packed FIFO entry: bits 31:30 carry direction/rate (00=PCDU slow,
/// 01=MCDU slow, 10=PCDU fast, 11=MCDU fast), bits 29:0 the absolute
/// pending count (stock PushCduFifo packing :1401-1412).
#[derive(Clone, Copy)]
struct CduFifo {
    counts: [u32; CDU_FIFO_CAP],
    ptr: usize,
    size: usize,
    next_update: u32,
    interval_type: u8,
}

impl CduFifo {
    const NEW: Self = Self {
        counts: [0; CDU_FIFO_CAP],
        ptr: 0,
        size: 0,
        next_update: 0,
        interval_type: 0,
    };
}


///
/// 0ms              2.5ms             5ms              7.5ms             10ms
/// |                 |                 |                 |                 |
/// |                 |                 |                 |                 |
/// |--------|--------|--------|--------|--------|--------|--------|--------|
/// |                 |                 |                 |                 |
/// TIME5           TIME4
impl AgcTimers {
    pub fn new() -> Self {
        Self {
            // Internal Counters to keep state of what is going on
            // with the timers
            mct_total: 0,
            downlink: 0,
            // Stock `agc_engine_init.c:285-286` arms the one-shot at
            // init (`DownruptTimeValid = 1; DownruptTime = 0`), but every
            // stock co-run setup behind this repo's golden corpus (the
            // libyaAGC replicas and oracle traces pinned by issue #42)
            // boots with it clear. ragc therefore keeps the core default
            // unarmed and models the socket-coupled power-up hook
            // explicitly: `AgcTimers::power_on_boot_downrupt`, invoked by
            // the CLI binary at power-on (see main.rs).
            downrupt_valid: false,
            downrupt_time: 0,
            exec_window: false,
            pending_arm: false,
            cdu: [CduFifo::NEW; CDU_FIFOS],
            cdu_checker: 0,
            cdu_pending: [0; CDU_FIFOS],
            last_cdu_cycles: 0,
            last_call_edge: true,
            pending_edge: false,
            total_calls: 0,
            ch13_mirror: 0,
            radar_gate: 0,
            al_radar_done: false,
            trap31a: false,
            trap31b: false,
            trap32: false,
            trap_pending: 0,
            al_tick: false,
            standby: false,
            sby_pressed: false,
            sby_still: false,
            ch32_mirror: 0,
            al_sby_sample: false,
            al_sby_entry: false,
            nw_tripped: false,
            time6_enable: false,
            out_ev: Vec::new(),
            dsky_163: 0,
            restart_light: false,
            dsky_mcts: 0,
            dsky_flash: 0,
            dsky_ch11: 0,
            dsky_ch30: 0,
            t6_clear: false,

            // scaler
            scaler: 0,
            scaler_mcts: 0,
            scaler_ticks: 0,
            stall: 0,
            last_stall: 0,
            al_rl_mirror: false,
            al_tc_mirror: false,
            al_nw_mirror: false,
            gojam: false,
            al_tc_arm: false,
            al_tc_chk: false,
            al_rl_arm: false,
            al_rl_chk: false,
            al_nw_arm: false,
            al_nw_chk: false,
            al_warn_charge: false,
            al_warn_decay: false,
            warning_filter: 0,
            generated_warning: false,

            // Timer values
            timer1: 0,
            timer3: 0,
            timer4: 0,
            timer5: 0,
            timer6: 0,
        }
    }

    ///
    /// ## `set_downrupt_flags` Function
    ///
    /// Downlink-pair arming latch, mirroring yaAGC CpuWriteIO
    /// (agc_engine.c:665-676): every CH34 output write sets bit 0 of the
    /// `Downlink` latch, every CH35 write sets bit 1; when both latches
    /// are set, DOWNRUPT is NOT requested immediately (the direct
    /// `InterruptRequests[8] = 1` is commented out at :671). Instead the
    /// 20 ms one-shot fires `AGC_PER_SECOND/50` = 1706 MCT later
    /// (agc_engine.c:673 + agc_engine.h:207) and the latch resets.
    /// A re-arm before the one-shot expires simply pushes the deadline out.
    ///
    /// ### Parameters
    ///
    ///  - `flags` - The following flags are used:
    ///     - 0x1 signals DOWNRUPT1 (CH34) was written to
    ///     - 0x2 signals DOWNRUPT2 (CH35) was written to
    ///
    pub fn set_downrupt_flags(&mut self, flags: u8) {
        self.downlink |= flags;
        if self.downlink == 3 {
            self.downlink = 0;
            if self.exec_window {
                self.pending_arm = true;
            } else {
                self.downrupt_valid = true;
                self.downrupt_time = self.mct_total + DOWNRUPT_DELAY_MCT;
            }
        }
    }

    fn increment_scaler(&mut self, _unprog: &mut Deque<AgcUnprogSeq, 8>) -> u16 {
        let mut interrupt_mask = 0;

        self.scaler += 1;
        self.scaler_ticks += 1;

        // yaAGC alarm-monitor scaler phases (agc_engine.c:2006-2144),
        // evaluated on the 15-bit scaler-1 counter value AFTER the tick
        // increment (:2014 sc1++ then the phase checks):
        //   TC trap:   arm sc1&037==020, check sc1&037==000 (:2129-2144)
        //   Rupt lock: arm sc1&777==400, check ==300 (:2108-2125)
        //   Night wm:  arm (sc1&7777)==4000, check ==0 (:2022-2077);
        //              sc1 itself wraps to 0 at 040000 (:2015-2018).
        let sc = self.scaler & 0o37777;
        self.al_tick = true;
        // Radar cycle completion (agc_engine.c:2223-2234): nine gate
        // steps AND scaler-1 phase 0o36 on the same tick; resets the
        // gate counter, hardware-clears the ch13 activity bit, runs the
        // (null in NullAPI) RequestRadarData callback, and raises
        // RADARUPT. The ch13 clear is applied by the CPU's alarm pass
        // via take_radar_done() (bit lives in the io space, not here).
        if !self.standby && self.radar_gate == 9 && (sc & 0o37) == 0o36 {
            self.radar_gate = 0;
            self.al_radar_done = true;
            interrupt_mask |= 1 << consts::cpu::RUPT_RADAR;
        }
        if !self.standby {
            if sc & 0o37 == 0o20 {
                self.al_tc_arm = true;
                self.al_tc_mirror = true; // State->TCTrap/NoTC set (:2145-2146)
            } else if sc & 0o37 == 0o00 {
                self.al_tc_chk = true;
            }
            if sc & 0o777 == 0o400 {
                self.al_rl_arm = true;
                self.al_rl_mirror = true; // State->RuptLock/NoRupt set (:2111-2112)
            } else if sc & 0o777 == 0o300 {
                self.al_rl_chk = true;
            }
        }
        // Standby circuit: 04000 tick = standby entry/wake decision
        // (:2020-2055); 0000 tick = SBY/PRO sample (:2058-2063). The
        // Night-Watchman arm/check trips are the !Standby gates at
        // :2025/:2065 (checked by the CPU against its nightwatch latch).
        if sc & 0o7777 == 0o4000 {
            if sc <= 0o20000 || self.standby {
                error!("SBY-TICK sc1 {:05o} ch13 {:05o} sbyp {} sby_still {} stby {}", sc, self.ch13_mirror, self.sby_pressed, self.sby_still, self.standby);
            }
            if !self.standby {
                self.al_nw_arm = true;
            }
            if self.sby_pressed && ((self.ch13_mirror & 0o2000) != 0 || self.standby) {
                if !self.standby {
                    self.standby = true;
                    self.sby_still = true;
                    self.al_sby_entry = true;
                    // Direct ChannelOutput(163) with STBY + EL-OFF
                    // (agc_engine.c:2043-2044). EL_OFF persists in the
                    // 163 register: UpdateDSKY's recompute mask
                    // (:1692) never clears bit 01000.
                    self.dsky_163 |= 0o400 | 0o1000;
                    self.out_ev.push((0o163, self.dsky_163 & 0o77777));
                } else if !self.sby_still {
                    self.standby = false;
                    // Wake clears both bits and re-emits (:2052-2053).
                    self.dsky_163 &= !(0o400 | 0o1000);
                    self.out_ev.push((0o163, self.dsky_163 & 0o77777));
                }
            }
        } else if sc & 0o7777 == 0o0000 {
            self.al_sby_sample = true;
            if !self.standby {
                self.al_nw_chk = true;
            }
        }
        // Stock gate is `(0400 == (0777 & ch4))` for the charge arm,
        // decay otherwise, all inside the outer `(07 & ch4)==0` gate
        // (agc_engine.c:2084-2103). Charge period = 512 ticks = 160 ms.
        if sc & 0o7 == 0o000 {
            if sc & 0o777 == 0o400 {
                self.al_warn_charge = true;
            } else {
                self.al_warn_decay = true;
            }
        }
        // TIME1..TIME6 increments and the radar gate step all live
        // inside the !Standby monitor block (agc_engine.c:2107).
        interrupt_mask |= if self.standby {
            0
        } else { match self.scaler & 0o37 {
            // At every 5ms offset of timer1 and timer3, timer5 is incremented.
            // Because of this.
            // Main timer + 5ms (Timer5)
            0 => {
                debug!("SCALAR: TIMER5 Update");
                // The TIME5 increment bills one ExtraDelay cycle
                // (yaAGC agc_engine.c:2169-2171). That stall cycle IS the
                // register-increment cost ("incrementing a timer register
                // takes 1 machine cycle", agc_engine.c:2002-2003): no
                // unprogrammed PINC step may charge another cycle for it
                // (issue #43: the double-charge desynced boot phase by one
                // cycle per timer tick).
                self.stall += 1;
                // Synchronously with the TIME5 increment, radar activity
                // (ch13 bit 010) steps the radar gate counter one radar
                // gate (agc_engine.c:2175-2178).
                if self.ch13_mirror & 0o10 != 0 {
                    self.radar_gate = self.radar_gate.saturating_add(1);
                }
                self.handle_timer5()
            }
            // Main Timer + 7.5ms (Timer4)
            8 => {
                debug!("SCALAR: TIMER4 Update");
                // The TIME4 increment bills one ExtraDelay cycle
                // (yaAGC agc_engine.c:2177-2183); see the TIME5 note above
                // on why no PINC sequence is queued.
                self.stall += 1;
                self.handle_timer4()
            }
            // Main timer + 10ms (Timer1 / Timer3)
            16 => {
                debug!("SCALAR: TIMER1/3 Update");
                // TIME1 and TIME3 each bill one ExtraDelay cycle
                // (agc_engine.c:2158 + :2164); the TIME1->TIME2 carry
                // overflows bill one more (:2160-2162). The stalls are the
                // increment cost: no PINC sequences are queued.
                self.stall += 2;
                let mask = self.handle_timer1_timer3(_unprog);
                if self.timer1 & 0o37777 == 0 {
                    // TIME1 low word just wrapped through zero: the
                    // TIME2 carry bills one more ExtraDelay cycle
                    // (agc_engine.c:2160-2162).
                    self.stall += 1;
                }
                mask
            }

            // Represents the offset of 2.5ms
            _ => 0,
        } };

        // Handle the TIME6 case differently. Every two scalers increments a
        // TIME6 counter
        if self.time6_enable && !self.standby {
            // If the timer is enabled, start processing the increment or decrement
            // of the counter
            // TIME6 counts on odd scaler ticks while enabled
            // (yaAGC virtualagc agc_engine.c:2189:
            // `InputChannel[ChanSCALER1] & 01) == 01`, i.e. every 2nd
            // scaler tick, 0.3125 ms after TIME1/TIME3).
            if self.scaler % 2 == 0o1 {
                // For every two scaler counts, handle a TIME6 DINC instruction
                // to handle.
                // One ExtraDelay cycle is billed for the TIME6 group on
                // every tick it runs, zero-crossing included
                // (yaAGC agc_engine.c:2191, single ExtraDelay++ before
                // the CounterDINC test).
                self.stall += 1;
                if self.timer6 == 0o77777 || self.timer6 == 0o00000 {
                    // If we are hitting the case where we got to zero, disable
                    // the timer and send the interrupt mask.
                    self.time6_enable = false;
                    // Stock disables by CpuWriteIO(013, ch13&037777)
                    // (:2196) which also STORES the clear and emits a
                    // ch13 ChannelOutput event; the CPU applies it.
                    self.t6_clear = true;
                    interrupt_mask |= 1 << consts::cpu::RUPT_TIME6;
                } else {
                    // Otherwise, we do an ABS value decrement of TIME6
                    // register. Per the documentation. The yaAGC DINC cost
                    // is the ExtraDelay stall above (agc_engine.c:2191),
                    // not a separate unprogrammed step.
                    if self.timer6 & 0o40000 == 0o40000 {
                        self.timer6 += 1;
                    } else {
                        self.timer6 -= 1;
                    }
                }
            }
        };

        // yaAGC TriggeredAlarm -> GOJAM (:2240-2261): evaluated inside the
        // tick call against the alarm latches, AFTER the monitor phase
        // checks and timer increments, and it bills `ExtraDelay += 2`
        // (the GOJAM + TC 4000 sequences) before the tick call's :2321
        // self-drain. Z=04000 and the request clear run inside the CPU's
        // handle_alarm_monitors (which consumes `gojam`); the pump stops
        // serving the interrupted window on this flag because stock
        // overwrites Z and clears PendFlag/ExtraCode (:2267, :2300-2303).
        if self.al_sby_entry
            || (!self.standby
                && ((self.al_tc_chk && self.al_tc_mirror)
                    || (self.al_rl_chk && self.al_rl_mirror)
                    || (self.al_nw_chk && self.al_nw_mirror)))
        {
            self.stall += 2;
            self.gojam = true;
        }

        // Return the current interrupt mask value
        interrupt_mask
    }

    /// `adv.0`/`adv.1`: does the FIRST / LAST served cycle of this window
    /// reach yaAGC's `ServiceCduFifo` gate at :1997? Stock advances the
    /// CDU checker on every call that passes the ED (:1978) and PD
    /// (:1988) early-outs, but a multi-cycle instruction's MIDDLE calls
    /// are PendDelay drains that return BEFORE :1997 — no CDU check, no
    /// checker advance. Only the exec call and the AllDone call of a
    /// window check.
    pub fn pump_mcts(
        &mut self,
        mcts: u16,
        unprog: &mut Deque<AgcUnprogSeq, 8>,
        adv: (bool, bool),
    ) -> u16 {
        self.last_stall = 0;
        let mut rupt = 0;
        debug!("SCALARcounter: {:?}", self.scaler_mcts);

        // Advance the timer hardware until `mcts` instruction cycles have
        // been served. Real machine cycles also include ExtraDelay stall
        // cycles billed by scaler ticks: during those, ScalerCounter and
        // the DOWNRUPT deadline advance but the CPU does not retire work
        // (yaAGC agc_engine.c:1933 ScalerCounter += SCALER_DIVIDER runs
        // EVERY engine call; the `if (State->ExtraDelay) { ExtraDelay--;
        // return }` early-out at :1964-1967 sits BEFORE the scaler
        // while-block at :2006, so stall cycles accumulate hardware time
        // without processing ticks or instructions).
        let mut served = 0;
        // `retry_edge`: an EDGE call deferred by the CDU serve return
        // (:2001) or the tick's ExtraDelay return (:2321, which sits
        // INSIDE the tick while-body, closed at :2328) is re-executed by
        // stock on the next non-drain call: that call again reaches SBY
        // (:2004) -> CDU (:1997) -> tick block (:2020) before the
        // deferred setup/AllDone dispatch (:2565). Without the sticky
        // flag rag treated the retry as a PendDelay drain, skipping a
        // due tick or CDU serve that stock processes BEFORE the deferred
        // retire -- the issue #61 wall's non-accumulating +/-1 call
        // jitter.
        let mut retry_edge = self.pending_edge;
        // The pre-pump setup-call window: one nominal MCT whose first
        // real call IS the instruction's setup call (adv (true,true)).
        // Only this window shape gets the GOJAM retry reallocation.
        let setup_win = mcts == 1 && adv.0 && adv.1;
        while served < mcts {
            rupt |= self.pump_real_cycle(unprog);
            self.total_calls += 1;
            if self.stall > 0 {
                // This real cycle was consumed by the ED/PD early-outs
                // (stock :1978/:1988).
                self.stall -= 1;
                self.last_stall += 1;
                self.last_call_edge = false;
                continue;
            }
            // Stock per-call order: ED (:1978) -> PD (:1988) -> SBY
            // (:1990) -> CDU (:1997) -> scaler/tick block (:2006). A
            // window's MIDDLE served cycles are PendDelay drain calls:
            // they return at :1988 and do NOT run the SBY check, the CDU
            // check, or the tick block. Ticks whose accumulation
            // completed during a drain defer to the next exec/AllDone
            // call (the catch-up `while` there stays faithful).
            let sidx = served + 1;
            let edge = retry_edge || (sidx == 1 && adv.0) || (sidx == mcts && adv.1);
            if edge {
                // SBY/PRO release check (stock :1990-1993 sits after the
                // ED/PD early-outs and before the CDU gate and scaler
                // while-loop).
                self.sby_release_check();
                if self.cdu_service() {
                    // Stock :1997-2002: servicing a queued CDU pulse consumes
                    // this real cycle before any instruction work (and before
                    // the scaler-tick block that follows it in the engine call).
                    // The dispatch/pend was deferred: the next pass-through
                    // call re-executes as this same edge.
                    self.last_cdu_cycles += 1;
                    retry_edge = true;
                    self.pending_edge = true;
                    self.last_call_edge = true;
                    continue;
                }
                // Stock's tick loop (:2020-2328) is self-limiting per
                // call: the `if (ExtraDelay) { ExtraDelay--; return (0); }`
                // check at :2321-2327 sits INSIDE the while body, so one
                // call processes at most ONE billed tick and then returns
                // (stock's own comment at :2019: "This can only iterate
                // once"). A tick that bills nothing (scaler phase with no
                // TIME work) continues the loop to the next due tick or
                // falls through to this call's dispatch/retire.
                let mut deferred = false;
                while self.scaler_mcts >= 80 {
                    self.scaler_mcts -= 80;
                    rupt |= self.increment_scaler(unprog);
                    if self.stall > 0 {
                        // The tick cycle itself retires no instruction:
                        // the handler billed ExtraDelay (:2158-2191) and
                        // this same call consumes one unit at :2325 and
                        // returns. Remaining units drain on following
                        // cycles via the ED early-out above; the deferred
                        // dispatch retries as this same edge (issue #43:
                        // retiring on the tick cycle advanced ragc's
                        // instruction phase 1-2 cycles past yaAGC around
                        // every timer tick; the GOJAM units (:2261) stay
                        // pending in `stall` for the GOJ step to drain,
                        // per the l131/sw119 goldens).
                        self.stall -= 1;
                        self.last_stall += 1;
                        deferred = true;
                        break;
                    }
                }
                if deferred {
                    retry_edge = true;
                    self.pending_edge = true;
                    // The deferring call WAS an edge call (it reached
                    // the tick block at :2020 before returning at :2321).
                    self.last_call_edge = true;
                    // GOJAM fires INSIDE the setup call's tick block:
                    // stock overwrites the Z register itself with the
                    // restart vector (agc_engine.c:2267 `c(RegZ) = 04000`)
                    // on that same call. The killed instruction's deferred
                    // retry NEVER happens -- after the two GOJAM
                    // ExtraDelay units (:2261) drain at the :1978
                    // early-out, the next real call fetches Z = 04000 and
                    // is the restart vector's first (setup) call (stock
                    // c055 @3414 tick/GOJAM, @3415/@3416 RET-ED drains,
                    // @3417 TIM PC=04000 retiring i=0). Serving the retry
                    // here instead retires the dead dispatch and makes the
                    // vector's step open one real call late -- the
                    // permanent +1 call-phase slip behind issue #61's
                    // 06223/06224 wall. Only the setup-call window (rag's
                    // pre-pump: mcts 1, adv (true,true)) has that shape;
                    // a GOJAM during an exec/unprogrammed window keeps
                    // the golden-verified in-window behaviour.
                    if setup_win && self.gojam {
                        // This one pump call IS stock's GOJAM tick call;
                        // its :2325 drain unit is inside the call, not an
                        // extra one. The two remaining stall units are
                        // billed by the GOJ step's drain_pending.
                        self.last_stall = 0;
                        break;
                    }
                    continue;
                }
            }
            retry_edge = false;
            self.pending_edge = false;
            self.last_call_edge = edge;
            served += 1;
        }

        // Return the interrupt mask to the CPU so it knows what to do next.
        // Majority of the time, it should continue on, but every so often,
        // an interrupt is signaled.
        rupt
    }

    /// Real cycles billed as ExtraDelay stalls during the most recent
    /// `pump_mcts` call. The CPU must add them to its total machine-cycle
    /// ledger (Night Watchman, DOWNRUPT deadline and uptime all count
    /// real cycles, agc_engine.c:1906 CycleCounter++ runs on every call).
    /// Outstanding ExtraDelay units still to drain on real cycles.
    pub fn stall_pending(&self) -> bool {
        self.stall > 0
    }

    /// See the `last_call_edge` field doc: did the last accumulated    /// call served by any pump run the engine-call preamble through the
    /// tick block (edge)? Governs the phasing prescan.
    pub fn last_call_edge(&self) -> bool {
        self.last_call_edge
    }

    pub fn take_stall(&mut self) -> u16 {
        core::mem::take(&mut self.last_stall)
    }

    /// Consume the sticky GOJAM trip raised by the scaler block
    /// (agc_engine.c:2240). The CPU replays the handler state changes
    /// (handle_goj) and queues the restart step on seeing this.
    pub fn take_gojam(&mut self) -> bool {
        core::mem::take(&mut self.gojam)
    }

    /// Mirror the CPU-side alarm latches into the scaler-block
    /// evaluation (State->RuptLock||NoRupt, State->TCTrap||NoTC,
    /// State->NightWatchman). Called before every pump; the latches
    /// only change at retires and monitor arms, and the arms are
    /// mirrored directly inside increment_scaler.
    pub fn set_alarm_latches(&mut self, rl: bool, tc: bool, nw: bool) {
        self.al_rl_mirror = rl;
        self.al_tc_mirror = tc;
        self.al_nw_mirror = nw;
    }

    /// Drain every pending ExtraDelay unit as its own real call (the
    /// :1964-1967 early-out: DOWNRUPT deadline + scaler accumulation
    /// only — no CDU gate, no tick block). Used by the GOJ step for the
    /// two GOJAM units (:2261). Returns (calls consumed, request bits).
    pub fn drain_pending(&mut self, unprog: &mut Deque<AgcUnprogSeq, 8>) -> (u16, u16) {
        let mut n = 0u16;
        let mut rupt = 0u16;
        while self.stall > 0 {
            rupt |= self.pump_real_cycle(unprog);
            self.total_calls += 1;
            self.stall -= 1;
            n += 1;
        }
        // Every drained call returned at the :1978 early-out: no tick
        // block ran on the last one.
        self.last_call_edge = false;
        (n, rupt)
    }

    /// Consume the alarm-monitor scaler-phase hits recorded since the last
    /// call. Return order: (tc_arm, tc_chk, rl_arm, rl_chk, nw_arm, nw_chk).
    pub fn take_alarm_phases(&mut self) -> (bool, bool, bool, bool, bool, bool, bool, bool) {
        (
            core::mem::take(&mut self.al_tc_arm),
            core::mem::take(&mut self.al_tc_chk),
            core::mem::take(&mut self.al_rl_arm),
            core::mem::take(&mut self.al_rl_chk),
            core::mem::take(&mut self.al_nw_arm),
            core::mem::take(&mut self.al_nw_chk),
            core::mem::take(&mut self.al_warn_charge),
            core::mem::take(&mut self.al_warn_decay),
        )
    }

    /// Open the software-write window of one instruction step: a
    /// downlink-pair arming observed inside it stamps `DownruptTime` at
    /// the END of the instruction's real-cycle window, not its start.
    /// yaAGC runs `CycleCounter++` (agc_engine.c:1906) once per engine
    /// call BEFORE the switch dispatches the instruction (dispatch lives
    /// at :2590+, after the PendFlag drain at :1964), so a software
    /// `WOR 34/35` executes on the window's LAST call and the arming
    /// CycleCounter already includes the whole window plus any billed
    /// stalls. Arming at mct_total (window start) latched a scripted
    /// DOWNRUPT two cycles early (batch 89, LUMINARY131 golden
    /// sw116_l131_scripted_yaagc_200k.txt @retire 3019).
    pub fn begin_exec_window(&mut self) {
        self.exec_window = true;
    }

    /// Close the instruction window and commit any deferred arming at
    /// the fully-charged `mct_total` (window + stalls, stock parity).
    pub fn end_exec_window(&mut self) {
        self.exec_window = false;
        if core::mem::take(&mut self.pending_arm) {
            self.downrupt_valid = true;
            self.downrupt_time = self.mct_total + DOWNRUPT_DELAY_MCT;
        }
        let pend = core::mem::take(&mut self.trap_pending);
        if pend & 1 != 0 {
            self.trap31a = true;
        }
        if pend & 2 != 0 {
            self.trap31b = true;
        }
        if pend & 4 != 0 {
            self.trap32 = true;
        }
    }

    /// HANDRUPT trap arming, mirroring CpuWriteIO ch13 (agc_engine.c:
    /// 603-613): bits 004000/010000/020000 of the written value latch
    /// Trap31A/Trap31B/Trap32 (the bits themselves are masked out of the
    /// stored channel value by the io layer, :614-617 — they cannot be
    /// read back). Arms made inside an instruction window defer to
    /// `end_exec_window` (tick block precedes dispatch, :2006 vs :2590).
    pub fn arm_traps(&mut self, value: u16) {
        let bits = (((value & 0o04000) != 0) as u8)
            | ((((value & 0o10000) != 0) as u8) << 1)
            | ((((value & 0o20000) != 0) as u8) << 2);
        if self.exec_window {
            self.trap_pending |= bits;
        } else {
            if bits & 1 != 0 {
                self.trap31a = true;
            }
            if bits & 2 != 0 {
                self.trap31b = true;
            }
            if bits & 4 != 0 {
                self.trap32 = true;
            }
        }
    }

    /// GOJAM disables all HANDRUPT traps (agc_engine.c:2268-2272,
    /// "HANDRUPT traps are all disabled"). Pending arms die with them.
    pub fn clear_traps(&mut self) {
        self.trap31a = false;
        self.trap31b = false;
        self.trap32 = false;
        self.trap_pending = 0;
    }

    /// Consume the "a scaler tick happened" flag (HANDRUPT edge checks
    /// run once per tick, agc_engine.c:2202-2216).
    pub fn take_tick(&mut self) -> bool {
        core::mem::take(&mut self.al_tick)
    }

    /// HANDRUPT edge check (agc_engine.c:2202-2216), once per scaler
    /// tick: each armed trap whose channel bits are NOT all-1s
    /// self-disarms; any such trap raises InterruptRequests[10].
    /// Returns true if any trap fired (caller raises RUPT_HANDRUPT).
    pub fn check_handrupt(&mut self, ch31: u16, ch32: u16) -> bool {
        let mut fired = false;
        if self.trap31a && (ch31 & 0o0077) != 0o0077 {
            self.trap31a = false;
            fired = true;
        }
        if self.trap31b && (ch31 & 0o7700) != 0o7700 {
            self.trap31b = false;
            fired = true;
        }
        if self.trap32 && (ch32 & 0o1777) != 0o1777 {
            self.trap32 = false;
            fired = true;
        }
        fired
    }

    /// ch32 SBY/PRO release check, one call per real non-stall cycle:
    /// any cycle with ch32 bit 15 SET clears both SbyPressed and
    /// SbyStillPressed (agc_engine.c:1990-1993).
    fn sby_release_check(&mut self) {
        if self.ch32_mirror & 0o20000 != 0 {
            self.sby_pressed = false;
            self.sby_still = false;
        }
    }

    /// Standby state (agc_t Standby). True freezes instruction
    /// execution at the engine-call level (agc_engine.c:2318-2320).
    pub fn is_standby(&self) -> bool {
        self.standby
    }

    /// Keep the timer's ch32 mirror in sync with the io-space register
    /// (SBY/PRO discrete bit 15 sampled at :1990 and :2061).
    pub fn set_ch32_mirror(&mut self, v: u16) {
        self.ch32_mirror = v;
    }

    /// Consume standby machine events since the last call:
    /// (sby_sample tick seen, standby entered this window).
    pub fn take_standby(&mut self) -> (bool, bool) {
        (
            core::mem::take(&mut self.al_sby_sample),
            core::mem::take(&mut self.al_sby_entry),
        )
    }

    /// Latch SbyPressed at an sc1&7777==0 tick with ch32 bit 15 clear
    /// (agc_engine.c:2058-2062, sampled by the CPU which owns io state).
    pub fn set_sby_pressed(&mut self) {
        self.sby_pressed = true;
    }

    pub fn set_nw_tripped(&mut self, v: bool) {
        self.nw_tripped = v;
    }

    pub fn get_nw_tripped(&self) -> bool {
        self.nw_tripped
    }

    /// GOJAM's direct `InputChannel[013] = 0` (:2273) does not run
    /// CpuWriteIO, so the TIME6 enable is NOT cleared by a restart in
    /// stock (only the T6RUPT zero-crossing clears it, :2196).
    pub fn gojam_ch13(&mut self) {
        self.time6_enable = (self.ch13_mirror & 0o40000) != 0;
    }

    /// Keep the timer's ch13 mirror in sync with the io-space register
    /// (radar gate sampling reads InputChannel[013] at :2177, completion
    /// writes :2232).
    pub fn set_ch13_mirror(&mut self, v: u16) {
        self.ch13_mirror = v;
    }

    /// One-shot radar-cycle completion event; clears the latched flag.
    pub fn take_radar_done(&mut self) -> bool {
        core::mem::take(&mut self.al_radar_done)
    }

    /// GOJAM cancels a pending DOWNRUPT one-shot (agc_engine.c:2282:
    /// `State->DownruptTimeValid = 0` inside the TriggeredAlarm block).
    pub fn clear_downrupt_one_shot(&mut self) {
        self.downrupt_valid = false;
        // GOJAM's CpuWriteIO(034/035, 0) (:2279-2280) re-sets both
        // downlink latches; the pair completion arms one more one-shot
        // at window end (end_exec_window), which stock's direct
        // `DownruptTimeValid = 0` (:2282) must also cancel.
        self.pending_arm = false;
    }

    /// Socket-coupled power-up hook (stock yaAGC binary only): arm the
    /// DOWNRUPT one-shot at deadline zero, exactly as
    /// `agc_engine_init.c:285-286` (`DownruptTimeValid = 1;
    /// DownruptTime = 0`) does — the engine's per-cycle check
    /// (agc_engine.c:1894-1898) then raises one DOWNRUPT request on the
    /// first cycle, which pulls the ROM out of FRESHSTART's masked-int
    /// park so the DSKY/downlink path goes live. The core default is
    /// unarmed (issue #42 goldens boot through libyaAGC replicas that
    /// clear the one-shot); the CLI enables this at power-on.
    pub fn power_on_boot_downrupt(&mut self) {
        self.downrupt_valid = true;
        self.downrupt_time = 0;
    }

    /// One real machine-cycle of the timer hardware: DOWNRUPT deadline
    /// check + ScalerCounter accumulation (both run on every engine call,
    /// stall or not — agc_engine.c:1894-1898, :1933).
    fn pump_real_cycle(&mut self, _unprog: &mut Deque<AgcUnprogSeq, 8>) -> u16 {
        let mut rupt = 0;

        // DOWNRUPT one-shot, yaAGC agc_engine.c:1894-1898: the request
        // flip-flop is raised ONLY when a CH34+CH35 downlink pair armed the
        // 20 ms deadline (:665-676); an un-armed engine can never request
        // DOWNRUPT. The old "fire every 1706 MCT unconditionally"
        // approximator was a periodic phantom (issue #43).
        //
        // Cycle-phase parity (batch 89, LUMINARY131 scripted DOWNRUPT):
        // the stock check runs BEFORE `CycleCounter++` (:1894 before :1906),
        // i.e. on the entry of the call whose index equals the number of
        // fully-consumed cycles. The latch therefore lands ON real cycle
        // index `downrupt_time`, not one earlier. Checking after the
        // increment latched a cycle early: a deadline landing on the
        // second cycle of a 2 MCT instruction is blocked there by
        // PendFlag (agc_engine.c:2489) so the instruction retires and the
        // NEXT one is replaced; a cycle-early latch mis-attributed the
        // event to the instruction's setup cycle and replaced the wrong
        // instruction (ragc replaced `AD`@06075 where stock retired it and
        // replaced `CS`@06076, golden sw116_l131_scripted_yaagc_200k.txt).
        if self.downrupt_valid && self.mct_total >= self.downrupt_time {
            self.downrupt_valid = false;
            rupt |= self.handle_downrupt();
        }
        self.mct_total += 1;

        // SCALER_DIVIDER=3 per cycle, one tick per SCALER_OVERFLOW=80
        // accumulated units (yaAGC agc_engine.c:1850-1851, :1933).
        self.scaler_mcts += 3;

        // sw-120: the cycle preamble's DSKY half. RestartLight is set
        // on the first cycle (agc_engine.c:1901-1903, `CycleCounter
        // == 0`); DskyTimer += SCALER_DIVIDER at :1934; UpdateDSKY at
        // :1947 runs later in the same cycle than this call's DOWNRUPT
        // check but earlier than increment_scaler's monitor block.
        if self.mct_total == 1 {
            self.restart_light = true;
        }
        self.dsky_mcts = self.dsky_mcts.wrapping_add(3);
        self.update_dsky();

        rupt
    }

    /// Serve EXACTLY `cycles` real machine cycles of hardware, no
    /// instruction-serving semantics at all: used by the CPU for the
    /// replaced-instruction window, where yaAGC still burns the elapsed
    /// cycles (ScalerCounter accumulation at :1933 and the DOWNRUPT check
    /// at :1894 run on every engine call, stall or slot cycle alike).
    /// Stalls generated inside the window consume following iterations of
    /// the same window (tick cycle returns at :2307, remainder drains at
    /// :1964); a remainder outliving the window stays pending and drains
    /// through the next pump, exactly like the hardware ED countdown.
    pub fn pump_cycles(&mut self, cycles: u16, unprog: &mut Deque<AgcUnprogSeq, 8>) -> u16 {
        self.last_stall = 0;
        let mut rupt = 0;
        for _ in 0..cycles {
            rupt |= self.pump_real_cycle(unprog);
            self.total_calls += 1;
            if self.stall > 0 {
                self.stall -= 1;
                self.last_stall += 1;
                self.last_call_edge = false;
                continue;
            }
            // Stock :1997-2002: every call that gets past the ED/PD
            // early-outs services the CDU FIFO round-robin — the prescan's
            // lead cycle included. Stock order: SBY (:1990) precedes the
            // CDU gate (:1997). Skipping this here let the checker drift
            // against the hardware cadence and shifted serve cycles into
            // the wrong instruction windows.
            self.sby_release_check();
            if self.cdu_service() {
                self.last_cdu_cycles += 1;
                continue;
            }
            // Single billed tick per call, exactly as in pump_mcts: the
            // stock :2321-2327 ExtraDelay return sits INSIDE the tick
            // while-body (:2020-:2328), so a call that processes a tick
            // which bills leaves any further due tick to the next call.
            // Every iteration here is already a full engine call, so the
            // deferral needs no retry flag -- the next iteration re-runs
            // SBY/CDU/tick before "dispatch", like stock's retry call.
            while self.scaler_mcts >= 80 {
                self.scaler_mcts -= 80;
                rupt |= self.increment_scaler(unprog);
                if self.stall > 0 {
                    self.stall -= 1;
                    self.last_stall += 1;
                    break;
                }
            }
            // This iteration was a full engine call (passed ED/PD,
            // reached SBY/CDU/tick): a tick at this accumulator level
            // has now been processed.
            self.last_call_edge = true;
        }
        rupt
    }

    /// True if pumping `mcts` more machine cycles would raise any timer
    /// RUPT request bit (scaler tick or armed DOWNRUPT one-shot). Used by
    /// the CPU to decide whether a timer event lands strictly BEFORE the
    /// executing cycle of a multi-MCT instruction, in which case yaAGC
    /// replaces that instruction rather than letting it retire
    /// (agc_engine.c:2006-2199 runs the scaler block before the execute
    /// section of every cycle; the interrupt check then supersedes the
    /// pending instruction — see the Retread50 @238 TIME3-wrap case in
    /// tests/sw109_timer_rupt_semantics.rs).
    pub fn event_due_within(&self, mcts: u16) -> bool {
        let mut sim = self.clone();
        let mut unprog: Deque<AgcUnprogSeq, 8> = Deque::new();
        // Serve the same `mcts` instruction cycles through the identical
        // stall-aware loop: any scaler tick or armed DOWNRUPT landing in
        // that real-time window raises a request bit. ExtraDelay stalls
        // billed mid-window extend the window's real time exactly as the
        // hardware does; ticks accumulated during stalls burst-process
        // before the instruction's final executing cycle, i.e. before the
        // interrupt check (agc_engine.c:2006 vs :2490 ordering).
        sim.pump_cycles(mcts, &mut unprog) != 0
    }

    /// Stock `CounterPINC` (agc_engine.c:1188-1215, Savage & Drake
    /// E-2052 1.4.8 one's-complement increment): the overflow latch trips
    /// at +037777 BEFORE the increment (register goes to +0, event
    /// raised); a register already past +037777 (a negative operand from
    /// `TS TIME4`-style seeding) counts up through 077777 and skips the
    /// -0/+0 seam (`-0 to +1 transition`, :1208-1209). On the positive
    /// counting path this is identical to the old `== 0o40000` equality
    /// check (both fire on the increment leaving 037777 and store 0).
    pub(crate) fn counter_pinc(v: u16) -> (u16, bool) {
        if v == 0o37777 {
            return (0, true);
        }
        let mut i = (v + 1) & 0o77777;
        if i == 0 {
            i = 1;
        }
        (i, false)
    }

    /// Stock `CounterMINC` (agc_engine.c:1220-1246): one's-complement
    /// decrement; overflow latch trips at 040000 (register goes to -0),
    /// and the +0 to -1 transition skips the +0/-0 seam (-1 = 077776).
    pub(crate) fn counter_minc(v: u16) -> (u16, bool) {
        if v == 0o40000 {
            return (0o77777, true);
        }
        let mut i = (v.wrapping_sub(1)) & 0o77777;
        if i == 0o77777 {
            i = 0o77776;
        }
        (i, false)
    }

    // ---------------------------------------------------------------------
    // CDU pulse FIFO (stock agc_engine.c :1413-1565)
    // ---------------------------------------------------------------------

    /// Stock `PushCduFifo` (:1413-1482): merge the pulse into the last
    /// FIFO entry when direction/rate match, else append; drop silently
    /// when full (:1465-1469). Only an empty-to-one push arms
    /// `next_update` (from then on the cadence is driven by
    /// `cdu_service`, whose 213/213/214 or 13/13/14 pattern keeps exactly
    /// 400/6400 pps on the 1024000/12 MCT clock).
    pub(crate) fn cdu_push(&mut self, axis: usize, inc_type: u8) {
        let (interval, base): (u32, u32) = match inc_type {
            1 => (213, 0),             // PCDU slow
            3 => (213, 1 << 30),       // MCDU slow
            0o21 => (13, 1 << 31),     // PCDU fast
            0o23 => (13, 3 << 30),     // MCDU fast
            _ => return,
        };
        let f = &mut self.cdu[axis];
        if f.size == 0 {
            f.ptr = 0;
            f.size = 1;
            f.counts[0] = base + 1;
            f.next_update = self.mct_total.wrapping_add(interval);
            f.interval_type = 1;
            return;
        }
        let mut next = f.ptr + f.size - 1;
        if next >= CDU_FIFO_CAP {
            next -= CDU_FIFO_CAP;
        }
        if f.counts[next] & 0xC000_0000 != base {
            if f.size >= CDU_FIFO_CAP {
                return;
            }
            f.size += 1;
            next += 1;
            if next >= CDU_FIFO_CAP {
                next -= CDU_FIFO_CAP;
            }
            f.counts[next] = base + 1;
            return;
        }
        f.counts[next] += 1;
    }

    /// Stock `ServiceCduFifo` (:1489-1565): check one axis per real cycle
    /// (round-robin `cdu_checker`, advanced unconditionally) and emit one
    /// pulse when its FIFO entry is due. Returns true when a pulse was
    /// emitted (the caller treats it as a consumed real cycle).
    fn cdu_service(&mut self) -> bool {
        let ax = self.cdu_checker;
        let mut ret = false;
        {
            let f = &mut self.cdu[ax];
            if f.size > 0 && self.mct_total.wrapping_sub(f.next_update) < 0x8000_0000 {
                // mct_total >= next_update, wrap-safe.
                let count = f.counts[f.ptr];
                let high_rate = count & (1 << 31) != 0;
                let down = count & (1 << 30) != 0;
                // The counter cell edit itself: two's-complement ±1
                // (stock CounterPCDU :1249-1261 / CounterMCDU :1263-1276),
                // applied to the cell at the retire boundary.
                self.cdu_pending[ax] = self.cdu_pending[ax].wrapping_add(if down { -1 } else { 1 });
                let low = (count & 0x3FFF_FFFF) - 1;
                if low != 0 {
                    f.counts[f.ptr] = (count & 0xC000_0000) | low;
                } else {
                    f.size -= 1;
                    f.ptr += 1;
                    if f.ptr >= CDU_FIFO_CAP {
                        f.ptr = 0;
                    }
                }
                if f.next_update == 0 {
                    f.next_update = self.mct_total;
                }
                if f.interval_type < 2 {
                    f.next_update += if high_rate { 13 } else { 213 };
                    f.interval_type += 1;
                } else {
                    f.next_update += if high_rate { 14 } else { 214 };
                    f.interval_type = 0;
                }
                ret = true;
            }
        }
        self.cdu_checker += 1;
        if self.cdu_checker >= CDU_FIFOS {
            self.cdu_checker = 0;
        }
        ret
    }

    /// Consume the per-axis pulse counts drained since the last call, to
    /// be applied to erasable cells 0o32-0o34 by the CPU.
    pub(crate) fn take_cdu_pending(&mut self) -> [i16; CDU_FIFOS] {
        core::mem::take(&mut self.cdu_pending)
    }

    /// Signed count of pulses still queued in each axis FIFO (stock
    /// entry layout: bit31 fast, bit30 down, bits 29..0 count —
    /// agc_engine.c:1489-1565). Lets a peripheral ledger distinguish
    /// its own queued pulses from external writes to cells 0o32-0o34.
    pub(crate) fn cdu_inflight(&self) -> [i16; CDU_FIFOS] {
        let mut out = [0i16; CDU_FIFOS];
        for (a, f) in self.cdu.iter().enumerate() {
            let mut s: i32 = 0;
            for k in 0..f.size {
                let mut j = f.ptr + k;
                if j >= CDU_FIFO_CAP {
                    j -= CDU_FIFO_CAP;
                }
                let c = f.counts[j];
                let n = (c & 0x3FFF_FFFF) as i32;
                s += if c & (1 << 30) != 0 { -n } else { n };
            }
            out[a] = s as i16;
        }
        out
    }

    /// Consume the count of real cycles consumed by CDU service during
    /// the most recent `pump_mcts` call (stock charges one engine call —
    /// i.e. one real MCT — per serviced pulse, agc_engine.c:1997-2002).
    pub(crate) fn take_cdu_cycles(&mut self) -> u16 {
        core::mem::take(&mut self.last_cdu_cycles)
    }

    pub fn handle_timer4(&mut self) -> u16 {
        let (v, ovf) = Self::counter_pinc(self.timer4);
        self.timer4 = v;
        if ovf {
            return 1 << consts::cpu::RUPT_TIME4;
        }

        0
    }

    pub fn handle_timer5(&mut self) -> u16 {
        let (v, ovf) = Self::counter_pinc(self.timer5);
        self.timer5 = v;
        if ovf {
            return 1 << consts::cpu::RUPT_TIME5;
        }

        0
    }

    ///
    /// # Description
    ///
    /// Setter function to either enable or disable TIME6 within the TIMER
    /// peripherial module.
    ///
    /// # Arguments
    ///
    ///  - `val` - bool - Boolean to either enable (true) or disable (false)
    ///           TIME6 hardware. This will be used for an IO register later
    ///           on.
    ///
    pub fn set_time6_enable(&mut self, val: bool) {
        self.time6_enable = val;
    }

    /// Consume the one-shot "TIME6 zero-crossing disabled itself" flag
    /// (agc_engine.c:2196): the CPU replays the stock
    /// CpuWriteIO(013, ch13 & 037777) so the ch13 store and the
    /// ChannelOutput event match stock.
    pub fn take_t6_clear(&mut self) -> bool {
        core::mem::take(&mut self.t6_clear)
    }

    /// RESTART-lamp flip-flop (agc_engine.c RestartLight). Raised by an
    /// alarm GOJAM (:2296), cleared by any CpuWriteIO to ch11 with bit
    /// 01000 (:651-656) or WriteIO of 022 (RSET) to ch15/16 (:587-591).
    pub fn set_restart_light(&mut self, v: bool) {
        self.restart_light = v;
    }

    /// The composed DSKY lamp register (stock DskyChannel163). An
    /// OUTPUT: stock ReadIO(163) is the raw InputChannel word, the lamp
    /// register only ever leaves the engine as ChannelOutput(0163).
    pub fn dsky_163(&self) -> u16 {
        self.dsky_163
    }

    /// Snapshot the input channels UpdateDSKY samples (agc_engine.c
    /// :1707-1716). Inputs only ever change at instruction-retire or
    /// harness-inject boundaries, so a per-window snapshot is exact for
    /// every MCT inside the window.
    pub fn set_dsky_inputs(&mut self, ch11: u16, ch30: u16) {
        self.dsky_ch11 = ch11;
        self.dsky_ch30 = ch30;
    }

    /// Port of stock UpdateDSKY (agc_engine.c:1689-1748). Recomposes
    /// the channel-163 lamp register from the lamp sources, runs the
    /// flash timer, and emits ChannelOutput(0163, v) on any change
    /// (:1746-1747). ch13 comes from the live mirror; ch11/ch30 from
    /// set_dsky_inputs.
    fn update_dsky(&mut self) {
        let last = self.dsky_163;
        // Clear every recomputed lamp, keep EL_OFF bit 01000 (:1692).
        self.dsky_163 &= !0o000751;
        if self.ch13_mirror & 0o1000 != 0 {
            // Light test: RESTART + STBY (:1694-1696).
            self.dsky_163 |= 0o200 | 0o400;
        }
        if self.standby {
            self.dsky_163 |= 0o400;
        }
        if self.restart_light {
            self.dsky_163 |= 0o200;
        }
        if (self.dsky_ch11 & 0o10) != 0 || (self.dsky_ch30 & 0o40000) != 0 {
            self.dsky_163 |= 0o10; // TEMP
        }
        if self.dsky_ch11 & 0o20 != 0 {
            self.dsky_163 |= 0o20; // KEY REL
        }
        if self.dsky_ch11 & 0o100 != 0 {
            self.dsky_163 |= 0o100; // OPER ERR
        }
        if self.warning_filter > 20000 {
            self.dsky_163 |= 0o1; // AGC WARNING
            // ch33 bit 13 pin is owned by mem.warning_tick (:1722).
        }
        while self.dsky_mcts >= 81920 {
            self.dsky_mcts -= 81920;
            self.dsky_flash = (self.dsky_flash + 1) % 4;
        }
        if !self.standby && self.dsky_flash == 0 {
            // 75%-duty flash: on phase 0 the flashable lamps are dark
            // (:1734-1744). DSKY_VN_FLASH bit SET means "suppress lit".
            if self.dsky_ch11 & 0o40 != 0 {
                self.dsky_163 |= 0o40;
            }
            self.dsky_163 &= !0o20; // KEY REL dark
            self.dsky_163 &= !0o100; // OPER ERR dark
        }
        if self.dsky_163 != last {
            self.out_ev.push((0o163, self.dsky_163 & 0o77777));
        }
    }

    ///
    /// # Description
    ///
    /// Setter function to either enable or disable TIME6 within the TIMER
    /// peripherial module.
    ///
    /// # Return Code
    ///
    ///  - bool - Boolean to either enable (true) or disable (false)
    ///           TIME6 hardware.
    ///
    pub fn get_time6_enable(&self) -> bool {
        return self.time6_enable;
    }

    /// The DOWNRUPT request bit raised by the armed one-shot in
    /// `pump_mct1` (yaAGC `InterruptRequests[8]`, agc_engine.c:1896).
    pub fn handle_downrupt(&mut self) -> u16 {
        return 1 << consts::cpu::RUPT_DOWNRUPT;
    }

    /// Read-only hardware-register snapshot (timer3/4/5 words, DOWNRUPT
    /// one-shot valid/deadline, real-cycle counter) for long-run invariant
    /// tests and stall diagnosis; mirrors what a stock `printf PCB` probe
    /// reports (agc_engine.c:1910-1916).
    pub fn debug_snapshot(&self) -> (u16, u16, u16, bool, u32, u32) {
        (
            self.timer3,
            self.timer4,
            self.timer5,
            self.downrupt_valid,
            self.downrupt_time,
            self.mct_total,
        )
    }

    pub fn handle_timer1_timer3(&mut self, unprog: &mut Deque<AgcUnprogSeq, 8>) -> u16 {
        self.timer1 += 1;
        // TIME1 wrap-time TIME2 carry: yaAGC bills it as one ExtraDelay
        // cycle (agc_engine.c:2160-2162), charged by the caller's stall
        // ledger; no unprogrammed PINC is queued for it.
        let _ = &unprog;

        let (t3, ovf) = Self::counter_pinc(self.timer3);
        self.timer3 = t3;
        debug!("New TIMER3: {:o}", self.timer3);
        if ovf {
            debug!("New TIMER3 interrupt!");
            return 1 << consts::cpu::RUPT_TIME3;
        }

        0
    }

    /// Seed the packed 28-bit TIME1/TIME2 counter directly (TIME2 is the top
    /// 14 bits, TIME1 the bottom 15). Needed by differential harnesses that
    /// must place an exact TIME2 bit pattern into the register file, which
    /// `set_time_value` cannot express through its u16 argument.
    pub fn set_timer1_packed(&mut self, value: u32) {
        self.timer1 = value & 0o1_7777_7777_77; // 28 bits
    }

    pub fn set_time_value(&mut self, timer_id: TimerType, value: u16) {
        match timer_id {
            TimerType::TIME1 => {
                self.timer1 = value as u32;
            }
            TimerType::TIME2 => {
                self.timer1 = value as u32;
            }
            TimerType::TIME3 => {
                self.timer3 = value & 0o77777;
            }
            TimerType::TIME4 => {
                self.timer4 = value & 0o77777;
            }
            TimerType::TIME5 => {
                self.timer5 = value & 0o77777;
            }
            TimerType::TIME6 => {
                self.timer6 = value & 0o77777;
            }
        };
    }

    ///
    /// ## read_scalar Function
    ///
    /// Provides the ability to read out the value of the current scalar value
    /// within the timer. This can be used to read for HI/LOSCALAR reads
    ///
    /// ### Paramaters
    ///
    ///  - None
    ///
    /// ### Result
    ///
    ///   - `u32` value that contains the SCALAR value that is composed of both
    ///     HISCALAR and LOSCALAR
    ///
    pub fn read_scalar(&self) -> u32 {
        self.scaler
    }

    ///
    /// ## `reset` Function
    ///
    /// Provides a method to reset the Timer module to set the appropriate values
    /// to their reset state.
    ///
    /// ### Parameters
    ///
    ///  - None
    ///
    /// ### Result
    ///
    ///  -  None
    ///
    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.timer1 = 0;
        self.timer3 = 0;
        self.timer4 = 0;
        self.timer5 = 0;
        self.timer6 = 0;
    }
}

impl AgcMemType for AgcTimers {
    fn read(&self, _bank_idx: usize, bank_offset: usize) -> u16 {
        let res = match bank_offset {
            consts::timer::MM_TIME2 => ((self.timer1 >> 14) & 0o37777) as u16,
            consts::timer::MM_TIME1 => (self.timer1 & 0o37777) as u16,
            consts::timer::MM_TIME3 => self.timer3,
            consts::timer::MM_TIME4 => self.timer4,
            consts::timer::MM_TIME5 => self.timer5,
            consts::timer::MM_TIME6 => self.timer6,
            _ => 0,
        };
        debug!("Reading TIMER: {:o} = {:o}", bank_offset, res);
        res
    }

    fn write(&mut self, _bank_idx: usize, bank_offset: usize, value: u16) {
        debug!(
            "Timers: Setting {:x} to bank_offet: {:o}",
            value, bank_offset
        );
        match bank_offset {
            consts::timer::MM_TIME2 => {
                self.set_time_value(TimerType::TIME1, value);
            }
            consts::timer::MM_TIME1 => {
                self.set_time_value(TimerType::TIME1, value);
            }
            consts::timer::MM_TIME3 => {
                self.set_time_value(TimerType::TIME3, value);
            }
            consts::timer::MM_TIME4 => {
                self.set_time_value(TimerType::TIME4, value);
            }
            consts::timer::MM_TIME5 => {
                self.set_time_value(TimerType::TIME5, value);
            }
            consts::timer::MM_TIME6 => {
                self.set_time_value(TimerType::TIME6, value);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod timer_modules_tests {
    use crate::mem::{AgcMemType, timer};
    use crate::consts;

    ///
    /// ## Timer Reset Test
    ///
    /// A simple test to demonstrate that a timer reset will set the timers to
    /// 0, when their prior value was non-zero.
    ///
    #[test]
    fn timer_reset_test() {
        let mut timer_mod = timer::AgcTimers::new();
        let timers_addr = [
            consts::timer::MM_TIME1,
            consts::timer::MM_TIME3, //timer::MM_TIME2,
            consts::timer::MM_TIME4,
            consts::timer::MM_TIME5,
            consts::timer::MM_TIME6,
        ];

        // Set a known value into the timers so we can compare what it is
        // prior to a reset
        for i in timers_addr.iter() {
            timer_mod.write(0, *i, 0o11111);
            assert_eq!(timer_mod.read(0, *i), 0o11111);
        }

        // Reset the CPU, which should reset the timers. The timers should then
        // be set to their default value, which is 0o00000 currently.
        timer_mod.reset();
        for i in timers_addr.iter() {
            assert_eq!(timer_mod.read(0, *i), 0o00000);
        }
    }

    #[test]
    ///
    /// # Description
    ///
    /// Test is to do a basic test to ensure for every 10ms, all the timers are
    /// incrementing on that basis. This does not take into consideration the
    /// phase of the timer. For now, show for every 10ms over 50ms that the
    /// timer is being incremented.
    ///
    fn timer_pump_test() {
        let mut timers = super::AgcTimers::new();
        let mut unprog = heapless::Deque::new();

        for time_idx in 1..=5 {
            // 855 REAL machine cycles = 10 ms (1/100 s at 85333 MCT/s).
            // pump_mcts() input counts instruction cycles; scaler ticks
            // bill yaAGC ExtraDelay stall cycles on top (agc_engine.c:
            // 2158-2191), so count real time as cycles + stalls.
            let mut real = 0;
            while real < 855 {
                // Emulate a program executing TCs every cycle: a real
                // TC/transient retire clears the TC-trap latch
                // (agc_engine.c:3511), so the NoTC monitor never GOJAMs.
                // Without this the bare-timer pump trips the NoTC check
                // every 5 ms window.
                timers.set_alarm_latches(false, false, false);
                timers.pump_mcts(1, &mut unprog, (true, true));
                real += 1 + timers.take_stall() as u32;
                // The CPU consumes monitor phase hits after every pump;
                // without this the raw flags would accumulate and re-fire
                // the TriggeredAlarm evaluation on later ticks.
                timers.take_alarm_phases();
                timers.take_gojam();
            }

            assert_eq!(
                timers.read(0, consts::timer::MM_TIME1),
                time_idx,
                "TIME1 did not count properly"
            );
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME2),
                0,
                "TIME2 is not the right value"
            );
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME3),
                time_idx,
                "TIME3 did not count properly"
            );
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME4),
                time_idx,
                "TIME4 did not count properly"
            );
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME5),
                time_idx,
                "TIME5 did not count properly"
            );
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME6),
                0,
                "TIME6 is not disabled when expected to be"
            );
        }
    }

    #[test]
    ///
    /// Pin the timer rates and scaler phases against the trusted oracle,
    /// yaAGC (virtualagc fork, yaAGC/agc_engine.c):
    ///   - SCALER_OVERFLOW = 80, SCALER_DIVIDER = 3 (agc_engine.c:1850-1851),
    ///     accumulated once per machine cycle (agc_engine.c:1933): one scaler
    ///     tick every 80/3 MCT = 1/3200 s (comment at agc_engine.c:1998-2003).
    ///   - TIME1 (+ TIME2 carry) and TIME3 update when SCALER1 & 037 == 020
    ///     (agc_engine.c:2156-2167), TIME5 when & 037 == 000
    ///     (agc_engine.c:2169-2174), TIME4 when & 037 == 010
    ///     (agc_engine.c:2181-2185): all 10 ms period, phase offsets
    ///     5 ms / 0 ms / 2.5 ms ahead of TIME3.
    ///   - TIME6 DINC-counts on every 2nd (odd) scaler tick while CH13
    ///     bit 15 is set (agc_engine.c:2187-2199).
    ///   - CounterPINC semantics (+1, skip -0, overflow at 037777,
    ///     agc_engine.c:1190-1215) are pinned by timer_reset_test,
    ///     test_time1_overflow_increment and test_time3/4/5_overflow.
    ///
    fn timer_phases_and_rates_match_yaagc() {
        let mut timers = super::AgcTimers::new();
        let mut unprog = heapless::Deque::new();
        timers.set_time6_enable(true);
        timers.write(0, consts::timer::MM_TIME6, 0o70);

        // Drive by REAL machine cycles: 1/1600 s periods plus the
        // ExtraDelay stall cycles each tick bills on top of instruction
        // work (agc_engine.c:1964-1967, :2158-2191). Ticks are read from
        // the counter itself, not a fixed-rate formula, because stalls
        // make instruction-time tick spacing irregular while the
        // tick SEQUENCE stays locked to the hardware divider.
        let mut real = 0u32;
        while real < 1706 {
            timers.pump_mcts(1, &mut unprog, (true, true));
            real += 1 + timers.take_stall() as u32;
            let ticks = timers.scaler_ticks;
            let t1_expect = if ticks >= 16 { ((ticks - 16) / 32 + 1) as u16 } else { 0 };
            let t4_expect = if ticks >= 8 { ((ticks - 8) / 32 + 1) as u16 } else { 0 };
            let t5_expect = (ticks / 32) as u16;
            let t6_expect = 0o70 - ((ticks + 1) / 2) as u16;
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME1),
                t1_expect,
                "TIME1 wrong at real={} ticks={}",
                real,
                ticks
            );
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME3),
                t1_expect,
                "TIME3 wrong at real={} ticks={}",
                real,
                ticks
            );
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME4),
                t4_expect,
                "TIME4 wrong at real={} ticks={}",
                real,
                ticks
            );
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME5),
                t5_expect,
                "TIME5 wrong at real={} ticks={}",
                real,
                ticks
            );
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME6),
                t6_expect,
                "TIME6 wrong at real={} ticks={}",
                real,
                ticks
            );
        }
    }

    #[test]
    ///
    /// # Description
    ///
    /// Test is to do a basic test to demonstrate an overflow from TIME1 to TIME2.
    /// The test will ensure that:
    ///   - Additional PINC will be added to the 10ms increment
    ///   - TIME2 is incremented by 1.
    ///
    fn test_time1_overflow_increment() {
        let mut timers = super::AgcTimers::new();
        let mut unprog = heapless::Deque::new();

        timers.write(0, consts::timer::MM_TIME1, 0o37777);
        assert_eq!(
            timers.read(0, consts::timer::MM_TIME1),
            0o37777,
            "TIME1 is not being properly set intitially before the test"
        );
        assert_eq!(
            timers.read(0, consts::timer::MM_TIME2),
            0,
            "TIME2 is not being properly set initially before the test"
        );

        // 855 real machine cycles (see timer_pump_test note).
        let mut real = 0;
        while real < 855 {
            timers.pump_mcts(1, &mut unprog, (true, true));
            real += 1 + timers.take_stall() as u32;
        }

        assert_eq!(
            timers.read(0, consts::timer::MM_TIME1),
            0o00000,
            "TIME1 did not count properly"
        );
        assert_eq!(
            timers.read(0, consts::timer::MM_TIME2),
            0o00001,
            "TIME2 is not the right value"
        );
        assert_eq!(
            unprog.len(),
            0,
            "TIME2 carry is billed via the ExtraDelay stall ledger, not a PINC step (agc_engine.c:2160-2162)"
        );
    }

    ///
    /// # Description
    ///
    /// Helper function to test a given timer that it will properly overflow
    /// and generate the associating interrupt flag.
    ///
    fn test_time_overflow(time_idx: usize, interrupt_number: u8) {
        let mut timers = super::AgcTimers::new();
        let mut unprog = heapless::Deque::new();

        timers.write(0, time_idx, 0o37777);
        assert_eq!(
            timers.read(0, time_idx),
            0o37777,
            "TIME is not being properly set intitially before the test"
        );

        let mut interrupt_flags = 0x0;
        // 855 real machine cycles (see timer_pump_test note).
        let mut real = 0;
        while real < 855 {
            interrupt_flags |= timers.pump_mcts(1, &mut unprog, (true, true));
            real += 1 + timers.take_stall() as u32;
        }

        assert_eq!(
            timers.read(0, time_idx),
            0o00000,
            "TIMER did not count properly"
        );
        assert_eq!(
            unprog.len(),
            0,
            "counter increments are billed as ExtraDelay stalls, not unprog steps (agc_engine.c:2002-2003)"
        );
        let flag_mask = 1 << interrupt_number;
        assert_eq!(
            interrupt_flags & flag_mask,
            flag_mask,
            "Did not receive interrupt flag"
        );
    }

    #[test]
    ///
    /// # Description
    ///
    /// Test to ensure that TIME3 is being properly overflowed and an interrupt
    /// flag is generated because of this.
    ///
    fn test_time3_overflow() {
        test_time_overflow(consts::timer::MM_TIME3, consts::cpu::RUPT_TIME3);
    }

    #[test]
    ///
    /// # Description
    ///
    /// Test to ensure that TIME4 is being properly overflowed and an interrupt
    /// flag is generated because of this.
    ///
    fn test_time4_overflow() {
        test_time_overflow(consts::timer::MM_TIME4, consts::cpu::RUPT_TIME4);
    }

    #[test]
    ///
    /// # Description
    ///
    /// Test to ensure that TIME5 is being properly overflowed and an interrupt
    /// flag is generated because of this.
    ///
    fn test_time5_overflow() {
        test_time_overflow(consts::timer::MM_TIME5, consts::cpu::RUPT_TIME5);
    }

    #[test]
    /// Stock CounterPINC (agc_engine.c:1188-1215) lap behavior for a TIME4
    /// register seeded past +037777 (a negative operand, as `TS TIME4` can
    /// store): the counter climbs through 077777, skips the -0/+0 seam
    /// (`-0 to +1 transition`, :1208-1209), and only THEN overflows at
    /// +037777 — one tick earlier than the old `== 0o40000` equality check
    /// and without ever reading +0 mid-lap.
    fn time4_negative_seed_pinc_lap() {
        let mut t = timer::AgcTimers::new();
        t.set_time_value(timer::TimerType::TIME4, 0o77776);
        // 077776 -> 077777, no event.
        assert_eq!(t.handle_timer4(), 0);
        assert_eq!(t.timer4, 0o77777);
        // 077777 -> 1 (skip the -0/+0 seam), no event.
        assert_eq!(t.handle_timer4(), 0);
        assert_eq!(t.timer4, 1);
        // Climb to +037777 without events, then the increment leaving
        // 037777 stores 0 and raises RUPT4.
        for v in 2..=0o37777u16 {
            assert_eq!(t.handle_timer4(), 0, "silent lap at {:o}", v);
            assert_eq!(t.timer4, v);
        }
        assert_eq!(t.handle_timer4(), 1 << consts::cpu::RUPT_TIME4);
        assert_eq!(t.timer4, 0);
    }

    /// Pump instruction cycles (stall-aware) until `n` more scaler ticks
    /// have fired; returns the OR of RUPT bits raised while pumping.
    /// Tick-count driven pumps are stable under the ExtraDelay stall
    /// model, where a fixed MCT budget straddles a varying tick count.
    fn pump_ticks(
        timers: &mut super::AgcTimers,
        unprog: &mut heapless::Deque<crate::cpu::AgcUnprogSeq, 8>,
        n: u32,
    ) -> u16 {
        let target = timers.scaler_ticks + n;
        let mut rupt = 0;
        while timers.scaler_ticks < target {
            rupt |= timers.pump_mcts(1, unprog, (true, true));
        }
        rupt
    }

    #[test]
    ///
    /// # Description
    ///
    /// Tests that we are able to properly enable and disable the TIME6 value,
    /// regardless of how many MCTs are being pumped into the timer module.
    ///
    fn test_time6_enable_disable() {
        let mut timers = super::AgcTimers::new();
        let mut unprog = heapless::Deque::new();

        for _i in 1..=5 {
            pump_ticks(&mut timers, &mut unprog, 2);
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME6),
                0,
                "TIME6 is not disabled when expected to be"
            );
        }

        timers.set_time6_enable(true);
        timers.write(0, consts::timer::MM_TIME6, 0o7);
        for time_idx in 1..=5 {
            // TIME6 counts one DINC per pair of scaler ticks (odd phase,
            // agc_engine.c:2189), so two ticks = one decrement.
            pump_ticks(&mut timers, &mut unprog, 2);
            assert_eq!(
                timers.read(0, consts::timer::MM_TIME6),
                0o7 - time_idx,
                "TIME6 is not disabled when expected to be"
            );
        }
    }

    #[test]
    ///
    /// # Description
    ///
    /// Tests that TIME6 is properly being incremented when a positive value is
    /// set for TIME6. Also, tests that we get an interrupt flag when we hit
    /// +/- 0 value
    ///
    fn test_time6_interrupt_positive() {
        let mut timers = super::AgcTimers::new();
        let mut unprog = heapless::Deque::new();

        timers.set_time6_enable(true);
        timers.write(0, consts::timer::MM_TIME6, 0o1);
        let mut interrupt_flags = 0;
        // First odd tick: DINC brings TIME6 to zero, no interrupt yet.
        pump_ticks(&mut timers, &mut unprog, 1);
        assert_eq!(
            timers.read(0, consts::timer::MM_TIME6),
            0,
            "TIME6 value is not what is expected."
        );
        assert_eq!(interrupt_flags, 0, "Got interrupt when not suppose to yet");
        assert_eq!(true, timers.get_time6_enable(), "TIME6 is not enabled");

        // Trigger another increment which triggers the interrupt and disables
        // the TIME6 value
        interrupt_flags |= pump_ticks(&mut timers, &mut unprog, 2);
        assert_eq!(
            interrupt_flags,
            1 << consts::cpu::RUPT_TIME6,
            "Did not get interrupt"
        );
        assert_eq!(
            timers.read(0, consts::timer::MM_TIME6),
            0,
            "TIME6 value is not what is expected."
        );
        assert_eq!(false, timers.get_time6_enable(), "TIME6 is not disabled");
    }

    #[test]
    ///
    /// # Description
    ///
    /// Tests that TIME6 is properly being incremented when a negative value is
    /// set for TIME6. Also, tests that we get an interrupt flag when we hit
    /// +/- 0 value
    ///
    fn test_time6_interrupt_negative() {
        let mut timers = super::AgcTimers::new();
        let mut unprog = heapless::Deque::new();
        let mut interrupt_flags = 0;

        // Enable the timer and prime it with a given value to test when the
        // timer hits 0.
        timers.set_time6_enable(true);
        timers.write(0, consts::timer::MM_TIME6, 0o77776);

        // One scaler tick pair: one TIME6 DINC toward -0.
        interrupt_flags |= pump_ticks(&mut timers, &mut unprog, 2);

        // Test that we have properly hit -0 and did not set the interrupt value
        // yet. Also TIME6 is not disabled yet. The next increment should be
        assert_eq!(
            timers.read(0, consts::timer::MM_TIME6),
            0o77777,
            "TIME6 value is not what is expected."
        );
        assert_eq!(interrupt_flags, 0, "Got interrupt when not suppose to yet");
        assert_eq!(true, timers.get_time6_enable(), "TIME6 is not enabled");

        interrupt_flags |= pump_ticks(&mut timers, &mut unprog, 2);
        assert_eq!(
            interrupt_flags,
            1 << consts::cpu::RUPT_TIME6,
            "Did not get interrupt"
        );
        assert_eq!(
            timers.read(0, consts::timer::MM_TIME6),
            0o77777,
            "TIME6 value is not what is expected."
        );
        assert_eq!(false, timers.get_time6_enable(), "TIME6 is not disabled");
    }

    /// CDU FIFO self-check: three queued slow-mode pulses (up, up, down)
    /// must drain one per ~213-214 MCT with the round-robin checker delay,
    /// direction packed per stock PushCduFifo, and CounterMINC's -0 seam.
    #[test]
    fn cdu_fifo_slow_cadence() {
        let mut timers = timer::AgcTimers::new();
        let mut unprog = heapless::Deque::new();
        assert_eq!(
            timer::AgcTimers::counter_minc(0),
            (0o77776, false),
            "0 -> -1 skip"
        );
        assert_eq!(
            timer::AgcTimers::counter_minc(0o40000),
            (0o77777, true),
            "MINC overflow at 040000"
        );

        timers.cdu_push(0, 1); // PCDU slow up x2 (merged into one entry)
        timers.cdu_push(0, 1);
        timers.cdu_push(0, 3); // MCDU slow down (new entry)

        let mut n = 0usize;
        let mut sign = [0i16; 4];
        let mut when = [0u32; 4];
        for _ in 0..1000 {
            timers.pump_real_cycle(&mut unprog);
            if timers.cdu_service() {
                let p = core::mem::take(&mut timers.cdu_pending);
                for (i, d) in p.iter().enumerate() {
                    if *d != 0 {
                        sign[n] = *d;
                        when[n] = timers.mct_total;
                        n += 1;
                    }
                }
            }
        }
        assert_eq!(n, 3, "pulse count");
        assert_eq!(sign[..3], [1, 1, -1][..]);
        assert!((213..=215).contains(&when[0]), "first pulse at {}", when[0]);
        for i in 1..3 {
            let gap = when[i] - when[i - 1];
            assert!((213..=218).contains(&gap), "pulse gap {gap}");
        }
    }
}

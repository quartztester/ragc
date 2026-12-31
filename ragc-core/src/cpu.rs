use log::{debug, error, info, warn};

use crate::disasm::disasm;
use crate::instr::{AgcArith, AgcControlFlow, AgcInterrupt, AgcIo, AgcLoadStore, AgcLogic};
use crate::instr::{AgcInst, AgcMnem};
use crate::mem::AgcMemoryMap;
use crate::consts::io;
use crate::utils::{overflow_correction, sign_extend};
use alloc::vec::Vec;

pub use crate::consts::cpu::*;

#[derive(Debug)]
#[allow(dead_code)]
pub enum AgcUnprogSeq {
    PINC,
    PCDU,
    MINC,
    MCDU,
    DINC,
    SHINC,
    SHANC,
    INOTRD,
    INOTLD,
    FETCH,
    STORE,
    GOJ,
    TCSAJ,
    RUPT,
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum AgcOverflow {
    None,
    Positive,
    Negative,
}

trait AgcUnprogInstr {
    fn handle_goj(&mut self) -> u16;
}

#[allow(dead_code)]
pub struct AgcCpu<'a> {
    mem: AgcMemoryMap<'a>,
    pub ir: u16,
    pub idx_val: u16,
    pub ec_flag: bool,
    pub total_cycles: usize,
    mct_counter: f64,
    timer_counter: u8,

    pub gint: bool,
    pub is_irupt: bool,

    unprog: heapless::Deque<AgcUnprogSeq, 8>,
    pub rupt: u16,
    /// Debug: per-line count of interrupts taken (see `rupt_counters`).
    rupt_taken: [u64; 11],
    /// Debug: per-alarm GOJAM counts [ruptlock, norupt, tctrap, notc,
    /// nightwatch, standby, generic] (see `alarm_counters`).
    alarm_ct: [u64; 7],

    // yaAGC alarm-monitor latches, the TriggeredAlarm sources of the
    // scaler block (agc_engine.c:2006-2298). Stock arms/checks these on
    // FIXED scaler-1 tick phases (see AgcTimers::increment_scaler) and
    // clears them per retired instruction (:3505-3512); a check tick that
    // still sees a latch set raises TriggeredAlarm -> GOJAM (:2240).
    nightwatch_armed: bool, // State->NightWatchman (:2026, :701)
    rl_latch: bool,         // State->RuptLock   (:2111, :3505)
    nr_latch: bool,         // State->NoRupt     (:2112, :3505)
    tc_trap_latch: bool,    // State->TCTrap     (:2131, :3512)
    no_tc_latch: bool,      // State->NoTC       (:2132, :3511)
    // stock State->TookBZF/TookBZMF (:2290-2291 clear, :3514-3515 update):
    // set when a BZF/BZMF branch was TAKEN on the previous retire; feed the
    // TCTransient latch (issue #45).
    took_bzf: bool,         // State->TookBZF
    took_bzmf: bool,        // State->TookBZMF
    pub just_took_bzf: bool,   // local JustTookBZF  (agc_engine.c:1887, :3218)
    pub just_took_bzmf: bool,  // local JustTookBZMF (agc_engine.c:1888, :3417)
    // HANDRUPT fired on a tick inside the PREVIOUS instruction's window.
    // Stock's dispatch check runs every call right after the tick block
    // (:2489), so the request delivers on the call FOLLOWING the fire
    // tick -- which is the setup call of the next instruction, i.e. it
    // REPLACES that instruction (golden sw119 campaign #4 @83602: the
    // retiring wait-TC at 00002 executes, the vector replaces the next
    // word; a same-window post-retire dispatch or a two-instruction
    // deferral both diverge).
    hr_deliver_pending: bool,

    // Set when a timer request was delivered on the instruction's own
    // SETUP call (the pump_pre_setup call below already billed that
    // delivery call): the RUPT sequence then only owes the fill cycle
    // (ExtraDelay++ at agc_engine.c:2539-2541), one real call, not the
    // usual two (delivery + fill).
    rupt_fill_only: bool,

}

impl <'a>AgcUnprogInstr for AgcCpu<'a> {
    fn handle_goj(&mut self) -> u16 {
        debug!("Handling GOJ (Restart of AGC)");

        // Within Memo #340, the following is listed on what GOJAM actions should
        // be performed.
        self.write_io(0o5, 0); // PYJETS
        self.write_io(0o6, 0); // ROLLJETS
        self.write_io(0o10, 0); // DSKY
        self.write_io(0o11, 0); // DSALMOUT
        self.write_io(0o12, 0); // 12
        self.write_io(0o13, 0); // 13
        self.write_io(0o14, 0); // 14
        self.write_io(0o34, 0); // DOWNWORD1
        self.write_io(0o35, 0); // DOWNWORD2

        // (The ch33 UPLINK-TOO-FAST bit is restored by the direct
        // `InputChannel[033] |= 002000` below, agc_engine.c:2277 —
        // stock does NOT run CpuWriteIO here, so no flip-flop bits
        // other than 11 are touched and no ChannelOutput event fires.
        // The old `write_io(0o33, val & 0o75777)` form re-asserted ALL
        // flip-flop bits via the ch33 write rule and emitted a spurious
        // output event; latch_io_bits reproduces the direct OR.)

        // yaAGC models a GOJAM as GOJAM + TC 4000 (agc_engine.c:2245-2285):
        // TC 4000 stores the interrupted Z in Q before restarting.
        let z = self.read(REG_PC);
        self.write(REG_Q, z);

        // GOJAM exits the interrupt state and clears every pending
        // interrupt request flip-flop (timer T1-T6, UPRUPT, DOWNRUPT,
        // RADARUPT, HANDRUPT alike: agc_engine.c:2263-2265). There is no
        // per-source clear path: requests are cleared either by delivery
        // (see take_rupt_request) or here.
        // TIME6's extra side-effect (clearing CH13 bit 15 when it fires) is
        // owned by the timer module. The timer counters themselves are NOT
        // reset by GOJAM (agc_engine.c:2150-2155).
        self.rupt = 0;
        self.is_irupt = false;
        self.gint = true;

        // The RESTART lamp is raised by restart() below via the DSKY
        // channel-0163 overlay, matching yaAGC: the alarm GOJAM sets the
        // RestartLight flip-flop (agc_engine.c:2293-2298) which
        // UpdateChannel163 mirrors into ch163 bit 0200 (:1703-1705).
        // Every AgcUnprogSeq::GOJ in this engine originates from an alarm
        // monitor, so GOJ == alarm GOJAM here.

        // GOJAM cancels a pending DOWNRUPT one-shot (agc_engine.c:2282).
        self.mem.fetch_timers().clear_downrupt_one_shot();
        // GOJAM disables all HANDRUPT traps (agc_engine.c:2268-2272).
        self.mem.fetch_timers().clear_traps();
        // sw-120 correction: GOJAM's ch13 clear IS a CpuWriteIO
        // (:2273 `CpuWriteIO(State, 013, 0)`), so the stored ch13 —
        // which carries the live TIME6 enable bit 040000 (:2188) — is
        // zeroed by the write_io(0o13, 0) above; no special survival
        // rule. The old `gojam_ch13()` preserved a stale enable.
        // The RESTART lamp and the AGC-warning charge are suppressed on a
        // standby-entry GOJAM (agc_engine.c:2293-2298, `if (!Standby)`).
        let standby_gojam = self.mem.fetch_timers().is_standby();
        // Alarm GOJAM lights the RESTART lamp unless the trip was the
        // standby entry itself (:2293-2298). The lamp now reaches the
        // DSKY register through the timer's UpdateDSKY port on the
        // next engine call (:1947), not a direct ch163 write.
        if !standby_gojam {
            self.mem.fetch_timers().set_restart_light(true);
        }
        // GOJAM resets the ch33 UPLINK-TOO-FAST bit 11 with a direct
        // InputChannel set (:2277) and charges the AGC-warning filter
        // via GeneratedWarning unless entering standby (:2293-2298;
        // ragc never models standby, so always charge).
        self.mem.latch_io_bits(io::CHANNEL_CHAN33, 0o002000);
        if !standby_gojam {
            self.mem.fetch_timers().generated_warning = true;
        }
        // GOJAM also clears the BZF/BZMF "just taken" latches
        // (agc_engine.c:2290-2291, issue #45).
        self.took_bzf = false;
        self.took_bzmf = false;
        // The alarm-monitor latches are NOT part of the GOJAM clear list
        // (agc_engine.c:2240-2298 touches none of them); they self-clear
        // on the first retired instruction exactly as in stock (:3505-3512),
        // and re-arm on the next scaler arm tick.

        // Reset the CPU by resetting to address 0x800. The RESTART lamp
        // overlay is skipped on a standby-entry GOJAM (:2293-2298).
        if standby_gojam {
            self.update_pc(0x800);
            self.gint = false;
        } else {
            self.restart();
        }

        // GOJAM enables interrupts on the way out (agc_engine.c:2255).
        self.gint = true;

        // "Push the CH77 updates to the outside world" (:2303): the
        // Restart Monitor Alarm Box latch word is emitted after the
        // clear block, inside the TriggeredAlarm block, even when the
        // alarm (and hence the clears above) was InhibitAlarms-gated —
        // handle_goj runs once per trip either way in ragc.
        let ch77 = self.read_io(0o77);
        self.mem.fetch_timers().out_ev.push((0o77, ch77 & 0o77777));

        2
    }
}

impl <'a>AgcCpu<'a> {
    ///
    /// ## `calculate_instr_data` Function
    ///
    /// The following function provides a common code function to get the
    /// current instruction data based on the current INDEX value and the
    /// precalculated IR data.
    ///
    fn calculate_instr_data(&self) -> u16 {
        // Stock parity: the INDEX offset folds into the *instruction word*
        // at fetch, before decode (agc_engine.c:2472-2473:
        // `Instruction = OverflowCorrected(AddSP16(SignExtend(IndexValue),
        // SignExtend(*WhereWord)))`, then `Instruction &= 077777` (:2475)).
        // The exact chain matters when either operand has bit14/15 set
        // (negative SP index or raw-16 cell): SignExtend copies bit14 into
        // bit15 (:1000-1004, `Word & 077777 | (Word << 1) & 0100000`),
        // AddSP16 end-arounds on bit16 overflow only (:1142-1152), and
        // OverflowCorrected folds bit15 into bit14, dropping bit14
        // (:1043-1047). ragc's plain s15_add disagrees by +-1 for
        // bit15-set operands and drops no bit14 — L099 retire 1343 wall:
        // an INDEX-charged era word 0140000 folds to 070052 in stock but
        // 070053 under s15_add, shifting the CA operand one cell over.
        // IndexValue is one-shot (agc_engine.c clears it; ragc clears
        // post-decode).
        let se = |v: u16| (v as u32 & 0o77777) | ((v as u32) << 1 & 0o100000);
        let mut sum = se(self.idx_val) + se(self.ir);
        if sum & 0o200000 != 0 {
            sum = (sum + 1) & 0o177777;
        }
        let mut inst_data =
            (sum & 0o37777) as u16 | (((sum >> 1) & 0o40000) as u16) & 0o77777;
        inst_data &= 0o77777;
        if self.ec_flag {
            inst_data |= 0x8000;
        }
        inst_data
    }

    pub fn new(memmap: AgcMemoryMap) -> AgcCpu {
        let mut cpu = AgcCpu {
            mem: memmap,
            ir: 0x0,
            ec_flag: false,
            idx_val: 0x0,
            unprog: heapless::Deque::new(),

            total_cycles: 0,
            mct_counter: 0.0,
            timer_counter: 0,
            rupt_taken: [0; 11],
            alarm_ct: [0; 7],

            gint: false,
            is_irupt: false,
            // The request register starts EMPTY at power-up / GOJAM.
            // yaAGC zeroes the whole `agc_t` state (`InterruptRequests[]`
            // is only ever set by event paths: agc_engine.c:1346-1357
            // timer-increment, :1894-1898 DOWNRUPT timer, :2156-2234
            // scaler ticks); there is no boot-pending DOWNRUPT here. The
            // stock binary's power-up one-shot arm (agc_engine_init.c:
            // 285-286) is modeled by `AgcCpu::power_on_boot_downrupt`,
            // which the CLI enables; arming it through the core default
            // or a raw register seed broke the issue #42 goldens (a raw
            // seed also bypassed the GOJAM cancel path and injected a
            // phantom RUPT8 at Retread50 step 181).
            rupt: 0,

            nightwatch_armed: false,
            rl_latch: false,
            nr_latch: false,
            tc_trap_latch: false,
            no_tc_latch: false,
            took_bzf: false,
            took_bzmf: false,
            just_took_bzf: false,
            just_took_bzmf: false,
            hr_deliver_pending: false,
            rupt_fill_only: false,
        };

        cpu.reset();
        cpu
    }

    pub fn reset(&mut self) {
        // Initial PC value for the AGC CPU is at 0x800
        // so set the PC value to that.
        self.update_pc(0x800);
        self.gint = false;
    }

    fn restart(&mut self) {
        // Initial PC value for the AGC CPU is at 0x800
        // so set the PC value to that.
        self.update_pc(0x800);
        self.gint = false;

        // The RESTART lamp is now owned by the timer's UpdateDSKY port
        // (agc_engine.c RestartLight :2296 -> :1703-1705); alarm GOJAMs
        // raise it in handle_goj and the engine's first cycle sets it
        // for boot (timer.rs pump_real_cycle, :1901-1903). A bare
        // restart() no longer pokes ch163 (stock ReadIO(163) is the raw
        // InputChannel word, never the lamp register).
    }

    pub fn update_pc(&mut self, val: u16) {
        self.write(REG_PC, val);
        self.ir = self.read(val as usize);
    }

    /// Access to the interval-timer module (harness/test support: seeding
    /// TIME1/TIME2/TIME5 with exact bit patterns before stepping).
    pub fn fetch_timers(&mut self) -> &mut crate::mem::timer::AgcTimers {
        self.mem.fetch_timers()
    }

    /// Drain the ordered ChannelOutput digest of (channel, value) pairs
    /// produced since the last call (sw-120 output-event contract:
    /// stock `ChannelOutput` sites CpuWriteIO :678, UpdateDSKY :1747,
    /// standby :2044/:2053, ch77 push :2303). Harness twins flush after
    /// every retired instruction and compare against the stock dump's
    /// `O` lines 1:1.
    pub fn take_output_events(&mut self) -> Vec<(u16, u16)> {
        self.mem.take_output_events()
    }

    /// True when a queued GOJ (alarm GOJAM) is anywhere in the unprog
    /// deque: the stock GOJAM handler (agc_engine.c:2240-2298) has already
    /// wiped the request register, so no RUPT may be delivered until the
    /// restart itself runs, even if IO polling re-arms a request bit.
    fn goj_queued(&self) -> bool {
        self.unprog.iter().any(|x| matches!(x, AgcUnprogSeq::GOJ))
    }

    pub fn set_unprog_seq(&mut self, unprog_type: AgcUnprogSeq) {
        debug!("Setting UnprogSeq: {:?}", unprog_type);
        match self.unprog.push_back(unprog_type) {
            Err(x) => {
                error!("Unable to push Unprogram Sequence {:?} in AgcCpu Queue", x);
            },
            _ => {}
        }
    }

    pub fn check_editing(&mut self, k: usize) {
        match k {
            0o20 | 0o21 | 0o22 | 0o23 => {
                let val = self.read_s15(k);
                self.write_s15(k, val);
            }
            _ => {}
        }
    }

    pub fn read(&mut self, idx: usize) -> u16 {
        if idx == 0o067 {
            // NEWJOB access disarms the Night Watchman (agc_engine.c:699-702,
            // FindMemoryWord clears State->NightWatchman on ANY 0o67 access).
            self.nightwatch_armed = false;
        }
        self.mem.read(idx)
    }

    ///
    ///  ## `read_s16` Function
    ///
    ///  Reads a sign value from the memory interface. This function
    ///   performs sign-extends the 15-bit or 16-bit value into a
    ///   16-bit value
    ///
    ///  ## Arguments
    ///   - `idx` - Address into the memory space to read from
    ///
    ///  ## Result
    ///  Returns a u16 that is sign extended to 16 bits
    ///
    ///
    /// Pair-instruction pseudo-cell: DAS/DXCH/DA/AD/DAS/DCA/DCS with k=0
    /// evaluate their `Address-1` operand below cell 0 (agc_engine.c DAS
    /// :2721/:2746, DA :2948, DXCH :2925/:2930, DCA/DCS :3364/:3396). That
    /// plane does not exist on the hardware: the write lands nowhere and
    /// the read observes 0. (Upstream yaAGC instead indexes
    /// `Erasable[0][-1]`, which aliases the top bytes of its own
    /// CycleCounter counter and corrupts every cycle-based cadence — a
    /// host memory-layout artifact, not era behavior; see the
    /// clean-engine oracle diff for Comanche055.) ragc models the
    /// hardware: reads return 0, writes are discarded.
    pub fn neg1_read(&self) -> u16 {
        0
    }

    pub fn neg1_write(&mut self, _v: u16) {}

    pub fn read_s16(&mut self, idx: usize) -> u16 {
        match idx {
            // Handle the case where the source of memory will
            // already return 16-bits. Do not perform a sign extend
            // of the value.
            REG_A | REG_Q => self.read(idx),

            // Otherwise, sign extend.
            _ => sign_extend(self.read(idx)),
        }
    }

    ///
    ///  ## `read_s15` Function
    ///
    ///  ## Arguments
    ///   - `idx` - Address into the memory space to read from
    ///
    ///  ## Result
    ///  Returns a u16 that is a signed 15 bits
    ///
    pub fn read_s15(&mut self, idx: usize) -> u16 {
        match idx {
            // With this, we are reading from a S16 bit value. We need to overflow
            // correct to a s15 bit value.
            REG_A | REG_Q => overflow_correction(self.read(idx)) & 0x7FFF,

            // Otherwise, just read the value
            _ => self.read(idx) & 0x7FFF,
        }
    }

    ///
    ///  Perform a write to a memory interface with a signed 16-bit value. For
    ///  registers A and Q, this is just a simple write with all 16 bits.
    ///  Otherwise, perform an overflow corrections to bring it to 15 bits
    ///
    /// # Arguments
    ///   - `idx` - Address into the memory space to write to
    ///   - `value` - Value to write that needs to be overflow corrected.
    ///               It is assumed to be a 16-bit signed value
    ///
    pub fn write_s16(&mut self, idx: usize, value: u16) {
        match idx {
            // Handle the case where the source of memory will
            // already return 16-bits. No need to change bit width
            REG_A | REG_Q => {
                self.write(idx, value);
            }

            // Otherwise, correct the overflow, since we have 16 bits and
            // we need to reduce to 15 bits. This assumes an overflow
            // correction for the 16bit to 15bit transfer.
            _ => {
                self.write(idx, overflow_correction(value) & 0o77777);
            }
        };
    }

    ///
    /// Perform a write to a memory interface with a signed 15-bit value. For
    ///  registers A and Q, the value must be sign extended to be 16-bits.
    /// Otherwise, the value is written as is.
    ///
    /// # Arguments
    ///   - `idx` - Address into the memory space to write to
    ///   - `value` - Value to write that needs to be overflow corrected.
    ///               It is assumed to be a 15-bit signed value
    ///
    pub fn write_s15(&mut self, idx: usize, value: u16) {
        match idx {
            // We are trying to write a signed 15-bit value to a 16-bit register
            // so we need to sign extend the value into the registers
            REG_A | REG_Q => {
                self.write(idx, sign_extend(value));
            }

            // Otherwise, just write the value. Mask it to ensure that the value
            // for Bit15 is not set, just in case.
            _ => {
                self.write(idx, value & 0o77777);
            }
        };
    }

    pub fn write(&mut self, idx: usize, val: u16) {
        if idx == 0o067 {
            // NEWJOB access disarms the Night Watchman (agc_engine.c:699-702,
            // FindMemoryWord clears State->NightWatchman on ANY 0o67 access).
            self.nightwatch_armed = false;
        }
        self.mem.write(idx, val)
    }

    #[allow(dead_code)]
    pub fn read_dp(&mut self, idx: usize) -> u32 {
        let upper: u32 = self.read_s15(idx) as u32;
        let lower: u32 = self.read_s15(idx + 1) as u32;

        // yaAGC SpToDecent (agc_engine.c:1075-1084): when the upper word is
        // +/-0 the overall sign is taken from the lower word (the DV
        // convention), not from the upper word's sign. Without this guard,
        // an upper of -0 (0o77777) with a non-negative lower falls into the
        // mixed-sign correction below and (-0, +0) wrongly yields -0; yaAGC
        // yields +0 there. Exhaustively verified against a verbatim port of
        // SpToDecent over all 2^30 (upper, lower) pairs: this was the only
        // differing case.
        if upper == 0o77777 || upper == 0o00000 {
            if lower & 0o40000 == 0o40000 {
                return 0o3777740000 | (lower & 0o37777);
            } else {
                return lower & 0o37777;
            }
        }

        match (upper & 0o40000) == (lower & 0o40000) {
            true => (upper << 14) | (lower & 0o37777),
            false => {
                let mut res = if lower & 0o40000 == 0o40000 {
                    let mut val: u32 = upper << 14;
                    val += lower | 0o3777740000;
                    val
                } else {
                    let mut val: u32 = (upper + 1) << 14;
                    val += lower - 1;
                    val
                };

                if res & 0o4000000000 == 0o4000000000 {
                    res += 1;
                }
                res & 0o3777777777
            }
        }
    }

    ///
    /// ## `write_dp` Function
    ///
    /// Perform a double precision write to a memory interface with a signed
    /// 28-bit value.
    ///
    /// ### Arguments
    ///   - `idx` - Address into the memory space to write to
    ///   - `value` - Value to write that needs to be overflow corrected.
    ///               It is assumed to be a 28-bit signed value
    ///
    pub fn write_dp(&mut self, idx: usize, val: u32) {
        let upper = ((val >> 14) & 0o77777) as u16;
        let lower = (val & 0o37777) as u16 | (upper & 0o40000);

        self.write_s15(idx, upper);
        self.write_s15(idx + 1, lower);
    }

    /// Harness/scripted-input entry point: drive an input channel exactly
    /// like a peripheral would (stock external `WriteIO` path,
    /// agc_engine.c:570-599 — see `AgcMemoryMap::inject_input_channel`).
    /// Never use for software writes; that is `write_io`.
    pub fn inject_input_channel(&mut self, idx: usize, value: u16) {
        self.mem.inject_input_channel(idx, value);
    }

    /// Harness-only: write a word at a flat erasable address, bypassing
    /// the EBANK window (`AgcMemoryMap::write_erasable_flat`). CM
    /// launch-sim era-load only; the LM path never calls it.
    pub fn write_erasable_flat(&mut self, idx: usize, val: u16) {
        self.mem.write_erasable_flat(idx, val);
    }

    /// Harness/diagnostic-only: read a word at a flat erasable address,
    /// bypassing the EBANK window (mirror of `write_erasable_flat`).
    pub fn read_erasable_flat(&mut self, idx: usize) -> u16 {
        self.mem.read_erasable_flat(idx)
    }

    pub fn read_io(&mut self, idx: usize) -> u16 {
        // TEMP PROBE (issue #61): locate the ch0401 read source.
        if idx > 0o377 {
            error!(
                "BAD-READ-IO ch{:o} PC {:05o} shadow {:05o}",
                idx,
                self.read(REG_PC),
                self.read(REG_PC_SHADOW)
            );
        }
        self.mem.read_io(idx)
    }

    pub fn write_io(&mut self, idx: usize, val: u16) {
        // TEMP PROBE (issue #61 diff): trace downlink-pair arming writes.
        if idx == 0o34 || idx == 0o35 {
            error!("DLARM-WRITE ch{} val {:05o}", idx, val);
        }
        self.mem.write_io(idx, val);
    }

    /// Harness/state-file-only superbank strap; see
    /// `AgcMemoryMap::set_superbank_strap`. Program writes to ch7 are inert.
    pub fn superbank_strap(&mut self, on: bool) {
        self.mem.set_superbank_strap(on);
    }

    /// Socket-coupled power-up hook (see `AgcTimers::power_on_boot_downrupt`):
    /// arm the stock init one-shot so the first engine cycle requests
    /// DOWNRUPT and the ROM's FRESHSTART park goes live. CLI binaries
    /// call this; scripted/golden harnesses do not.
    pub fn power_on_boot_downrupt(&mut self) {
        self.mem.fetch_timers().power_on_boot_downrupt();
    }

    /// SocketAPI ch7 tier for socket-coupled sessions (see
    /// `AgcMemoryMap::set_socket_channel_output`): program writes to ch7
    /// latch the superbank exactly as the stock default binary does
    /// (SocketAPI.c:116). Default is the NullAPI no-op.
    pub fn socket_channel_output(&mut self, on: bool) {
        self.mem.set_socket_channel_output(on);
    }

    /// Harness-only: allow tests to pin synthetic instruction cells into
    /// the ROM image (oracle co-run probes, engine-parity audit vectors).
    pub fn enable_rom_write(&mut self) {
        self.mem.enable_rom_write();
    }

    fn is_overflow(&mut self) -> bool {
        let a = self.read(REG_A);
        match a & 0xC000 {
            0xC000 | 0x0000 => false,
            _ => true,
        }
    }

    fn rupt_disabled(&mut self) -> bool {
        // Mirrors yaAGC's accept condition (agc_engine.c:2489-2491):
        // !InIsr && INTMASK && !ExtraCode && !Overflow, with the proviso
        // that the interrupt is never taken IN PLACE OF a RELINT, INHINT
        // or EXTEND instruction (Instruction != 3 && != 4 && != 6); those
        // execute and delivery defers to the next boundary.
        if matches!(self.ir, 3 | 4 | 6) {
            return true;
        }
        if self.ec_flag == true || self.gint == false || self.is_irupt == true || self.is_overflow()
        {
            return true;
        }
        return false;
    }

    fn rupt_pending(&self) -> bool {
        // Check to see if we have any interrupts to handle
        if self.rupt != 0 {
            return true;
        }
        return false;
    }

    ///
    /// Raise an interrupt request flip-flop, RUPT 1..=10 (bit index in
    /// `self.rupt`, vector bank-1 0o4000 + 4*i). This is the single generic
    /// request entry point every hardware source uses: the timer module
    /// returns request bits from `pump_mcts`, IO peripherals return them
    /// from `is_interrupt`, and `INCR`/`AUG`/`DIM` on TIME3/4/5 raise them
    /// directly (yaAGC agc_engine.c:1346-1360). Like the hardware flip-flop,
    /// raising an already-pending request is a no-op, and the request stays
    /// set until it is delivered or a GOJAM clears it.
    ///
    pub fn raise_rupt(&mut self, rupt_num: u8) {
        debug_assert!((1..=10).contains(&rupt_num), "RUPT index out of range");
        if (1..=10).contains(&rupt_num) {
            self.rupt |= 1u16 << rupt_num;
        }
    }

    ///
    /// Search the request register for the highest-priority pending request
    /// and clear its flip-flop. Requests are numbered 1..=10
    /// (NUM_INTERRUPT_TYPES, agc_engine.h:292); bit 0 is not an interrupt.
    /// Vectors sit in ascending priority order at bank-1 0o4000 + 4*i, so a
    /// lowest-index-first scan is the priority arbiter
    /// (agc_engine.c:2496-2515). Returns the vector address, or None if no
    /// request is pending.
    ///
    pub(crate) fn take_rupt_request(&mut self) -> Option<u16> {
        for i in 1..=10u16 {
            let mask = 1u16 << i;
            if self.rupt & mask != 0 {
                self.rupt ^= mask;
                self.rupt_taken[i as usize] += 1;
                return Some(0x800 + (i * 4));
            }
        }
        None
    }

    /// Debug probe: per-line count of interrupts actually taken by
    /// `take_rupt_request` (index = yaAGC InterruptRequests line, 1=TIME6 …
    /// 10=HANDRUPT). Used by ragc/tests/c055_key_drive.rs.
    pub fn rupt_counters(&self) -> [u64; 11] {
        self.rupt_taken
    }

    /// Debug probe: cumulative scaler-1 ticks (issue #61 diff tooling).
    pub fn probe_scaler_ticks(&mut self) -> u32 {
        self.mem.fetch_timers().scaler_ticks
    }

    /// Debug probe: GOJAM counts per alarm source, see `alarm_ct` field.
    pub fn alarm_counters(&self) -> [u64; 7] {
        self.alarm_ct
    }

    ///
    /// Map an overflowing increment of a hardware timer register to its
    /// RUPT request flip-flop, mirroring yaAGC InterruptRequests()
    /// (agc_engine.c:1346-1360): TIME5->RUPT2 (T5), TIME3->RUPT3 (T3),
    /// TIME4->RUPT4 (T4). TIME1's overflow only pinches TIME2 (no request,
    /// handled by the timer module) and TIME6 needs a DINC ZOUT, so neither
    /// maps here.
    ///
    pub(crate) fn timer_incr_rupt(&mut self, k: usize) {
        match k {
            crate::consts::timer::MM_TIME5 => self.raise_rupt(RUPT_TIME5),
            crate::consts::timer::MM_TIME3 => self.raise_rupt(RUPT_TIME3),
            crate::consts::timer::MM_TIME4 => self.raise_rupt(RUPT_TIME4),
            _ => {}
        }
    }

    fn handle_rupt(&mut self, replaced_pc: u16) {
        debug!("Interrupt Mask: {:x}", self.rupt);
        if let Some(new_pc) = self.take_rupt_request() {
            // yaAGC does NOT clear INTMASK (AllowInterrupt) when taking a
            // RUPT; re-entry is blocked by InIsr (agc_engine.c:2489), which
            // ragc tracks in `is_irupt`. INTMASK is only changed by
            // RELINT/INHINT/GOJAM.

            // Store registers to Save State. ZRUPT = address of the word
            // the RUPT replaced, plus one, so the replaced word re-executes
            // after RESUME (yaAGC: `c(RegZRUPT) = ProgramCounter + 1`,
            // agc_engine.c:2529, where ProgramCounter is the replaced
            // instruction's address). Passed in as an argument because
            // ragc's REG_PC cell is the fork's G5 alias and unreliable at
            // this point in the cycle.
            let val = replaced_pc + 1;
            self.write(REG_PC_SHADOW, val);
            self.write(REG_IR, self.calculate_instr_data());
            self.idx_val = 0;

            // Change the PC to specific interrupt handler code
            self.update_pc(new_pc);
        }
    }

    pub fn execute(&mut self, inst: &AgcInst) -> u16 {
        // TC-trap / rupt-lock monitor LATCH updates, mirroring the
        // per-instruction tail of the stock engine (agc_engine.c:3505-3512):
        //   if (State->InIsr) State->NoRupt = 0; else State->RuptLock = 0;
        //   if (ExecutedTC || TCTransient) State->NoTC = 0;
        //   if (!ExecutedTC) State->TCTrap = 0;
        // ExecutedTC is set by the real TC branch only (agc_engine.c:2631,
        // :2685) — RELINT/INHINT/EXTEND never set it; ragc's TC/TCF mnems
        // are exactly those branches (disasm.rs:151-152 routes k=3/4 to
        // RELINT/INHINT).
        // TCTransient (issue #45) raises a TC-line transient when
        //  (a) a taken BZF is followed by a retire whose word is not
        //      EXTEND (:2585-2587);
        //  (b) RELINT/INHINT retires right after a taken BZF/BZMF
        //      (:2604-2617 — TookBZMF-only edge);
        //  (c) every CS (:2836), DXCH (:2897), TS (:2941) or XCH (:2970)
        //      retires, regardless of operands.
        // A transient clears NoTC exactly like a real TC (:3511).
        self.just_took_bzf = false;
        self.just_took_bzmf = false;
        let exec_tc = matches!(inst.mnem, AgcMnem::TC | AgcMnem::TCF);
        let tc_transient = match inst.mnem {
            AgcMnem::CS | AgcMnem::DXCH | AgcMnem::TS | AgcMnem::XCH => true,
            AgcMnem::RELINT | AgcMnem::INHINT => self.took_bzf || self.took_bzmf,
            _ => self.took_bzf && !matches!(inst.mnem, AgcMnem::EXTEND),
        };
        if self.is_irupt {
            self.nr_latch = false;
        } else {
            self.rl_latch = false;
        }
        if exec_tc || tc_transient {
            self.no_tc_latch = false;
        }
        if !exec_tc {
            self.tc_trap_latch = false;
        }

        let cycles = match inst.mnem {
            AgcMnem::AD => self.ad(&inst),
            AgcMnem::ADS => self.ads(&inst),
            AgcMnem::AUG => self.aug(&inst),
            AgcMnem::BZF => self.bzf(&inst),
            AgcMnem::BZMF => self.bzmf(&inst),
            AgcMnem::CA => self.ca(&inst),
            AgcMnem::CCS => self.ccs(&inst),
            AgcMnem::CS => self.cs(&inst),
            AgcMnem::DAS => self.das(&inst),
            AgcMnem::DCA => self.dca(&inst),
            AgcMnem::DCS => self.dcs(&inst),
            AgcMnem::DIM => self.dim(&inst),
            AgcMnem::DXCH => self.dxch(&inst),
            AgcMnem::DV => self.dv(&inst),
            AgcMnem::EDRUPT => self.edrupt(&inst),
            AgcMnem::EXTEND => {
                self.ec_flag = true;
                self.idx_val = 0x0;
                1
            }
            AgcMnem::INCR => self.incr(&inst),
            AgcMnem::INDEX => {
                let bits = if inst.is_extended() {
                    inst.get_data_bits()
                } else {
                    inst.get_data_bits() & 0o1777
                };
                let v = self.read(bits as usize);
                // Stock IndexValue (agc_engine.c:2851-2862 plain, :2884-2892
                // extended): register-cell sources (k < REG16) load through
                // OverflowCorrected — the bit-trick (V & 037777) | ((V>>1) &
                // 040000) (:1043-1047) that folds bit15 into bit14, e.g.
                // raw -0 0o177777 -> 0o77777 (L099 retire 640 wall: an
                // INDEX 0 off A = -0 must charge +32777, not the raw -1,
                // or the folded instruction lands one word low).
                // Memory-cell sources load the raw mapped word (:2860).
                self.idx_val = if bits < 16 {
                    (v & 0o37777) | ((v >> 1) & 0o40000)
                } else {
                    v
                };
                // Stock INDEX is a PURE read: `IndexValue = *WhereWord`
                // (agc_engine.c:2858-2861) — no AssignFromPointer, so it
                // never triggers the editing read-back normalization that
                // CA/CS/AD/CCS/LXCH/TS perform. Ragc's fetch-side
                // check_editing here wrote phantom normalized values into
                // cells 0o20..=0o23 (L099 retire 2411 wall: INDEX 0020 off
                // CYR cell 020006 silently rewrote the cell to 010003 a
                // full 345 retires before stock's first real read-back at
                // 2756, so the later CCS 0020 folded word dabs()ed the
                // wrong operand).
                2
            }
            AgcMnem::INHINT => self.inhint(&inst),
            AgcMnem::LXCH => self.lxch(&inst),
            AgcMnem::MASK => self.mask(&inst),
            AgcMnem::MP => self.mp(&inst),
            AgcMnem::MSU => self.msu(&inst),
            AgcMnem::QXCH => self.qxch(&inst),
            AgcMnem::RELINT => self.relint(&inst),
            AgcMnem::RESUME => self.resume(&inst),
            AgcMnem::ROR => self.ror(&inst),
            AgcMnem::RAND => self.rand(&inst),
            AgcMnem::READ => self.read_instr(&inst),
            AgcMnem::RXOR => self.rxor(&inst),
            AgcMnem::SU => self.su(&inst),
            AgcMnem::TC => self.tc(&inst),
            AgcMnem::TCF => self.tcf(&inst),
            AgcMnem::TS => self.ts(&inst),
            AgcMnem::WAND => self.wand(&inst),
            AgcMnem::WOR => self.wor(&inst),
            AgcMnem::WRITE => {
                self.write_instr(&inst)
            }
            AgcMnem::XCH => self.xch(&inst),
            _ => {
                warn!("Unimplemented Execution of Instruction: {:?}", inst.mnem);
                self.ec_flag = false;
                self.idx_val = 0x0;
                0
            }
        };
        // stock :3514-3515: TookBZF/TookBZMF latch the branch that was
        // taken on THIS retire, seen by the next instruction's decode.
        self.took_bzf = self.just_took_bzf;
        self.took_bzmf = self.just_took_bzmf;
        cycles
    }

    pub fn print_state(&mut self) {
        info!("=========================================================");
        //debug!("AGCCpu State:");
        info!(
            "A: {:04x} L: {:04x} Q: {:04x} EB: {:04x} FB: {:04x} Z: {:04x} BB: {:04x}",
            self.read(0),
            self.read(1),
            self.read(2),
            self.read(3),
            self.read(4),
            self.read(5),
            self.read(6)
        );
        info!(
            "A': {:04x} L': {:04x} Q': {:04x} Z': {:04x} BB': {:04x} IR: {:04x}",
            self.read(8),
            self.read(9),
            self.read(0xA),
            self.read(0xD),
            self.read(0xE),
            self.read(0xF)
        );
        info!("IntMask: {:x} {:?}", self.rupt, self.gint);
        info!("IR: {:x} | INDEX: {:x}", self.ir, self.idx_val);
    }

    /// yaAGC TriggeredAlarm monitors (agc_engine.c:2006-2298), driven by
    /// scaler-tick phases reported by the timer module. Each monitor arms
    /// on its arm tick, is cleared per retired instruction (execute()),
    /// and trips GOJAM on its check tick if the latch is still set.
    /// Multiple monitors tripping in the same window produce ONE GOJAM
    /// (single TriggeredAlarm flag, agc_engine.c:2240) but each latches
    /// its own CH77 alarm bit.
    fn handle_alarm_monitors(&mut self) {
        // Radar-cycle completion clears the activity bit hardware-side
        // (agc_engine.c:2232 `InputChannel[013] &= ~010`), bypassing
        // CpuWriteIO; the RADARUPT request itself was already folded into
        // the pump's request bits at the tick.
        if self.mem.fetch_timers().take_radar_done() {
            let v = self.read_io(0o13) & !0o10;
            self.inject_input_channel(0o13, v);
        }
        // TIME6 zero-crossing self-disable (agc_engine.c:2196) is a
        // full CpuWriteIO: replay it so the ch13 store and the
        // sw-120 output event match stock.
        if self.mem.fetch_timers().take_t6_clear() {
            let v = self.read_io(0o13) & 0o37777;
            self.write_io(0o13, v);
        }
        let timers = self.mem.fetch_timers();
        let (tc_arm, tc_chk, rl_arm, rl_chk, nw_arm, nw_chk, warn_chg, warn_dec) =
            timers.take_alarm_phases();
        let (sby_sample, sby_entry) = timers.take_standby();
        {
            let tc = self.total_cycles & 0x0000_FFFF_FFFF_FFFF;
            if (1125290..=1125335).contains(&tc) {
                error!(
                    "ALARMPH cyc {} tcA {} tcC {} rlA {} rlC {} nwA {} nwC {} sbyS {} sbyE {} standby {}",
                    tc, tc_arm, tc_chk, rl_arm, rl_chk, nw_arm, nw_chk,
                    sby_sample, sby_entry, timers.is_standby()
                );
            }
        }
        let standby_now = timers.is_standby();
        // AGC-warning filter charge/decay for this tick window
        // (agc_engine.c:2084-2103); the >threshold effect on ch33 is
        // applied inside warning_tick (:1717-1724).
        self.mem.warning_tick(warn_chg, warn_dec);

        // Arm phases (stock :2129-2132 TC, :2110-2112 RuptLock, :2022-2026 NW).
        if tc_arm {
            self.tc_trap_latch = true;
            self.no_tc_latch = true;
        }
        if rl_arm {
            self.rl_latch = true;
            self.nr_latch = true;
        }
        if nw_arm {
            self.nightwatch_armed = true;
        }

        // TriggeredAlarm -> GOJAM (:2240): the timer pump evaluated the
        // monitor latches INSIDE the tick (stock :2113-2144 gates, mirrors
        // fed by `set_alarm_latches`) and billed the handler's
        // `ExtraDelay += 2` (:2261). Consumed here for the trip bookkeeping
        // (alarm counters, ch77 bits) and to queue the restart step.
        let triggered = self.mem.fetch_timers().take_gojam();

        // STANDBY entry = TriggeredAlarm GOJAM without a ch77 bit
        // (agc_engine.c:2030-2046; wake at :2047-2055 raises no alarm).
        if sby_entry {
            debug!("STANDBY: GOJAM");
            self.alarm_ct[5] += 1;
        }
        // Rupt lock check (:2113-2125): still "inside ISR the whole 160 ms"
        // (RuptLock) or "no ISR at all the whole 160 ms" (NoRupt).
        // Every monitor except the standby/warn circuits is gated off
        // during standby (agc_engine.c:2107).
        if rl_chk && !standby_now && (self.rl_latch || self.nr_latch) {
            debug!("RUPTLOCK/NO-RUPT alarm: GOJAM");
            self.alarm_ct[0] += 1;
            self.mem.latch_io_bits(io::CHANNEL_CH77, io::CH77_RUPT_LOCK);
        }
        // TC trap check (:2133-2144): only TCs (TCTrap survived) or no
        // instruction at all (NoTC survived) since the 5ms arm tick.
        if tc_chk && !standby_now && (self.tc_trap_latch || self.no_tc_latch) {
            debug!("TC TRAP alarm: GOJAM");
            self.alarm_ct[2] += 1;
            self.mem.latch_io_bits(io::CHANNEL_CH77, io::CH77_TC_TRAP);
        }
        // HANDRUPT edge check (agc_engine.c:2202-2216): runs on every
        // scaler tick inside the !Standby block. Stock raises
        // InterruptRequests[10] BEFORE the same tick's GOJAM handler, so
        // on a tick that also trips an alarm the request is raised and
        // immediately wiped by the request clear (:2264) — net effect:
        // the traps still disarm, but no HANDRUPT request survives a
        // trip tick (golden sw119 campaign #4 @retire 83603: stock
        // restarts at 04000, a naive post-wipe raise delivers 04050).
        if self.mem.fetch_timers().take_tick() && !standby_now {
            let ch31 = self.read_io(0o31);
            let ch32 = self.read_io(0o32);
            if self.mem.fetch_timers().check_handrupt(ch31, ch32) && !triggered {
                debug!("HANDRUPT: InterruptRequests[10]");
                self.rupt |= 1 << crate::consts::cpu::RUPT_HANDRUPT;
                self.hr_deliver_pending = true;
            }
        }
        // Night watchman check (:2058-2077): NEWJOB (CH 0o67) never
        // accessed between the 0o4000 arm and the 0 wrap. The
        // SbyPressed-sample tick (&7777==0) is the same tick; stock's
        // else branch at :2076 drops NightWatchmanTripped whenever this
        // tick does not trip (the 1.28 s ch77 forced-assert window).
        if nw_chk && !standby_now && self.nightwatch_armed {
            debug!("NIGHT WATCHMAN alarm: GOJAM");
            self.alarm_ct[4] += 1;
            self.mem.latch_io_bits(io::CHANNEL_CH77, io::CH77_NIGHT_WATCHMAN);
            self.mem.fetch_timers().set_nw_tripped(true);
        } else if sby_sample {
            self.mem.fetch_timers().set_nw_tripped(false);
        }
        // SbyPressed sample (:2061): ch32 bit 15 clear at the tick latches
        // the button "held" (the mirror clear at :1990 is per-cycle in the
        // timer pump and already ran for the tick's own call).
        if sby_sample && (self.read_io(0o32) & 0o20000) == 0 {
            self.mem.fetch_timers().set_sby_pressed();
        }

        // TriggeredAlarm -> GOJAM (:2240). Queued before the next step can
        // deliver any pending RUPT: step_unprogrammed pops GOJ first and
        // handle_goj zeroes the request register (agc_engine.c:2263-2265
        // clears every InterruptRequests[i] inside the same handler).
        // The request-register clear is also applied HERE, at trip time:
        // in stock, the alarm monitors (:2129-2144) and the GOJAM handler
        // (:2240-2298) both run BEFORE the timer increments (:2158-2191)
        // of the same tick and far before the delivery check (:2489), so
        // a timer overflow on the very tick that trips the TC trap has
        // its request wiped before it can ever be delivered (Comanche055
        // @cycle 3414: TIME5 wraps on the TC-trap check tick; stock
        // restarts with Q=Z=0, a late alarm would instead deliver
        // RUPT2 at 04010).
        if triggered {
            let tc = self.total_cycles & 0x0000_FFFF_FFFF_FFFF;
            if (1125290..=1125335).contains(&tc) {
                error!(
                    "GOJFIRE cyc {} sbyE {} rl {} nr {} tcl {} ntc {} nw {} rlchk {} tcchk {} nwchk {}",
                    tc,
                    sby_entry,
                    self.rl_latch,
                    self.nr_latch,
                    self.tc_trap_latch,
                    self.no_tc_latch,
                    self.nightwatch_armed,
                    rl_chk,
                    tc_chk,
                    nw_chk
                );
            }
            self.set_unprog_seq(AgcUnprogSeq::GOJ);
            self.rupt = 0;
        }
    }

    /// Feed one unprogrammed counter increment from the environment
    /// (PIPA ΔV pulses, CDU angle pulses...) into the counter hardware.
    /// See `AgcMem::unprogrammed_increment` for the stock law
    /// (agc_engine.c `UnprogrammedIncrement` :1572-1625); CDU axis cells
    /// 0o32-0o34 are pulse-scheduled through the mechanical FIFO, so the
    /// cell only moves at the hardware cadence during subsequent pumps.
    pub fn unprogrammed_increment(&mut self, counter: usize, inc_type: u8) {
        self.mem.unprogrammed_increment(counter, inc_type);
    }

    /// Signed pulses still queued in the mechanical CDU FIFOs serving
    /// cells 0o32-0o34 (`AgcMemoryMap::cdu_inflight`).
    pub fn cdu_inflight(&self) -> [i16; 3] {
        self.mem.cdu_inflight()
    }

    /// Consume CDU service cycles/pulses accumulated by the timer pumps
    /// since the last take (stock :1997-2002 charges one real MCT per
    /// serviced pulse and edits the counter cell with a plain wrap —
    /// CounterPCDU/MCDU are ordinary Assign writes, agc_engine.c:1249-1276).
    /// Returns the extra real cycles to bill for them.
    fn take_cdu_charge(&mut self) -> u16 {
        let cdu_cycles = self.mem.fetch_timers().take_cdu_cycles();
        let cdu_pending = self.mem.fetch_timers().take_cdu_pending();
        for (i, d) in cdu_pending.iter().enumerate() {
            if *d != 0 {
                let cell = 0o32 + i;
                let cur = self.mem.read(cell) as i32;
                self.mem.write(cell, ((cur + *d as i32) as u16) & 0o77777);
            }
        }
        cdu_cycles
    }

    fn update_cycles(&mut self, cycles: u16, adv: (bool, bool)) {
        // Pump the timer hardware first: a scaler tick inside this
        // instruction's window bills yaAGC ExtraDelay stall cycles
        // (agc_engine.c:1964-1967, :2158-2191) which are REAL machine
        // cycles — Night Watchman, DOWNRUPT deadlines and uptime all
        // count them (CycleCounter++ at :1906 runs on every engine call).
        // sw-120: UpdateDSKY samples ch11 (KEY REL / OPER ERR / TEMP /
        // VN FLASH) and ch30 (TEMP bit 15) every cycle (agc_engine.c
        // :1707-1716). Those registers only change at retire/inject
        // boundaries, so this per-window snapshot is exact per MCT.
        let (ch11_snap, ch30_snap) = (self.mem.read_io(0o11), self.mem.read_io(0o30));
        let timers = self.mem.fetch_timers();
        timers.set_dsky_inputs(ch11_snap, ch30_snap);
        // Timer request bits (T6=1, T5=2, T3=3, T4=4, DOWNRUPT=8) land in
        // the request register; bit 0 is never an interrupt.
        let trupt = (timers.pump_mcts(cycles, &mut self.unprog, adv) & !0x0001) as u16;
        let stall = timers.take_stall();
        // CDU pulses serviced inside this window: each drains one FIFO
        // pulse that consumed a real MCT (stock :1997-2002 early-return),
        // and the pending pulses edit their counter cell (see
        // take_cdu_charge).
        let cdu_cycles = self.take_cdu_charge();

        let real = cycles + stall + cdu_cycles;
        self.rupt |= trupt;
        self.mct_counter += real as f64 * 12.0;
        self.total_cycles += real as usize;
        debug!("TotalCyles: {:?}", self.total_cycles * 12);

        // Alarm monitors read the scaler-phase hits accumulated by the
        // pump above (and by any prescan pump_cycles window since the
        // last consume); phase hits are order-insensitive across a window
        // because no instruction retires inside a tick's stall drain.
        self.handle_alarm_monitors();
        // Commit downlink-pair arming done by software writes inside this
        // instruction: stock stamps DownruptTime on the window's last
        // engine call, after the full window + stalls were billed
        // (CycleCounter++ at :1906 precedes dispatch at :2590).
        self.mem.fetch_timers().end_exec_window();
    }

    fn step_unprogrammed(&mut self) -> u16 {
        let instr = self.unprog.pop_front().unwrap();
        // GOJ is not an MCT window: the GOJAM handler ran inside the tick
        // call, and its two ExtraDelay units (:2261) drain on the two
        // following real calls at the :1978 early-out (accumulation only,
        // no CDU gate, no tick block). The next fetch lands on the 04000
        // restart vector, like stock's N+3 call (@5974 restart: tick at
        // 5974, drains 5975/5976, setup 5977).
        if matches!(instr, AgcUnprogSeq::GOJ) {
            {
                let tc = self.total_cycles & 0x0000_FFFF_FFFF_FFFF;
                if (5960..=5990).contains(&tc) || (1125720..=1125800).contains(&tc) || (330..=360).contains(&tc) {
                    error!("GOJ-STEP cyc {} SC1 {:05o}", tc, self.read_io(0o35));
                }
            }
            let (drained, drupt) = self.mem.fetch_timers().drain_pending(&mut self.unprog);
            self.rupt |= drupt & !0x0001;
            self.total_cycles += drained as usize;
            self.mct_counter += drained as f64 * 12.0;
            self.handle_goj();
            return drained;
        }
        let rupt_fill =
            matches!(instr, AgcUnprogSeq::RUPT) && core::mem::take(&mut self.rupt_fill_only);
        let cycles = match instr {
            AgcUnprogSeq::TCSAJ => 2,
            AgcUnprogSeq::STORE => 2,
            AgcUnprogSeq::FETCH => 2,
            // RUPT entry cost, verified against yaAGC: taking an interrupt
            // consumes the replaced instruction's fetch cycle (the step
            // that detects the request charges 0 MCT for it) plus one fill
            // cycle, which yaAGC adds via `State->ExtraDelay++`
            // (agc_engine.c:2539-2541; the "two extra MCTs" comment at
            // agc_engine.c:2499-2500 counts fetch+fill together). Training
            // manual p.44's "3 MCT" is fetch + ZRUPT fill + BRUPT fill;
            // yaAGC's engine burns exactly 2 ticks per entry (detection
            // tick where the replaced instruction would have run, then the
            // ExtraDelay tick). ragc's dispatch(0) + RUPT(2) matches that
            // 2-tick cost; raising this to 3 would desync instruction
            // traces from the oracle by 1 MCT per interrupt.
            AgcUnprogSeq::RUPT => {
                if rupt_fill {
                    // Delivery already billed on the replaced
                    // instruction's setup call: only the fill cycle
                    // (:2539 ExtraDelay++, :1978 early-out call — no
                    // tick block, no delivery check) is owed.
                    1
                } else {
                    2
                }
            }
            _ => 1,
        };

        // Update Timers based on instruction MCTs. Checker-advance
        // pattern: RUPT = hijack call (reaches :1997, advances the CDU
        // checker) + one ED drain call (:1978 early-out, no check).
        let adv = match instr {
            AgcUnprogSeq::RUPT => {
                if rupt_fill {
                    (false, false)
                } else {
                    (true, false)
                }
            }
            _ => (false, false),
        };
        self.update_cycles(cycles, adv);

        if !self.rupt_disabled() {
            self.rupt |= self.mem.check_interrupts();
            if self.rupt_pending() == true && !self.goj_queued() {
                debug!("Handling Interrupt: {:?} {:x}", self.gint, self.rupt);
                let replaced_pc = (self.read(REG_PC) & 0xFFFF) as u16;
                self.handle_rupt(replaced_pc);
                self.is_irupt = true;

                self.set_unprog_seq(AgcUnprogSeq::RUPT);
                let inst_data = self.calculate_instr_data();

                let addr: usize = replaced_pc as usize;
                let i = disasm(addr as u16, inst_data).unwrap();
                debug!("{:x?}++++", i);
            }
        }

        if rupt_fill {
            // Raw-MCT ledger (what step() returns and the goldens sum):
            // the RUPT entry's full 2-MCT cost, fetch + fill. The real
            // fetch/delivery call was already billed to total_cycles by
            // the replaced instruction's setup pump; this step only
            // pumped the fill call (cycles = 1).
            return 2;
        }

        cycles
        //// Check for any interrupts to service at the beginning of
        //// the step process, if we are allowed
        //self.print_state();
        //
        //let mut inst_data = self.ir + self.idx_val;
        //if self.ec_flag {
        //    inst_data = inst_data | 0x8000;
        //}
        //
        //let addr : usize = ((self.read(REG_PC) & 0xFFFF)) as usize;
        //let i = disasm(addr as u16, inst_data).unwrap();
        //info!("{:x?}------", i);
    }

    fn step_programmed(&mut self) -> u16 {
        // Decode the pending instruction up front: the timer-phasing
        // prescan below needs its MCT cost, and the interrupt check that
        // used to precede the decode does not depend on it.
        let inst_data = self.calculate_instr_data();

        let addr: usize = (self.read(REG_PC) & 0xFFFF) as usize;
        let i = disasm(addr as u16, inst_data).unwrap();

                // yaAGC's interrupt gate refuses to replace raw instruction words
        // 3, 4, and 6 (BZF/BZMF/EXTEND microcode entries): the delivery
        // condition at agc_engine.c:2489-2491 ends with
        // `Instruction != 3 && Instruction != 4 && Instruction != 6`. With
        // a request pending, those instructions retire untouched and the
        // vector replaces a LATER instruction instead. The following
        // extended instruction is shielded too — its first call sees
        // `!State->ExtraCode` fail in the same gate — which ragc already
        // models via rupt_disabled()'s ec_flag term. Without this
        // exemption the scripted DOWNRUPT (batch 89, LUMINARY131 golden
        // sw116_l131_scripted_yaagc_200k.txt @retire 3020) replaced the
        // EXTEND@07135 where stock retired it plus its extended operand
        // and replaced the op after them.
        let ruetable = !matches!(inst_data, 3 | 4 | 6);

        // HANDRUPT replacement (see hr_deliver_pending): the fire tick
        // lives in the PREVIOUS window; stock's delivery check on the
        // call right after the tick (:2489, gate !InIsr && INTMASK &&
        // !ExtraCode && !Overflow) lands on this instruction's setup
        // call, so it is replaced before executing.
        if self.hr_deliver_pending {
            self.hr_deliver_pending = false;
            if !self.rupt_disabled() && ruetable && self.rupt_pending()
                && !self.goj_queued()
            {
                debug!("HANDRUPT next-call delivery replaces {:05o}", addr);
                let replaced_pc = (self.read(REG_PC) & 0xFFFF) as u16;
                self.handle_rupt(replaced_pc);
                self.is_irupt = true;
                self.set_unprog_seq(AgcUnprogSeq::RUPT);
                return 0;
            }
        }

        // Poll IO peripherals (DSKY keys, downlink) so their requests
        // arrive on ordinary instruction boundaries too, not just after
        // unprogrammed sequences. Request latching is unconditional in
        // stock (agc_engine.c:1894 runs every call); only the delivery/
        // replacement below is gated.
        if !self.rupt_disabled() {
            self.rupt |= self.mem.check_interrupts();
        }

        // Stock setup-call-before-dispatch (issue #61): every instruction
        // slot opens with a real engine call that runs accumulation
        // (:1947), the ED (:1978) and PD (:1988) early-outs, SBY (:1990),
        // the CDU gate (:1997), the scaler tick block (:2020-2328) and the
        // delivery check (:2503) BEFORE the PendFlag setup at :2565 — and
        // the instruction itself only executes on a LATER call. Serve that
        // first real call here, before executing: a timer request raised on
        // this call reaches :2503 with PendFlag still 0 and replaces this
        // instruction (l131 @1920: TIME4 tick on 06101's setup call
        // replaces 06101, RET-INT @1921). A tick on a later call of the
        // window (PendFlag=1) defers delivery past this step's retire: the
        // head check of the NEXT step performs it, replacing the next
        // instruction (c055 wall @1125760: tick on 06223's AllDone call,
        // 06223 retires, RET-INT @1125762 replaces 06224). This supersedes
        // the lead-1 phasing prescan, which could only simulate this call.
        {
            let (ch11_snap, ch30_snap) = (self.mem.read_io(0o11), self.mem.read_io(0o30));
            let timers = self.mem.fetch_timers();
            timers.set_dsky_inputs(ch11_snap, ch30_snap);
            let pre_rupt =
                (timers.pump_mcts(1, &mut self.unprog, (true, true)) & !0x0001) as u16;
            let pre_stall = timers.take_stall();
            let pre_cdu = self.take_cdu_charge();
            let pre_real = 1 + pre_stall + pre_cdu;
            self.rupt |= pre_rupt;
            self.total_cycles += pre_real as usize;
            self.mct_counter += pre_real as f64 * 12.0;
            // Stock runs the alarm monitors (and the GOJAM they trigger)
            // inside the tick block (:2129-2144 / :2240), before the
            // delivery check of the SAME call.
            self.handle_alarm_monitors();
            if self.goj_queued() {
                // GOJAM ran inside the setup call; its ExtraDelay units
                // drain on the GOJ step. No retire, no delivery (the
                // handler cleared the requests, :2254-2298). The step's
                // ledger return stays 0: like the delivery step, its
                // real call is billed to total_cycles by the pre-pump,
                // outside the raw-MCT batch ledger the goldens pin.
                return 0;
            }
        }

        // Check for any interrupts to service at the beginning of
        // the step process, if we are allowed
        if !self.rupt_disabled() && ruetable {
            // yaAGC timer phasing (issue #43): the scaler/DOWNRUPT blocks
            // run at the TOP of every machine cycle (agc_engine.c:1894-1898
            // and :2006-2199, before the execute section). If a timer event
            // lands on any cycle of a multi-MCT instruction BEFORE its
            // final executing cycle, the end-of-cycle interrupt check
            // supersedes that instruction: it never executes and
            // ZRUPT = its address + 1. Retread50 @instruction 238 is the
            // golden case: the 16th scaler tick lands on the first MCT of
            // the 2 MCT `CCS 1050` at 0o5012, TIME3 wraps 0o37777->0
            // raising RUPT3 (agc_engine.c:2156-2167), and yaAGC replaces
            // the CCS (A keeps its old value) instead of letting it retire.
            // Without this prescan ragc delivers the same RUPT3 one
            // instruction late, because pump_mcts only ran after retire.
            // The window is exactly ONE cycle for every instruction: the
            // interrupt check at :2489 runs before the instruction's OWN
            // setup at :2550, so a tick landing on the first cycle of the
            // slot defers setup via the :2307 return and the check on the
            // following cycle replaces it (1-MCT: the tick's return skips
            // the exec cycle outright). Ticks landing on any LATER cycle
            // of a multi-MCT slot cannot replace it: PendFlag (set by the
            // setup) suppresses the check on the exec cycle (:2490 vs the
            // :2566 clear), so the instruction retires and the NEXT one
            // is replaced. Retread50 goldens: ev@238 (2-MCT CCS 05012
            // replaced by TIME3 tick on its first cycle) and ev@3466
            // (1-MCT 05014 replaced, TIME4 tick on its only cycle).
            let lead = 1u16;
            // EXPERIMENT (issue #61 cycle 2): disable the phasing prescan.
            let prescan_needed = false;
            let _ = lead;
            if prescan_needed && self.mem.fetch_timers().event_due_within(lead) {
                let _tc = self.total_cycles & 0x0000_FFFF_FFFF_FFFF;
                if (5965..=5985).contains(&_tc) || (1125720..=1125800).contains(&_tc) {
                    error!(
                        "PRESCAN cyc {} z {:05o} acc {}",
                        _tc,
                        self.read(REG_PC),
                        self.mem.fetch_timers().scaler_mcts
                    );
                }
                // The timer hardware consumes the leading cycles of the
                // replaced instruction's slot (yaAGC burns them before the
                // replacement check fires: accumulation :1933 and the tick
                // block :2006 run every call). Charge EXACTLY those `lead`
                // real cycles — pumping or charging the full `mct` window
                // ran the timer accumulation 1-2 cycles ahead of the
                // ledger per prescan replacement, which made the next
                // timer tick land on the following instruction's SETUP
                // cycle and replaced an instruction yaAGC retires
                // (PendFlag suppresses the check on exec cycles,
                // agc_engine.c:2489-2491 vs :2566) — issue #43 ev@2900.
                let timers = self.mem.fetch_timers();
                // Pump the `lead` cycles, then every billed stall cycle as
                // its own real cycle: yaAGC burns the whole ExtraDelay
                // drain BEFORE the check that performs the replacement
                // (early-out :1964 precedes the check :2489), and the tick
                // cycle itself is already one of the `lead` pumped — its
                // billed unit (consumed at :2307) must NOT be charged
                // again (issue #43: double-charge added +1 cycle per RUPT
                // entry, TIME3/TIME4 goldens at 426/4479).
                self.rupt |=
                    (timers.pump_cycles(lead, &mut self.unprog) & !0x0001) as u16;
                let mut spent = lead;
                while timers.stall_pending() {
                    self.rupt |=
                        (timers.pump_cycles(1, &mut self.unprog) & !0x0001) as u16;
                    spent += 1;
                }
                self.total_cycles += spent as usize;
                self.mct_counter += spent as f64 * 12.0;
                // Stock per-tick order: alarm monitors and the GOJAM they
                // trigger run BEFORE the interrupt-delivery check of the
                // same cycle (:2129-2144 / :2240 before :2489). The prescan
                // just pumped the tick that raised both the alarm phase
                // and (maybe) a timer request; let the monitors fire and
                // wipe their requests before the delivery below sees them
                // (Comanche055 @3414: TIME5 wrap + TC-trap check on the
                // same tick — stock GOJAMs, never delivers RUPT2).
                self.handle_alarm_monitors();
                if self.goj_queued() {
                    // Stock's GOJAM runs INSIDE the tick call
                    // (agc_engine.c:2254-2298: Z=04000, request clear,
                    // ED+=2) and that call ends at the :2321-2327 drain
                    // without ever fetching; the prescan's lead cycle plus
                    // the stall-drain loop above already billed every one
                    // of those real calls. Retiring the pending
                    // instruction here would burn an MCT stock never
                    // spent (its Z was overwritten): return without a
                    // retire; the queued GOJ step runs handle_goj().
                    return 0;
                }
            }

            if self.rupt_pending() == true && !self.goj_queued() {
                debug!("Handling Interrupt: {:?} {:x}", self.gint, self.rupt);
                let replaced_pc = (self.read(REG_PC) & 0xFFFF) as u16;
                // The setup call just pumped above IS stock's delivery
                // call (:2503 after the tick block): its real cycle is
                // already billed, so the RUPT sequence owes only the
                // fill cycle (:2539 ExtraDelay++).
                self.rupt_fill_only = true;
                self.handle_rupt(replaced_pc);
                self.is_irupt = true;

                self.set_unprog_seq(AgcUnprogSeq::RUPT);
                let inst_data = self.calculate_instr_data();

                let addr: usize = replaced_pc as usize;
                let i = disasm(addr as u16, inst_data).unwrap();
                debug!("{:x?}++++", i);

                return 0;
            }
        }

        // Check for any interrupts to service at the beginning of
        // the step process, if we are allowed
        //self.print_state();

        let next_pc = ((addr + 1) & 0xFFFF) as u16;
        //self.reg_write(REG_PC, next_pc);
        //self.ir = self.read(next_pc as usize);
        self.update_pc(next_pc);

        //debug!("PC: {:04x} {:04x} {:04x}", addr, self.ir, self.idx_val);
        self.idx_val = 0;

        // Stock pend model (agc_engine.c:2565-2577): the timing tables
        // (:495-517) reserve `i` real calls AFTER the setup call; the
        // instruction dispatches on the LAST of them (:2580 clears
        // PendFlag, :3503 gates the execute section). That final call
        // passes the PD early-out (:1988), runs the SBY check (:1990),
        // the CDU serve (:1997) and the scaler tick block (:2020)
        // BEFORE the dispatch — so a CDU pulse due on the exec call
        // lands in its counter cell before the instruction reads it.
        // c055 retire 800202 `CCS 00034`: stock dabs()ed 014276 (the
        // exec call served the queued PCDU first); rag served it after
        // the effect and read 014275. Pre-serve the exec call for the
        // two-call (timing value 1) instructions; the ledger charge
        // still lands outside the batch `cycles` return, and multi-call
        // instructions (MUL/DIV: timing 2/5) keep the old post-effect
        // pump (their middle calls are PD drains that never reach the
        // CDU gate, and their cost is not visible before execute).
        let pend1 = {
            // InstructionTiming / ExtracodeTiming, agc_engine.c:495-517.
            const IT: [u16; 32] = [
                0, 0, 0, 0, 1, 0, 0, 0, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1,
                1, 1, 1, 1, 1, 1,
            ];
            const ET: [u16; 32] = [
                1, 1, 1, 1, 5, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 0,
                0, 0, 2, 2, 2, 2,
            ];
            let q = ((inst_data & 0o77777) >> 10) as usize;
            (if self.ec_flag { ET } else { IT })[q] == 1
        };

        if self.ec_flag {
            match i.mnem {
                AgcMnem::INDEX => {}
                _ => {
                    self.ec_flag = false;
                }
            }
        }

        //self.ir = self.read(next_pc as usize);
        self.mem.fetch_timers().begin_exec_window();
        if pend1 {
            // Serve the exec call (stock's post-PD call: SBY, CDU gate,
            // scaler block) with the window's edge phasing.
            let (ch11_snap, ch30_snap) = (self.mem.read_io(0o11), self.mem.read_io(0o30));
            let timers = self.mem.fetch_timers();
            timers.set_dsky_inputs(ch11_snap, ch30_snap);
            let trupt =
                (timers.pump_mcts(1, &mut self.unprog, (false, true)) & !0x0001) as u16;
            let stall = timers.take_stall();
            let cdu_cycles = self.take_cdu_charge();
            let real = 1 + stall + cdu_cycles;
            self.rupt |= trupt;
            self.total_cycles += real as usize;
            self.mct_counter += real as f64 * 12.0;
            self.handle_alarm_monitors();
            if self.goj_queued() {
                // GOJAM ran inside the exec call's tick block (:2267
                // overwrites Z, :2321 returns before the dispatch): the
                // instruction neither executes nor retires; every real
                // call of the window is already billed. Ledger return 0,
                // the queued GOJ step runs handle_goj().
                return 0;
            }
        }
        let cycles = self.execute(&i);
        if pend1 {
            if cycles != 2 {
                error!(
                    "PEND-MISMATCH pc {:05o} data {:06o} table=2 handler={}",
                    addr, inst_data, cycles
                );
            }
            self.mem.fetch_timers().end_exec_window();
        } else {
            // The window's first real call (the setup call) was already
            // served and billed by the pre-pump above; pump the rest.
            let rest = cycles.saturating_sub(1);
            self.update_cycles(rest, (false, true));
        }
        cycles
    }

    pub fn step(&mut self) -> u16 {
        // Mirror the alarm latches into the timer's TriggeredAlarm
        // evaluation (agc_engine.c:2113-2144) BEFORE anything can retire:
        // stock evaluates the monitors inside every scaler tick, and the
        // calls of this step's window sit strictly before its dispatch,
        // so they see exactly this latch state. (Arms are mirrored
        // directly inside increment_scaler.)
        let timers = self.mem.fetch_timers();
        timers.set_alarm_latches(
            self.rl_latch || self.nr_latch,
            self.tc_trap_latch || self.no_tc_latch,
            self.nightwatch_armed,
        );
        // STANDBY freeze: stock returns at agc_engine.c:2318-2320 after
        // the scaler block — the tick/standby/warn hardware keeps
        // running, no instruction executes, no interrupt is delivered.
        // Queued unprogrammed sequences (the entry GOJAM itself) drain
        // first: stock sets Z=4000 inside the entry call, before
        // execution can freeze.
        if self.unprog.is_empty() && self.mem.fetch_timers().is_standby() {
            self.update_cycles(1, (true, true));
            return 0;
        }
        // Check to see if we have an unprogrammed sequence instruction
        // that was performed. If we did, create a bubble before executing
        if self.unprog.len() > 0 {
            //info!("StepUnprogrammed");
            self.step_unprogrammed()
        }
        else {
            // Execute Stepped programm and update timers based
            // on instruction MCTs
            self.step_programmed()
        }
    }
}

#[cfg(test)]
mod cpu_tests {
    use crate::cpu;
    use crate::instr::tests::init_agc;
    use std::println;

    ///
    /// ## READ_DP() Unit test - RAM Address
    ///
    /// The following test will perform specific corner case testing of loading
    /// (reading) a Double Precision value from a specific location in RAM. The
    /// test will verify the functionality of both WORD with same and different
    /// sign values.
    ///
    #[test]
    fn cpu_read_dp_ram_tests() {
        let mut cpu = init_agc();
        let setup = [
            // Standard 14bit | 14 bit with the same positive and negative signs
            (0o37777, 0o37777, 0o1777777777),
            // Testing Positive Upper and Negative Lower Values and their
            // double positive counterpart
            (0o37777, 0o40000, 0o1777700001),
            (0o37776, 0o00001, 0o1777700001),
            (0o17777, 0o40000, 0o777700001),
            (0o17776, 0o00001, 0o777700001),
            // Testing Standard Negative / Negative Signs
            (0o77777, 0o77777, 0o3777777777),
            (0o67777, 0o77777, 0o3377777777),
            // Testing Negative Upper and Positive Lower values and their
            // double negative counterpart. All expectations below were
            // cross-verified against a verbatim port of yaAGC SpToDecent
            // (agc_engine.c:1069-1127), exhaustively compared against
            // read_dp over all 2^30 (upper, lower) pairs. The previously
            // commented-out claims of 0o3377777777 for (0o67776, 0o00000)
            // and 0o3400000000 for (0o67777, 0o00000) were wrong: yaAGC
            // yields 0o3377737777 and 0o3377777777 respectively (a zero
            // lower word simply adopts the upper's sign).
            (0o67776, 0o00000, 0o3377737777),
            (0o67777, 0o00000, 0o3377777777),
            (0o70000, 0o40000, 0o3400000000),

            // Positive and negative zeros. yaAGC SpToDecent follows the DV
            // convention: when the upper word is +/-0, the overall sign is
            // the sign of the lower word. So (-0, +0) reads as +0. ragc's
            // read_dp previously returned -0 for that pair; fixed.
            (0o77777, 0o00000, 0o0),
            (0o00000, 0o00000, 0o0),
            (0o77777, 0o77777, 0o3777777777),
            (0o00000, 0o77777, 0o3777777777),
        ];

        for (rega, regl, expect_val) in setup.iter() {
            cpu.reset();
            cpu.write(0o200, *rega);
            cpu.write(0o201, *regl);
            std::println!("read_dp: Testing {:o} {:o} => {:o}", rega, regl, expect_val);
            assert_eq!(cpu.read_s15(0o200), *rega);
            assert_eq!(cpu.read_s15(0o201), *regl);

            let a = cpu.read_dp(0o200);
            std::println!("Reading: {:o}", a);
            assert_eq!(a, *expect_val);
        }
    }

    /// ## READ_DP() Unit test - REG Address
    ///
    /// The following test will perform specific corner case testing of loading
    /// (reading) a Double Precision value from a specific location in register
    /// space. The test will verify the functionality of both WORD with same and
    /// different sign values, and the use of a 16-bit register
    #[test]
    fn cpu_read_dp_rega_tests() {
        let mut cpu = init_agc();
        let setup = [
            // Standard 14bit | 14 bit with the same positive and negative signs
            (0o37777, 0o37777, 0o1777777777),
            // Testing Positive Upper and Negative Lower Values and their
            // double positive counterpart
            (0o37777, 0o40000, 0o1777700001),
            (0o37776, 0o00001, 0o1777700001),
            (0o17777, 0o40000, 0o777700001),
            (0o17776, 0o00001, 0o777700001),
            // Testing Standard Negative / Negative Signs
            (0o77777, 0o77777, 0o3777777777),
            (0o67777, 0o77777, 0o3377777777),
            // Testing Negative Upper and Positive Lower values and their
            // double negative counterpart, plus the +/- zero combinations.
            // Expectations cross-verified against a verbatim port of yaAGC
            // SpToDecent (agc_engine.c:1069-1127); see cpu_read_dp_ram_tests
            // for details.
            (0o67777, 0o00000, 0o3377777777),
            (0o70000, 0o40000, 0o3400000000),
            (0o67777, 0o00001, 0o3400000000),
            (0o77777, 0o00000, 0o0),
            (0o00000, 0o77777, 0o3777777777),
        ];

        for (rega, regl, expect_val) in setup.iter() {
            cpu.reset();
            cpu.write_s15(cpu::REG_A, *rega);
            cpu.write_s15(cpu::REG_L, *regl);
            std::println!("read_dp: Testing {:o} {:o} => {:o}", rega, regl, expect_val);
            assert_eq!(cpu.read_s15(cpu::REG_A), *rega, "Readback failed for REGA");
            assert_eq!(cpu.read_s15(cpu::REG_L), *regl, "Readback failed for REGL");
            let a = cpu.read_dp(cpu::REG_A);
            //std::println!("Reading: {:o}", a);
            assert_eq!(a, *expect_val, "Readback failed for read_dp");
        }
    }

    /// ## WRITE_DP() Unit test - REG Address
    ///
    /// The following test will perform specific corner case testing of writing
    /// a Double Precision value to a specific location in register space. The
    /// test will verify the use of a 16-bit register
    #[test]
    fn cpu_write_dp_rega_tests() {
        let mut cpu = init_agc();
        let setup = [
            // Standard 14bit | 14 bit with the same positive and negative signs
            (0o37777, 0o37777, 0o1777777777),
            (0o177777, 0o77777, 0o3777777777),
        ];

        for (expect_a, expect_l, val) in setup.iter() {
            cpu.reset();
            cpu.write_dp(cpu::REG_A, *val);
            std::println!(
                "read_dp: Testing {:o} => {:o} {:o}",
                *val, *expect_a, *expect_l
            );
            assert_eq!(cpu.read(cpu::REG_A), *expect_a);
            assert_eq!(cpu.read(cpu::REG_L), *expect_l);
            assert_eq!(*val, cpu.read_dp(cpu::REG_A));
        }
    }

}

#[cfg(test)]
mod goj_and_boot_tests {
    use super::AgcUnprogInstr;
    use crate::consts::cpu::REG_PC;
    use crate::cpu::AgcCpu;
    use crate::mem::periph::AgcIoPeriph;
    use crate::mem::AgcMemoryMap;
    use heapless::spsc::Queue;

    struct NoPeriph;
    impl AgcIoPeriph for NoPeriph {
        fn read(&self, _channel_idx: usize) -> u16 {
            0o00000
        }
        fn write(&mut self, _channel_idx: usize, _value: u16) {}
        fn is_interrupt(&mut self) -> u16 {
            0o00000
        }
    }

    ///
    /// GOJ (restart) must reset the IO channels listed in Memo #340 using
    /// their octal channel numbers. Before the fix, the channel numbers were
    /// written as decimal literals, so e.g. channel 0o12 was never cleared
    /// and reading channel 33 decimal (0o41, nonexistent) flooded the log
    /// with "Unknown IO Channel: 41" on every GOJ.
    ///
    #[test]
    fn goj_clears_io_channels_octal() {
        let mut rupt_queue: Queue<u8, 8> = Queue::new();
        let (rupt_tx, _rupt_rx) = rupt_queue.split();

        let mm = AgcMemoryMap::new_blank(rupt_tx);
        let mut cpu = AgcCpu::new(mm);

        cpu.write_io(0o11, 0o177777); // DSALMOUT
        cpu.write_io(0o12, 0o177777); // CHAN12
        cpu.write_io(0o14, 0o177777); // CHAN14

        cpu.handle_goj();

        assert_eq!(cpu.read_io(0o11), 0o00000, "DSALMOUT not cleared by GOJ");
        assert_eq!(cpu.read_io(0o12), 0o00000, "CHAN12 not cleared by GOJ");
        assert_eq!(cpu.read_io(0o14), 0o00000, "CHAN14 not cleared by GOJ");
        assert_eq!(cpu.read(REG_PC), 0x800, "GOJ must restart at 0x800");
    }

    ///
    /// The Validation ROM must boot and make real progress: the PC visits
    /// many distinct addresses and eventually parks in the ERRORDSP
    /// PRONWAIT checkpoint loop, which polls the PRO key via
    /// EXTEND READ CH32. Note ragc's linear address map is not the AGC
    /// octal map (ROM words are big-endian with parity in bit 0 and the
    /// fixed-module banks are reordered), so the PRONWAIT location is
    /// located by scanning ROM for its word signature:
    /// CS NEWJOB / EXTEND / READ CH32.
    /// Regression test for issue #1, where a dead (all-zero) ROM image
    /// pinned Z to 0 with a `TC 0` self-loop.
    ///
    #[test]
    fn validation_rom_boots_to_pronwait() {
        let mut rupt_queue: Queue<u8, 8> = Queue::new();
        let (rupt_tx, _rupt_rx) = rupt_queue.split();

        let mut downrupt = NoPeriph;
        let mut dsky = NoPeriph;
        let mm = AgcMemoryMap::new(
            ragc_ropes::VALIDATION_ROPE,
            &mut downrupt,
            &mut dsky,
            rupt_tx,
        );
        let mut cpu = AgcCpu::new(mm);
        cpu.reset();

        // Locate all copies of the PRONWAIT loop: CS NEWJOB / EXTEND / READ CH32
        let mut pronwaits = [0u16; 8];
        let mut n_pronwait = 0usize;
        let mut z = 0x800usize;
        while z < 0xFFF - 2 && n_pronwait < pronwaits.len() {
            if cpu.read(z) == 0o40067
                && cpu.read(z + 1) == 0o00006
                && cpu.read(z + 2) == 0o00032
            {
                pronwaits[n_pronwait] = z as u16;
                n_pronwait += 1;
            }
            z += 1;
        }
        if n_pronwait == 0 {
            panic!("PRONWAIT signature not found in ROM image");
        }

        // Bitset of visited PC values (16-bit address space)
        let mut seen = [0u64; 1024];
        let mut unique: u32 = 0;
        let mut pronwait_streak: u32 = 0;
        let mut parked_at: u64 = 0;
        let mut steps: u64 = 0;
        while steps < 40_000_000 {
            cpu.step();
            steps += 1;
            let z = cpu.read(REG_PC) & 0xFFFF;
            if (seen[(z >> 6) as usize] & (1u64 << (z & 63))) == 0 {
                seen[(z >> 6) as usize] |= 1u64 << (z & 63);
                unique += 1;
            }
            // PRONWAIT loop is 6 instructions long; a long run of samples
            // inside the loop region means the checkpoint display is parked
            // waiting for the PRO key (correct headless behavior). The
            // streak resets on timer RUPTs servicing the DSKY display,
            // hence the modest threshold.
            if pronwaits[..n_pronwait]
                .iter()
                .any(|p| z >= *p && z <= *p + 7)
            {
                pronwait_streak += 1;
                if pronwait_streak > 150 {
                    parked_at = steps;
                    break;
                }
            } else {
                pronwait_streak = 0;
            }
        }

        assert!(
            parked_at > 0,
            "Validation suite never parked in the ERRORDSP PRONWAIT loop (steps={}, unique Z={}, pronwait copies={:?})",
            steps,
            unique,
            &pronwaits[..n_pronwait]
        );
        assert!(
            unique >= 100,
            "Validation suite made too little progress: unique Z={}",
            unique
        );
        // The suite's final act (Validation.agc, after test 65) is
        // `CA MAXERR / TS ERRNUM / CA ZEROES / TS ERRSUB / TC ERRORDSP`,
        // i.e. park in ERRORDSP with ERRNUM = 77777 = every test ran and
        // none failed (a failing test would have parked in ERRORDSP
        // earlier at a lower ERRNUM).
        assert_eq!(cpu.read(0o61), 0o77777, "ERRNUM at park != MAXERR");
        assert_eq!(cpu.read(0o62), 0, "ERRSUB at park != 0");
    }
}
///
/// RUPT request register behavior (issue #3), cross-checked against yaAGC
/// agc_engine.c: delivery condition at 2489-2492, priority scan and vector
/// 04000+4*i at 2496-2515, ZRUPT/BRUPT save at 2529-2530, request clear at
/// 2507, GOJAM clear-all at 2263-2265, INCR/AUG request generation at
/// 1346-1360.
///
#[cfg(test)]
mod rupt_request_tests {
    use super::AgcUnprogInstr;
    use crate::consts::cpu::*;
    use crate::cpu::AgcCpu;
    use crate::mem::AgcMemoryMap;
    use heapless::spsc::Queue;

    /// Build a blank-mem CPU with its own RUPT queue owned by the calling
    /// test (heapless spsc halves borrow the queue, so it must outlive the
    /// CPU; a macro keeps both in the test's frame).
    macro_rules! make_cpu {
        ($name:ident) => {
            let mut rupt_queue: Queue<u8, 8> = Queue::new();
            let (rupt_tx, _rupt_rx) = rupt_queue.split();
            let mm = AgcMemoryMap::new_blank(rupt_tx);
            let mut $name = AgcCpu::new(mm);
        };
    }

    /// Blank CPU parked in a TC 4000 self-loop with a clean request
    /// register (AgcCpu::new presets a boot DOWNRUPT FF; tests here start
    /// from an explicit state instead).
    macro_rules! make_parked_cpu {
        ($name:ident) => {
            make_cpu!($name);
            // Blank map boots with ROM writes locked; test programs are
            // assembled into the ROM bank, so unlock it first.
            $name.mem.enable_rom_write();
            $name.write(0x800, 0o04000);
            $name.restart();
            $name.rupt = 0;
        };
    }

    #[test]
    ///
    /// Full request lifecycle: raise_rupt sets the flip-flop, the next
    /// instruction boundary delivers it into the 0o4000+4*i vector,
    /// delivery clears exactly that flip-flop, and the handler can then
    /// run and RESUME back.
    ///
    fn rupt_set_deliver_clear_cycle() {
        make_cpu!(cpu);
        // A TC 4000 self-loop, staged in the prefetch registers: the fork
        // keeps PC in the G5 cell and IR in `cpu.ir`, both writable.
        cpu.write(REG_PC, 0x800);
        cpu.ir = 0o04000;
        cpu.rupt = 0;
        cpu.gint = true; // pretend RELINT ran; boot leaves INTMASK inhibited

        // (1) set: flip-flop only, no state change until delivery
        cpu.raise_rupt(4);
        assert_eq!(cpu.rupt, 1 << 4);
        assert_eq!(cpu.read(REG_PC), 0x800);
        assert_eq!(cpu.is_irupt, false);

        // step 1: the pending RUPT replaces the fetch of the word at 4000.
        // The dispatch step returns 0 MCT for the replaced instruction, but
        // it first serves the setup call of that instruction's slot (the
        // real call on which yaAGC performs the delivery check at
        // agc_engine.c:2503), so one real cycle is billed to total_cycles
        // even though the step returns 0.
        let c1 = cpu.step();
        assert_eq!(c1, 0, "dispatch tick charges 0 MCT to the replaced instruction");

        // (2) deliver: vector for RUPT 4 is 0o4000 + 4*4 = 0o4020
        assert_eq!(cpu.read(REG_PC), 0x810, "RUPT 4 must enter vector 0o4020");
        // ZRUPT = address after the replaced instruction, BRUPT = IR word
        assert_eq!(cpu.read(REG_PC_SHADOW), 0o04001);
        assert_eq!(cpu.read(REG_IR), 0o04000);
        assert_eq!(cpu.is_irupt, true);
        // yaAGC gates re-entry with InIsr, not by clearing INTMASK
        // (agc_engine.c:2489): AllowInterrupt is untouched.
        assert_eq!(cpu.gint, true, "RUPT delivery must not touch INTMASK");

        // step 2: the unprogrammed RUPT sequence. Hardware billed 2 real
        // calls total (delivery call on the setup pump + fill call); the
        // raw-MCT ledger return is still the full 2-MCT entry cost.
        let c2 = cpu.step();
        assert_eq!(c2, 2, "RUPT entry returns the full 2-MCT ledger cost");

        // (3) clear: the delivered request was consumed, none pending
        assert_eq!(cpu.rupt, 0);

        // handler at the vector: load the prefetch with RESUME (plain
        // INDEX 17, yaAGC agc_engine.c:2852-2856) and run it.
        cpu.ir = 0o50017;
        let c3 = cpu.step();
        assert_eq!(c3, 2, "RESUME costs 2 MCT");
        assert_eq!(cpu.is_irupt, false, "RESUME clears InIsr");
        // PC = ZRUPT - 1 so the replaced instruction re-executes, and IR
        // comes from BRUPT (yaAGC's SubstituteInstruction, :2882)
        assert_eq!(cpu.read(REG_PC) & 0xFFFF, 0o04000);
        assert_eq!(cpu.ir, 0o04000, "RESUME must re-execute the word from BRUPT");
        // RESUME does NOT re-enable INTMASK: RELINT owns it (yaAGC:2874)
        assert_eq!(cpu.gint, true);
    }

    #[test]
    ///
    /// Priority: the request register is scanned i=1..10 and the lowest
    /// index wins, i.e. lowest 0o4000+4*i vector address = highest
    /// priority (yaAGC agc_engine.c:2496-2515). Also checks that bit 0 is
    /// never delivered and RUPT 10 (HANDRUPT) reaches 0o4050.
    ///
    fn rupt_priority_scan_order() {
        make_parked_cpu!(cpu);

        // bit 0 is not an interrupt: it must never vector or get cleared
        // via the priority scan (it is only ever OR'd in masked-out anyway)
        cpu.rupt = 0;
        assert_eq!(cpu.take_rupt_request(), None);

        // simultaneous requests: TIME6(1) and DOWNRUPT(8)
        cpu.raise_rupt(8);
        cpu.raise_rupt(1);
        let v = cpu.take_rupt_request();
        assert_eq!(v, Some(0x800 + 0o4), "T6RUPT wins over DOWNRUPT");
        assert_eq!(cpu.rupt, 1 << 8, "winner's FF cleared, loser pending");

        // next delivery takes DOWNRUPT: vector 0o4000+4*8 = 0o4040 = 0x820
        let v = cpu.take_rupt_request();
        assert_eq!(v, Some(0x800 + 0o40));
        assert_eq!(cpu.rupt, 0);

        // HANDRUPT (10) is reachable: vector 0o4000+4*10 = 0o4050
        cpu.raise_rupt(10);
        assert_eq!(cpu.take_rupt_request(), Some(0x800 + 0o50));
    }

    #[test]
    ///
    /// Delivery gating (yaAGC agc_engine.c:2489): an interrupt is taken
    /// only when !InIsr && INTMASK && !ExtraCode && !Overflow. Inhibit
    /// sources must leave the request pending, not consumed.
    ///
    fn rupt_delivery_gating() {
        make_cpu!(cpu);
        // Blank ROM sits at TC 0 forever; the request register starts clean.
        cpu.rupt = 0;
        cpu.raise_rupt(3);

        // INTMASK inhibited (gint == false, e.g. after INHINT/boot):
        // instruction runs normally, request stays pending
        assert_eq!(cpu.gint, false);
        let c = cpu.step();
        assert_eq!(c, 1, "TC must execute while INTMASK inhibited");
        assert_eq!(cpu.rupt, 1 << 3, "gated request must stay pending");

        // inside an ISR already (InIsr): nested RUPT not allowed
        cpu.gint = true;
        cpu.is_irupt = true;
        let c = cpu.step();
        assert_eq!(c, 1);
        assert_eq!(cpu.rupt, 1 << 3);
        cpu.is_irupt = false;

        // EXTEND-prefixed instruction (ExtraCode): no delivery; TC clears
        // the EXTEND flag as it executes.
        cpu.ec_flag = true;
        cpu.step();
        assert_eq!(cpu.rupt, 1 << 3, "EXTEND must defer delivery");
        assert_eq!(cpu.ec_flag, false);

        // accumulator overflow blocks delivery (yaAGC `!Overflow` term)
        cpu.write_s16(REG_A, 0o40000); // bits 15/14 differ => overflowed
        cpu.step();
        assert_eq!(
            cpu.rupt, 1 << 3,
            "overflowed A must defer RUPT like yaAGC Overflow flag"
        );
        cpu.write_s16(REG_A, 0);

        // RELINT is never replaced by a RUPT (agc_engine.c:2491:
        // Instruction != 3): stage a prefetched RELINT and check it
        // executes anyway, sets INTMASK, and leaves delivery deferred.
        cpu.ir = 0o00003;
        cpu.gint = false;
        let c = cpu.step();
        assert_eq!(c, 1, "RELINT itself must not be replaced by a RUPT");
        assert_eq!(cpu.gint, true, "RELINT must set INTMASK");
        assert_eq!(cpu.rupt, 1 << 3, "RELINT defers delivery, not services it");

        // With everything permissive again, the next boundary delivers
        // RUPT 3 into vector 0o4000 + 4*3 = 0o4014. The delivery step
        // charges 0 MCT to the replaced instruction.
        let c = cpu.step();
        assert_eq!(c, 0);
        assert_eq!(cpu.rupt, 0);
        assert_eq!(cpu.is_irupt, true);
        assert_eq!(cpu.read(REG_PC), 0x800 + 0o14, "RUPT 3 vector 0o4014");
    }

    #[test]
    ///
    /// RUPT sequence MCT cost, pinned against the manual (Block Two
    /// training manual p.44: RUPT = 3 MCT) and the yaAGC accounting
    /// (agc_engine.c:2499-2500 "two extra MCTs ... one each for filling
    /// ZRUPT and BRUPT" + ExtraDelay++ at 2540): fetch-replacement cycle +
    /// ZRUPT fill + BRUPT fill. ragc splits it as the delivery
    /// step billing the real call on which stock's delivery check runs
    /// (the replaced instruction's setup call) and the unprogrammed RUPT
    /// bubble billing the fill cycle, so the MCT consumed between the last
    /// ordinary instruction and the first vector instruction is 1 + 1 = 2,
    /// and the total including the replaced fetch is 3.
    ///
    fn rupt_sequence_mct_cost() {
        make_parked_cpu!(cpu);
        cpu.gint = true;
        let before = cpu.total_cycles;

        cpu.raise_rupt(2);
        let c1 = cpu.step(); // detection tick: replaced fetch discarded
        let c2 = cpu.step(); // unprogrammed RUPT sequence
        let spent = cpu.total_cycles - before;

        // yaAGC accounting (agc_engine.c:2499-2500 comment "two extra MCTs
        // ... one each for filling ZRUPT and BRUPT" + ExtraDelay++ at
        // 2540): the detection tick and the fill tick each cost 2 engine
        // ticks in the manual's count (fetch, ZRUPT fill, BRUPT fill = 3
        // MCT total), of which the engine burns 2 after discarding the
        // replaced instruction. ragc's split: dispatch charges 0 for the
        // vanished fetch, the RUPT bubble charges 2.
        // MCT consumed between the last ordinary instruction and the first
        // vector instruction is 2 either way.
        assert_eq!(c1, 0, "dispatch tick charges 0 MCT to the replaced instruction");
        assert_eq!(c2, 2, "RUPT sequence returns the full 2-MCT entry ledger cost");
        assert_eq!(spent, 2, "total engine cost per interrupt = 2 MCT");
        // And the whole entry, counted like the training manual p.44 does
        // (replaced fetch + ZRUPT fill + BRUPT fill), is 3 MCT: the 1 MCT
        // the TC at 4000 would have cost + 2 charged here.
        assert_eq!(spent + 1, 3, "manual's 3 MCT = discarded fetch + 2 fill");

    }

    #[test]
    ///
    /// GOJAM clears every pending request (yaAGC agc_engine.c:2263-2265)
    /// including timer and uplink FFs, leaves ISR state, and enables
    /// interrupts (2255). This resolves the old TIMER/UPRUPT clear TODOs:
    /// GOJAM (restart) is the hardware clear-all.
    ///
    fn gojam_clears_all_rupt_requests() {
        make_cpu!(cpu);

        // all ten request FFs set, plus ISR state and inhibited INTMASK
        cpu.rupt = 0o1776; // bits 1..=10
        cpu.is_irupt = true;
        cpu.gint = false;
        cpu.update_pc(0x812);

        cpu.handle_goj();

        assert_eq!(cpu.rupt, 0, "GOJAM must clear all RUPT request FFs");
        assert_eq!(cpu.is_irupt, false);
        assert_eq!(cpu.gint, true, "GOJAM enables interrupts (yaAGC:2255)");
        assert_eq!(cpu.read(REG_PC) & 0xFFFF, 0x800, "GOJAM restarts at 0o4000");
    }

    ///
    /// Cross-engine probe: runs the same probe_rupt.agc.bin through ragc
    /// that was run through yaAGC and compares the final machine state.
    /// yaAGC (step 1500) `info registers`:
    ///   A=0x0001 ZRUPT=0x084a BRUPT=0x084a IRQMSK=1 ISR=0, COUNT(0o300)=1.
    ///
    #[test]
    #[ignore = "requires /home/erik/.hermes/cache/scratch/probe_rupt.agc.bin"]
    fn probe_rupt_bin_matches_yaagc() {
        use crate::mem::periph::AgcIoPeriph;
        struct NoPeriph;
        impl AgcIoPeriph for NoPeriph {
            fn read(&self, _c: usize) -> u16 {
                0o00000
            }
            fn write(&mut self, _c: usize, _v: u16) {}
            fn is_interrupt(&mut self) -> u16 {
                0o00000
            }
        }

        let data = std::fs::read("/home/erik/.hermes/cache/scratch/probe_rupt.agc.bin")
            .expect("probe bin missing");
        let mut banks =
            [[0u16; crate::consts::ROM_BANK_NUM_WORDS]; crate::consts::ROM_NUM_BANKS];
        // Same byte order as the CLI loader (main.rs::load_agcbin_file).
        for (i, c) in data.chunks_exact(2).enumerate() {
            let bank = i / crate::consts::ROM_BANK_NUM_WORDS;
            let off = i % crate::consts::ROM_BANK_NUM_WORDS;
            if bank >= crate::consts::ROM_NUM_BANKS {
                break;
            }
            banks[bank][off] = ((c[1] as u16) << 8) | c[0] as u16;
        }

        let mut downrupt = NoPeriph;
        let mut dsky = NoPeriph;
        let mut rupt_queue: Queue<u8, 8> = Queue::new();
        let (rupt_tx, _rupt_rx) = rupt_queue.split();
        let mm = AgcMemoryMap::new(&banks, &mut downrupt, &mut dsky, rupt_tx);
        let mut cpu = AgcCpu::new(mm);
        cpu.reset();

        // 400 steps: enough to pass the full boot-DOWNRUPT -> INCR-overflow
        // -> T5RUPT -> handler -> RESUME -> HANG sequence ~40x over, and
        // short enough to stay inside ragc's TC-trap window (the fork
        // GOJAM-restarts after 1282 MCT of consecutive TCs, Memo #260
        // behavior that yaAGC models as an alarm only; out of scope here).
        for _ in 0..400 {
            cpu.step();
        }

        assert_eq!(cpu.read(REG_A), 0x0001, "A: yaAGC 0x0001");
        assert_eq!(cpu.read(REG_PC_SHADOW), 0x084a, "ZRUPT: yaAGC 0x084a");
        assert_eq!(cpu.read(REG_IR), 0x084a, "BRUPT(word TC 4112): yaAGC 0x084a");
        assert_eq!(cpu.read(0o300), 0x0001, "COUNT: yaAGC 0x0001");
        // TIME5 ends at 1 in both engines: the handler's final `TS 0030`
        // stores A=1 into TIME5 (yaAGC erasable 0o30 reads 0x0001; its
        // `info registers TIME5` line reports a separate shadow cell).
        assert_eq!(cpu.read(0o30), 1, "TIME5: yaAGC erasable 0x0001");
        assert_eq!(cpu.gint, true, "IRQMSK: yaAGC 1");
        assert_eq!(cpu.is_irupt, false, "ISR: yaAGC 0");
        assert_eq!(cpu.rupt, 0, "no stale request pending after servicing");
    }

    #[test]
    ///
    /// Request generation from INCR on a timer register, the pinch-hit in
    /// yaAGC (agc_engine.c:1346-1360, INCR path 2771-2784): incrementing
    /// TIME5 through positive overflow raises RUPT 2. Mirrors the
    /// probe_rupt.agc ROM flow used for the cross-engine check.
    ///
    fn incr_time5_overflow_raises_rupt2() {
        make_parked_cpu!(cpu);

        // 0o30 = TIME5 (MM_TIME5)
        cpu.write(0o30, 0o37776);
        let inst = crate::disasm::disasm(0x845, 0o24030).unwrap(); // INCR TIME5
        assert_eq!(cpu.execute(&inst), 2);
        assert_eq!(cpu.rupt, 0, "no overflow yet");

        let inst = crate::disasm::disasm(0x846, 0o24030).unwrap();
        assert_eq!(cpu.execute(&inst), 2);
        assert_eq!(cpu.rupt, 1 << 2, "TIME5 overflow must raise RUPT2 request FF");
        // not TIME3
        cpu.rupt = 0;
        cpu.write(0o26, 0o37777); // TIME3
        let inst = crate::disasm::disasm(0x847, 0o24026).unwrap(); // INCR TIME3
        cpu.execute(&inst);
        assert_eq!(cpu.rupt, 1 << 3, "TIME3 overflow raises RUPT3");
    }

    #[test]
    ///
    /// raise_rupt is idempotent (flip-flop, not counter) and out-of-range
    /// indices are rejected instead of corrupting the mask.
    ///
    fn raise_rupt_semantics() {
        make_parked_cpu!(cpu);
        cpu.raise_rupt(5);
        cpu.raise_rupt(5);
        assert_eq!(cpu.rupt, 1 << 5);
        cpu.raise_rupt(0); // bit 0 is not a RUPT
        cpu.raise_rupt(11);
        assert_eq!(cpu.rupt, 1 << 5);
    }
}

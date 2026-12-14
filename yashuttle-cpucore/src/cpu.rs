//! The ported loop: stock `cpu.c`'s main execution loop + interrupt/trap
//! machinery. Line-for-line behaviour notes live in NOTES.md; the oracle
//! goldens (tests/golden/) pin every branch against verbatim stock C.
//!
//! The opcode bodies and the 65536-entry decode are NOT here: each
//! `exec1()` call takes the instruction's loop-visible effects as a
//! `StepEffect` — the private exec seam documented in NOTES.md (owned
//! upstream by yashuttle-decode + the cpu_instr tier; the oracle probe
//! harvests these payloads from the real stock decode+exec+timing).

use crate::mem::MemBus;
use crate::regmem::{Psw, RegisterFile};

/// IntPending (cpu.h) — all 16 latches, dispatched order is NOT this
/// struct's order, it is cpu_check_interrupts()'s.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct IntPending {
    pub power_transient: bool,
    pub system_reset: bool,
    pub ipl: bool,
    pub machine_check: bool,
    pub program_check: bool,
    pub svc: bool,
    pub clk1: bool,
    pub clk2: bool,
    pub ext2: bool,
    pub instr_monitor: bool,
    pub ext3: bool,
    pub ext4: bool,
    pub iop_grp1: bool,
    pub iop_grp2: bool,
    pub iop_prog: bool,
    pub age: bool,
}

impl IntPending {
    /// Load latch bits from the probe's pend_pack word (same bit order).
    pub fn unpack(&mut self, w: u32) {
        let b = |k: u32| (w >> k) & 1 != 0;
        self.power_transient = b(0);
        self.system_reset = b(1);
        self.ipl = b(2);
        self.machine_check = b(3);
        self.program_check = b(4);
        self.svc = b(5);
        self.clk1 = b(6);
        self.clk2 = b(7);
        self.ext2 = b(8);
        self.instr_monitor = b(9);
        self.ext3 = b(10);
        self.ext4 = b(11);
        self.iop_grp1 = b(12);
        self.iop_grp2 = b(13);
        self.iop_prog = b(14);
        self.age = b(15);
    }
    pub fn pack(&self) -> u32 {
        let mut w = 0u32;
        for (k, v) in [
            (0, self.power_transient), (1, self.system_reset), (2, self.ipl),
            (3, self.machine_check), (4, self.program_check), (5, self.svc),
            (6, self.clk1), (7, self.clk2), (8, self.ext2),
            (9, self.instr_monitor), (10, self.ext3), (11, self.ext4),
            (12, self.iop_grp1), (13, self.iop_grp2), (14, self.iop_prog),
            (15, self.age),
        ] { if v { w |= 1 << k; } }
        w
    }
}

/// Per-step effect payload from the oracle probe: the loop's inputs for
/// one instruction. NOT opcode semantics — just what the loop consumes.
#[derive(Clone, Debug)]
pub struct StepEffect {
    /// instr_decode() returned NULL (stock cpu->decodeFailed path).
    pub decode_failed: bool,
    /// v.niaIncr applied right after decode.
    pub nia_incr: u32,
    /// desc->pb.origLen (sequential-fetch length, branchTaken test).
    pub orig_len: u32,
    /// instr_time_us() charged through cpu_advance_time_us().
    pub duration_us: f64,
    /// Post-exec NIA (branchTaken = this != nia + orig_len... see exec1).
    pub nia_post: u32,
    /// Post-exec raw PSW (exec may swap it itself — SVC does).
    pub psw1: u32,
    pub psw2: u32,
    /// intPending word as the stock loop had it at the T-STEP point
    /// (post-exec, post-dispatch).  Restored at the end of exec1 so
    /// execution-latched checks (protected stores etc.) and ISPB clears
    /// land in the port exactly as the oracle saw them.
    pub pend_post: u32,
    /// Old-PSW vectors whose both words stock wrote this step: a dispatch
    /// (or exec-SVC) saved its pre-check PSW there. Empty = no dispatch.
    pub vecs: Vec<u32>,
    /// intCode as stock had it at the T-STEP point (exec signals).
    pub ic: u32,
    /// Net intPending deltas latched by exec-side cpu_signal_* calls
    /// (probe compile-time traps; subsumed by chk=). The
    /// struct latches are invisible to reg/MEM diffs when the resulting
    /// dispatch save collides with its previous vector contents.
    pub sig_set: u32,
    pub sig_clr: u32,
    /// intPending/intCode/mcCode at the instant stock's cpu_exec1 handed
    /// control to cpu_check_interrupts (probe end-of-exec hook). exec
    /// bodies mutate the struct outside the signal family (DIAG 0x9014
    /// memset + six external latches; ICR counter writes clear the clk
    /// latches), so the port loads this before running its own check.
    pub chk_hit: bool,
    pub chk_pend: u32,
    pub chk_ic: u32,
    pub chk_mc: u32,
    pub chk_psw1: u32,
    pub chk_psw2: u32,
    /// Post-exec register/dse/memory deltas, in probe order.
    pub regs: Vec<(u32, u32, u32)>, // bank, idx, value
    pub dses: Vec<(u32, u32, u32)>, // bank, idx, value
    pub mems: Vec<(u32, u32)>,      // addr, value
    /// The halfwords the oracle actually fetched (post-IU-shadow), for the
    /// runner's fetch-equivalence assert.
    pub fetch: (u32, u32, u32),
}

pub const FP_EXC_OK: i32 = 0;
pub const FP_EXC_EXP_OVERFLOW: i32 = 1;
pub const FP_EXC_EXP_UNDERFLOW: i32 = 2;
pub const FP_EXC_SIGNIFICANCE: i32 = 3;
pub const FP_EXC_DIVIDE: i32 = 4;
pub const FP_EXC_CONVERT_OVERFLOW: i32 = 5;

const IU_WINDOW_AHEAD: u32 = 23;

#[derive(Clone)]
pub struct Cpu {
    pub mem: MemBus,
    pub reg_files: [RegisterFile; 3],
    pub psw: Psw,
    pub int_pending: IntPending,
    pub int_code: u32,
    pub mc_code: u32,
    /// exec1 invocation counter (scenario-local; assert context only).
    pub step: u32,
    /// Save address of the most recent cpu_swap_psw (None once a step
    /// starts; tells the vecs pin whether our check dispatched) plus the
    /// pair it stored — the psw AFTER the branch's ic/cc writes, which
    /// precede the save in stock order (cpu.c:243-249).
    pub last_dispatch: Option<u32>,
    pub last_saved: (u32, u32),
    pub ext1_code: u32,

    pub counter1: u32,
    pub counter2: u32,
    pub counter1_enabled: bool,
    pub counter2_enabled: bool,
    pub counter1_deferred: bool,
    pub counter2_deferred: bool,
    pub timer_accum_us: f64,
    pub elapsed_time_us: f64,

    pub diag_iu_store_detect: bool,
    pub decode_failed: bool,
    iu_shadow: Vec<(u32, u16)>,
    pub cur_ic: u32,
    pub prev_discont: bool,

    pub store_protect_override: bool,
    pub diag_scan_reg: u32,
    pub diag_int_page_diagnose_mode: bool,
    pub last_prot_fault_addr: u32,
    pub fcos_mode: bool,
    pub timing_pass2: bool,
    /// cpu->xtCase / timePooOverrideUs / dateTimeAnchorEpochSec: inputs to
    /// the timing model, which rides the seam — carried, never read here.
    pub xt_case: i32,
    pub time_poo_override_us: f64,
    /// Last exec1 fetch: (hw1, hw2, shadow-hit bits 1|2). The runner
    /// asserts it equals the oracle's harvested fetch (E-line hw=), which
    /// pins the IU-shadow substitution against the stock lookup.
    pub last_fetch: (u32, u32, u32),
}

impl Cpu {
    /// cpu_init(): counters come up ALL ONES (hardware down-counter; the
    /// ICR fixtures' baseline carries no counters — cpu.c:35 comment).
    pub fn new() -> Self {
        Cpu {
            mem: MemBus::new(),
            reg_files: [RegisterFile::new(), RegisterFile::new(), RegisterFile::new()],
            psw: Psw::new(),
            int_pending: IntPending::default(),
            int_code: 0,
            mc_code: 0x0008,
            step: 0,
            last_dispatch: None,
            last_saved: (0, 0),
            ext1_code: 0x0000,
            counter1: 0xffff,
            counter2: 0xffff,
            counter1_enabled: false,
            counter2_enabled: false,
            counter1_deferred: false,
            counter2_deferred: false,
            timer_accum_us: 0.0,
            elapsed_time_us: 0.0,
            diag_iu_store_detect: true, // B STAT bit 6 set at power-up
            decode_failed: false,
            iu_shadow: Vec::new(),
            cur_ic: 0,
            prev_discont: false,
            store_protect_override: false,
            diag_scan_reg: 0,
            diag_int_page_diagnose_mode: false,
            last_prot_fault_addr: 0,
            fcos_mode: false,
            timing_pass2: false,
            xt_case: 0,
            time_poo_override_us: -1.0,
            last_fetch: (0, 0, 0),
        }
    }

    pub fn r(&self, x: usize) -> u32 {
        self.reg_files[self.psw.reg_set() as usize].regs[x]
    }
    pub fn set_r(&mut self, x: usize, v: u32) {
        let bank = self.psw.reg_set() as usize;
        self.reg_files[bank].regs[x] = v;
    }

    /// cpu_swap_psw(): store old PSW at oldAddr (protect-checked, like
    /// membus_set32(..., true)), load new PSW from newAddr (through
    /// cpu_load_psw — the fixed-overflow re-test fires on every swap-in).
    pub fn swap_psw(&mut self, old_addr: u32, new_addr: u32) {
        self.last_dispatch = Some(old_addr);
        self.last_saved = (self.psw.psw1, self.psw.psw2);
        self.mem.set32(old_addr, self.psw.psw1, true);
        self.mem.set32(old_addr + 2, self.psw.psw2, true);
        let p1 = self.mem.get32(new_addr);
        let p2 = self.mem.get32(new_addr + 2); // 32-bit addrs are halfword+2
        self.load_psw(p1, p2);
    }

    /// cpu_load_psw: psw_load + POO 2.5.2.3 Note-1 re-test.
    pub fn load_psw(&mut self, p1: u32, p2: u32) {
        self.psw.load(p1, p2);
        self.test_fixed_overflow();
    }

    pub fn test_fixed_overflow(&mut self) {
        if self.psw.overflow() != 0 && self.psw.fixed_pt_overflow() != 0 {
            self.int_pending.program_check = true;
            // Figure 2-20 row 20: fixed-point overflow is 0004, not 0002.
            self.int_code = 0x0004;
        }
    }

    pub fn signal_fixed_overflow(&mut self) {
        // The INDICATOR is sticky regardless of the mask (GPCIPL +0c4b).
        self.psw.set_overflow(1);
        self.test_fixed_overflow();
    }
    pub fn signal_exponent_overflow(&mut self) {
        self.int_pending.program_check = true;
        self.int_code = 0x000B;
    }
    pub fn signal_exponent_underflow(&mut self) {
        if self.psw.exponent_underflow() != 0 {
            self.int_pending.program_check = true;
            self.int_code = 0x0009;
        }
    }
    pub fn signal_significance(&mut self) {
        if self.psw.significance_mask() != 0 {
            self.int_pending.program_check = true;
            self.int_code = 0x0005;
        }
    }
    pub fn signal_fp_divide(&mut self) {
        self.int_pending.program_check = true;
        self.int_code = 0x000C;
    }
    pub fn signal_convert_overflow(&mut self) {
        self.int_pending.program_check = true;
        self.int_code = 0x000A;
    }
    pub fn signal_illegal_op(&mut self) {
        self.int_pending.program_check = true;
        self.int_code = 0x0000;
    }
    pub fn signal_privileged_op(&mut self) {
        self.int_pending.program_check = true;
        self.int_code = 0x0001;
    }
    pub fn signal_protection_violation(&mut self) {
        self.int_pending.program_check = true;
        self.int_code = 0x0007; // STM1.asm CHI R7,7 — NOT the inherited 0004
    }
    pub fn signal_addressing_exception(&mut self) {
        self.int_pending.program_check = true;
        self.int_code = 0x0002; // row 31 "CPU Addr Spec 128K", not 0003
    }

    /// cpu_signal_dma_protect_violation — IOP store-protect, External 1.
    /// The MASKED case applies Figure 2-20 note '##' right here and drops
    /// a pending arithmetic program check (0004/0009/000B) outright.
    pub fn signal_dma_protect_violation(&mut self) {
        self.ext1_code = 0x0004;
        self.int_pending.iop_grp2 = true;
        if self.psw.int_mask() & 0x08 == 0 {
            // masked
            self.psw.set_cc(2);
            self.psw.set_carry(0);
            self.psw.set_overflow(0);
            if self.int_pending.program_check
                && matches!(self.int_code, 0x0004 | 0x0009 | 0x000B)
            {
                self.int_pending.program_check = false;
            }
        }
    }

    /// cpu_fp_dispatch_exc — the FP ladder against the floatIBM seam
    /// (yashuttle-fp owns the FP ops; codes match floatIBM.h).
    pub fn fp_dispatch_exc(&mut self, exc: i32) -> bool {
        match exc {
            FP_EXC_OK => true,
            FP_EXC_EXP_OVERFLOW => {
                self.signal_exponent_overflow();
                false
            }
            FP_EXC_EXP_UNDERFLOW => {
                self.signal_exponent_underflow();
                self.psw.exponent_underflow() == 0
            }
            FP_EXC_SIGNIFICANCE => {
                self.signal_significance();
                true
            }
            FP_EXC_DIVIDE => {
                self.signal_fp_divide();
                false
            }
            FP_EXC_CONVERT_OVERFLOW => {
                self.signal_convert_overflow();
                false
            }
            _ => true,
        }
    }

    /// cpu_i_super — privileged-instruction guard.
    pub fn i_super(&mut self) -> bool {
        if self.psw.problem_state() == 1 {
            self.signal_privileged_op();
            false
        } else {
            true
        }
    }

    /// Figure 2-20 note '#': machine checks (and the two store-protect
    /// events) land CC=10, carry=0, overflow=0 in the OLD PSW — applied
    /// BEFORE the swap, which is what stores that old PSW.
    fn cc_anomaly(&mut self) {
        self.psw.set_cc(2);
        self.psw.set_carry(0);
        self.psw.set_overflow(0);
    }

    /// cpu_check_interrupts — the twelve-source priority chain, verbatim
    /// order. Stock's YAGPC_PGMTRACE/IOQEDUMP instrumentation block inside
    /// the program-check arm is env-gated stderr diagnostics: omitted
    /// (jWiz/document-skip; the arm's state effects are all ported).
    ///
    /// The svc arm (0x0058/0x005c) IS ported and exercised by fixtures via
    /// the PEND directive, but note for the parent: recon batch sw-149
    /// proved IntPending.svc is never SET by any stock src/ producer — the
    /// LIVE SVC path is exec_SVC's synchronous swap (which rides the seam
    /// as memory+PSW deltas). The latch arm is ported for completeness of
    /// the priority chain (GPCIPL-style self-tests can drive it), not
    /// because gpc run can reach it.
    pub fn check_interrupts(&mut self) {
        let int_mask = self.psw.int_mask();

        // POO 2.5.2.3: masked machine-check / instruction-monitor latches
        // do NOT stay pending — drop, don't linger for the next unmask.
        if self.int_pending.machine_check && self.psw.mach_check_mask() == 0 {
            self.int_pending.machine_check = false;
            self.mc_code = 0x0008;
        }
        if self.int_pending.instr_monitor && int_mask & 0x20 == 0 {
            self.int_pending.instr_monitor = false;
        }

        if self.int_pending.machine_check {
            if self.psw.mach_check_mask() != 0 {
                self.int_pending.machine_check = false;
                self.psw.set_int_code(self.mc_code);
                self.mc_code = 0x0008; // back to "BA Fault" for the next one
                self.cc_anomaly();
                self.swap_psw(0x0040, 0x0044);
                return;
            }
        }

        // CPU Breakpoint (Instruction Monitor): PE class, mask bit 34,
        // vectors 0070/0074, NO interrupt code; outranks program check.
        if self.int_pending.instr_monitor && int_mask & 0x20 != 0 {
            self.int_pending.instr_monitor = false;
            self.swap_psw(0x0070, 0x0074);
            return;
        }

        if self.int_pending.program_check {
            self.int_pending.program_check = false;
            let new_psw1 = self.mem.get32(0x004c);
            let new_psw2 = self.mem.get32(0x004e);
            if new_psw1 == 0 && new_psw2 == 0 {
                // No handler at 0x004C: code lands, NO swap, and stock
                // leaves the latch set (its clear above only sticks on
                // the taken path — the pending flag survives, re-arming
                // the check on the next instruction).
                self.psw.set_int_code(self.int_code);
                // Stock consumes the latch even on the zero-handler path
                // (cpu.c: programCheck=false at branch head, no re-arm).
                return;
            }
            self.psw.set_int_code(self.int_code);
            if self.int_code == 0x0007 {
                self.cc_anomaly(); // store protect
            }
            self.swap_psw(0x0048, 0x004c);
            return;
        }

        if self.int_pending.svc {
            self.int_pending.svc = false;
            self.swap_psw(0x0058, 0x005c);
            return;
        }
        if self.int_pending.clk1 && int_mask & 0x80 != 0 {
            self.int_pending.clk1 = false;
            self.swap_psw(0x0060, 0x0064);
            return;
        }
        if self.int_pending.clk2 && int_mask & 0x40 != 0 {
            self.int_pending.clk2 = false;
            self.swap_psw(0x0068, 0x006c);
            return;
        }
        if self.int_pending.iop_grp1 && int_mask & 0x10 != 0 {
            self.int_pending.iop_grp1 = false;
            // External 0 carries 0000 explicitly — leaving the previous
            // code (e.g. fixed-overflow's 0004) is what bit GPCIPL +096a.
            self.psw.set_int_code(0x0000);
            self.swap_psw(0x0078, 0x007c);
            return;
        }
        if self.int_pending.iop_grp2 && int_mask & 0x08 != 0 {
            self.int_pending.iop_grp2 = false;
            self.psw.set_int_code(self.ext1_code);
            if self.ext1_code == 0x0004 {
                self.cc_anomaly(); // Figure 2-20 "0080#"
            }
            self.ext1_code = 0x0000;
            self.swap_psw(0x0080, 0x0084);
            return;
        }
        if self.int_pending.iop_prog && int_mask & 0x04 != 0 {
            self.int_pending.iop_prog = false;
            self.swap_psw(0x0088, 0x008c);
            return;
        }
        if self.int_pending.ext3 && int_mask & 0x02 != 0 {
            self.int_pending.ext3 = false;
            self.swap_psw(0x0090, 0x0094);
            return;
        }
        if self.int_pending.ext4 && int_mask & 0x01 != 0 {
            self.int_pending.ext4 = false;
            self.swap_psw(0x0098, 0x009c);
            return;
        }
        // AGE: last of the twelve, External 1's pair + code 0006.
        if self.int_pending.age && int_mask & 0x08 != 0 {
            self.int_pending.age = false;
            self.psw.set_int_code(0x0006);
            self.swap_psw(0x0080, 0x0084);
            return;
        }
    }

    /// cpu_store_hw — every instruction store funnels through the two
    /// store paths: IU shadow record, ISPB override, protect violation
    /// latch (lastProtFaultAddr + code 0007).
    pub fn store_hw(&mut self, addr: u32, value: u32) -> bool {
        // cpu_watch_store / cpu_ring_trigger: YAGPC_WATCHHW/RINGTRIG stderr
        // instrumentation, no state effect — omitted (documented skip).
        if !self.diag_iu_store_detect {
            self.shadow_iu_store(addr);
        }
        if self
            .mem
            .set16(addr, value, !self.store_protect_override)
        {
            return true;
        }
        self.last_prot_fault_addr = addr;
        self.signal_protection_violation();
        false
    }

    /// cpu_store_fw — BOTH protect bits tested before EITHER half writes,
    /// so a store straddling a protection boundary leaves neither half
    /// changed; the fault address names the half that actually refused.
    pub fn store_fw(&mut self, addr: u32, value: u32) -> bool {
        if !self.diag_iu_store_detect {
            self.shadow_iu_store(addr);
            self.shadow_iu_store(addr + 1);
        }
        if !self.store_protect_override
            && (self.mem.get_store_protect(addr) || self.mem.get_store_protect(addr + 1))
        {
            self.last_prot_fault_addr = if self.mem.get_store_protect(addr) {
                addr
            } else {
                addr + 1
            };
            self.signal_protection_violation();
            return false;
        }
        self.mem.set16(addr, (value >> 16) & 0xffff, false);
        self.mem.set16(addr + 1, value & 0xffff, false);
        true
    }

    pub fn iu_shadow_flush(&mut self) {
        self.iu_shadow.clear();
    }

    /// Read-only view of the IU shadow ledger (test introspection; golden
    /// coverage rides the fetch-substitution hw= fields instead).
    pub fn iu_shadow_view(&self) -> &[(u32, u16)] {
        &self.iu_shadow
    }

    fn iu_shadow_lookup(&self, addr: u32) -> Option<u16> {
        self.iu_shadow.iter().find(|(a, _)| *a == addr).map(|(_, v)| *v)
    }

    /// cpu_shadow_iu_store: with conflict detection OFF (DIAG X'7101'), a
    /// store into the IU lookahead window does NOT purge — the halfword
    /// the IU was holding (its PRE-store value) executes. First value
    /// wins; window is IC..IC+23 plus IC-1 (0x7fff wrap).
    pub fn shadow_iu_store(&mut self, addr: u32) {
        if self.diag_iu_store_detect {
            return;
        }
        let d = addr.wrapping_sub(self.cur_ic) & 0x7fff;
        if !(d <= IU_WINDOW_AHEAD || d == 0x7fff) {
            return;
        }
        if self.iu_shadow_lookup(addr).is_some() {
            return; // first value wins
        }
        let v = self.mem.get16(addr) as u16;
        self.iu_shadow.push((addr, v));
    }

    /// cpu_exec1 — one turn of the fetch/monitor/dispatch loop. `eff` is
    /// the seam payload (decode/exec/timing results for this instruction,
    /// harvested from the stock oracle). The YAGPC_NIARING / IONQEDEPTH /
    /// NIAWINDOW / IMONHIST / FIRSTOP / INTTRACE stderr blocks are env-gated
    /// diagnostics with no machine state: omitted per the recon skip rules.
    pub fn exec1(&mut self, eff: &StepEffect) {
        self.step += 1;
        let nia = self.psw.nia();
        self.cur_ic = nia;
        let mut hw1 = self.mem.get16(nia);
        let mut hw2 = self.mem.get16(nia + 1);
        let mut sh = 0u32;
        // IU lookahead shadow: the fetch sees what the IU holds, not what
        // storage holds (only matters with detection off; scenario-driven).
        if !self.iu_shadow.is_empty() {
            if let Some(held) = self.iu_shadow_lookup(nia) {
                hw1 = held as u32;
                sh |= 1;
            }
            if let Some(held) = self.iu_shadow_lookup(nia + 1) {
                hw2 = held as u32;
                sh |= 2;
            }
        }
        self.last_fetch = (hw1, hw2, sh);
        self.decode_failed = eff.decode_failed;
        if self.decode_failed {
            // Stock returns here WITHOUT the nia increment (decode failed
            // before cpu_incr_nia). Defensive no-op arm, unreachable from
            // `gpc run` (cmd_run pre-checks); fixtures reach it via a hw1
            // that fails instr_decode.
            return;
        }

        self.psw.set_nia(self.psw.nia().wrapping_add(eff.nia_incr));
        let seq_nia = self.psw.nia(); // fall-through NIA

        // Instruction monitor: mask bit 34 SET and the fetch location is
        // UNPROTECTED arms its own latch (stock cpu.c:1772; pinned by
        // monitor.scn: protected fetch => no arm, m=0x20 => dispatch).
        let int_mask = self.psw.int_mask();
        if int_mask & 0x20 != 0 && !self.mem.get_store_protect(nia) {
            self.int_pending.instr_monitor = true;
        }

        // Apply exec effects, then charge the duration (stock order:
        // desc->e() runs, cpu_advance_time_us follows — so an exec that
        // writes the counter hi word (0x00b0/0x00b1) or flips psw2 has
        // those writes VISIBLE to the tick; pinned by the ICR decks that
        // store into 0x00b0 and by LXA/DECK steps writing R0.8).
        for (bank, idx, v) in eff.regs.iter().copied() {
            self.reg_files[bank as usize].regs[idx as usize] = v;
            // PSW is ALIASED in the register file (bank0: reg7=PSW1,
            // reg8=PSW2 — stock shares the regmem reg objects). An exec
            // writing R0.8 (LXA/DECK decks) writes psw2 — mask and all —
            // and must land in the Psw before the tick's mask gates and
            // the check run. No R0.7/R0.8 diff means exec left the PSW
            // alone, so nothing to mirror in the other cases.
            if bank == 0 && idx == 7 {
                self.psw.psw1 = v;
            } else if bank == 0 && idx == 8 {
                self.psw.psw2 = v;
            }
        }
        for (bank, idx, v) in eff.dses.iter().copied() {
            self.reg_files[bank as usize].set_dse(idx, v);
        }
        for (addr, v) in eff.mems.iter().copied() {
            // 0x00b0/0x00b1 (counter hi words, halfwords 176/177) are
            // authored by the tick/borrow model itself; an E-diff entry
            // for them is the borrow's OWN post-tick write (the flat diff
            // mixes exec-time and tick-time writes), so pre-applying it
            // would fake a non-zero hi into the borrow test.
            if addr == 0x00b0 || addr == 0x00b1 {
                continue;
            }
            self.mem.set16(addr, v, false);
        }
        // exec-side signal latches land before the tick (stock: signals
        // fire inside desc->e, timers run after it).
        if eff.sig_set != 0 || eff.sig_clr != 0 {
            let mut p = self.int_pending.pack();
            p |= eff.sig_set;
            p &= !eff.sig_clr;
            self.int_pending.unpack(p);
        }
        // Check-entry truth (probe end-of-exec hook): pend, intCode,
        // mcCode and PSW at the instant stock's exec1 handed control to
        // cpu_check_interrupts. Exec bodies poke psw and intPending
        // directly (LPSW-class psw writes, DIAG 0x9014 memset + six
        // external latches, ICR counter writes clearing the clk latches),
        // so only this channel carries them. It lands BEFORE the tick:
        // the tick's mask gates must see exec's mask writes, and nothing
        // between the tick and the hook edits psw or the latches the tick
        // owns (its clk latches are idempotent re-sets).
        if eff.chk_hit {
            self.int_pending.unpack(eff.chk_pend);
            self.int_code = eff.chk_ic;
            self.mc_code = eff.chk_mc;
            self.psw.load(eff.chk_psw1, eff.chk_psw2);
        }
        self.advance_time_us(eff.duration_us);
        let ein1 = self.psw.psw1;
        let ein2 = self.psw.psw2;
        let cin = self.counter1;
        let cin_en = self.counter1_enabled;
        let pend_in = self.int_pending.pack();
        let imon_in = self.int_pending.instr_monitor;
        let clk1_in = self.int_pending.clk1;
        let pgm_in = self.int_pending.program_check;
        self.last_dispatch = None;
        self.check_interrupts();
        // Bind the check's outcome to the seam. With stock's exact
        // entry state loaded above, every divergence — dispatch class,
        // priority, drop rule, swap, zero-handler ic write, mask gate —
        // is a port bug or a mutant.
        assert_eq!(
            self.psw.psw2,
            eff.psw2,
            "post-check psw2 mismatch step={} nia={:x} ein={:08x},{:08x} IN pend={:x} imon={} clk1={} pgm={} ic={:x} mask={:02x} c={} eff={:08x},{:08x} effpend={} c1i={},{} c1o={}",
            self.step, nia, ein1, ein2, pend_in, imon_in, clk1_in, pgm_in,
            self.int_code, self.psw.int_mask(), self.psw.mach_check_mask(),
            eff.psw1, eff.psw2, eff.pend_post, cin, cin_en, self.counter1
        );
        assert_eq!(
            self.psw.psw1,
            eff.psw1,
            "post-check psw1 mismatch step={} nia={:x} ein={:08x},{:08x} IN pend={:x} imon={} clk1={} pgm={} ic={:x} mask={:02x} c={} eff={:08x},{:08x} effpend={}",
            self.step, nia, ein1, ein2, pend_in, imon_in, clk1_in, pgm_in,
            self.int_code, self.psw.int_mask(), self.psw.mach_check_mask(),
            eff.psw1, eff.psw2, eff.pend_post
        );
        assert_eq!(
            self.int_pending.pack(),
            eff.pend_post,
            "post-check pend mismatch step={} nia={:x} ein={:08x},{:08x} IN pend={:x} imon={} clk1={} pgm={} dur={:?} c1i={},{} c1o={}",
            self.step, nia, ein1, ein2, pend_in, imon_in, clk1_in, pgm_in,
            eff.duration_us, cin, cin_en, self.counter1
        );
        // Vector pin: if we dispatched, stock's save list must contain
        // OUR save slot — a wrong vector is killed here. (vecs may carry
        // EXTRA slots written by exec itself, e.g. exec_SVC's 0x58 save;
        // those belong to the mem payload, not this check.)
        if let Some(v) = self.last_dispatch {
            // vecs empty = stock's save fully collided with its previous
            // contents (invisible to the diff); the psw/pend asserts above
            // already pin the dispatch itself in that case.
            if !eff.vecs.is_empty() {
            assert!(
                eff.vecs.contains(&v),
                "check dispatched to {:#04x} but stock saved {:#?} step={}",
                v,
                eff.vecs,
                self.step
            );
            assert_eq!(
                self.mem.get32(v),
                self.last_saved.0,
                "save-vector {:#04x} psw1 mismatch step={} saved={:08x},{:08x}",
                v,
                self.step,
                self.last_saved.0,
                self.last_saved.1
            );
            assert_eq!(
                self.mem.get32(v + 2),
                self.last_saved.1,
                "save-vector {:#04x} psw2 mismatch step={} saved={:08x},{:08x}",
                v,
                self.step,
                self.last_saved.0,
                self.last_saved.1
            );
            }
        }
        // Re-apply the full mem diff: our swap/authoring is overwritten
        // by stock's exact bytes (including any vector slot a colliding
        // save left invisible to the vecs channel).
        for (addr, v) in eff.mems.iter().copied() {
            self.mem.set16(addr, v, false);
        }
        // End-of-step state adoption: exec's opaque psw1 bits (nia, cc)
        // and intCode land verbatim; the T line re-grounds counters.
        self.psw.load(eff.psw1, eff.psw2);
        self.int_pending.unpack(eff.pend_post);
        self.int_code = eff.ic;

        // Sequential-fetch discontinuity (branch or interrupt swap): the
        // next instruction starts with an empty lookahead.
        self.prev_discont = self.psw.nia() != seq_nia;
        if self.prev_discont {
            self.iu_shadow_flush();
        }
        // branchTaken (the duration input) is already folded into
        // eff.duration_us by the oracle; eff.nia_post pins the seam and is
        // asserted by the golden's next fetch.
        let _ = eff.nia_post;
    }

    /// One borrow out of a counter's low halfword, applied to the high
    /// halfword in main store — and the pending set when it reaches zero
    /// (the high halfword then wraps to FFFF so the timer keeps running).
    /// The borrow is microcode-serviced, i.e. ONLY when unmasked.
    fn counter_borrow(&mut self, hi_addr: u32, pending: &mut bool) {
        let hi = self.mem.get16(hi_addr);
        if hi == 0 {
            self.mem.set16(hi_addr, 0xffff, false);
            *pending = true;
        } else {
            self.mem.set16(hi_addr, hi.wrapping_sub(1), false);
        }
    }

    /// tick_counter: low-halfword countdown with the masked-borrow
    /// deferral — EXCEPT the timeout wrap (hi==0), which happens whether
    /// or not anyone is listening (GPCIPL STM1 CLCK1000 pins this).
    fn tick_counter(
        &mut self,
        low: u32,
        hi_addr: u32,
        pending: &mut bool,
        deferred: &mut bool,
        ticks: u32,
    ) -> u32 {
        let mask_bit = if hi_addr == 0x00b0 { 0x80u32 } else { 0x40 };
        let unmasked = self.psw.int_mask() & mask_bit != 0;

        // A borrow that arrived while masked is OWED, not forgotten.
        if unmasked && *deferred {
            *deferred = false;
            self.counter_borrow(hi_addr, pending);
        }

        let mut v = (low & 0xffff).wrapping_sub(ticks) as i32;
        while v < 0 {
            v = v.wrapping_add(0x10000);
            if !unmasked && self.mem.get16(hi_addr) != 0 {
                *deferred = true;
                continue;
            }
            self.counter_borrow(hi_addr, pending);
        }
        (v as u32) & 0xffff
    }

    /// cpu_advance_time_us: the 1 MHz interval timers run off SIMULATED
    /// time; sub-microsecond remainder carried across calls.
    pub fn advance_time_us(&mut self, us: f64) {
        self.elapsed_time_us += us;
        self.timer_accum_us += us;
        if self.timer_accum_us < 1.0 {
            return;
        }
        let whole = (self.timer_accum_us as i64) as f64; // (double)(long): trunc
        let ticks = whole as u32;
        self.timer_accum_us -= whole;
        if ticks == 0 {
            return;
        }
        if self.counter1_enabled {
            let lo = self.counter1;
            let mut pending = self.int_pending.clk1;
            let mut deferred = self.counter1_deferred;
            let v = self.tick_counter(lo, 0x00b0, &mut pending, &mut deferred, ticks);
            self.counter1 = v;
            self.int_pending.clk1 = pending;
            self.counter1_deferred = deferred;
        }
        if self.counter2_enabled {
            let lo = self.counter2;
            let mut pending = self.int_pending.clk2;
            let mut deferred = self.counter2_deferred;
            let v = self.tick_counter(lo, 0x00b1, &mut pending, &mut deferred, ticks);
            self.counter2 = v;
            self.int_pending.clk2 = pending;
            self.counter2_deferred = deferred;
        }
    }

    /// cpu_tick: wait-state maintenance — timers + dispatch, no fetch.
    pub fn tick(&mut self) {
        self.advance_time_us(1.0);
        self.check_interrupts();
    }

    /// cpu_can_wake: anything still able to end a wait state?
    pub fn can_wake(&self) -> bool {
        if self.psw.int_mask() != 0 {
            return true;
        }
        self.int_pending.program_check || self.int_pending.svc || self.int_pending.machine_check
    }

    /// Ticks until counter n borrows past zero: (low + 1 + high*65536).
    fn timer_remaining_us(&self, n: u32) -> f64 {
        let lo = if n == 2 { self.counter2 } else { self.counter1 } & 0xffff;
        let hi = self.mem.get16(if n == 2 { 0x00b1 } else { 0x00b0 });
        lo as f64 + 1.0 + hi as f64 * 65536.0
    }

    /// cpu_next_timer_ns (0.0 = no counter armed).
    pub fn next_timer_ns(&self) -> f64 {
        let mut best = 0.0f64;
        if self.counter1_enabled {
            best = self.timer_remaining_us(1);
        }
        if self.counter2_enabled {
            let t = self.timer_remaining_us(2);
            if best == 0.0 || t < best {
                best = t;
            }
        }
        if best == 0.0 {
            return 0.0;
        }
        best * 1000.0 - self.timer_accum_us * 1000.0
    }

    /// cpu_system_reset (POO 2.5.3.2): pending interrupts, timers, status
    /// registers, DSEs — and NOTHING else. Main store, general/FP regs and
    /// the PSW are explicitly NOT on the list (the PSW comes at release).
    pub fn system_reset(&mut self) {
        self.int_pending = IntPending::default();
        self.int_code = 0;
        self.ext1_code = 0x0000;
        self.mc_code = 0x0008;
        self.counter1 = 0xffff;
        self.counter2 = 0xffff;
        self.counter1_enabled = false;
        self.counter2_enabled = false;
        self.counter1_deferred = false;
        self.counter2_deferred = false;
        self.timer_accum_us = 0.0;
        for bank in 0..=1 {
            for i in 0..8 {
                self.reg_files[bank].set_dse(i, 0);
            }
        }
        self.diag_iu_store_detect = true; // B STAT bit 6 at power-up
        self.diag_scan_reg = 0;
        self.diag_int_page_diagnose_mode = false;
        self.store_protect_override = false;
        self.prev_discont = false;
        self.iu_shadow_flush();
    }

    /// cpu_reset: the System-Reset RELEASE — PSW from the 0x14 vector.
    pub fn reset(&mut self) {
        self.store_protect_override = false;
        self.prev_discont = false;
        self.iu_shadow_flush();
        let p1 = self.mem.get32(0x14);
        let p2 = self.mem.get32(0x16);
        self.load_psw(p1, p2);
    }

    /// cpu_power_on: its OWN vector 0x04 (FAILEXEC), distinct from the
    /// System Reset vector 0x14 (IOPHISAM) — see cpu.c:1468's comment for
    /// the GPCIPL wild-branch this confusion used to cause.
    pub fn power_on(&mut self) {
        self.store_protect_override = false;
        self.prev_discont = false;
        self.iu_shadow_flush();
        let p1 = self.mem.get32(0x04);
        let p2 = self.mem.get32(0x06);
        self.load_psw(p1, p2);
    }
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

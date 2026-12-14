//! Plain-data mirror of the machine state the AGE snapshot codec reads and
//! writes: the CPU fields `ageharness_dump_state`/`load_state` touch, the IOP
//! fields, and the store-protect map. Field names/types follow the stock
//! structs in `cpu.h` / `iop.h` / `membus.h`; `Default` reproduces the
//! defaults `ap101_init` leaves behind (verified against the oracle's
//! `dump-fresh` golden, which pins every one of them).
//!
//! The cross-tier composition in `ageharness_init`/`configure_from_opts`/
//! `firmware_ipl` (AP101/HalUCP/SymbolTable construction, FCM loading,
//! IPL fills, cpu_reset/power_on PSW vectors) is NOT here: those are
//! orchestration over the CPU/IOP/halUCP/symtab tiers — see NOTES.md "Port
//! map / deferrals".

/// 0x40000 words (`mcm_create(0x40000)`) => halfwords.
pub const DEFAULT_HW_COUNT: u32 = 0x8_0000;
/// `iop.c:84` DISCRETE_IN_A_DEFAULT.
pub const DISCRETE_IN_A_DEFAULT: u32 = 0x0a00_0000;
/// `iop.c:85` DISCRETE_IN_B_DEFAULT.
pub const DISCRETE_IN_B_DEFAULT: u32 = 0x2100_0000;

/// MIA latch/pacing state (`iop.h`), the fields the codec dumps.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mia {
    pub latch: u32,
    pub latch_valid: bool,
    pub latch_cmd_sync: bool,
    pub last_from_latch: bool,
    pub last_cmd_sync: bool,
    pub rx_next_us: f64,
}

/// One BCE's in-flight delay/receive state (`iop.h`), the fields the codec
/// dumps. `bceNum` is implicit (array position + 1), like stock's dump.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bce {
    pub delay_active: bool,
    pub delay_pc: u32,
    pub delay_until_us: f64,
    pub recv_active: bool,
    pub recv_pc: u32,
    pub recv_addr: u32,
    pub recv_left: u32,
    pub recv_since_us: f64,
    pub recv_got_any: bool,
    pub recv_await_cmd: bool,
    pub recv_skipped_echo: bool,
    pub recv_errored: bool,
    pub wire_hold_until_us: f64,
    pub recv_count: u32,
    pub mia: Mia,
}

/// One queued DMA request (dump order = ring order head-first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaEntry {
    pub addr: u32,
    pub dir: i32,
    /// 1..=24 or -1 (`iop_dma_queue_restore` clamps out-of-range to none).
    pub bce: i32,
}

/// `cpu.h` IntPending, in the dump's field order.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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

/// Everything the snapshot codec can observe, as plain data.
#[derive(Debug, Clone, PartialEq)]
pub struct Machine {
    // ---- CPU (cpu.h), values from cpu_init/psw_init/register_init ----
    pub psw1: u32,
    pub psw2: u32,
    pub reg_files: [[u32; 8]; 3], // [0]=R0-R7 [1]=R8-R15 [2]=FP0-FP7
    pub dse: [[u8; 8]; 3],
    pub counter1: u32,
    pub counter2: u32,
    pub counter1_enabled: bool,
    pub counter2_enabled: bool,
    pub counter1_deferred: bool,
    pub counter2_deferred: bool,
    pub timer_accum_us: f64,
    pub elapsed_time_us: f64,
    pub int_code: u32,
    pub int_pending: IntPending,

    // ---- IOP (iop.h) ----
    pub reg_halt: u32,
    pub reg_xmit_ena: u32,
    pub reg_recv_ena: u32,
    pub reg_busy_wait: u32,
    pub reg_prog_except: u32,
    pub reg_indicator: u32,
    pub reg_discrete_out: u32,
    pub reg_discrete_in_a: u32,
    pub reg_discrete_in_b: u32,
    pub reg_rm_status: u32,
    pub msc_reg_fail_disc: u32,
    pub msc_reg_int_prog: u32,
    pub msc_fail_disc_seen: u32,
    pub reg_cc_data: u32,
    pub reg_interrupts: [u32; 5],
    pub cur_pe: i32,
    pub ls_slice: i32,
    pub ls_cur_bce: i32,
    pub ls_cur_page: i32,
    /// 26 pages x 16 words. `iopls_at(ls,pg,w/4,w%4)` indexes exactly
    /// `(w/4)*4 + w%4 == w`, so the dump's word loop is the identity map.
    pub ls: [[u32; 16]; 26],
    pub bce: [Bce; 24],
    pub wd_count: u32,
    pub wd_running: bool,
    pub wd_timeout: bool,
    pub wd_accum_us: f64,
    pub wd_last_us: f64,
    pub rm_voter_inhibit: bool,
    pub rm_test_inputs: u32,
    pub rm_voter_fail: bool,
    pub int_force_test: bool,
    pub parity_enabled: bool,
    pub force_hbus_parity: bool,
    pub force_queue_parity: bool,
    pub force_dma_parity: bool,
    pub force_mia_parity: bool,
    pub ls_bad_parity: [u32; 26],
    pub msc_repeat_active: bool,
    pub msc_repeat_pc: u32,
    pub msc_repeat_until_us: f64,
    pub bus_free_us: [f64; 32],
    pub xmit_words: [i64; 32],
    pub dma_queued_read: [i64; 32],
    pub clear_watch: [i32; 32],
    pub dma: Vec<DmaEntry>,

    // ---- memory / store protect (membus.h) ----
    pub hw_count: u32,
    pub protect: Vec<bool>,
}

impl Machine {
    pub fn set_store_protect(&mut self, a: u32, v: bool) {
        // Mirrors membus_set_store_protect (membus.c:79-104): the bus
        // silently refuses protect=true on PSA-reserved halfwords
        // (membus.c:62-77, HANDOFF-OPS9) before touching the MCM map.
        // stock masks with the bus addrMask (power-of-two size); odd sizes
        // only exist in unit tests, where masking would corrupt the index
        let a = if self.hw_count.is_power_of_two() {
            a & (self.hw_count - 1)
        } else {
            a
        };
        let v = v && !psa_must_not_protect(a);
        if let Some(slot) = self.protect.get_mut(a as usize) {
            *slot = v;
        }
    }
}

/// membus.c:62-77 — PSA-reserved halfwords the bus will never protect.
pub fn psa_must_not_protect(hw: u32) -> bool {
    if hw <= 0x0007 {
        return true; // power off interrupt PSW
    }
    if (0x00a4..=0x00a5).contains(&hw) {
        return true; // BCE 25 storage
    }
    if (0x00b0..=0x00b1).contains(&hw) {
        return true; // counter 1/2 high
    }
    if (0x00c0..=0x0102).contains(&hw) {
        return true; // putaway
    }
    if (0x0104..=0x013f).contains(&hw) {
        return true; // diagnostics
    }
    // Old PSW locations: each interrupt class has an old/new pair four
    // halfwords apart; hardware stores into the OLD half.
    const OLD_PSW: [u32; 11] = [0x0040, 0x0048, 0x0058, 0x0060, 0x0068, 0x0070, 0x0078, 0x0080,
        0x0088, 0x0090, 0x0098];
    OLD_PSW.iter().any(|&p| hw >= p && hw < p + 4)
}

impl Default for Machine {
    fn default() -> Self {
        // Every value here is what ap101_init leaves behind and is pinned by
        // the dump_fresh golden. The interval counters come up ALL ONES
        // (cpu.c:43-46); discretes get the defaults (iop.c:133-136);
        // everything else zeroes.
        Machine {
            psw1: 0,
            psw2: 0,
            reg_files: [[0; 8]; 3],
            dse: [[0; 8]; 3],
            counter1: 0xffff,
            counter2: 0xffff,
            counter1_enabled: false,
            counter2_enabled: false,
            counter1_deferred: false,
            counter2_deferred: false,
            timer_accum_us: 0.0,
            elapsed_time_us: 0.0,
            int_code: 0,
            int_pending: IntPending::default(),
            reg_halt: 0,
            reg_xmit_ena: 0,
            reg_recv_ena: 0,
            reg_busy_wait: 0,
            reg_prog_except: 0,
            reg_indicator: 0,
            reg_discrete_out: 0,
            reg_discrete_in_a: DISCRETE_IN_A_DEFAULT,
            reg_discrete_in_b: DISCRETE_IN_B_DEFAULT,
            reg_rm_status: 0,
            msc_reg_fail_disc: 0,
            msc_reg_int_prog: 0,
            msc_fail_disc_seen: 0,
            reg_cc_data: 0,
            reg_interrupts: [0; 5],
            cur_pe: 0,
            ls_slice: 0,
            ls_cur_bce: 0,
            ls_cur_page: 0,
            ls: [[0; 16]; 26],
            bce: [Bce::default(); 24],
            wd_count: 0,
            wd_running: false,
            wd_timeout: false,
            wd_accum_us: 0.0,
            wd_last_us: 0.0,
            rm_voter_inhibit: false,
            rm_test_inputs: 0,
            rm_voter_fail: false,
            int_force_test: false,
            parity_enabled: false,
            force_hbus_parity: false,
            force_queue_parity: false,
            force_dma_parity: false,
            force_mia_parity: false,
            ls_bad_parity: [0; 26],
            msc_repeat_active: false,
            msc_repeat_pc: 0,
            msc_repeat_until_us: 0.0,
            bus_free_us: [0.0; 32],
            xmit_words: [0; 32],
            dma_queued_read: [0; 32],
            clear_watch: [0; 32],
            dma: Vec::new(),
            hw_count: DEFAULT_HW_COUNT,
            protect: vec![false; DEFAULT_HW_COUNT as usize],
        }
    }
}

//! IOP engine — port of iop.c. The MIA servicer, peer-wait, discretes/vehicle
//! peers and per-machine YAGPC_* trace hooks are the yaGPC2 embedding surface;
//! the goldens run this tier headless with no peers attached (the stock code
//! paths through absent peers are inert), so those hooks are ported as the
//! inert paths only.
//! shortcut: env-var debug hooks (YAGPC_*trace/ring/dump) not ported; add them
//! only when a workload needs orbiter-style diagnostics.
#![allow(clippy::too_many_arguments)]

use crate::cpu::Cpu;
use crate::instr::DInstr;

pub const PROC_MSC: usize = 0;
pub const PROC_SELFTEST: usize = 25;
pub const PROC_ALL: u32 = 0xffff_ff80;
pub const PROC_ALL_BCE: u32 = 0x7fff_ff80;

pub const INTA_GO_NOGO: u32 = 0x8000_0000;
pub const INTA_ROS_PAR: u32 = 0x1000_0000;
pub const INTA_CM_IDLE: u32 = 0x2000_0000;
pub const INTA_IOP_FAIL: u32 = 0x4000_0000;

pub const INTB_DEV_OUT: u32 = 1;
pub const INTB_R123: u32 = 2;
pub const INTB_DMA: u32 = 3;
pub const INTB_QUEUE: u32 = 4;
pub const INTB_MIA: u32 = 5;
const INTB_CODE_MASK: u32 = 0x7000_0000;
const INTB_CODE_SHIFT: u32 = 28;
pub const INTB_QUEUE_OVF: u32 = 0x0800_0000;

pub const BST_S: u32 = 1 << (31 - 15);
pub const BST_ST: u32 = 1 << (31 - 22);
pub const BST_TO: u32 = 1 << (31 - 26);
pub const BST_ITO: u32 = 1 << (31 - 25);
pub const BST_I: u32 = 1 << (31 - 29);

const WD_TICK_US: f64 = 768.0;
const WD_COUNT_MASK: u32 = 0xfff;
const MIA_WRITE_MASK: u32 = 0x7fff_ff80;
const MIA_READ_MASK: u32 = 0xffff_ff00;
const RECV_TIMEOUT_FLOOR_US: f64 = 2000.0;
const MTO_TICK_US: f64 = 16.5;
const MSC_REPEAT_TICK_US: f64 = 33.0;
const DISCRETE_IN_A_DEFAULT: u32 = 0x0a00_0000;
const DISCRETE_IN_B_DEFAULT: u32 = 0x2100_0000;
const DISCRETE_A_MM1_READY: u32 = 0x0200_0000;
const DISCRETE_A_MM2_READY: u32 = 0x0100_0000;
const MM1_BCE: usize = 18;
const MM2_BCE: usize = 19;

use crate::regmem::{Register, RegisterFile};

pub fn proc_bit(p: usize) -> u32 {
    0x8000_0000u32 >> p
}
pub fn proc_get(r: &Register, p: usize) -> u32 {
    if r.get32() & proc_bit(p) != 0 {
        1
    } else {
        0
    }
}
pub fn proc_set(r: &mut Register, p: usize, v: u32) {
    let m = proc_bit(p);
    let cur = r.get32();
    r.set32(if v != 0 { cur | m } else { cur & !m });
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DmaDir {
    Read,
    Write,
}

#[derive(Clone, Copy)]
pub struct DmaReq {
    pub addr: u32,
    pub dir: DmaDir,
    pub bce: i32, // -1 none, else bceNum-1 index
}

#[derive(Clone)]
pub struct Msc {
    pub reg_fail_disc: Register,
    pub fail_disc_seen: u32,
    pub reg_int_prog: Register,
}

#[derive(Clone)]
pub struct Mia {
    pub bce_num: i32,
    pub latch: u32,
    pub latch_valid: bool,
    pub latch_cmd_sync: bool,
    pub last_from_latch: bool,
    pub rx_next_us: f64,
    pub last_cmd_sync: bool,
}

#[derive(Clone)]
pub struct Bce {
    pub bce_num: i32,
    pub mia: Mia,
    pub delay_active: bool,
    pub delay_pc: u32,
    pub delay_until_us: f64,
    pub recv_active: bool,
    pub recv_pc: u32,
    pub recv_addr: u32,
    pub recv_cmd: u32,
    pub recv_left: u32,
    pub recv_since_us: f64,
    pub recv_got_any: bool,
    pub recv_await_cmd: bool,
    pub recv_skipped_echo: bool,
    pub recv_errored: bool,
    pub wire_hold_until_us: f64,
    pub recv_count: u32,
    pub arming_words: i32,
}

pub struct Iop {
    pub cpu: Cpu,
    pub msc: Msc,
    pub bce: Vec<Bce>,
    pub cur_pe: usize,
    pub dma_burst: bool,
    pub dma_force_bad_parity: bool,
    pub data_force_bad_parity: bool,
    pub reg_xmit_ena: Register,
    pub reg_recv_ena: Register,
    pub bus_marks_sync: u32,
    pub wire_hold_buses: u32,
    pub reg_prog_except: Register,
    pub reg_busy_wait: Register,
    pub reg_halt: Register,
    pub reg_indicator: Register,
    pub last_bus_cmd: [u32; 32],
    pub reg_discrete_out: Register,
    pub reg_discrete_in_a: Register,
    pub reg_discrete_in_b: Register,
    pub reg_rm_status: Register,
    pub wd_count: u32,
    pub wd_running: bool,
    pub wd_timeout: bool,
    pub wd_accum_us: f64,
    pub wd_last_us: f64,
    pub rm_voter_inhibit: bool,
    pub rm_test_inputs: u32,
    pub rm_voter_fail: bool,
    pub reg_interrupts: RegisterFile,
    pub int_force_test: bool,
    pub parity_enabled: bool,
    pub force_h_bus_parity: bool,
    pub force_queue_parity: bool,
    pub force_dma_parity: bool,
    pub force_mia_parity: bool,
    pub ls_bad_parity: [u32; 26],
    pub reg_cc_data: Register,
    // local store
    pub store_page: Vec<RegisterFile>,
    pub slice: i32,
    pub cur_bce: i32,
    pub cur_page: usize,
    // dma queue
    pub dma_items: Vec<DmaReq>,
    pub dma_head: usize,
    pub dma_count: usize,
    pub clock_cycle_count: i64,
    pub bus_free_us: [f64; 32],
    pub msc_repeat_active: bool,
    pub msc_repeat_pc: u32,
    pub msc_repeat_until_us: f64,
    pub recv_timeout_floor_us: f64,
    pub fc_zero_completions: i64,
    pub dma_queued_read: [i64; 32],
    pub clear_watch: [i32; 32],
}

impl Iop {
    pub fn new(cpu: Cpu) -> Self {
        let mut iop = Iop {
            cpu,
            msc: Msc {
                reg_fail_disc: Register::default(),
                fail_disc_seen: 0,
                reg_int_prog: Register::default(),
            },
            bce: (1..=24)
                .map(|n| Bce {
                    bce_num: n,
                    mia: Mia {
                        bce_num: n,
                        latch: 0,
                        latch_valid: false,
                        latch_cmd_sync: false,
                        last_from_latch: false,
                        rx_next_us: 0.0,
                        last_cmd_sync: false,
                    },
                    delay_active: false,
                    delay_pc: 0,
                    delay_until_us: 0.0,
                    recv_active: false,
                    recv_pc: 0,
                    recv_addr: 0,
                    recv_cmd: 0,
                    recv_left: 0,
                    recv_since_us: 0.0,
                    recv_got_any: false,
                    recv_await_cmd: false,
                    recv_skipped_echo: false,
                    recv_errored: false,
                    wire_hold_until_us: 0.0,
                    recv_count: 0,
                    arming_words: -1,
                })
                .collect(),
            cur_pe: 0,
            dma_burst: true,
            dma_force_bad_parity: false,
            data_force_bad_parity: false,
            reg_xmit_ena: Register::default(),
            reg_recv_ena: Register::default(),
            bus_marks_sync: 0,
            wire_hold_buses: 0,
            reg_prog_except: Register::default(),
            reg_busy_wait: Register::default(),
            reg_halt: Register::default(),
            reg_indicator: Register::default(),
            last_bus_cmd: [0; 32],
            reg_discrete_out: Register::default(),
            reg_discrete_in_a: Register::default(),
            reg_discrete_in_b: Register::default(),
            reg_rm_status: Register::default(),
            wd_count: 0,
            wd_running: false,
            wd_timeout: false,
            wd_accum_us: 0.0,
            wd_last_us: 0.0,
            rm_voter_inhibit: false,
            rm_test_inputs: 0,
            rm_voter_fail: false,
            reg_interrupts: RegisterFile::create(5),
            int_force_test: false,
            parity_enabled: false,
            force_h_bus_parity: false,
            force_queue_parity: false,
            force_dma_parity: false,
            force_mia_parity: false,
            ls_bad_parity: [0; 26],
            reg_cc_data: Register::default(),
            store_page: (0..=PROC_SELFTEST).map(|_| RegisterFile::create(16)).collect(),
            slice: 0,
            cur_bce: 0,
            cur_page: 0,
            dma_items: Vec::new(),
            dma_head: 0,
            dma_count: 0,
            clock_cycle_count: 0,
            bus_free_us: [0.0; 32],
            msc_repeat_active: false,
            msc_repeat_pc: 0,
            msc_repeat_until_us: 0.0,
            recv_timeout_floor_us: RECV_TIMEOUT_FLOOR_US,
            fc_zero_completions: 0,
            dma_queued_read: [0; 32],
            clear_watch: [0; 32],
        };
        iop_reset_discrete_inputs(&mut iop);
        iop
    }

    // ---- local store ----
    pub fn ls32(&self, page: usize, bank: usize, word: usize) -> u32 {
        self.store_page[page].regs[bank * 4 + word].get32()
    }
    pub fn set_ls32(&mut self, page: usize, bank: usize, word: usize, v: u32) {
        self.store_page[page].regs[bank * 4 + word].set32(v);
    }
    pub fn ls16(&self, page: usize, bank: usize, word: usize) -> u32 {
        self.store_page[page].regs[bank * 4 + word].get16()
    }
    pub fn set_ls16(&mut self, page: usize, bank: usize, word: usize, v: u32) {
        self.store_page[page].regs[bank * 4 + word].set16(v);
    }
    pub fn next_slice(&mut self) {
        self.slice += 1;
        if self.slice == 33 {
            self.slice = 0;
            self.cur_bce = 0;
            self.cur_page = 0;
        }
        if self.slice % 4 != 0 {
            self.cur_bce += 1;
            self.cur_page = self.cur_bce as usize;
        } else {
            self.cur_page = 0;
        }
    }
}

pub fn iop_now_us(iop: &Iop) -> f64 {
    iop.cpu.elapsed
}

pub fn get_pc(iop: &Iop) -> u32 {
    iop.ls32(iop.cur_page, 0, 2)
}
pub fn get_acc(iop: &Iop) -> u32 {
    (iop.ls16(iop.cur_page, 1, 3) << 16) | iop.ls16(iop.cur_page, 2, 3)
}
pub fn set_acc(iop: &mut Iop, v: u32) {
    let p = iop.cur_page;
    iop.set_ls16(p, 1, 3, v >> 16);
    iop.set_ls16(p, 2, 3, v & 0xffff);
}
pub fn get_bst(iop: &Iop) -> u32 {
    (iop.ls16(iop.cur_page, 2, 6) << 16) | iop.ls16(iop.cur_page, 2, 7)
}
pub fn set_bst(iop: &mut Iop, v: u32) {
    let p = iop.cur_page;
    iop.set_ls16(p, 2, 6, v >> 16);
    iop.set_ls16(p, 2, 7, v & 0xffff);
}
pub fn get_d(iop: &Iop) -> u32 {
    (iop.ls16(iop.cur_page, 1, 0) << 16) | iop.ls16(iop.cur_page, 2, 0)
}
pub fn set_d(iop: &mut Iop, v: u32) {
    let p = iop.cur_page;
    iop.set_ls16(p, 1, 0, v >> 16);
    iop.set_ls16(p, 2, 0, v & 0xffff);
}
pub fn set_nia(iop: &mut Iop, x: u32) {
    let p = iop.cur_page;
    iop.set_ls32(p, 0, 2, x & 0x3fff_f);
}
pub fn incr_nia(iop: &mut Iop, incr: i32) {
    let pc = get_pc(iop);
    set_nia(iop, (pc.wrapping_add(incr as u32)) & 0x3fff_f);
}

pub fn iop_msc_ea(iop: &Iop, mut disp: u32, indexed: bool) -> u32 {
    if disp & 0x400 != 0 {
        disp |= 0xffff_f800;
    }
    let pc = (get_pc(iop) + 1) & 0x3fff_f;
    let mut ea = pc.wrapping_add(disp) & 0x3fff_f;
    if indexed {
        let x = iop.ls32(iop.cur_page, 0, 3);
        ea = ea.wrapping_add(x) & 0x3fff_f;
    }
    ea
}
pub fn iop_msc_long_ea(iop: &Iop, addr: u32, indexed: bool) -> u32 {
    let mut ea = addr & 0x3fff_f;
    if indexed {
        let x = iop.ls32(iop.cur_page, 0, 3);
        ea = ea.wrapping_add(x) & 0x3fff_f;
    }
    ea
}
pub fn iop_bce_ea(iop: &Iop, mut disp: u32, m: bool) -> u32 {
    if disp & 0x400 != 0 {
        disp |= 0xffff_f800;
    }
    let mut ea = get_pc(iop).wrapping_add(1).wrapping_add(disp) & 0x3fff_f;
    if m {
        ea = ea.wrapping_add(2 * iop.cur_pe as u32) & 0x3fff_f;
    }
    ea
}

// ---- data-flow parity ----
pub fn iop_check_dma_parity(iop: &mut Iop) -> bool {
    if !(iop.parity_enabled && iop.force_dma_parity) {
        return false;
    }
    iop_signal_data_flow_parity(iop, INTB_DMA)
}
pub fn iop_check_queue_parity(iop: &mut Iop) -> bool {
    if !(iop.parity_enabled && iop.force_queue_parity) {
        return false;
    }
    iop_signal_data_flow_parity(iop, INTB_QUEUE)
}
pub fn iop_check_mia_parity(iop: &mut Iop) -> bool {
    if !(iop.parity_enabled && iop.force_mia_parity) {
        return false;
    }
    iop_signal_data_flow_parity(iop, INTB_MIA)
}
pub fn iop_check_local_store_parity(iop: &mut Iop, page: usize) -> bool {
    if !iop.parity_enabled || page > PROC_SELFTEST {
        return false;
    }
    if iop.ls_bad_parity[page] == 0 {
        return false;
    }
    iop.ls_bad_parity[page] = 0;
    iop_signal_data_flow_parity(iop, INTB_R123)
}
pub fn iop_signal_data_flow_parity(iop: &mut Iop, code: u32) -> bool {
    if !iop.parity_enabled {
        return false;
    }
    let cur = (iop.reg_interrupts.regs[1].get32() & INTB_CODE_MASK) >> INTB_CODE_SHIFT;
    let code = if cur > code { cur } else { code };
    let b = (iop.reg_interrupts.regs[1].get32() & !INTB_CODE_MASK) | (code << INTB_CODE_SHIFT);
    iop.reg_interrupts.regs[1].set32(b);
    iop.reg_halt.set32(0);
    iop.reg_xmit_ena.set32(0);
    iop.reg_recv_ena.set32(0);
    iop.reg_discrete_out.set32(0);
    iop.parity_enabled = false;
    iop.force_h_bus_parity = false;
    iop.force_queue_parity = false;
    iop.force_dma_parity = false;
    iop.force_mia_parity = false;
    iop.cpu.psw.set_int_code(0);
    iop.cpu.int_pending.iop_grp2 = true;
    true
}

// ---- memory ----
pub fn iop_g_eaf(iop: &mut Iop, addr: u32) -> u32 {
    if iop_check_dma_parity(iop) {
        return 0;
    }
    iop.cpu.main_storage.get32(addr)
}
pub fn iop_g_eah(iop: &mut Iop, addr: u32) -> u32 {
    if iop_check_dma_parity(iop) {
        return 0;
    }
    iop.cpu.main_storage.get16(addr)
}
fn iop_write_main16(iop: &mut Iop, addr: u32, value: u32) -> bool {
    if iop.cpu.main_storage.set16(addr, value, true) {
        return true;
    }
    crate::cpu::signal_dma_protect_violation(&mut iop.cpu);
    false
}
pub fn iop_s_eaf(iop: &mut Iop, addr: u32, value: u32) {
    if iop_check_dma_parity(iop) {
        return;
    }
    if !iop_write_main16(iop, addr, (value >> 16) & 0xffff) {
        return;
    }
    iop_write_main16(iop, addr + 1, value & 0xffff);
}
pub fn iop_s_eah(iop: &mut Iop, addr: u32, value: u32) {
    if iop_check_dma_parity(iop) {
        return;
    }
    iop_write_main16(iop, addr, value);
}

// ---- discretes / RM ----
pub fn iop_reset_discrete_inputs(iop: &mut Iop) {
    iop.reg_discrete_in_a.set32(DISCRETE_IN_A_DEFAULT);
    iop.reg_discrete_in_b.set32(DISCRETE_IN_B_DEFAULT);
}
fn iop_channel_running(iop: &Iop, p: usize) -> bool {
    let m = proc_bit(p);
    iop.reg_halt.get32() & iop.reg_busy_wait.get32() & m != 0
}
fn iop_mm_ready(iop: &Iop, stored: u32, mask: u32, bce: usize) -> u32 {
    if stored & mask == 0 {
        return 0;
    }
    if iop_channel_running(iop, bce) {
        0
    } else {
        mask
    }
}
pub fn iop_discrete_in_a(iop: &Iop) -> u32 {
    let stored = iop.reg_discrete_in_a.get32();
    let mut v = stored & !(DISCRETE_A_MM1_READY | DISCRETE_A_MM2_READY);
    v |= iop_mm_ready(iop, stored, DISCRETE_A_MM1_READY, MM1_BCE);
    v |= iop_mm_ready(iop, stored, DISCRETE_A_MM2_READY, MM2_BCE);
    v
}
pub fn iop_discrete_in_b(iop: &Iop) -> u32 {
    iop.reg_discrete_in_b.get32()
}
pub fn iop_rm_status(iop: &Iop) -> u32 {
    let mut v = iop.reg_rm_status.get32() & 0x0000_6000;
    if iop.rm_voter_inhibit {
        v |= 0x4000_0000;
    }
    v |= (iop.rm_test_inputs & 0xf) << 17;
    if iop.rm_voter_fail {
        v |= 0x0001_0000;
    }
    if iop.wd_timeout {
        v |= 0x0000_8000;
    }
    if iop.rm_voter_fail || iop.wd_timeout {
        v |= 0x8000_0000;
    }
    v |= iop.wd_count & WD_COUNT_MASK;
    v
}
fn iop_load_watchdog(iop: &mut Iop, value: u32) {
    iop.wd_count = value & WD_COUNT_MASK;
    iop.wd_running = true;
    iop.wd_timeout = false;
    iop.wd_accum_us = 0.0;
    iop.wd_last_us = iop.cpu.elapsed;
}
fn iop_load_watchdog_test(iop: &mut Iop, value: u32) {
    iop_load_watchdog(iop, value);
    iop.wd_running = false;
    iop.wd_count = (iop.wd_count + 1) & WD_COUNT_MASK;
    if iop.wd_count == 0 {
        iop.wd_timeout = true;
        iop_signal_group1(iop, INTA_GO_NOGO);
    }
}
fn iop_load_voter_test(iop: &mut Iop, data: u32) {
    iop.rm_voter_inhibit = data & 0x10 != 0;
    iop.rm_test_inputs = data & 0xf;
    let mut votes = 0;
    let mut b = 8u32;
    while b != 0 {
        if iop.rm_test_inputs & b != 0 {
            votes += 1;
        }
        b >>= 1;
    }
    iop.rm_voter_fail = votes >= 2;
}
pub fn iop_tick_watchdog(iop: &mut Iop) {
    if !iop.wd_running {
        return;
    }
    let now = iop.cpu.elapsed;
    iop.wd_accum_us += now - iop.wd_last_us;
    iop.wd_last_us = now;
    while iop.wd_accum_us >= WD_TICK_US {
        iop.wd_accum_us -= WD_TICK_US;
        iop.wd_count = (iop.wd_count + 1) & WD_COUNT_MASK;
        if iop.wd_count == 0 {
            iop.wd_timeout = true;
            iop.wd_running = false;
            iop.wd_accum_us = 0.0;
            iop_signal_group1(iop, INTA_GO_NOGO);
            return;
        }
    }
}
pub fn iop_signal_group1(iop: &mut Iop, bit: u32) {
    let a = iop.reg_interrupts.regs[0].get32() | bit;
    iop.reg_interrupts.regs[0].set32(a);
    iop.cpu.int_pending.iop_grp1 = true;
}

// ---- MIA (no servicer: latch-only) ----
pub fn mia_data_available(iop: &Iop, bce_idx: usize) -> bool {
    iop.bce[bce_idx].mia.latch_valid
}
pub fn mia_get_data(iop: &mut Iop, bce_idx: usize) -> u32 {
    let m = &mut iop.bce[bce_idx].mia;
    m.last_cmd_sync = false;
    if m.latch_valid {
        m.latch_valid = false;
        m.last_from_latch = true;
        m.last_cmd_sync = m.latch_cmd_sync;
        m.latch
    } else {
        m.last_from_latch = false;
        0
    }
}
pub fn mia_xmit_word(_iop: &mut Iop, _bce_idx: usize, _halfword: u32) {
    // no servicer attached: transmission leaves the machine
}
pub fn mia_xmit_cmd(iop: &mut Iop, bce_idx: usize, cmd24: u32) {
    let m = &mut iop.bce[bce_idx].mia;
    m.latch = cmd24 & 0x00ff_ffff;
    m.latch_valid = true;
    m.latch_cmd_sync = true;
    // no servicer: no wire echo beyond the adapter latch (stock inert path)
}

// ---- DMA queue ----
fn dmaq_push(iop: &mut Iop, req: DmaReq) {
    iop.dma_items.push(req);
    iop.dma_count += 1;
}
pub fn iop_queue_dma(iop: &mut Iop, addr: u32, dir: DmaDir, bce_idx: i32) {
    if bce_idx >= 0 && dir == DmaDir::Read {
        iop.dma_queued_read[bce_idx as usize + 1] += 1;
    }
    dmaq_push(iop, DmaReq { addr, dir, bce: bce_idx });
}
fn dmaq_shift(iop: &mut Iop) -> Option<DmaReq> {
    if iop.dma_count == 0 {
        return None;
    }
    let r = iop.dma_items[iop.dma_head];
    iop.dma_head += 1;
    iop.dma_count -= 1;
    Some(r)
}
fn dmaq_drop_for_bce(iop: &mut Iop, bce_idx: i32) {
    // rebuild the window without this BCE's requests (stock drop path, no trace)
    let mut kept: Vec<DmaReq> = Vec::new();
    for i in 0..iop.dma_count {
        let r = iop.dma_items[iop.dma_head + i];
        if r.bce != bce_idx {
            kept.push(r);
        }
    }
    iop.dma_items = kept;
    iop.dma_head = 0;
    iop.dma_count = iop.dma_items.len();
}
pub fn iop_exec_dma_queue(iop: &mut Iop) {
    if iop.dma_count == 0 {
        return;
    }
    // YAGPC_BUS_WORD_US defaults 0 = free wire: plain shift
    let req = match dmaq_shift(iop) {
        Some(r) => r,
        None => return,
    };
    match req.dir {
        DmaDir::Read => {
            let data = iop.cpu.main_storage.get16(req.addr);
            set_d(iop, data);
            if req.bce >= 0 {
                mia_xmit_word(iop, req.bce as usize, data);
            }
        }
        DmaDir::Write => {
            let data = if req.bce >= 0 && mia_data_available(iop, req.bce as usize) {
                let d = mia_get_data(iop, req.bce as usize);
                set_d(iop, d);
                d
            } else {
                get_d(iop)
            };
            iop.cpu.main_storage.set16(req.addr, data, false); // bypasses protection
        }
    }
    if iop.dma_burst && iop.dma_count > 0 {
        iop_exec_dma_queue(iop);
    }
}

// ---- BCE receive / delay / error ----
pub fn iop_cur_bce_idx(iop: &Iop) -> Option<usize> {
    if iop.cur_page > 0 {
        Some(iop.cur_page - 1)
    } else {
        None
    }
}
pub fn iop_bce_receive_starting(iop: &Iop) -> bool {
    match iop_cur_bce_idx(iop) {
        None => true,
        Some(i) => {
            let pc = get_pc(iop) & 0x3fff_f;
            !(iop.bce[i].recv_active && iop.bce[i].recv_pc == pc)
        }
    }
}
pub fn iop_bce_status_or(iop: &mut Iop, p: usize, bits: u32) {
    if bits == 0 || p > PROC_SELFTEST {
        return;
    }
    let h = iop.ls16(p, 2, 6) | ((bits >> 16) & 0xffff);
    iop.set_ls16(p, 2, 6, h);
    let l = iop.ls16(p, 2, 7) | (bits & 0xffff);
    iop.set_ls16(p, 2, 7, l);
}
pub fn iop_bce_error_terminate(iop: &mut Iop, p: usize, cause: u32) {
    proc_set(&mut iop.reg_prog_except, p, 0);
    proc_set(&mut iop.reg_busy_wait, p, 0);
    proc_set(&mut iop.reg_indicator, p, 1);
    iop_bce_status_or(iop, p, cause);
    if p < 1 || p > 24 {
        return;
    }
    {
        let b = &mut iop.bce[p - 1];
        b.recv_active = false;
        b.recv_left = 0;
        b.recv_got_any = false;
    }
    while mia_data_available(iop, p - 1) {
        mia_get_data(iop, p - 1);
    }
    dmaq_drop_for_bce(iop, (p - 1) as i32);
}
fn iop_recv_timeout_us(iop: &Iop, p: usize) -> f64 {
    let mto = iop.ls32(p, 1, 3) & 0x3fff_f;
    let t = mto as f64 * MTO_TICK_US;
    if t > iop.recv_timeout_floor_us {
        t
    } else {
        iop.recv_timeout_floor_us
    }
}
fn bce_take_words(iop: &mut Iop, p: usize, now: f64) {
    // p is 1-based bus/pe number; bce index p-1
    while iop.bce[p - 1].recv_left > 0 && mia_data_available(iop, p - 1) {
        let data = mia_get_data(iop, p - 1);
        let (await_cmd, last_cmd_sync) =
            (iop.bce[p - 1].recv_await_cmd, iop.bce[p - 1].mia.last_cmd_sync);
        if await_cmd || last_cmd_sync {
            if await_cmd {
                let iuar_iua = iop.ls32(iop.cur_page, 2, 5) & 0x1f; // IUAR
                if last_cmd_sync && ((data >> 19) & 0x1f) == iuar_iua {
                    iop.bce[p - 1].recv_await_cmd = false;
                    iop.bce[p - 1].recv_since_us = now;
                }
                continue; // nothing is stored
            }
            let xmit_ena = proc_get(&iop.reg_xmit_ena, p) != 0;
            if !iop.bce[p - 1].recv_got_any && !iop.bce[p - 1].recv_skipped_echo && xmit_ena {
                iop.bce[p - 1].recv_skipped_echo = true;
                iop.bce[p - 1].recv_since_us = now;
                continue;
            }
            iop_bce_error_terminate(iop, p, BST_S);
            iop.bce[p - 1].recv_active = false;
            iop.bce[p - 1].recv_errored = true;
            return;
        }
        set_d(iop, data);
        let addr = iop.bce[p - 1].recv_addr;
        iop_write_main16(iop, addr, data);
        iop.bce[p - 1].recv_addr = (addr + 1) & 0x3fff_f;
        iop.bce[p - 1].recv_left -= 1;
        iop.bce[p - 1].recv_got_any = true;
        iop.bce[p - 1].recv_since_us = now;
    }
}
pub fn iop_bce_receive(iop: &mut Iop, addr: u32, count: u32) -> bool {
    let bi = match iop_cur_bce_idx(iop) {
        Some(i) => i,
        None => return true,
    };
    let p = iop.cur_pe;
    let pc = get_pc(iop) & 0x3fff_f;
    let now = iop.cpu.elapsed;
    iop.bce[bi].arming_words = -1;
    if !iop.bce[bi].recv_active || iop.bce[bi].recv_pc != pc {
        if count == 1 {
            iop.clear_watch[p] = 1;
        }
        iop.bce[bi].recv_active = true;
        iop.bce[bi].recv_pc = pc;
        iop.bce[bi].recv_addr = addr & 0x3fff_f;
        iop.bce[bi].recv_left = count;
        iop.bce[bi].recv_count = count;
        iop.bce[bi].recv_since_us = now;
        iop.bce[bi].recv_got_any = false;
        let bce_num = iop.bce[bi].bce_num as usize;
        iop.bce[bi].recv_await_cmd = proc_get(&iop.reg_xmit_ena, p) == 0
            && bce_num < 32
            && ((iop.bus_marks_sync >> bce_num) & 1) != 0;
        iop.bce[bi].recv_skipped_echo = false;
        iop.bce[bi].recv_errored = false;
        iop.bce[bi].recv_cmd = 0;
    }
    bce_take_words(iop, p, now);
    if iop.bce[bi].recv_errored {
        iop.bce[bi].recv_errored = false;
        return false;
    }
    if iop.bce[bi].recv_left == 0 {
        iop.bce[bi].recv_active = false;
        return true;
    }
    if !iop.bce[bi].recv_await_cmd && now - iop.bce[bi].recv_since_us >= iop_recv_timeout_us(iop, p)
    {
        // YAGPC_FC_ZERO buses (14-17,20-23) disabled: default not compiled in
        let cause = if iop.bce[bi].recv_got_any { BST_TO } else { BST_ITO };
        iop_bce_error_terminate(iop, p, cause);
    }
    false
}
pub fn iop_bce_delay(iop: &mut Iop, count: u32) -> bool {
    let bi = match iop_cur_bce_idx(iop) {
        Some(i) => i,
        None => return true,
    };
    let pc = get_pc(iop) & 0x3fff_f;
    let now = iop.cpu.elapsed;
    if !iop.bce[bi].delay_active || iop.bce[bi].delay_pc != pc {
        iop.bce[bi].delay_active = true;
        iop.bce[bi].delay_pc = pc;
        iop.bce[bi].delay_until_us = now + count as f64 * MTO_TICK_US;
    }
    if now < iop.bce[bi].delay_until_us {
        let mut held = false;
        while mia_data_available(iop, bi) {
            let d = mia_get_data(iop, bi);
            let cs = iop.bce[bi].mia.last_cmd_sync;
            iop.bce[bi].mia.latch = d;
            iop.bce[bi].mia.latch_cmd_sync = cs;
            held = true; // re-latches what it just took
        }
        if held {
            iop.bce[bi].mia.latch_valid = true;
        }
        return false;
    }
    iop.bce[bi].delay_active = false;
    true
}
pub fn iop_msc_repeat(iop: &mut Iop, v: &DInstr, met: bool) {
    let pc = get_pc(iop) & 0x3fff_f;
    let now = iop.cpu.elapsed;
    if !iop.msc_repeat_active || iop.msc_repeat_pc != pc {
        let mut count = v.df_get(b'd');
        if v.df_get(b'i') != 0 {
            count += iop.ls32(iop.cur_page, 0, 3) & 0x3fff_f;
        }
        iop.msc_repeat_active = true;
        iop.msc_repeat_pc = pc;
        iop.msc_repeat_until_us = now + count as f64 * MSC_REPEAT_TICK_US;
    }
    if met {
        iop.msc_repeat_active = false;
        incr_nia(iop, 2);
    } else if now >= iop.msc_repeat_until_us {
        iop.msc_repeat_active = false;
        incr_nia(iop, 1);
    }
}

// ---- wheel ----
pub fn iop_exec_processors(iop: &mut Iop) {
    iop.next_slice();
    let page = iop.cur_page;
    iop.cur_pe = page;
    if page == 0 {
        if proc_get(&iop.reg_halt, PROC_MSC) == 0 {
            return;
        }
        if proc_get(&iop.reg_busy_wait, PROC_MSC) == 0 {
            return;
        }
    } else {
        if proc_get(&iop.reg_halt, page) == 0 {
            return;
        }
        if proc_get(&iop.reg_busy_wait, page) == 0 {
            return;
        }
        if page >= 1
            && page <= 24
            && iop.cpu.elapsed < iop.bce[page - 1].wire_hold_until_us
        {
            return;
        }
    }
    if iop_check_queue_parity(iop) {
        return;
    }
    if iop_check_dma_parity(iop) {
        return;
    }
    if iop_check_local_store_parity(iop, page) {
        return;
    }
    let pc = get_pc(iop);
    let hw1 = iop.cpu.main_storage.get16(pc);
    let hw2 = iop.cpu.main_storage.get16(pc + 1);
    iop.set_ls16(page, 1, 2, hw1);
    iop.set_ls16(page, 2, 2, hw2);
    if page == 0 {
        crate::msc::msc_instr_exec(iop, hw1, hw2);
    } else {
        crate::bce::bce_instr_exec(iop, hw1, hw2);
    }
}
pub fn iop_exec_idle(iop: &mut Iop) {
    iop_exec_dma_queue(iop);
    iop_exec_processors(iop);
}
pub fn iop_exec(iop: &mut Iop) {
    iop_exec_dma_queue(iop); // channel-control stub is empty in stock
    iop_exec_processors(iop);
    iop_tick_watchdog(iop);
}
pub fn iop_exec_rm(iop: &mut Iop) {
    iop_tick_watchdog(iop);
}

pub fn iop_system_reset(iop: &mut Iop) {
    for b in iop.bce.iter_mut() {
        b.delay_active = false;
        b.delay_pc = 0;
        b.delay_until_us = 0.0;
        b.recv_active = false;
        b.recv_pc = 0;
        b.recv_addr = 0;
        b.recv_left = 0;
        b.recv_since_us = 0.0;
        b.recv_got_any = false;
        b.mia.latch = 0;
        b.mia.latch_valid = false;
        b.mia.rx_next_us = 0.0;
    }
    iop.cur_pe = 0;
    iop.dma_force_bad_parity = false;
    iop.data_force_bad_parity = false;
    for r in [
        &mut iop.reg_xmit_ena,
        &mut iop.reg_recv_ena,
        &mut iop.reg_prog_except,
        &mut iop.reg_busy_wait,
        &mut iop.reg_halt,
        &mut iop.reg_indicator,
        &mut iop.reg_discrete_out,
        &mut iop.reg_rm_status,
    ] {
        r.init();
    }
    iop.wd_count = 0;
    iop.wd_running = false;
    iop.wd_timeout = false;
    iop.wd_accum_us = 0.0;
    iop.rm_voter_inhibit = false;
    iop.rm_test_inputs = 0;
    iop.rm_voter_fail = false;
    iop.parity_enabled = false;
    iop.force_h_bus_parity = false;
    iop.force_queue_parity = false;
    iop.force_dma_parity = false;
    iop.force_mia_parity = false;
    iop.ls_bad_parity = [0; 26];
    for r in iop.reg_interrupts.regs.iter_mut() {
        r.init();
    }
    iop.int_force_test = false;
    iop.reg_cc_data.init();
    for rf in iop.store_page.iter_mut() {
        for r in rf.regs.iter_mut() {
            r.init();
        }
        rf.dse = [0; 8];
    }
    iop.slice = 0;
    iop.cur_bce = 0;
    iop.cur_page = 0;
    iop.dma_head = 0;
    iop.dma_count = 0;
    iop.msc_repeat_active = false;
    iop.msc_repeat_pc = 0;
    iop.msc_repeat_until_us = 0.0;
}
pub fn iop_get_cc_data(iop: &Iop) -> u32 {
    iop.reg_cc_data.get32()
}

pub fn iop_recv_from_cpu(iop: &mut Iop, cmd: u32, data: u32) {
    let is_output = cmd >> 31;
    let dev_select = (cmd >> 26) & 0x1f;
    iop.reg_cc_data.set32(data);
    let hbus_poisoned = iop.parity_enabled && iop.force_h_bus_parity;
    let queue_poisoned = iop.parity_enabled && iop.force_queue_parity;
    match cmd {
        0xc003_0000 => iop.dma_burst = false,
        0xc104_0000 => iop.dma_burst = true,
        0xc110_0000 => iop.dma_force_bad_parity = true,
        0xc010_0000 => iop.dma_force_bad_parity = false,
        0xc120_0000 => iop.data_force_bad_parity = true,
        0xc101_0000 => iop.parity_enabled = true,
        0xc001_0000 => {
            iop.parity_enabled = false;
            iop.force_h_bus_parity = false;
            iop.force_queue_parity = false;
            iop.force_dma_parity = false;
            iop.force_mia_parity = false;
        }
        0xc102_0000 => iop.force_h_bus_parity = true,
        0xc108_0000 => iop.force_queue_parity = true,
        0xc140_0000 => iop.force_dma_parity = true,
        0xc180_0000 => iop.force_mia_parity = true,
        0xc020_0000 => iop.data_force_bad_parity = false,
        0x8404_0000 | 0x8504_0000 => {
            let before = iop.reg_xmit_ena.get32();
            let after = if cmd == 0x8504_0000 {
                before | (data & MIA_WRITE_MASK)
            } else {
                before & !(data & MIA_WRITE_MASK)
            };
            iop.reg_xmit_ena.set32(after);
        }
        0x8408_0000 => {
            let v = iop.reg_recv_ena.get32() & !(data & MIA_WRITE_MASK);
            iop.reg_recv_ena.set32(v);
        }
        0x8508_0000 => {
            let v = iop.reg_recv_ena.get32() | (data & MIA_WRITE_MASK);
            iop.reg_recv_ena.set32(v);
        }
        0x8410_0000 => {
            let r0 = iop.reg_discrete_out.get32();
            let r2 = r0 & data;
            let r1 = r0 ^ r2;
            iop.reg_discrete_out.set32(r1);
        }
        0x8510_0000 => {
            let r1 = iop.reg_discrete_out.get32() | data;
            iop.reg_discrete_out.set32(r1);
        }
        0x8620_0000 => {
            let r1 = iop.reg_halt.get32();
            iop.reg_halt.set32(r1 & !data);
        }
        0x8720_0000 => {
            let r1 = iop.reg_halt.get32();
            if data & proc_bit(PROC_MSC) != 0 && r1 & proc_bit(PROC_MSC) == 0 {
                proc_set(&mut iop.reg_busy_wait, PROC_MSC, 0);
                let mst = iop.ls32(PROC_MSC, 2, 7) & !1u32;
                iop.set_ls32(PROC_MSC, 2, 7, mst);
            }
            iop.reg_halt.set32(r1 | data);
        }
        0x8440_0000 => {
            iop.reg_prog_except.set32(PROC_ALL);
            iop.reg_busy_wait.set32(0);
            iop.reg_halt.set32(0);
            iop.reg_xmit_ena.set32(0);
            iop.reg_recv_ena.set32(0);
            iop.reg_discrete_out.set32(0);
            for i in 1..=4 {
                iop.reg_interrupts.regs[i].set32(0);
            }
            let kept = iop.reg_interrupts.regs[0].get32() & (INTA_GO_NOGO | INTA_IOP_FAIL);
            iop.reg_interrupts.regs[0].set32(kept | INTA_CM_IDLE);
            iop.cpu.int_pending.iop_grp1 = true;
            iop.wd_count = 0;
            iop.wd_running = false;
            iop.wd_accum_us = 0.0;
        }
        0x8804_0000 => iop_load_watchdog(iop, data),
        0x8804_8000 => iop_load_watchdog_test(iop, data),
        0x8808_0000 => {
            let timer_latch = (data >> 1) & 1;
            let voter_latch = data & 1;
            let r1 = (iop.reg_rm_status.get32() & !0x6000) | (timer_latch << 13) | (voter_latch << 14);
            iop.reg_rm_status.set32(r1);
        }
        0x8810_0000 => iop_load_voter_test(iop, data),
        0x8818_0000 => {
            iop.int_force_test = true;
            iop.reg_interrupts.regs[0].set32(0xfc00_0000);
            iop.reg_interrupts.regs[1].set32(0x0c00_0000);
            iop.reg_interrupts.regs[3].set32(0x8000_0000);
            iop.reg_interrupts.regs[4].set32(0x8000_0000);
            iop.cpu.int_pending.iop_grp1 = true;
            iop.cpu.int_pending.iop_grp2 = true;
            iop.cpu.int_pending.ext3 = true;
            iop.cpu.int_pending.ext4 = true;
        }
        0x8814_0000 => iop.int_force_test = false,
        0x9200_0000 => {
            let v = iop.reg_prog_except.get32() | data;
            iop.reg_prog_except.set32(v);
        }
        0x9204_0000 => {
            proc_set(&mut iop.reg_busy_wait, PROC_MSC, 1);
            let mst = iop.ls32(PROC_MSC, 2, 7) | 1u32;
            iop.set_ls32(PROC_MSC, 2, 7, mst);
        }
        0xc100_8000 => return,
        0x0400_0000 => {
            let v = (iop.reg_xmit_ena.get32() << 1) & MIA_READ_MASK;
            iop.reg_cc_data.set32(v);
        }
        0x0404_0000 => {
            let v = (iop.reg_recv_ena.get32() << 1) & MIA_READ_MASK;
            iop.reg_cc_data.set32(v);
        }
        0x0408_0000 => {
            let v = iop.reg_discrete_out.get32();
            iop.reg_cc_data.set32(v);
        }
        0x040c_0000 => {
            let v = iop.reg_halt.get32();
            iop.reg_cc_data.set32(v);
        }
        0x0800_0000 | 0x0804_0000 | 0x0808_0000 | 0x080c_0000 | 0x0810_0000 => {
            let i = ((cmd >> 18) & 7) as usize; // 0x0800 step = 0x00040000 → >>18 gives 2,3,4,5,6/... use table
            let idx = match cmd {
                0x0800_0000 => 0,
                0x0804_0000 => 1,
                0x0808_0000 => 2,
                0x080c_0000 => 3,
                _ => 4,
            };
            let _ = i;
            let v = iop.reg_interrupts.regs[idx].get32();
            iop.reg_cc_data.set32(v);
            if !iop.int_force_test {
                iop.reg_interrupts.regs[idx].set32(0);
            }
        }
        0x0814_0000 => {
            let v = iop_rm_status(iop);
            iop.reg_cc_data.set32(v);
            if !iop.int_force_test {
                iop.reg_interrupts.regs[5].set32(0);
            }
        }
        0x0818_0000 => {
            let v = iop_discrete_in_a(iop);
            iop.reg_cc_data.set32(v);
        }
        0x081c_0000 => {
            let v = iop_discrete_in_b(iop);
            iop.reg_cc_data.set32(v);
        }
        0x1000_0000 => {
            let v = iop.reg_prog_except.get32();
            iop.reg_cc_data.set32(v);
        }
        0x1004_0000 => {
            let v = iop.reg_busy_wait.get32();
            iop.reg_cc_data.set32(v);
        }
        _ => {}
    }
    if dev_select == 0x8 {
        let data_select = (cmd >> 15) & 0x3ff;
        let region = data_select >> 5;
        let bank = (data_select >> 3) & 0x3;
        let word = data_select & 0x7;
        let region = region + ((cmd >> 4) & 0x1f);
        if region <= PROC_SELFTEST as u32 {
            if is_output == 1 {
                iop.set_ls32(region as usize, bank as usize, word as usize, data & 0x3fff_f);
                if region == PROC_MSC as u32 && bank == 0 && word == 2 {
                    iop.msc_repeat_active = false;
                }
                let bit = 1u32 << (bank * 4 + word);
                if hbus_poisoned {
                    iop.ls_bad_parity[region as usize] |= bit;
                } else {
                    iop.ls_bad_parity[region as usize] &= !bit;
                }
            } else {
                let v = 0xfffc_0000 | (iop.ls32(region as usize, bank as usize, word as usize) & 0x3fff_f);
                iop.reg_cc_data.set32(v);
            }
        }
        if queue_poisoned && iop_check_queue_parity(iop) {
            return;
        }
    }
    if hbus_poisoned {
        iop_signal_data_flow_parity(iop, INTB_DEV_OUT);
    }
}

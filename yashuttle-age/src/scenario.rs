//! Golden-scenario machine setups. `rich()` mirrors `oracle/probe.c`'s
//! dump-rich pokes value-for-value (both sides are pinned against the stock
//! oracle output, so any drift fails the byte goldens).

use crate::machine::{DmaEntry, Machine};

/// The scenario "dump-rich" machine.
pub fn rich() -> Machine {
    let mut m = Machine::default();

    // CPU
    m.psw1 = 0x8DCA_4031;
    m.psw2 = 0x000C_0014; // bit 19 set => reg set 1 => "r" reads set [1]
    for i in 0..8 {
        m.reg_files[0][i] = 0xA0 + i as u32;
        m.reg_files[1][i] = 0xB0 + i as u32;
        m.reg_files[2][i] = 0xC0 + 2 * i as u32;
    }
    m.dse[0][0] = 3;
    m.dse[0][7] = 15;
    m.dse[1][2] = 9;
    for i in 0..8 {
        m.dse[2][i] = (i & 0xf) as u8;
    }
    m.counter1 = 0xF00D_4242;
    m.counter2 = 0x2710;
    m.counter1_enabled = true;
    m.counter2_enabled = true;
    m.counter1_deferred = true;
    m.timer_accum_us = 0.125;
    m.elapsed_time_us = 1000.0;
    m.int_code = 0x0503_0000;
    m.int_pending.machine_check = true;
    m.int_pending.program_check = true;
    m.int_pending.clk1 = true;
    m.int_pending.iop_prog = true;
    m.int_pending.age = true;

    // IOP registers
    m.reg_halt = 0x03FF_FFFF;
    m.reg_xmit_ena = 0x8000_0100;
    m.reg_recv_ena = 0x0000_0008;
    m.reg_busy_wait = 0x4000_0000;
    m.reg_prog_except = 0x0080_0000;
    m.reg_indicator = 0x1234_0000;
    m.reg_discrete_out = 0x0000_FFFF;
    m.reg_discrete_in_a = 0x0A00_00FF;
    m.reg_discrete_in_b = 0x2100_0042;
    m.reg_rm_status = 0x0006_0000;
    m.msc_reg_fail_disc = 0x0000_001F;
    m.msc_reg_int_prog = 0x0000_0ABC;
    m.msc_fail_disc_seen = 0x8000_0000;
    m.reg_cc_data = 0xDEAD_BEEF;
    m.reg_interrupts = [0x8000_0000, 0x0000_0004, 0, 0x2000_0000, 0];
    m.cur_pe = 5;
    m.ls_slice = 11;
    m.ls_cur_bce = 3;
    m.ls_cur_page = 4;
    m.ls[0][2] = 0x0003_0001;
    m.ls[1][15] = 0xCAFE_BABE;
    m.ls[25][0] = 0x1234_5678;
    m.ls[25][7] = 0x00FF_00FF;

    // watchdog / RM / parity
    m.wd_count = 4095;
    m.wd_running = true;
    m.wd_timeout = true;
    m.wd_accum_us = 2.5;
    m.wd_last_us = 900.0;
    m.rm_voter_inhibit = true;
    m.rm_test_inputs = 0xA;
    m.rm_voter_fail = true;
    m.int_force_test = true;
    m.parity_enabled = true;
    m.force_hbus_parity = true;
    m.force_mia_parity = true;
    m.ls_bad_parity[0] = 0xDEAD;
    m.ls_bad_parity[25] = 0xBEEF;
    m.bus_free_us[7] = 1234.5;
    m.msc_repeat_active = true;
    m.msc_repeat_pc = 0x001A_2B3C;
    m.msc_repeat_until_us = 1010.5;
    m.xmit_words[3] = 77;
    m.dma_queued_read[3] = 12;
    m.clear_watch[9] = 1;

    // BCE 1 full, BCE 2 partial, BCE 24 default (pinned false/0.000 rows)
    let b = &mut m.bce[0];
    b.delay_active = true;
    b.delay_pc = 0x4400;
    b.delay_until_us = 1500.0;
    b.recv_active = true;
    b.recv_pc = 0x4410;
    b.recv_addr = 0x2100;
    b.recv_left = 6;
    b.recv_since_us = 950.0;
    b.recv_got_any = true;
    b.mia.latch = 0x2468_ACE0;
    b.mia.latch_valid = true;
    b.recv_await_cmd = true;
    b.recv_errored = true;
    b.recv_count = 819;
    b.wire_hold_until_us = 1250.25;
    b.mia.rx_next_us = 1033.0;
    b.mia.latch_cmd_sync = true;
    b.mia.last_cmd_sync = true;
    let b = &mut m.bce[1];
    b.delay_pc = 0x11;
    b.recv_left = 1;
    b.recv_count = 1;

    // DMA queue: real BCE, none, edge BCE 24, out-of-range 25 (clamps to none)
    m.dma = vec![
        DmaEntry { addr: 0x1000, dir: 0, bce: 1 },
        DmaEntry { addr: 0x1004, dir: 1, bce: -1 },
        DmaEntry { addr: 0x1008, dir: 0, bce: 24 },
        DmaEntry { addr: 0x100C, dir: 0, bce: -1 },
    ];

    // store protect: run start, byte boundaries, high end — through the
    // bus route, like the C probe: PSA arms (0x0-0x7 …) are refused.
    for x in 0x00000u32..0x00010 {
        m.set_store_protect(x, true);
    }
    for a in [0x2000u32, 0x2001, 0x40000, 0x40007, 0x40008, 0x7FFFE, 0x7FFFF] {
        m.set_store_protect(a, true);
    }
    m
}

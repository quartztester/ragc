//! Scenario driver mirroring oracle/probe.c — same scenario tables, same dump
//! formats — so Rust stdout/stderr diff byte-for-byte against tests/golden/.

use crate::cpu::Cpu;
use crate::iohost::IOHost;
use crate::iop::*;

const TICK_US: f64 = 16.5;

struct Sim {
    iop: Iop,
}

impl Sim {
    fn new() -> Sim {
        let mut cpu = Cpu::new(0x40000);
        cpu.gpc_id = 1;
        Sim { iop: Iop::new(cpu) }
    }
    fn ld(&mut self, addr: u32, hw: u32) {
        self.iop.cpu.main_storage.set16(addr, hw, false);
    }
    fn ldw(&mut self, addr: u32, fw: u32) {
        self.ld(addr, fw >> 16);
        self.ld(addr + 1, fw & 0xffff);
    }
    fn ls_write(&mut self, region: u32, bank: u32, word: u32, data: u32) {
        let dsel = (region << 5) | (bank << 3) | word;
        iop_recv_from_cpu(&mut self.iop, 0x8000_0000 | (8 << 26) | (dsel << 15), data);
    }
    fn ls_read(&mut self, region: u32, bank: u32, word: u32) {
        let dsel = (region << 5) | (bank << 3) | word;
        iop_recv_from_cpu(&mut self.iop, (8 << 26) | (dsel << 15), 0);
    }
    fn cmd(&mut self, c: u32, d: u32) {
        iop_recv_from_cpu(&mut self.iop, c, d);
    }
    fn slice(&mut self) {
        self.iop.cpu.elapsed += TICK_US;
        iop_exec(&mut self.iop);
    }
    fn rg(&self, region: usize, bank: usize, word: usize) -> u32 {
        self.iop.ls32(region, bank, word)
    }
    fn acc_of(&self, page: usize) -> u32 {
        (self.iop.ls16(page, 1, 3) << 16) | self.iop.ls16(page, 2, 3)
    }
    fn bst_of(&self, page: usize) -> u32 {
        self.rg(page, 2, 6) << 16 | (self.rg(page, 2, 7) & 0xffff)
    }
    fn dump_state(&self, n: i32) {
        let page = self.iop.cur_page;
        println!(
            "S{:04} t={:.1} pg={:<2} pc={:05x} I={:04x} {:04x} acc={:08x} x={:05x} bst={:08x} halt={:08x} busy={:08x} ind={:08x} pex={:08x} dma={}",
            n,
            self.iop.cpu.elapsed,
            page,
            self.rg(page, 0, 2) & 0x3fff_f,
            self.rg(page, 1, 2) & 0xffff,
            self.rg(page, 2, 2) & 0xffff,
            self.acc_of(page),
            self.rg(page, 0, 3) & 0x3fff_f,
            self.bst_of(page),
            self.iop.reg_halt.get32(),
            self.iop.reg_busy_wait.get32(),
            self.iop.reg_indicator.get32(),
            self.iop.reg_prog_except.get32(),
            self.iop.dma_count
        );
    }
    fn cmd_dump(&mut self, n: i32, c: u32, d: u32) {
        self.cmd(c, d);
        println!(
            "C{:02} cmd={:08x} data={:08x} cc={:08x} halt={:08x} busy={:08x} ind={:08x} pex={:08x} iA={:08x} iB={:08x} rm={:08x}",
            n,
            c,
            d,
            iop_get_cc_data(&self.iop),
            self.iop.reg_halt.get32(),
            self.iop.reg_busy_wait.get32(),
            self.iop.reg_indicator.get32(),
            self.iop.reg_prog_except.get32(),
            self.iop.reg_interrupts.regs[0].get32(),
            self.iop.reg_interrupts.regs[1].get32(),
            iop_rm_status(&self.iop)
        );
    }
    fn dump_final(&self, n: i32, scn: &str) {
        println!("E n={} scn={} t={:.1}", n, scn, self.iop.cpu.elapsed);
        let ip = &self.iop.cpu.int_pending;
        println!(
            "INT p={}{}{}{}{} code={:04} ext1={:04x} psw1={:08x} psw2={:08x} cc={:08x}",
            ip.iop_grp1 as u8,
            ip.iop_grp2 as u8,
            ip.iop_prog as u8,
            ip.ext3 as u8,
            ip.ext4 as u8,
            self.iop.cpu.int_code,
            self.iop.cpu.ext1_code,
            self.iop.cpu.psw.raw1(),
            self.iop.cpu.psw.raw2(),
            iop_get_cc_data(&self.iop)
        );
        println!(
            "MIA xmit={:08x} recv={:08x} par={} fH={} fQ={} fD={} fM={}",
            self.iop.reg_xmit_ena.get32(),
            self.iop.reg_recv_ena.get32(),
            self.iop.parity_enabled as u8,
            self.iop.force_h_bus_parity as u8,
            self.iop.force_queue_parity as u8,
            self.iop.force_dma_parity as u8,
            self.iop.force_mia_parity as u8
        );
        const WINS: [(u32, u32); 5] = [
            (0x0100, 0x0130),
            (0x02C0, 0x02D0),
            (0x0340, 0x0370),
            (0x0400, 0x0410),
            (0x04B0, 0x04D2),
        ];
        for (lo, hi) in WINS {
            for a in lo..hi {
                println!("H {:05x} {:04x}", a, self.iop.cpu.main_storage.get16(a));
            }
        }
        for pg in 0..=25usize {
            print!("P{:02}", pg);
            for k in 0..17 {
                print!(" {:08x}", self.rg(pg, k / 4, k % 4));
            }
            println!();
        }
        for p in 1..=24usize {
            let b = &self.iop.bce[p - 1];
            println!(
                "B{:02} dly={} rpc={:05x} rcv={} addr={:05x} left={} cnt={} since={:.1} got={} aw={} lat={:06x} lv={} wh={:.1}",
                p,
                b.delay_active as u8,
                b.delay_pc,
                b.recv_active as u8,
                b.recv_addr,
                b.recv_left,
                b.recv_count,
                b.recv_since_us,
                b.recv_got_any as u8,
                b.arming_words,
                b.mia.latch,
                b.mia.latch_valid as u8,
                b.wire_hold_until_us
            );
        }
    }
}

// ---------------------------------------------------------------- scenarios

/// Poison-matrix data injection: latch a non-command-sync MIA word so
/// bce_take_words stores it (not command echo-skip, not await-cmd).
fn inj(s: &mut Sim, bce_idx: usize, w: u32) {
    mia_xmit_cmd(&mut s.iop, bce_idx, w);
    s.iop.bce[bce_idx].mia.latch_cmd_sync = false;
}

fn sc_msc1() {
    let mut s = Sim::new();
    s.ldw(0x0100, 0x0000_CAFE);
    s.ldw(0x0102, 0xFFFF_FFFB);
    s.ldw(0x0104, 0x0000_F0F0);
    s.ldw(0x0106, 0x0000_0000);
    s.ldw(0x0108, 0x0000_0F0F);
    s.ldw(0x010A, 0x0000_5A5A);
    s.ldw(0x010C, 0x0000_0000);
    s.ldw(0x0290, 0x0000_0084);
    s.ldw(0x00F0, 0x0000_0007);
    s.ldw(0x00F4, 0x0000_FF00);
    s.ldw(0x0212, 0xFFFF_FFFF);
    for a in 0x00C0..0x00D0 {
        s.ld(a, 0);
    }
    s.ls_write(0, 2, 6, 0x00C0); // ECR
    s.cmd(0x8720_0000, 0x8000_0000); // enable MSC
    s.ls_write(0, 0, 2, 0x0010); // MSC PC
    s.cmd(0x9204_0000, 0); // LOAD MSC BUSY

    s.ld(0x0010, 0xF100);
    s.ld(0x0011, 0x0120);
    s.ld(0x0012, 0xEF05);
    s.ld(0x0013, 0xEB02);
    for i in 0..28u32 {
        s.ld(0x0014 + i, 0x0800 + i); // fillers
    }
    s.ld(0x0122, 0xEF2A);
    s.ld(0x0123, 0xE600);
    s.ld(0x0124, 0xF000);
    s.ld(0x0125, 0x0040);
    s.ld(0x0126, 0xEF77);
    s.ld(0x0127, 0xA798);
    s.ld(0x00CE, 0xF000);
    s.ld(0x00CF, 0x0126);
    let words: &[(u32, u32)] = &[
        (0x0040, 0xEF05),
        (0x0041, 0xEB02),
        (0x0042, 0xF400),
        (0x0043, 0x0100),
        (0x0044, 0xED03),
        (0x0045, 0x80FB),
        (0x0046, 0xF402),
        (0x0047, 0x0102),
        (0x0048, 0xF502),
        (0x0049, 0x0112),
        (0x004A, 0x48B3),
        (0x004B, 0x50B7),
        (0x004C, 0x60B5),
        (0x004D, 0x70B8),
        (0x004E, 0x2403),
        (0x004F, 0xEF00),
        (0x0050, 0x2403),
        (0x0051, 0xEF09),
        (0x0052, 0xEF0A),
        (0x0053, 0xEF0B),
        (0x0054, 0xEF07),
        (0x0055, 0xF600),
        (0x0056, 0x0007),
        (0x0057, 0xEF11),
        (0x0058, 0xEF12),
        (0x0059, 0xEF13),
        (0x005A, 0xEF14),
        (0x005B, 0xEF05),
        (0x005C, 0xE901),
        (0x005D, 0xEB80),
        (0x005E, 0xE500),
        (0x005F, 0xEA02),
        (0x0060, 0xEF64),
        (0x0061, 0xEE05),
        (0x0062, 0xEC02),
        (0x0063, 0xE805),
        (0x0064, 0x90AD),
        (0x0065, 0x1000),
        (0x0066, 0xE000),
        (0x0067, 0xE001),
        (0x0068, 0xE002),
        (0x0069, 0xE003),
        (0x006A, 0xE100),
        (0x006B, 0xE200),
        (0x006C, 0xE300),
        (0x006D, 0xE400),
        (0x006E, 0x3012),
        (0x006F, 0x38F0),
        (0x0070, 0xF400),
        (0x0071, 0x0212),
        (0x0072, 0xD002),
        (0x0073, 0xEF77),
        (0x0074, 0xC800),
        (0x0075, 0xD400),
    ];
    // second half verbatim
    let words2: &[(u32, u32)] = &[
        (0x0076, 0xEF99),
        (0x0077, 0xF604),
        (0x0078, 0x00F0),
        (0x0079, 0xEF9A),
        (0x007A, 0xEF9B),
        (0x007B, 0xEF9C),
        (0x007C, 0xF704),
        (0x007D, 0x00F4),
        (0x007E, 0xEF9D),
        (0x007F, 0xEF9E),
        (0x0080, 0xEF9F),
        (0x0081, 0xF004),
        (0x0082, 0x0290),
        (0x0083, 0xEFA0),
        (0x0084, 0xEFAB),
        (0x0085, 0x0800),
    ];
    for (a, w) in words.iter().filter(|(a, _)| *a < 0x0076) {
        s.ld(*a, *w);
    }
    for (a, w) in words2 {
        s.ld(*a, *w);
    }
    for i in 0..220 {
        s.slice();
        s.dump_state(i);
    }
    s.dump_final(220, "msc1");
}

fn sc_bce1() {
    let mut s = Sim::new();
    s.iop.recv_timeout_floor_us = 0.0;
    s.ldw(0x0100, 0x1000_0000);
    s.ldw(0x0120, 0);
    s.ldw(0x0290, 0);
    s.ld(0x02CE, 0x0000);
    s.ld(0x02CF, 0x03A0);
    s.ld(0x02C6, 0x0000);
    s.ld(0x02C7, 0x0500);
    s.ldw(0x0354, 0x0000_0360);
    for a in 0x0400..0x0410 {
        s.ld(a, 0xA000 | a);
    }
    // MSC dispatch micro: @LF SIO mask, @SIO, @WAT
    s.ld(0x0010, 0xF400);
    s.ld(0x0011, 0x0100);
    s.ld(0x0012, 0xE400);
    s.ld(0x0013, 0x0800);
    s.cmd(0x8720_0000, 0x8000_0000 | 0x1000_0000); // enable MSC + BCE3
    s.ls_write(0, 0, 2, 0x0010);
    s.ls_write(3, 0, 2, 0x0300); // BCE3 PC
    s.ls_write(3, 2, 3, 0x0400); // BCE3 BASE
    s.ls_write(3, 1, 3, 10); // BCE3 MTO = 10
    s.cmd(0x8504_1000, 0x1000_0000); // XMIT ENA bce3
    s.cmd(0x8508_1000, 0x1000_0000); // RECV ENA bce3
    proc_set(&mut s.iop.reg_busy_wait, 3, 1);

    s.ld(0x0300, 0xF200);
    s.ld(0x0301, 0x0400);
    s.ld(0x0302, 0xF640);
    s.ld(0x0303, 0x082A);
    s.ld(0x0304, 0x8200);
    s.ld(0x0305, 0xF508);
    s.ld(0x0306, 0x0003);
    s.ld(0x0307, 0x000C);
    s.ld(0x0308, 0x0123);
    s.ld(0x0309, 0xC003);
    s.ld(0x030A, 0x2020);
    s.ld(0x030B, 0x6000);
    s.ld(0x032C, 0x0000);
    s.ld(0x032D, 0x0000);
    s.ld(0x0354, 0x0000);
    s.ld(0x0355, 0x0360);
    s.ld(0x0360, 0xF300);
    s.ld(0x0361, 0x0001);
    s.ld(0x0362, 0xE800);
    s.ld(0x0363, 0x0800);
    s.ld(0x0380, 0xE800);
    s.ld(0x0381, 0x5137);
    s.ld(0x0382, 0x1000);
    s.ld(0x0383, 0xB005);
    s.ld(0x0384, 0xE000);
    s.ld(0x0385, 0xF800);
    s.ld(0x0386, 0x02C8);
    s.ld(0x03A0, 0xFA00);
    s.ld(0x03A1, 0x02C0);
    s.ld(0x03A2, 0x412D);
    s.ld(0x03A3, 0x0800);
    s.ld(0x03C0, 0x0000);

    println!("PHASE A");
    for i in 0..350 {
        s.slice();
        s.dump_state(i);
    }
    s.cmd_dump(0, 0x8504_1000, 0x1000_0000); // XMIT DISABLE bce3
    s.ls_write(3, 0, 2, 0x030A);
    proc_set(&mut s.iop.reg_busy_wait, 3, 1);
    s.cmd_dump(1, 0x9204_0000, 0);
    proc_set(&mut s.iop.reg_busy_wait, 0, 0);
    mia_xmit_cmd(&mut s.iop, 2, 0x40082A); // injected listen command (iua 8)
    println!("PHASE B");
    for i in 350..500 {
        s.slice();
        s.dump_state(i);
    }
    s.cmd_dump(2, 0x8504_1000, 0x1000_0000); // XMIT ENABLE bce3
    s.ls_write(3, 0, 2, 0x0380);
    proc_set(&mut s.iop.reg_busy_wait, 3, 1);
    println!("PHASE C");
    for i in 500..850 {
        s.slice();
        s.dump_state(i);
    }
    s.ls_write(3, 0, 2, 0x03C0);
    proc_set(&mut s.iop.reg_busy_wait, 3, 1);
    println!("PHASE D");
    for i in 850..1000 {
        s.slice();
        s.dump_state(i);
    }
    s.dump_final(1000, "bce1");
}

fn sc_mscbce() {
    let mut s = Sim::new();
    s.iop.recv_timeout_floor_us = 0.0;
    s.ldw(0x0100, 0);
    s.ldw(0x0210, 0x0000_2000);
    for a in 0x0400..0x0410 {
        s.ld(a, 0xB000 | a);
    }
    let v = 0xF300_0000 | (18 << 19) | 0x0320; // @LBP bce18 addr 0x0320
    s.ld(0x0200, v >> 16);
    s.ld(0x0201, v & 0xffff);
    let v = 0xF200_0000 | (18 << 19) | 0x0400; // @LBB bce18 base=0x0400
    s.ld(0x0202, v >> 16);
    s.ld(0x0203, v & 0xffff);
    s.ld(0x0204, 0xF400);
    s.ld(0x0205, 0x0210);
    s.ld(0x0206, 0xE400);
    s.ld(0x0207, 0xD464);
    s.ld(0x0208, 0xEF01);
    s.ld(0x0209, 0xE790);
    s.ld(0x020A, 0x3012);
    s.ld(0x020B, 0x0800);
    s.ld(0x0320, 0xF200);
    s.ld(0x0321, 0x0400);
    s.ld(0x0322, 0xF300);
    s.ld(0x0323, 0x0003);
    s.ld(0x0324, 0xE800);
    s.ld(0x0325, 0x0800);
    s.cmd(0x8720_0000, 0x8000_0000 | 0x0000_2000); // enable MSC + BCE18
    s.ls_write(0, 0, 2, 0x0200);
    s.ls_write(18, 1, 3, 3); // BCE18 MTO=3 (same cell as ACC-high — stock)
    s.cmd(0x8504_1000, 0x0000_2000); // xmit enable bce18
    s.cmd(0x9204_0000, 0); // LOAD MSC BUSY
    println!("PHASE A");
    for i in 0..220 {
        s.slice();
        s.dump_state(i);
    }
    s.ld(0x0030, 0xF400);
    s.ld(0x0031, 0x0210);
    s.ld(0x0032, 0xE400);
    s.ld(0x0033, 0xE300);
    s.ld(0x0034, 0x0800);
    s.ls_write(18, 0, 2, 0x0320);
    proc_set(&mut s.iop.reg_busy_wait, 18, 1);
    s.cmd_dump(0, 0x8620_0000, 0x0000_2000);
    proc_set(&mut s.iop.reg_halt, 18, 1);
    s.cmd_dump(1, 0x9204_0000, 0);
    proc_set(&mut s.iop.reg_prog_except, 0, 1);
    println!("PHASE B");
    for i in 220..400 {
        s.slice();
        s.dump_state(i);
    }
    s.dump_final(400, "mscbce");
}

fn sc_mscbce2() {
    let mut s = Sim::new();
    s.iop.recv_timeout_floor_us = 0.0;

    s.ld(0x0102, 0xFFFB); // phase D: negative halfword
    s.ld(0x0320, 0xF300); // A: #RDLI 1 starve -> MTO ITO
    s.ld(0x0321, 0x0001);
    s.ld(0x0330, 0xF300); // B: #RDLI 1 completes
    s.ld(0x0331, 0x0001);
    s.ld(0x0332, 0xE800); // #SIB
    s.ld(0x0333, 0x0800); // #WAT
    s.ldw(0x0340, 0xF6500123); // C: #CMDI u=10 i=0x123
    s.ld(0x0342, 0xE800);
    s.ld(0x0343, 0x0800);
    s.ldw(0x0010, 0xF4080102); // D: @LH (bits26-18=100000010)
    s.ldw(0x0012, 0xF5000120); // D: @STF
    s.ld(0x0014, 0x0800); // D: @WAT

    s.cmd(0x8720_0000, 0x8000_0000 | 0x0000_2000); // enable MSC + BCE18
    s.ls_write(18, 2, 3, 0x0400); // BASE (recv lands in H window)
    // MTO=21: 346.5us stock vs 693us mutant — straddles the 33-slice
    // (544.5us) revisit period, so the ITO lands on a different visit
    s.ls_write(18, 1, 3, 21);
    s.ls_write(18, 0, 2, 0x0320); // bce1-style dispatch
    proc_set(&mut s.iop.reg_busy_wait, 18, 1);

    println!("PHASE A"); // P05: MTO-timed ITO
    for i in 0..60 {
        s.slice();
        s.dump_state(i);
    }

    println!("PHASE B"); // P04: #RDLI completes -> incr 2
    s.ls_write(18, 1, 3, 1000); // MTO = 1000: no timeout
    s.ls_write(18, 0, 2, 0x0330);
    proc_set(&mut s.iop.reg_busy_wait, 18, 1);
    for i in 60..135 {
        s.slice();
        if i == 70 {
            inj(&mut s, 17, 0x1234);
        }
        if i == 95 {
            inj(&mut s, 17, 0x5678);
        }
        s.dump_state(i);
    }

    println!("PHASE C"); // P08: #CMDI, xmit DISABLED
    s.cmd_dump(0, 0x8404_0000, 0x0000_2000); // XMIT DISABLE bce18
    s.ls_write(18, 0, 2, 0x0340);
    proc_set(&mut s.iop.reg_busy_wait, 18, 1);
    for i in 135..175 {
        s.slice();
        s.dump_state(i);
    }

    println!("PHASE D"); // P13: @LH negative -> sign-ext
    s.ls_write(0, 0, 2, 0x0010);
    s.cmd_dump(1, 0x9204_0000, 0); // LOAD MSC BUSY
    for i in 175..215 {
        s.slice();
        s.dump_state(i);
    }
    s.dump_final(215, "mscbce2");
}

fn sc_cpulink() {
    let mut s = Sim::new();
    let mut n = 0;
    s.cmd_dump(n, 0x8720_0000, 0x8000_0000 | 0x1000_0000 | 0x0000_2000);
    n += 1; // enable MSC,BCE3,BCE18
    s.cmd_dump(n, 0x9204_0000, 0);
    n += 1; // LOAD MSC BUSY
    for i in 0..3 {
        s.slice();
        s.dump_state(i);
    }
    s.ls_write(3, 0, 2, 0x0300);
    s.ls_write(18, 0, 2, 0x0320);
    s.ls_write(0, 2, 6, 0x0116); // ECR
    s.ls_read(3, 0, 2);
    println!("LS3PC cc={:08x}", iop_get_cc_data(&s.iop));
    s.cmd_dump(n, 0x8504_1000, 0x1000_0000);
    n += 1; // XMIT ENA bce3
    s.cmd_dump(n, 0x0400_0000, 0);
    n += 1; // READ MIA XMIT STATUS
    s.cmd_dump(n, 0x8408_0000, 0x1000_0000);
    n += 1; // RECV DIS bce3
    s.cmd_dump(n, 0x0404_0000, 0);
    n += 1; // READ MIA RECV STATUS
    s.cmd_dump(n, 0x8510_0000, 0x0F00_0000);
    n += 1; // DISCRETE OUT SET
    s.cmd_dump(n, 0x8410_0000, 0x1000_0000);
    n += 1; // DISCRETE OUT RESET
    s.cmd_dump(n, 0x0408_0000, 0);
    n += 1; // READ DISCRETE OUT
    s.cmd_dump(n, 0x0818_0000, 0);
    n += 1; // READ DISCRETE A
    proc_set(&mut s.iop.reg_busy_wait, 18, 1);
    s.cmd_dump(n, 0x0818_0000, 0);
    n += 1;
    proc_set(&mut s.iop.reg_busy_wait, 3, 1);
    s.cmd_dump(n, 0x0818_0000, 0);
    n += 1;
    proc_set(&mut s.iop.reg_busy_wait, 3, 0);
    s.cmd_dump(n, 0x081c_0000, 0);
    n += 1; // READ DISCRETE B
    s.cmd_dump(n, 0x1000_0000, 0);
    n += 1; // READ STATUS1
    s.cmd_dump(n, 0x1004_0000, 0);
    n += 1; // READ STATUS4
    s.cmd_dump(n, 0x8620_0000, 0x1000_0000);
    n += 1; // CONFIGURE HALT bce3
    s.cmd_dump(n, 0x8804_0000, 0x0000_0FFF);
    n += 1; // LOAD GO/NO-GO
    s.iop.cpu.elapsed += 1000.0;
    s.cmd_dump(n, 0x0814_0000, 0);
    n += 1; // READ RM STATUS
    for _ in 0..3 {
        s.iop.cpu.elapsed += 1500.0;
        iop_exec_rm(&mut s.iop);
    }
    s.cmd_dump(n, 0x0814_0000, 0);
    n += 1;
    s.cmd_dump(n, 0x8810_0000, 0x0000_0012);
    n += 1; // LOAD TEST REG (2 votes -> fail)
    s.cmd_dump(n, 0x0814_0000, 0);
    n += 1;
    s.cmd_dump(n, 0x8808_0000, 0x0000_0003);
    n += 1; // CONFIG TERM LATCHES
    s.cmd_dump(n, 0x0814_0000, 0);
    n += 1;
    s.cmd_dump(n, 0x8818_0000, 0);
    n += 1; // TEST INTERRUPTS
    s.cmd_dump(n, 0x0800_0000, 0);
    n += 1;
    s.cmd_dump(n, 0x0800_0000, 0);
    n += 1;
    s.cmd_dump(n, 0x8814_0000, 0);
    n += 1; // ENABLE INTERRUPTS
    s.cmd_dump(n, 0x0800_0000, 0);
    n += 1; // READ INT A (destructive now)
    s.cmd_dump(n, 0x0804_0000, 0);
    n += 1;
    s.cmd_dump(n, 0x0808_0000, 0);
    n += 1;
    s.cmd_dump(n, 0x080c_0000, 0);
    n += 1;
    s.cmd_dump(n, 0x0810_0000, 0);
    n += 1;
    s.cmd_dump(n, 0x8440_0000, 0);
    n += 1; // MASTER RESET
    s.cmd_dump(n, 0xC003_0000, 0);
    n += 1; // DMA BURST INHIBIT
    s.cmd_dump(n, 0xC104_0000, 0);
    n += 1; // DMA BURST ENABLE
    s.cmd_dump(n, 0xC101_0000, 0);
    n += 1; // ENABLE FLOW PARITY
    s.cmd_dump(n, 0xC102_0000, 0);
    n += 1; // FORCE H-BUS PARITY
    s.cmd_dump(n, 0x8000_0000 | (8 << 26) | ((((5 << 5) | (1 << 3) | 1) as u32) << 15), 0x1234);
    n += 1; // LS W r5b1w1: poisoned
    s.cmd_dump(n, 0xC101_0000, 0);
    n += 1;
    s.cmd_dump(n, 0xC108_0000, 0);
    n += 1; // FORCE QUEUE PARITY
    s.cmd_dump(n, (8 << 26) | ((((3 << 5) | 2) as u32) << 15), 0);
    n += 1; // LS R r3b0w2: queue error
    s.cmd_dump(n, 0xC101_0000, 0);
    n += 1;
    s.cmd_dump(n, 0xC140_0000, 0);
    n += 1; // FORCE DMA PARITY
    s.cmd(0x8720_0000, 0x8000_0000); // re-enable MSC
    s.ls_write(0, 0, 2, 0x0010);
    s.cmd(0x9204_0000, 0); // LOAD MSC BUSY
    s.ld(0x0010, 0x3012);
    s.ld(0x0011, 0x0800); // @INT, @WAT
    for i in 0..5 {
        s.slice();
        s.dump_state(i);
    }
    s.cmd_dump(n, 0x0804_0000, 0);
    n += 1; // READ INT B (DMA code?)
    iop_system_reset(&mut s.iop);
    println!(
        "RST halt={:08x} busy={:08x} ind={:08x} pex={:08x}",
        s.iop.reg_halt.get32(),
        s.iop.reg_busy_wait.get32(),
        s.iop.reg_indicator.get32(),
        s.iop.reg_prog_except.get32()
    );
    s.ls_read(25, 0, 0);
    println!("LS25 cc={:08x}", iop_get_cc_data(&s.iop));
    s.dump_final(n, "cpulink");
}

fn sc_dmaprot() {
    let mut s = Sim::new();
    s.iop.cpu.main_storage.set_store_protect(0x0116, true);
    s.iop.cpu.main_storage.set_store_protect(0x0117, true);
    s.ldw(0x0116, 0x1111_1111);
    s.ldw(0x011A, 0x2222_2222);
    s.ld(0x0010, 0xEF55);
    s.ld(0x0011, 0xF500);
    s.ld(0x0012, 0x0116);
    s.ld(0x0013, 0xF500);
    s.ld(0x0014, 0x011A);
    s.ld(0x0015, 0x0800);
    s.cmd(0x8720_0000, 0x8000_0000);
    s.ls_write(0, 0, 2, 0x0010);
    s.cmd(0x9204_0000, 0);
    for i in 0..20 {
        s.slice();
        s.dump_state(i);
    }
    s.dump_final(20, "dmaprot");
}

fn sc_iohost(path: &str) {
    let mut io = IOHost::default();
    io.verbose = true;
    io.in_files[0] = Some(path.to_string());
    if io.init().is_err() {
        std::process::exit(1);
    }
    let mut ln = 0;
    while let Some(line) = io.read_input_line(0) {
        println!("LINE {} [{}]", ln, line);
        ln += 1;
    }
    let _ = io.read_input_line(0); // exhausted message (stderr)
    println!(
        "IOH lines={} ascii={} has={}",
        ln,
        1, // !ebcdic -> halUCP->iobufAscii
        io.has_file_input(0) as u8
    );
    IOHost::handle_output("OUT-OK\n", 3);
}

pub fn run(scn: &str, arg: Option<&str>) -> i32 {
    println!("PROBE {}", scn);
    match scn {
        "msc1" => sc_msc1(),
        "bce1" => sc_bce1(),
        "mscbce" => sc_mscbce(),
        "mscbce2" => sc_mscbce2(),
        "cpulink" => sc_cpulink(),
        "dmaprot" => sc_dmaprot(),
        "iohost" => sc_iohost(arg.unwrap_or("/dev/null")),
        _ => {
            eprintln!("unknown scenario {}", scn);
            return 2;
        }
    }
    0
}

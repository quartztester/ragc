//! sw-64 ROM-differential tests, real-logic tier batch 33.
//! Each port runs the ragc engine through the SAME seeded state; the port's
//! pure model must reproduce Z/Q/A and every touched erasable cell.
//! Landing words are pinned (raw 12-bit data fields), NEVER executed.
use agc_sw_support::{
    attached, dspscan, hbad, jobwake4, p20lemb3, p52v, p71nowq, vsc1,
};
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

fn o(v: usize) -> String {
    format!("0o{:06o}/0x{:04X}", v & 0o177777, (v & 0xFFFF) as u16)
}

fn cpu() -> AgcCpu<'static> {
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(
        ragc_ropes::LUMINARY131_ROPE,
        Box::leak(Box::new(NoPeriph)),
        Box::leak(Box::new(NoPeriph)),
        tx,
    );
    let mut c = AgcCpu::new(mm);
    c.rupt = 0;
    c
}

fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    if bank >= 0o40 {
        c.write_io(0o7, 0o000100);
        c.write(0o4, (bank - 0o10) << 10);
    } else {
        c.write(0o4, bank << 10);
    }
    for (j, w) in words.iter().enumerate() {
        let cell = entry as usize + j;
        assert_eq!(c.read(cell), *w, "SELFCHECK {} want {}", o(cell), o(*w as usize));
    }
    c.update_pc(entry);
    c
}

fn eq(c: &mut AgcCpu<'static>, cell: usize, want: u16, tag: &str) {
    assert_eq!(
        o(c.read(cell) as usize),
        o(want as usize),
        "{tag} cell {} want {}",
        o(cell),
        o(want as usize)
    );
}

#[test]
fn p20lemb3_diff() {
    // legs: BZF1 (RADMODES all-ones -> CS zero) 4; BZF2 (FLAGWRD2 zero) 8;
    // fall TC DOWNFLAG 9.
    let words = [0o040110u16, 0o074737, 0o000006, 0o012205, 0o034355, 0o070076, 0o000006, 0o012211, 0o005516];
    for (tag, rad, f2) in [
        ("leg-bzf1", 0o77777u16, 0o00000u16),
        ("leg-bzf2", 0o00000u16, 0o00000u16),
        ("leg-tc", 0o00000u16, 0o77777u16),
    ] {
        let mut c = win(0o24, 0o2170, &words);
        let rc = c.read(0o4737) as u16;
        let b1314 = c.read(0o4355) as u16;
        c.write(0o110, rad);
        c.write(0o76, f2);
        let lr = c.read(0o110) as u16;
        let f = c.read(0o76) as u16;
        c.write(REG_Q, 0o15151);
        let m = p20lemb3(lr, rc, b1314, f, 0o15151, 0o2205, 0o2211, 0o2201);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("P20LEMB3 {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("P20LEMB3 {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("P20LEMB3 {tag} Q"));
    }
}

#[test]
fn p52v_diff() {
    // legs: OPTION2 clear -> CCS zero skips TC P52W FREE, TC INTPRET raw-lands
    // 0o6042 (Q parks 0o2135); set -> TC P52W (Q parks 0o2134). 4 steps.
    let words = [0o031144u16, 0o074752, 0o010000, 0o002137, 0o006042];
    for (tag, opt) in [("clear", 0o00000u16), ("set", 0o77777u16)] {
        let mut c = win(0o15, 0o2130, &words);
        let bit2 = c.read(0o4752) as u16;
        c.write(0o1144, opt);
        let r = c.read(0o1144) as u16;
        c.write(REG_Q, 0o15151);
        let m = p52v(r, bit2, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("P52V {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("P52V {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("P52V {tag} Q"));
    }
}

#[test]
fn attached_diff() {
    // legs: SURFFBIT clear -> BZF ALM/END (4, no park); set -> CAF PRIO10 +
    // TC FINDVAC (6, Q parks 0o3171).
    let words = [0o040104u16, 0o074744, 0o000006, 0o012116, 0o034737, 0o005105];
    for (tag, f8) in [("taken", 0o77777u16), ("fall", 0o00000u16)] {
        let mut c = win(0o43, 0o3163, &words);
        let surff = c.read(0o4744) as u16;
        let prio10 = c.read(0o4737) as u16;
        c.write(0o104, f8);
        let f = c.read(0o104) as u16;
        c.write(REG_Q, 0o15151);
        let m = attached(f, surff, prio10, 0o15151, 0o2116, 0o3171);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("ATTACHED {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("ATTACHED {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("ATTACHED {tag} Q"));
    }
}

#[test]
fn hbad_diff() {
    // legs: RNGSCBIT clear -> BZF HSTILBAD-1 0o3627 (4); set -> TC DOWNFLAG
    // (5, Q parks 0o3625).
    let words = [0o030101u16, 0o074742, 0o000006, 0o013627, 0o005516];
    for (tag, f5) in [("taken", 0o00000u16), ("fall", 0o77777u16)] {
        let mut c = win(0o34, 0o3620, &words);
        let rngsc = c.read(0o4742) as u16;
        c.write(0o101, f5);
        let f = c.read(0o101) as u16;
        c.write(REG_Q, 0o15151);
        let m = hbad(f, rngsc, 0o15151, 0o3625);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("HBAD {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("HBAD {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("HBAD {tag} Q"));
    }
}

#[test]
fn jobwake4_diff() {
    // TS EXECTEM2 / INDEX LOCCTR(=1 -> CCS k 0o170) / CCS PRIORITY / TCF.
    // pos: TCF JOBWAKE3 0o3036 (no park); zero: broken TC word 0o14 runs,
    // Z 0o14, Q parks 0o3035 (ragc verbatim, sw-43). 4 steps both.
    let words = [0o054062u16, 0o050064, 0o010167, 0o013036, 0o000014];
    for (tag, prio) in [("pos", 0o00005u16), ("zero", 0o00000u16)] {
        let mut c = win(0o1, 0o3030, &words);
        c.write(0o64, 0o0001);
        c.write(0o170, prio);
        c.write(REG_A, 0o00012);
        c.write(REG_Q, 0o15151);
        let lc = c.read(0o64) as u16;
        let pv = c.read(0o170) as u16;
        let a0 = c.read(REG_A) as u16;
        let m = jobwake4(a0, lc, pv, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("JOBWAKE4 {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("JOBWAKE4 {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("JOBWAKE4 {tag} Q"));
        eq(&mut c, 0o62, m.exectem2, &format!("JOBWAKE4 {tag} EXECTEM2"));
    }
}

#[test]
fn dspscan_diff() {
    // DSPCNT = 2 -> CCS DSPTAB k 0o1024. Legs: tab + (CCS DSPCNT + -> loop
    // 0o2030, 4), tab 0 (skip 2nd CCS FREE -> loop, 3), tab - (skip loop TCF
    // too -> DSPLAY 0o2047, 3), DSPCNT 0 (zero arm skips loop TCF -> DSPLAY,
    // 4). -0 arms culled (asserted).
    let words = [0o050775u16, 0o011022, 0o010775, 0o012030, 0o012047, 0o000012];
    for (tag, cnt, tab) in [
        ("tab+cnt+", 0o00002u16, 0o00005u16),
        ("tab0", 0o00002u16, 0o00000u16),
        ("tab-", 0o00002u16, 0o40000u16),
        ("cnt0", 0o00000u16, 0o00005u16),
    ] {
        let mut c = win(0o6, 0o2032, &words);
        let tab_cell = 0o1022 + cnt as usize;
        c.write(0o775, cnt);
        c.write(tab_cell, tab);
        c.write(REG_Q, 0o15151);
        let cntv = c.read(0o775) as u16;
        let tabv = c.read(tab_cell) as u16;
        let m = dspscan(cntv, tabv, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("DSPSCAN {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("DSPSCAN {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("DSPSCAN {tag} Q"));
    }
}

#[test]
fn p71nowq_diff() {
    // legs: BZF taken (CS MODREG + LIVE 1DEC71 word 0o107 -> 0xFFFF) 4;
    // fall: ragc CHAN30 hardwired 0o77777 -> A 0x3FFF, COM 0xC000, MASK
    // BIT4 = 0 -> CCS zero skips TCF FREE, Z parks next-section cell 0o2056
    // (10 steps), L = wr15(0xC000). BIT4-set arm dead in ragc (asserted).
    let words = [
        0o041010u16, 0o062104, 0o000006, 0o012145, 0o000006, 0o000030, 0o040000, 0o054001,
        0o074750, 0o010000, 0o012073,
    ];
    for (tag, modreg) in [("bzf", 0o00107u16), ("fall", 0o12345u16)] {
        let mut c = win(0o21, 0o2043, &words);
        let dec = c.read(0o2104) as u16;
        eq(&mut c, 0o2104, 0o00107, "P71NOW? 1DEC71 pin");
        let bit4 = c.read(0o4750) as u16;
        c.write(0o1010, modreg);
        let mr = c.read(0o1010) as u16;
        c.write(REG_Q, 0o15151);
        let m = p71nowq(mr, dec, bit4, 0o15151, 0o2145);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("P71NOW? {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("P71NOW? {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("P71NOW? {tag} Q"));
        if tag != "bzf" {
            eq(&mut c, REG_L, m.l, &format!("P71NOW? {tag} L"));
        }
    }
}

#[test]
fn vsc1_diff() {
    // DXCH BUF pair (0o130,0o131) <-> (A,L); CAF ZERO live pool; TS FBANK
    // zeroes the window; TCF V/SC2 pin. 4 steps, Q untouched.
    let words = [0o052131u16, 0o034755, 0o054004, 0o012654];
    let mut c = win(0o3, 0o3635, &words);
    let zero = c.read(0o4755) as u16;
    eq(&mut c, 0o4755, 0o00000, "V/SC1 ZERO pin");
    c.write(0o130, 0o77777);
    c.write(0o131, 0o40000);
    c.write(REG_A, 0o12345);
    c.write(REG_L, 0o02000);
    c.write(REG_Q, 0o15151);
    let a0 = c.read(REG_A) as u16;
    let l0 = c.read(REG_L) as u16;
    let b0 = c.read(0o130) as u16;
    let b1 = c.read(0o131) as u16;
    let eb = c.read(0o3) as u16;
    let m = vsc1(a0, l0, b0, b1, zero, 0o15151, (eb >> 8) & 7);
    for _ in 0..m.steps {
        c.step();
    }
    eq(&mut c, REG_Z, m.z, "V/SC1 Z");
    eq(&mut c, REG_A, m.a, "V/SC1 A");
    eq(&mut c, REG_Q, m.q, "V/SC1 Q");
    eq(&mut c, REG_L, m.l, "V/SC1 L");
    eq(&mut c, 0o130, m.buf, "V/SC1 BUF");
    eq(&mut c, 0o131, m.buf1, "V/SC1 BUF+1");
    eq(&mut c, 0o4, m.fbank, "V/SC1 FBANK moved");
    eq(&mut c, 0o6, m.bb, "V/SC1 BB re-encode");
}

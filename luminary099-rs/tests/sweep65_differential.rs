//! sw-65 ROM-differential tests, real-logic tier batch 34.
//! Each port runs the ragc engine through the SAME seeded state; the port's
//! pure model must reproduce Z/Q/A/L and every touched erasable cell.
//! Landing words are pinned (raw 12-bit data fields), NEVER executed.
use agc_sw_support::{
    bufplus, comptgo, dynmdisp, gtsfin, mkvacfnd, onenetmin, r59ret, setissw,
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
fn gtsfin_diff() {
    // DXCH SFTEMP1 pair 0o123/0o124 (era RAM), INDEX A -> DCA windowed pair
    // (0o3464, 0o3465) at idx 0o1000, TCF raw-lands 0o2145 no park. 5 steps.
    let words = [0o052124u16, 0o000006, 0o050000, 0o032465, 0o012145];
    let mut c = win(0o42, 0o2147, &words);
    c.write(0o123, 0o01000);
    c.write(0o124, 0o02424);
    c.write(REG_A, 0o12345);
    c.write(REG_L, 0o37465);
    c.write(REG_Q, 0o15151);
    let sf123 = c.read(0o123) as u16;
    let sf124 = c.read(0o124) as u16;
    let w_lo = c.read(0o3464) as u16;
    let w_hi = c.read(0o3465) as u16;
    let m = gtsfin(0o12345, 0o37465, sf123, sf124, w_lo, w_hi, 0o15151);
    assert_eq!(m.cell, 0o3464, "GTSFIN fold windowed pair cell");
    for _ in 0..m.steps {
        c.step();
    }
    eq(&mut c, REG_Z, m.z, "GTSFIN Z");
    eq(&mut c, REG_A, m.a, "GTSFIN A");
    eq(&mut c, REG_L, m.l, "GTSFIN L");
    eq(&mut c, REG_Q, m.q, "GTSFIN Q");
    eq(&mut c, 0o123, m.st123, "GTSFIN SFTEMP1");
    eq(&mut c, 0o124, m.st124, "GTSFIN SFTEMP1+1");
}

#[test]
fn setissw_diff() {
    // CAF OCT15 / MASK IMODES30 / EXT MP BIT10 / CA IMODES30 / EXT ROR LCHAN
    // (io ch1 = L reg: MP lower half flows back) / CS A / MASK OCT15000 /
    // CCS A positive (A-1) / TCF 0o2726. 11 steps. Zero CCS arm banned.
    let words = [
        0o034761u16, 0o071277, 0o000006, 0o074742, 0o031277, 0o000006, 0o004001, 0o040000,
        0o075025, 0o010000, 0o012726,
    ];
    for (tag, im) in [("bits12-set", 0o14532u16), ("bits12-clear", 0o04532)] {
        let mut c = win(0o6, 0o2703, &words);
        c.write(0o1277, im);
        c.write(REG_Q, 0o15151);
        // io_mem[1] seed is DEAD (engine reads the L register on ch 1) —
        // skew it anyway to prove the model ignores it.
        c.write_io(1, 0o00001);
        let im30 = c.read(0o1277) as u16;
        let p761 = c.read(0o4761) as u16;
        let p742 = c.read(0o4742) as u16;
        let p025 = c.read(0o5025) as u16;
        let m = setissw(im30, p761, p742, p025, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("SETISSW {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("SETISSW {tag} A"));
        eq(&mut c, REG_L, m.l, &format!("SETISSW {tag} L"));
        eq(&mut c, REG_Q, m.q, &format!("SETISSW {tag} Q"));
    }
}

#[test]
fn onenetmin_diff() {
    // CA ANET / EXT / INDEX -SIGNAOS (raw offset 0o10 -> MP cell 0o140) /
    // MP: A := se(upper), L := lower (write_dp). Z parks 0o3730. 4 steps.
    let words = [0o030157u16, 0o000006, 0o050164, 0o070130];
    for (tag, anet) in [("anet-neg", 0o14000u16), ("anet-pos", 0o04000)] {
        let mut c = win(0o20, 0o3724, &words);
        c.write(0o157, anet);
        c.write(0o164, 0o00010);
        c.write(0o140, 0o12345);
        c.write(REG_Q, 0o15151);
        let a157 = c.read(0o157) as u16;
        let a164 = c.read(0o164) as u16;
        let a140 = c.read(0o140) as u16;
        let m = onenetmin(a157, a164, a140, 0o15151);
        assert_eq!(m.cell, 0o140, "1/NETMIN folded MP operand cell");
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("1/NETMIN {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("1/NETMIN {tag} A"));
        eq(&mut c, REG_L, m.l, &format!("1/NETMIN {tag} L"));
        eq(&mut c, REG_Q, m.q, &format!("1/NETMIN {tag} Q"));
    }
}

#[test]
fn comptgo_diff() {
    // EXT / QXCH RTRN (era alias 0o1465) / CAF ZERO / TS DISPDEX / CAF BIT2
    // / INHINT / TC WAITLIST parks Q 0o2446. 7 steps.
    let words = [
        0o000006u16, 0o023465, 0o034755, 0o055162, 0o034752, 0o000004, 0o005203,
    ];
    let mut c = win(0o35, 0o2437, &words);
    c.write(0o1465, 0o07654);
    c.write(0o1162, 0o70707);
    c.write(REG_A, 0o36000);
    c.write(REG_L, 0o17021);
    c.write(REG_Q, 0o15151);
    let rtrn = c.read(0o1465) as u16;
    let zero_w = c.read(0o4755) as u16;
    let bit2_w = c.read(0o4752) as u16;
    let m = comptgo(rtrn, 0o15151, zero_w, bit2_w, 0o17021);
    for _ in 0..m.steps {
        c.step();
    }
    eq(&mut c, REG_Z, m.z, "COMPTGO Z");
    eq(&mut c, REG_A, m.a, "COMPTGO A");
    eq(&mut c, REG_L, m.l, "COMPTGO L");
    eq(&mut c, REG_Q, m.q, "COMPTGO Q");
    eq(&mut c, 0o1465, m.st1465, "COMPTGO RTRN alias");
    eq(&mut c, 0o1162, m.st1162, "COMPTGO DISPDEX");
}

#[test]
fn bufplus_diff() {
    // EXT / DCA BUF (pair 130/131) / DXCH BUF2 (pair 133/134) / TCF /NORM.
    // 4 steps, no Q park.
    let words = [0o000006u16, 0o030131, 0o052134, 0o012732];
    let mut c = win(0o0, 0o2721, &words);
    c.write(0o130, 0o14000);
    c.write(0o131, 0o17777);
    c.write(0o133, 0o00013);
    c.write(0o134, 0o10010);
    c.write(REG_Q, 0o15151);
    let (b130, b131, b133, b134) = (
        c.read(0o130) as u16,
        c.read(0o131) as u16,
        c.read(0o133) as u16,
        c.read(0o134) as u16,
    );
    let m = bufplus(b130, b131, b133, b134, 0o15151);
    for _ in 0..m.steps {
        c.step();
    }
    eq(&mut c, REG_Z, m.z, "/BUF+ Z");
    eq(&mut c, REG_A, m.a, "/BUF+ A");
    eq(&mut c, REG_L, m.l, "/BUF+ L");
    eq(&mut c, REG_Q, m.q, "/BUF+ Q");
    eq(&mut c, 0o133, m.st133, "/BUF+ BUF2 low");
    eq(&mut c, 0o134, m.st134, "/BUF+ BUF2 high");
    eq(&mut c, 0o130, b130, "/BUF+ BUF untouched");
}

#[test]
fn mkvacfnd_diff() {
    // AD TWO / TS MARKSTAT / CAF ZERO / INDEX MARKSTAT / TS 0 -1 (folded onto
    // VACUSE cell off-1) / CAF PRIO15 / TC FINDVAC parks 0o2040. 7 steps.
    let words = [
        0o064752u16, 0o055307, 0o034755, 0o051307, 0o053777, 0o035025, 0o005105,
    ];
    let mut c = win(0o7, 0o2031, &words);
    c.write(0o1307, 0o66666); // dead: overwritten by TS MARKSTAT
    c.write(0o14, 0o70707); // VACUSE target (adr 0o15 -> cell 0o14)
    c.write(REG_A, 0o00013);
    c.write(REG_Q, 0o15151);
    let two_w = c.read(0o4752) as u16;
    let zero_w = c.read(0o4755) as u16;
    let prio15 = c.read(0o5025) as u16;
    let m = mkvacfnd(0o00013, two_w, zero_w, prio15, 0);
    assert_eq!(m.vacuse, 0o14, "MKVACFND folded VACUSE cell");
    for _ in 0..m.steps {
        c.step();
    }
    eq(&mut c, REG_Z, m.z, "MKVACFND Z");
    eq(&mut c, REG_A, m.a, "MKVACFND A");
    eq(&mut c, REG_Q, m.q, "MKVACFND Q");
    eq(&mut c, 0o1307, m.st1307, "MKVACFND MARKSTAT");
    eq(&mut c, 0o14, m.stvac, "MKVACFND VACUSE");
}

#[test]
fn dynmdisp_diff() {
    // CA DISPDEX / EXT / BZMF ENDOFJOB / TC INTPRET parks 0o3371.
    let words = [0o031162u16, 0o000006, 0o065155, 0o006042];
    for (tag, seed) in [("fall", 0o00005u16), ("zero-taken", 0o00000), ("neg0-taken", 0o77777)] {
        let mut c = win(0o36, 0o3365, &words);
        c.write(0o1162, seed);
        c.write(REG_Q, 0o15151);
        let d = c.read(0o1162) as u16;
        let m = dynmdisp(d, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("DYNMDISP {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("DYNMDISP {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("DYNMDISP {tag} Q"));
    }
}

#[test]
fn r59ret_diff() {
    // CA STARIND / EXT / BZF ASTAR / TC PHASCHNG parks 0o3043.
    let words = [0o031757u16, 0o000006, 0o013052, 0o005353];
    for (tag, seed) in [("zero-taken", 0o00000u16), ("fall", 0o01234), ("neg0-taken", 0o77777)] {
        let mut c = win(0o15, 0o3037, &words);
        c.write(0o1757, seed);
        c.write(REG_Q, 0o15151);
        let s = c.read(0o1757) as u16;
        let m = r59ret(s, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("R59RET {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("R59RET {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("R59RET {tag} Q"));
    }
}

//! sw-63 ROM-differential tests, real-logic tier batch 32.
//! Each port runs the ragc engine through the SAME seeded state; the port's
//! pure model must reproduce Z/Q/A and every touched erasable cell.
//! Landing words are pinned (raw 12-bit data fields), NEVER executed.
use agc_sw_support::{
    b2f8, endradar, hfail, nouveau, r29rrrq, rrdesdun, store1s, vfail, wakeplay,
};
use luminary099_rs::addr::{REG_A, REG_Q, REG_Z};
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

const HFAIL_WORDS: [u16; 10] = [
    0o041671, 0o000006, 0o013532, 0o061670, 0o077750, 0o000006, 0o013530, 0o013532, 0o005504,
    0o000263,
];
const VFAIL_WORDS: [u16; 10] = [
    0o041673, 0o000006, 0o013547, 0o061672, 0o077750, 0o000006, 0o013545, 0o013547, 0o005504,
    0o000262,
];

#[test]
fn hfail_diff() {
    // legs: CS-zero 3 steps; MASK-zero -> live TC 8 steps; MASK-nonzero TCF 8.
    for (tag, lrr, lrl, skew) in [
        ("leg1-zero", 0o77777u16, 0o12345u16, true),
        ("leg-tc", 0o00001u16, 0o00003u16, true),
        ("leg-tcf", 0o00001u16, 0o00004u16, false),
    ] {
        let mut c = win(0o33, 0o3520, &HFAIL_WORDS);
        let neg3 = c.read(0o7750) as u16;
        c.write(0o1671, lrr);
        c.write(0o1670, lrl);
        let lr = c.read(0o1671) as u16;
        let ll = c.read(0o1670) as u16;
        c.write(REG_Q, 0o15151);
        let m = hfail(lr, ll, neg3, 0o15151, 0o3532, 0o5504, 0o3531);
        let _ = skew;
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("HFAIL {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("HFAIL {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("HFAIL {tag} Q"));
    }
}

#[test]
fn vfail_diff() {
    for (tag, lrs, lrm) in [
        ("leg1-zero", 0o77777u16, 0o12345u16),
        ("leg-tc", 0o00001u16, 0o00003u16),
        ("leg-tcf", 0o00001u16, 0o00004u16),
    ] {
        let mut c = win(0o33, 0o3535, &VFAIL_WORDS);
        let neg3 = c.read(0o7750) as u16;
        c.write(0o1673, lrs);
        c.write(0o1672, lrm);
        let ls = c.read(0o1673) as u16;
        let lm = c.read(0o1672) as u16;
        c.write(REG_Q, 0o15151);
        let m = vfail(ls, lm, neg3, 0o15151, 0o3547, 0o5504, 0o3546);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("VFAIL {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("VFAIL {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("VFAIL {tag} Q"));
    }
}

#[test]
fn endradar_diff() {
    let words = [0o034745u16, 0o070110, 0o010000, 0o013560, 0o013565];
    for (tag, rad) in [("set", 0o77777u16), ("clear", 0o00000u16)] {
        let mut c = win(0o25, 0o3551, &words);
        let rcduf = c.read(0o4745) as u16;
        c.write(0o110, rad);
        let r = c.read(0o110) as u16;
        c.write(REG_Q, 0o15151);
        let m = endradar(rcduf, r, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("ENDRADAR {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("ENDRADAR {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("ENDRADAR {tag} Q"));
    }
}

#[test]
fn r29rrrq_diff() {
    let words = [0o040101u16, 0o074742, 0o010000, 0o013476, 0o005516];
    for (tag, f5) in [("set", 0o00000u16), ("clear", 0o77777u16)] {
        let mut c = win(0o24, 0o3467, &words);
        let bit10 = c.read(0o4742) as u16;
        c.write(0o101, f5);
        let f = c.read(0o101) as u16;
        c.write(REG_Q, 0o15151);
        let m = r29rrrq(f, bit10, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("R29RRR? {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("R29RRR? {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("R29RRR? {tag} Q"));
    }
}

#[test]
fn rrdesdun_diff() {
    let words = [0o044742u16, 0o070110, 0o000004, 0o054110, 0o005516];
    for (tag, rad) in [("full", 0o77777u16), ("zero", 0o00000u16)] {
        let mut c = win(0o25, 0o3015, &words);
        let bit10 = c.read(0o4742) as u16;
        c.write(0o110, rad);
        c.write(REG_Q, 0o15151);
        let m = rrdesdun(bit10, rad, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("RRDESDUN {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("RRDESDUN {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("RRDESDUN {tag} Q"));
        eq(&mut c, 0o110, m.radmodes, &format!("RRDESDUN {tag} RADMODES"));
    }
}

#[test]
fn b2f8_diff() {
    let words = [0o034752u16, 0o070104, 0o010000, 0o013544, 0o006042];
    for (tag, f8) in [("set", 0o77777u16), ("clear", 0o00000u16)] {
        let mut c = win(0o15, 0o3162, &words);
        let inita = c.read(0o4752) as u16;
        c.write(0o104, f8);
        let f = c.read(0o104) as u16;
        c.write(REG_Q, 0o15151);
        let m = b2f8(inita, f, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("B2F8 {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("B2F8 {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("B2F8 {tag} Q"));
    }
}

#[test]
fn nouveau_diff() {
    let words = [0o032330u16, 0o070074, 0o010000, 0o012322, 0o005516];
    for (tag, f0) in [("set", 0o77777u16), ("clear", 0o00000u16)] {
        let mut c = win(0o4, 0o2314, &words);
        let oct500 = c.read(0o2330) as u16;
        eq(&mut c, 0o2330, 0o00500, "NOUVEAU OCT500 pin");
        c.write(0o74, f0);
        let f = c.read(0o74) as u16;
        c.write(REG_Q, 0o15151);
        let m = nouveau(oct500, f, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("NOUVEAU {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("NOUVEAU {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("NOUVEAU {tag} Q"));
    }
}

#[test]
fn store1s_diff() {
    let words = [0o033703u16, 0o055733, 0o000004, 0o006032];
    let mut c = win(0o26, 0o3667, &words);
    let all1s = c.read(0o3703) as u16;
    c.write(REG_Q, 0o15151);
    let m = store1s(all1s, 0o15151);
    for _ in 0..m.steps {
        c.step();
    }
    eq(&mut c, REG_Z, m.z, "STORE1S Z");
    eq(&mut c, REG_A, m.a, "STORE1S A");
    eq(&mut c, REG_Q, m.q, "STORE1S Q");
    eq(&mut c, 0o1733, m.datagood, "STORE1S DATAGOOD");
}

#[test]
fn wakeplay_diff() {
    let words = [0o054160u16, 0o050160, 0o033525, 0o064751, 0o003555];
    for (tag, a0) in [("fold12", 0o00012u16), ("fold0", 0o00000u16)] {
        let mut c = win(0o10, 0o3025, &words);
        // the TS kills the TEMPOR2 seed: the INDEX offset is wr15(a0)
        let folded_cell = 0o3525 + a0 as usize;
        let ca_operand = c.read(folded_cell) as u16;
        let four = c.read(0o4751) as u16;
        c.write(REG_A, a0);
        c.write(REG_Q, 0o15151);
        let m = wakeplay(a0, ca_operand, four, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("WAKEPLAY {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("WAKEPLAY {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("WAKEPLAY {tag} Q"));
        eq(&mut c, 0o160, m.tempor2, &format!("WAKEPLAY {tag} TEMPOR2"));
    }
}

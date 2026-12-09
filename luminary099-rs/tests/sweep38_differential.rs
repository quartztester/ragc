//! sw-36 real-logic tier batch 7: eight self-contained LUMINARY131 roots
//! stepped step-by-step against the ragc engine, differential vs the
//! `agc-sw-support` ports. Landing words pinned (NEVER executed). Every
//! literal prints hex next to octal.
use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_L, REG_Z};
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

/// Fresh CPU, BBANK/FBANK parked on `bank`, words SELFCHECK-pinned at
/// `entry`, PC at `entry`.
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, bank << 10);
    for (j, w) in words.iter().enumerate() {
        let cell = entry as usize + j;
        assert_eq!(c.read(cell), *w, "SELFCHECK {} want {}", o(cell), o(*w as usize));
    }
    c.update_pc(entry);
    c
}

fn pin(c: &mut AgcCpu<'static>, cell: usize, want: u16) {
    assert_eq!(c.read(cell), want, "PIN {} want {}", o(cell), o(want as usize));
}

#[test]
fn minqr_diff() {
    // MINQR @b17:0o2320 — TS TJV(0o1526) / CA MINADR(window 0o2350 LIVE) /
    // TS RETJADR(0o1477) / CAF ONE(0o4753 LIVE) / TS OLDQRMIN(0o1461),
    // falls through to MINRTN 0o2325.
    let words = [0o55526u16, 0o32350, 0o55477, 0o34753, 0o55461];
    let mut chk = win(0o17, 0o2320, &words);
    println!(
        "MINQR SELFCHECK-OK words={} minadr0o2350={} pool0o4753={} land0o2325={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o2350) as usize), o(chk.read(0o4753) as usize), o(chk.read(0o2325) as usize)
    );
    for a in [0o177777u16, 0, 0o40001, 0o100000, 0o12345] {
        let mut c = win(0o17, 0o2320, &words);
        c.write(REG_A, a);
        c.write(0o1526, 0o12345);
        c.write(0o1477, 0o1);
        c.write(0o1461, 0o2);
        let minadr = c.read(0o2350);
        let one = c.read(0o4753);
        let m = minqr(a, minadr, one);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "MINQR A={} P2350={} P4753={} -> TJV={} RETJADR={} OLDQRMIN={} A'={} Z={} steps={}",
            o(a as usize), o(minadr as usize), o(one as usize), o(m.tjv as usize),
            o(m.retjadr as usize), o(m.oldqrmin as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1526) as usize), o(m.tjv as usize), "MINQR TJV a={a}");
        assert_eq!(o(c.read(0o1477) as usize), o(m.retjadr as usize), "MINQR RETJADR a={a}");
        assert_eq!(o(c.read(0o1461) as usize), o(m.oldqrmin as usize), "MINQR OLDQRMIN a={a}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "MINQR A a={a}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "MINQR Z a={a}");
        pin(&mut c, 0o2325, 0o55505); // MINRTN entry (ported this batch), NEVER executed
    }
}

#[test]
fn minrtn_diff() {
    // MINRTN @b17:0o2325 — TS AXISCTR(0o1505) / CA DAPBOOLS(0o111) / MASK
    // CSMDOCKD(0o4737 LIVE pool 0o10000) / EXT / BZF MIMRET(0o2341) /
    // INDEX AXISCTR / CCS TJU+idx / CAF 60MS(0o4776 LIVE) / TCF +2(0o2337)
    // / CS 60MS / INDEX / TS TJU+idx
    let words = [0o55505u16, 0o30111, 0o74737, 0o6, 0o12341, 0o51505, 0o11525,
                 0o34776, 0o12337, 0o44776, 0o51505, 0o55525];
    let mut chk = win(0o17, 0o2325, &words);
    println!(
        "MINRTN SELFCHECK-OK words={} pool0o4737={} pool0o4776={} land0o2341={} land0o2337={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4737) as usize), o(chk.read(0o4776) as usize),
        o(chk.read(0o2341) as usize), o(chk.read(0o2337) as usize)
    );
    for (ain, dap, tju) in [
        (0u16, 0o4737u16, 0o40u16),  // bit 0o10000 gone -> BZF MIMRET
        (0, 0, 0),                   // zero DAPBOOLS -> BZF
        (0, 0o10042, 0o40),          // docked, TJU+0=40 positive -> CAF 60MS leg
        (0, 0o10042, 0),              // docked, TJU=0 -> skip CAF, TCF leg
        (0, 0o10042, 0o76543),        // TJU images negative -> CS 60MS leg
        (0, 0o10042, 0o77777),        // raw 0o77777 cell -> -0 skip3 leg
        (0o40001, 0o10042, 0o40),     // armed first TS: clamp, skip CA -> BZF
        (0o56, 0o10042, 0o7000),      // wr15(A-in)=0o56 IS the fold: CCS/TS ride 0o1603
    ] {
        let mut c = win(0o17, 0o2325, &words);
        let fold = (0o55525usize + (wr15(ain) as usize)) & 0o1777;
        c.write(REG_A, ain);
        c.write(0o111, dap);
        c.write(0o1525, if fold == 0o1525 { tju } else { 0 });
        c.write(0o1526, if fold == 0o1526 { tju } else { 0 });
        c.write(0o1603, if fold == 0o1603 { tju } else { 0 });
        let csm = c.read(0o4737);
        let ms60 = c.read(0o4776);
        let tju_img = c.read(fold);
        let m = minrtn(ain, dap, csm, tju_img, ms60);
        assert_eq!(m.foldcell as usize, fold, "MINRTN foldcell");
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "MINRTN Ain={} DAP={} TJU@{}={} P4737={} P4776={} -> AXISCTR={} docked={} TJU'={} A'={} Z={} steps={}",
            o(ain as usize), o(dap as usize), o(fold), o(tju_img as usize), o(csm as usize),
            o(ms60 as usize), o(m.axisctr as usize), m.docked, o(m.tju_store as usize),
            o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1505) as usize), o(m.axisctr as usize), "MINRTN AXISCTR dap={dap}");
        if m.docked {
            assert_eq!(o(c.read(fold) as usize), o(m.tju_store as usize), "MINRTN TJU-fold dap={dap} tju={tju}");
        }
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "MINRTN A dap={dap}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "MINRTN Z dap={dap}");
        pin(&mut c, 0o2341, 0o30111); // MIMRET entry (ported this batch), NEVER executed
    }
}

#[test]
fn topseudo_diff() {
    // TOPSEUDO @b17:0o2553 — CS QRBIT(0o4741 LIVE) / MASK RCSFLAGS(0o1262)
    // / TS RCSFLAGS / CA HANDADR(window 0o2622 LIVE) / TS RETJADR(0o1477) /
    // CAF ONE(0o4753 LIVE), falls through to 0o2561.
    let words = [0o44741u16, 0o71262, 0o55262, 0o32622, 0o55477, 0o34753];
    let mut chk = win(0o17, 0o2553, &words);
    println!(
        "TOPSEUDO SELFCHECK-OK words={} pool0o4741={} win0o2622={} pool0o4753={} land0o2561={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4741) as usize), o(chk.read(0o2622) as usize),
        o(chk.read(0o4753) as usize), o(chk.read(0o2561) as usize)
    );
    for rcs in [0o7777u16, 0o4000, 0, 0o5555] {
        let mut c = win(0o17, 0o2553, &words);
        c.write(0o1262, rcs);
        c.write(0o1477, 0);
        let qrbit = c.read(0o4741);
        let handadr = c.read(0o2622);
        let one = c.read(0o4753);
        let m = topseudo(qrbit, rcs, handadr, one);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "TOPSEUDO RCSFLAGS={} P4741={} P2622={} P4753={} -> RCSFLAGS'={} RETJADR'={} A'={} Z={} steps={}",
            o(rcs as usize), o(qrbit as usize), o(handadr as usize), o(one as usize),
            o(m.rcsflags as usize), o(m.retjadr as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1262) as usize), o(m.rcsflags as usize), "TOPSEUDO RCSFLAGS rcs={rcs}");
        assert_eq!(o(c.read(0o1477) as usize), o(m.retjadr as usize), "TOPSEUDO RETJADR rcs={rcs}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TOPSEUDO A rcs={rcs}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "TOPSEUDO Z rcs={rcs}");
        pin(&mut c, 0o2561, 0o55505); // next routine TS AXISCTR, NEVER executed
    }
}

#[test]
fn mimret_diff() {
    // MIMRET @b17:0o2341 — CA DAPBOOLS(0o111) / MASK AORBTRAN(0o4742 LIVE)
    // / CCS A / CAF ONE(0o4753 LIVE) / AD TWO(0o4752 LIVE) / TS
    // NUMBERT(0o1742) / TCF AFTERTJ(0o2756)
    let words = [0o30111u16, 0o74742, 0o10000, 0o34753, 0o64752, 0o55742, 0o12756];
    let mut chk = win(0o17, 0o2341, &words);
    println!(
        "MIMRET SELFCHECK-OK words={} pool0o4742={} pool0o4753={} pool0o4752={} land0o2756={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4742) as usize), o(chk.read(0o4753) as usize),
        o(chk.read(0o4752) as usize), o(chk.read(0o2756) as usize)
    );
    for dap in [0o7777u16, 0o4742, 0o42, 0] {
        let mut c = win(0o17, 0o2341, &words);
        c.write(0o111, dap);
        c.write(0o1742, 0o76543); // garbage seed, store must overwrite
        let aorb = c.read(0o4742);
        let one = c.read(0o4753);
        let two = c.read(0o4752);
        let m = mimret(dap, aorb, one, two);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "MIMRET DAP={} P4742={} P4753={} P4752={} -> NUMBERT={} A'={} Z={} steps={}",
            o(dap as usize), o(aorb as usize), o(one as usize), o(two as usize),
            o(m.numbert as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1742) as usize), o(m.numbert as usize), "MIMRET NUMBERT dap={dap}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "MIMRET A dap={dap}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "MIMRET Z dap={dap}");
        pin(&mut c, 0o2756, 0o30101); // AFTERTJ entry, NEVER executed
    }
}

#[test]
fn feedback_diff() {
    // FEEDBACK @b17:0o3100 — CS THREE(fixed 0o6250 LIVE) / AD
    // NUMBERT(0o1742) / EXT / BZMF +3(0o3106) / CAF TWO(0o4752 LIVE) /
    // TCF +2(0o3107) / CAF ONE(0o4753 LIVE) / INDEX AXISCTR(0o1505) /
    // TS NO.UJETS+idx(0o1522 base) / TCF LOOPER(0o3034)
    let words = [0o46250u16, 0o61742, 0o6, 0o63106, 0o34752, 0o13107, 0o34753,
                 0o51505, 0o55522, 0o13034];
    let mut chk = win(0o17, 0o3100, &words);
    println!(
        "FEEDBACK SELFCHECK-OK words={} fixed0o6250={} pool0o4752={} pool0o4753={} land0o3034={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o6250) as usize), o(chk.read(0o4752) as usize),
        o(chk.read(0o4753) as usize), o(chk.read(0o3034) as usize)
    );
    for (num, idx) in [
        (0o1777u16, 0u16),  // ~3 + 1777 positive -> fall, TWO leg
        (0, 0),             // ~3 raw-negative -> BZMF taken, ONE leg
        (3, 0),             // ~3 + 3 = 0 -> BZMF zero arm
        (0o40000, 1),       // raw-negative overflow image -> ONE leg, fold 0o1523
        (0o3777, 3),        // positive fall, fold cell 0o1525
    ] {
        let mut c = win(0o17, 0o3100, &words);
        c.write(0o1742, num);
        c.write(0o1505, idx);
        c.write(0o1522, 0o76543); // garbage, fold target may alias it at idx 0
        let three = c.read(0o6250);
        let two = c.read(0o4752);
        let one = c.read(0o4753);
        let m = feedback(num, idx, three, two, one);
        let fold = (0o55522usize + idx as usize) & 0o1777;
        assert_eq!(m.foldcell as usize, fold, "FEEDBACK foldcell");
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "FEEDBACK NUMBERT={} IDX={} P6250={} P4752={} P4753={} -> store@{} ={} A'={} Z={} steps={}",
            o(num as usize), o(idx as usize), o(three as usize), o(two as usize),
            o(one as usize), o(fold), o(m.store as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(fold) as usize), o(m.store as usize), "FEEDBACK fold num={num} idx={idx}");
        if idx > 0 {
            // the base cell must stay at its garbage seed (11-bit fold moves the store)
            assert_eq!(o(c.read(0o1522) as usize), o(0o76543usize), "FEEDBACK base untouched idx={idx}");
        }
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "FEEDBACK A num={num}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "FEEDBACK Z num={num}");
        pin(&mut c, 0o3034, 0o11505); // LOOPER CCS POLY1, NEVER executed
    }
}

#[test]
fn posdrive_diff() {
    // POSDRIVE @b21:0o3574 — CS BIT1(0o4753 LIVE) / TS L / INDEX
    // QRCNTR(0o1747) / XCH NEGUQ+idx(0o1501 base) / EXT / MP L / CCS L /
    // TCF LOUPE(0o3620) / TCF ZEROLOUP(0o3615) / TCF REVERSAL(0o3607) /
    // TCF ZEROLOUP
    let words = [0o44753u16, 0o54001, 0o51747, 0o57501, 0o6, 0o70001, 0o10001,
                 0o13620, 0o13615, 0o13607, 0o13615];
    let mut chk = win(0o21, 0o3574, &words);
    println!(
        "POSDRIVE SELFCHECK-OK words={} pool0o4753={} land0o3620={} land0o3615={} land0o3607={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4753) as usize), o(chk.read(0o3620) as usize),
        o(chk.read(0o3615) as usize), o(chk.read(0o3607) as usize)
    );
    for (neg, idx) in [
        (0o1234u16, 0u16),  // product -0 -> CCS -0 -> ZEROLOUP 0o3615
        (0, 0),             // zero NEGUQ -> same -0 leg, store differs
        (0o76543, 0),       // negative NEGUQ -> positive product, L=+0 -> +0 skip1 leg
        (0o4000, 1),        // fold onto 0o1502
        (0o100, 2),         // fold onto 0o1503
    ] {
        let mut c = win(0o21, 0o3574, &words);
        let fold = (0o57501usize + idx as usize) & 0o1777;
        c.write(0o1501, if idx == 0 { neg } else { 0 });
        c.write(0o1502, if idx == 1 { neg } else { 0 });
        c.write(0o1503, if idx == 2 { neg } else { 0 });
        c.write(0o1747, idx);
        let bit1 = c.read(0o4753);
        let neq = c.read(fold);
        let m = posdrive(bit1, neq, idx);
        assert_eq!(m.foldcell as usize, fold, "POSDRIVE foldcell");
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "POSDRIVE NEGUQ@{}={} IDX={} P4753={} -> store@{} ={} L'={} A'={} Z={} steps={}",
            o(fold), o(neq as usize), o(idx as usize), o(bit1 as usize), o(fold),
            o(m.store as usize), o(m.l as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(fold) as usize), o(m.store as usize), "POSDRIVE store neg={neg}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "POSDRIVE L neg={neg}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "POSDRIVE A neg={neg}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "POSDRIVE Z neg={neg}");
        let lw = c.read(0o3620);
        pin(&mut c, 0o3620, 0o11747); // LOUPE INDEX, NEVER executed
        pin(&mut c, 0o3615, 0o41262); // CS RCSFLAGS word, NEVER executed
        pin(&mut c, 0o3607, 0o51747); // REVERSAL INDEX, NEVER executed
        let _ = lw;
    }
}

#[test]
fn negate_diff() {
    // NEGATE @b21:0o3322 — EXTEND / DCS K2CNTRAL(0o1741 pair) / DXCH
    // K2CNTRAL / TCF RSTOFGTS(0o3523)
    let words = [0o6u16, 0o41742, 0o53742, 0o13523];
    let mut chk = win(0o21, 0o3322, &words);
    println!(
        "NEGATE SELFCHECK-OK words={} land0o3523={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3523) as usize)
    );
    for (k0, k1) in [(0o1234u16, 0o6710u16), (0, 0), (0o40000, 0o77777), (0o76543, 0o1)] {
        let mut c = win(0o21, 0o3322, &words);
        c.write(0o1741, k0);
        c.write(0o1742, k1);
        let w0 = c.read(0o1741);
        let w1 = c.read(0o1742);
        let m = negate(w0, w1);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "NEGATE K0={} K1={} -> K0'={} K1'={} A'={} L'={} Z={} steps={}",
            o(w0 as usize), o(w1 as usize), o(m.k0 as usize), o(m.k1 as usize),
            o(m.a as usize), o(m.l as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1741) as usize), o(m.k0 as usize), "NEGATE k0 k0={k0}");
        assert_eq!(o(c.read(0o1742) as usize), o(m.k1 as usize), "NEGATE k1 k0={k0}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NEGATE A k0={k0}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "NEGATE L k0={k0}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "NEGATE Z k0={k0}");
        pin(&mut c, 0o3523, 0o3440); // RSTOFGTS CAF, NEVER executed
    }
}

#[test]
fn goodarg_diff() {
    // GOODARG @b21:0o3457 — CAF ZERO(0o4755 LIVE) / TS SHFTFLAG(0o1740) /
    // CAF TWELVE(fixed 0o5741 LIVE) / TS ININDEX(0o1743) / TCF
    // SCALLOOP(0o3472)
    let words = [0o34755u16, 0o55740, 0o35741, 0o55743, 0o13472];
    let mut chk = win(0o21, 0o3457, &words);
    println!(
        "GOODARG SELFCHECK-OK words={} pool0o4755={} fixed0o5741={} land0o3472={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4755) as usize), o(chk.read(0o5741) as usize), o(chk.read(0o3472) as usize)
    );
    let mut c = win(0o21, 0o3457, &words);
    c.write(0o1740, 0o1234); // garbage seeds, stores must overwrite
    c.write(0o1743, 0o5677);
    let zero = c.read(0o4755);
    let twelve = c.read(0o5741);
    let m = goodarg(zero, twelve);
    for _ in 0..m.steps {
        c.step();
    }
    println!(
        "GOODARG P4755={} P5741={} -> SHFTFLAG={} ININDEX={} A'={} Z={} steps={}",
        o(zero as usize), o(twelve as usize), o(m.shftflag as usize),
        o(m.inindex as usize), o(m.a as usize), o(m.z as usize), m.steps
    );
    assert_eq!(o(c.read(0o1740) as usize), o(m.shftflag as usize), "GOODARG SHFTFLAG");
    assert_eq!(o(c.read(0o1743) as usize), o(m.inindex as usize), "GOODARG ININDEX");
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GOODARG A");
    assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GOODARG Z");
    pin(&mut c, 0o3472, 0o41750); // SCALLOOP CS XA1 word, NEVER executed
}

//! sw-56 real-logic tier batch 25: eight self-contained LUMINARY131 roots
//! (GET22/32 b21, V59GP63 b25, DESRETRN b25, MR.KLEAN b5, LONGCLCL b1,
//! MAJ+ b7, GTSQAXIS b21, DNDUMP2 b5), stepped step-by-step against the
//! ragc engine, differential vs the `agc-sw-support` ports. Landing words
//! pinned (NEVER executed). Every literal prints hex beside octal.
use agc_sw_support::*;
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

/// Fresh CPU, FBANK window on `bank` (superbank for >= 0o40), words
/// SELFCHECK-pinned at `entry`.
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    if bank >= 0o40 {
        c.superbank_strap(true);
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

fn pin(c: &mut AgcCpu<'static>, cell: usize, want: u16) {
    assert_eq!(c.read(cell), want, "PIN {} want {}", o(cell), o(want as usize));
}

fn say(name: &str, words: &[u16]) {
    println!(
        "{name} SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
}

/// pre-seed value into all 8 EBANK window slots (sw-41 trick) so the
/// value is invariant across any EBANK switch inside the root.
fn seed_win8(c: &mut AgcCpu<'static>, cell: usize, v: u16) {
    for e in 0..8u16 {
        c.write(3, e);
        c.write(3, e << 8);
        // Fix5 stock alias: at EB=0 a window cell with (cell&0o377) < 0o40
        // lands on the Erasable[0] register/edit/timer plane (would clobber
        // ZERO/BB/edit counters).  Skip; roots read these cells only under
        // the EB they set themselves (or see the untouched plane, which the
        // flat pre-snapshot captures identically).
        if e == 0 && (cell & 0o377) < 0o40 {
            continue;
        }
        c.write(cell, v);
    }
    c.write(3, 0);
}

#[test]
fn get2232_diff() {
    // GET22/32 @b21:0o2551 — CAF EBANK6(0o5015) / TS EBANK / CA M22(win
    // 0o1417) / TS ITEMP3(0o63) / CA M32(win 0o1420) / TS ITEMP4(0o64) /
    // CAF EBANK7(0o5016) / TS EBANK. Landing 0o2561 pinned. 8 steps.
    let words = [0o035015u16, 0o054003, 0o031417, 0o054063, 0o031420, 0o054064, 0o035016, 0o054003];
    let mut chk = win(0o21, 0o2551, &words);
    pin(&mut chk, 0o2561, 0o030064); // landing (NEVER run)
    say("GET22/32", &words);
    for (m22, m32) in [
        (0o012345u16, 0o023456u16),
        (0o77777u16, 0o00000u16),
        (0o37777u16, 0o77776u16),
    ] {
        let mut c = win(0o21, 0o2551, &words);
        seed_win8(&mut c, 0o1417, m22);
        seed_win8(&mut c, 0o1420, m32);
        c.write(0o063, 0o1);
        c.write(0o064, 0o2);
        // The rope CAs both operands under EB=6 (its own `CAF EBANK6 /
        // TS EBANK`); read them in that context. seed_win8 skips plane
        // cells at EB=0 (fix5 Erasable[0] alias), so the EB=0 window view
        // is not the seeded bank-6 word.
        c.write(3, 6 << 8);
        let m = get2232(c.read(0o5015), c.read(0o5016), c.read(0o1417), c.read(0o1420));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "GET22/32 m22={} m32={} -> A'={} Z'={} eb'={} t3'={} t4'={}",
            o(m22 as usize), o(m32 as usize), o(m.a as usize), o(m.z as usize),
            o(m.ebank_st as usize), o(m.itemp3_st as usize), o(m.itemp4_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GET22/32 Z m22={m22:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GET22/32 A m22={m22:o}");
        assert_eq!(o(c.read(3) as usize), o(m.ebank_st as usize), "GET22/32 EBANK m22={m22:o}");
        assert_eq!(o(c.read(0o063) as usize), o(m.itemp3_st as usize), "GET22/32 T3 m22={m22:o}");
        assert_eq!(o(c.read(0o064) as usize), o(m.itemp4_st as usize), "GET22/32 T4 m22={m22:o}");
    }
}

#[test]
fn v59gp63_diff() {
    // V59GP63 @b25:0o3541 — CA EBANK7 / TS EBANK / CA POSMAX(0o4733) /
    // TS RPCRTIME(win 0o1427) / CS BIT14(0o4736) / TS RPCRTQSW(win
    // 0o1430). Landing 0o3547 pinned. 6 steps.
    let words = [0o035016u16, 0o054003, 0o034733, 0o055427, 0o044736, 0o055430];
    let mut chk = win(0o25, 0o3541, &words);
    pin(&mut chk, 0o3547, 0o004635); // landing (NEVER run)
    say("V59GP63", &words);
    for (posmax, bit14) in [
        (0o037777u16, 0o020000u16),
        (0o77777u16, 0o77777u16),
        (0o00000u16, 0o00001u16),
    ] {
        let mut c = win(0o25, 0o3541, &words);
        c.write(0o4733, posmax);
        c.write(0o4736, bit14);
        seed_win8(&mut c, 0o1427, 0o33333);
        seed_win8(&mut c, 0o1430, 0o44444);
        let m = v59gp63(c.read(0o5016), c.read(0o4733), c.read(0o4736));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "V59GP63 pos={} bit={} -> A'={} Z'={} eb'={} t'={} qsw'={}",
            o(posmax as usize), o(bit14 as usize), o(m.a as usize), o(m.z as usize),
            o(m.ebank_st as usize), o(m.rpcrtime_st as usize), o(m.rpcrqsw_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "V59GP63 Z pos={posmax:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "V59GP63 A pos={posmax:o}");
        assert_eq!(o(c.read(3) as usize), o(m.ebank_st as usize), "V59GP63 EBANK");
        assert_eq!(o(c.read(0o1427) as usize), o(m.rpcrtime_st as usize), "V59GP63 TIME pos={posmax:o}");
        assert_eq!(o(c.read(0o1430) as usize), o(m.rpcrqsw_st as usize), "V59GP63 QSW pos={posmax:o}");
    }
}

#[test]
fn desretrn_diff() {
    // DESRETRN @b25:0o2457 — CA RADCADR(0o1303) / EXTEND / BZF DESRTRN
    // (+4) / TC ENDOFJOB. ragc EXTEND-BZF does NOT decrement A on fall.
    // 0/-0 -> 3 steps Z=0o2463; else 4 steps, TC lands on the OPERAND
    // 0o5155 (ragc `tc` quirk) and parks Q = own+1 = 0o2463.
    let words = [0o031303u16, 0o000006, 0o012463, 0o005155];
    let mut chk = win(0o25, 0o2457, &words);
    pin(&mut chk, 0o02463, 0o000003); // DESRTRN leg (NEVER run)
    pin(&mut chk, 0o05155, 0o035163); // ENDOFJOB landing (NEVER run)
    say("DESRETRN", &words);
    for seed in [0o00000u16, 0o77777, 0o01303, 0o77776] {
        let mut c = win(0o25, 0o2457, &words);
        c.write(0o1303, seed);
        let m = desretrn(c.read(0o1303));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DESRETRN r={seed:o} -> A'={} Z'={} Q'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.q as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DESRETRN Z r={seed:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DESRETRN A r={seed:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "DESRETRN Q r={seed:o}");
    }
}

#[test]
fn mr_klean_diff() {
    // MR.KLEAN @b5:0o2641 — INHINT / EXTEND / DCA NEG0(k=0o4754 pair) /
    // DXCH -PHASE2(pair 0o753/0o754). A := se(NEG0) raw = 0xFFFF, L :=
    // wr15(se(ZERO)); DXCH swaps regs with the PHASE pair. 4 steps,
    // Z = 0o2645.
    let words = [0o000004u16, 0o000006, 0o034755, 0o052754];
    let mut chk = win(0o5, 0o2641, &words);
    pin(&mut chk, 0o2645, 0o000006); // landing (NEVER run)
    say("MR.KLEAN", &words);
    for (ph1, ph2) in [
        (0o011111u16, 0o022222u16),
        (0xFFFFu16, 0o00001u16),
        (0o77776u16, 0o77777),
    ] {
        let mut c = win(0o5, 0o2641, &words);
        c.write(0o753, ph1);
        c.write(0o754, ph2);
        let m = mr_klean(c.read(0o4754), c.read(0o4755), c.read(0o753), c.read(0o754));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "MR.KLEAN ph1={ph1:o} ph2={ph2:o} -> A'={} L'={} p1'={} p2'={}",
            o(m.a as usize), o(m.l as usize), o(m.ph1_st as usize), o(m.ph2_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "MR.KLEAN Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "MR.KLEAN A ph1={ph1:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "MR.KLEAN L ph1={ph1:o}");
        assert_eq!(o(c.read(0o753) as usize), o(m.ph1_st as usize), "MR.KLEAN PH1 ph1={ph1:o}");
        assert_eq!(o(c.read(0o754) as usize), o(m.ph2_st as usize), "MR.KLEAN PH2 ph1={ph1:o}");
    }
}

#[test]
fn longclcl_diff() {
    // LONGCLCL @b1:0o3730 — CA LGCLCADR(0o3773) / TS GOLOC-1(0o704) /
    // EXTEND / DCA LONGTIME(k=0o1152) / TC GOLOC-1(0o704). TC lands raw
    // on the operand cell and parks Q = own+1 = 0o3735. 5 steps.
    let words = [0o033773u16, 0o054704, 0o000006, 0o031153, 0o000704];
    let mut chk = win(0o1, 0o3730, &words);
    pin(&mut chk, 0o3735, 0o033775); // post-root word (NEVER run)
    say("LONGCLCL", &words);
    for (lt0, lt1) in [
        (0o030000u16, 0o031111u16),
        (0o77777u16, 0o77776u16),
        (0o00000u16, 0o00001),
    ] {
        let mut c = win(0o1, 0o3730, &words);
        c.write(0o1152, lt0);
        c.write(0o1153, lt1);
        c.write(0o704, 0o77777); // GOLOC-1 scratch
        let m = longclcl(c.read(0o3773), c.read(0o1152), c.read(0o1153));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "LONGCLCL lt=[{lt0:o},{lt1:o}] -> A'={} L'={} Z'={} Q'={} g04'={}",
            o(m.a as usize), o(m.l as usize), o(m.z as usize), o(m.q as usize), o(m.goloc_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "LONGCLCL Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "LONGCLCL A lt0={lt0:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "LONGCLCL L lt0={lt0:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "LONGCLCL Q");
        assert_eq!(o(c.read(0o704) as usize), o(m.goloc_st as usize), "LONGCLCL GOLOC-1 lt0={lt0:o}");
    }
}

#[test]
fn majp_diff() {
    // MAJ+ @b7:0o3460 — EXTEND / DCA GYROFRAC(k=0o3620 pair) / DAS
    // RUPTREG1(k=0o70 pair 70/71) / CA ITEMP4 / EXTEND / WOR CHAN14 /
    // CAF LOW7 / MASK RUPTREG2 / XCH RUPTREG2. Z = 0o3471 PIN. 9 steps.
    // io14 write is VDC-visible via read_io.
    let words = [0o000006u16, 0o033621, 0o020071, 0o030064, 0o000006, 0o005014, 0o036077, 0o070071, 0o056071];
    let mut chk = win(0o7, 0o3460, &words);
    pin(&mut chk, 0o3471, 0o000006); // landing PIN (NEVER run)
    say("MAJ+", &words);
    for (gf0, gf1, itemp4, io14, r70, r71) in [
        (0o00000u16, 0o00034u16, 0o034567u16, 0o040020u16, 0o023456u16, 0o077777u16),
        (0o00001, 0o00001, 0o00001, 0o00000, 0o00001, 0o00001),
        (0o012345, 0o034567, 0o00000, 0o020000, 0o77777, 0o77777),
        (0o77777, 0o00001, 0o12345, 0o77777, 0o40001, 0o37777),
        // DAS-low and WOR legs ABOVE 0o177: kills LOW7-mask equivalence
        // and the wr15/rd15 WOR-view equivalence (bit-14 itemp4).
        (0o00000, 0o70000, 0o60000, 0o20000, 0o00000, 0o77777),
        (0o12345, 0o65432, 0o60001, 0o00010, 0o10000, 0o70000),
    ] {
        let mut c = win(0o7, 0o3460, &words);
        c.write(0o3620, gf0);
        c.write(0o3621, gf1);
        c.write(0o064, itemp4);
        c.write(0o070, r70);
        c.write(0o071, r71);
        c.write_io(0o14, io14);
        let m = majp(
            c.read(0o3620), c.read(0o3621), c.read(0o064),
            c.read_io(0o14), c.read(0o6077), c.read(0o070), c.read(0o071),
        );
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "MAJ+ gf=[{gf0:o},{gf1:o}] i4={itemp4:o} io={io14:o} r=[{r70:o},{r71:o}] -> A'={} Z'={} L'={} r70'={} r71'={} io'={}",
            o(m.a as usize), o(m.z as usize), o(c.read(REG_L) as usize),
            o(m.r70_st as usize), o(m.r71_st as usize), o(m.io14_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "MAJ+ Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "MAJ+ A gf0={gf0:o}");
        assert_eq!(o(c.read(REG_L) as usize), "0o000000/0x0000", "MAJ+ L cleared gf0={gf0:o}");
        assert_eq!(o(c.read(0o070) as usize), o(m.r70_st as usize), "MAJ+ R70 gf0={gf0:o}");
        assert_eq!(o(c.read(0o071) as usize), o(m.r71_st as usize), "MAJ+ R71 gf0={gf0:o}");
        assert_eq!(o(c.read_io(0o14) as usize), o(m.io14_st as usize), "MAJ+ io14 gf0={gf0:o}");
    }
}

#[test]
fn gtsqaxis_diff() {
    // GTSQAXIS @b21:0o3132 — DXCH WCENTRAL-1(pair 1742/1743) / INDEX
    // QRCNTR / CA KQ(folded 0o1504) / TS KCENTRAL(0o1740) / EXTEND /
    // BZF POSDRIVE+1(0o3575) / INDEX QRCNTR / CA QDIFF(folded 0o1450,
    // plain CA decode — no EXTEND precedes it). Taken: 6 steps Z=0o3575
    // (pinned). Fall: 8 steps Z=0o3142 (pinned).
    let words = [0o053743u16, 0o051747, 0o031504, 0o055740, 0o000006, 0o013575, 0o051747, 0o031450];
    let mut chk = win(0o21, 0o3132, &words);
    pin(&mut chk, 0o3575, 0o054001); // BZF-taken landing (NEVER run)
    pin(&mut chk, 0o3142, 0o000006); // fall landing (NEVER run)
    say("GTSQAXIS", &words);
    for (a_in, l_in, kq, qdiff) in [
        (0o00000u16, 0o00000u16, 0o00000u16, 0o044444u16),
        (0xFFFF, 0o077777, 0o012345, 0o044444),
        (0o011111, 0o022222, 0o77776, 0o055555),
        (0xFFFF, 0x8010, 0o00000, 0o00000),
    ] {
        let mut c = win(0o21, 0o3132, &words);
        c.write(REG_A, a_in);
        c.write(REG_L, l_in);
        seed_win8(&mut c, 0o1742, 0o011111); // WCENTRAL-1 pair
        seed_win8(&mut c, 0o1743, 0o022222);
        seed_win8(&mut c, 0o1747, 0o00000); // QRCNTR = 0 (no fold shift)
        seed_win8(&mut c, 0o1740, 0o033333); // KCENTRAL
        seed_win8(&mut c, 0o1504, kq);
        seed_win8(&mut c, 0o1450, qdiff);
        let pre: Vec<u16> = (0usize..0o10000).map(|i| c.read(i)).collect();
        let m = gtsqaxis(c.read(REG_A), c.read(REG_L), c.read(0o1742), c.read(0o1743), c.read(0o1747), &|i| pre[i as usize]);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "GTSQAXIS a={a_in:o} l={l_in:o} kq={kq:o} qd={qdiff:o} -> A'={} L'={} Z'={} w0'={} w1'={} kc'={} kq@{} qd@{} steps={}",
            o(m.a as usize), o(m.l as usize), o(m.z as usize), o(m.w0_st as usize),
            o(m.w1_st as usize), o(m.kcentr_st as usize), o(m.kq_cell), o(m.qdiff_cell), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GTSQAXIS Z a={a_in:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GTSQAXIS A a={a_in:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "GTSQAXIS L a={a_in:o}");
        assert_eq!(o(c.read(0o1742) as usize), o(m.w0_st as usize), "GTSQAXIS W0 a={a_in:o}");
        assert_eq!(o(c.read(0o1743) as usize), o(m.w1_st as usize), "GTSQAXIS W1 a={a_in:o}");
        assert_eq!(o(c.read(0o1740) as usize), o(m.kcentr_st as usize), "GTSQAXIS KC a={a_in:o}");
    }
}

#[test]
fn dndump2_diff() {
    // DNDUMP2 @b5:0o3750 — CA DUMPLOC(0o336) / TS EBANK / MASK LOW8 /
    // TS Q / CA NEG0 / TS L / INDEX Q / MASK 1401 / XCH L / INDEX Q /
    // MASK 1400 / TCF DNTMEXIT. ragc folds C(Q) into the WHOLE word, so
    // big-Q seeds walk the fold out of the window (seeded slots cover
    // the touched cells). TCF lands raw on 0o3713, NO Q park. 12 steps.
    let words = [0o030336u16, 0o054003, 0o074357, 0o054002, 0o034754, 0o054001,
                 0o050002, 0o071401, 0o056001, 0o050002, 0o071400, 0o013713];
    let mut chk = win(0o5, 0o3750, &words);
    pin(&mut chk, 0o3764, 0o000006); // word after the root (NEVER run)
    println!("DNDUMP2 live DNTMEXIT word = {}", o(chk.read(0o3713) as usize));
    say("DNDUMP2", &words);
    for (dl, w1401q, w1400q) in [
        (0o00006u16, 0o044444u16, 0o033333u16),
        (0o02077, 0o077777, 0o00001),
        (0o77777, 0o055555, 0o012345),
    ] {
        let mut c = win(0o5, 0o3750, &words);
        c.write(0o336, dl);
        let q = (rd15(dl) as usize) & 0o377; // MASK LOW8 preview (LOW8=0o377)
        let cell1 = (0o71401usize.wrapping_add(q) + (0o71401usize.wrapping_add(q) >> 15)) & 0o77777 & 0o7777;
        let cell2 = (0o71400usize.wrapping_add(q) + (0o71400usize.wrapping_add(q) >> 15)) & 0o77777 & 0o7777;
        seed_win8(&mut c, cell1, w1401q);
        seed_win8(&mut c, cell2, w1400q);
        let pre: Vec<u16> = (0usize..0o10000).map(|i| c.read(i)).collect();
        let m = dndump2(c.read(0o336), c.read(0o4357), c.read(0o4754), &|i| pre[i as usize]);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DNDUMP2 dl={dl:o} -> A'={} L'={} Q'={} Z'={} eb'={} c1={} c2={} steps={}",
            o(m.a as usize), o(m.l as usize), o(m.q as usize), o(m.z as usize),
            o(m.eb_st as usize), o(m.cell1), o(m.cell2), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DNDUMP2 Z dl={dl:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DNDUMP2 A dl={dl:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "DNDUMP2 L dl={dl:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "DNDUMP2 Q dl={dl:o}");
        assert_eq!(o(c.read(3) as usize), o(m.eb_st as usize), "DNDUMP2 EB dl={dl:o}");
        assert_eq!(m.q, q as u16, "DNDUMP2 Q==LOW8 preview dl={dl:o}");
    }
}

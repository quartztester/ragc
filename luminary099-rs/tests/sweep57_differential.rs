//! sw-57 real-logic tier batch 26: seven self-contained LUMINARY131 roots
//! (LVMINLM b21, NOTALLOW b21, TIMQGMBL b21, REVERSAL b21, NEGEDOT b17,
//! GLINVERT b6, NXTBNK b43-super), stepped step-by-step against the ragc
//! engine, differential vs the `agc-sw-support` ports. Landing words pinned
//! (NEVER executed). Every literal prints hex beside octal.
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

fn pin(c: &mut AgcCpu<'static>, cell: usize, want: u16) {
    assert_eq!(c.read(cell), want, "PIN {} want {}", o(cell), o(want as usize));
}

fn say(name: &str, words: &[u16]) {
    println!(
        "{name} SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
}

#[test]
fn lvminlm_diff() {
    // LVMINLM @b21:0o3017 — INDEX QRNDXER(0o65) / CS LATVMETR / INDEX /
    // AD LATVEL. Both k-fields fold C(0o65) via s15_add (-0 adds as +0).
    // Landing 0o3023 pinned. 4 steps.
    let words = [0o050065u16, 0o041676, 0o050065, 0o061700];
    let mut chk = win(0o21, 0o3017, &words);
    pin(&mut chk, 0o3023, 0o050065); // landing (NEVER run)
    say("LVMINLM", &words);
    for idx in [0o000000u16, 0o000001, 0o000002, 0o77777] {
        let mut c = win(0o21, 0o3017, &words);
        c.write(0o65, idx);
        // Distinct neighbors so a wrong fold reads a different value.
        c.write(0o1676, 0o15252);
        c.write(0o1677, 0o25252);
        c.write(0o1675, 0o35353);
        c.write(0o1700, 0o17373);
        c.write(0o1701, 0o27373);
        c.write(0o1674, 0o37474);
        let (mc, vc) = lvminlm_cells(c.read(0o65));
        let m = lvminlm(c.read(mc), c.read(vc));
        for _ in 0..4 {
            c.step();
        }
        println!(
            "LVMINLM idx={} met@{}={} vel@{}={} -> A'={}",
            o(idx as usize),
            o(mc),
            o(c.read(mc) as usize),
            o(vc),
            o(c.read(vc) as usize),
            o(m as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m as usize), "LVMINLM A idx={idx:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(0o3023), "LVMINLM Z idx={idx:o}");
    }
}

#[test]
fn notallow_diff() {
    // NOTALLOW @b21:0o3416 — CAF OCT31(0o6010) / INDEX QRNDXER(0o66) /
    // TS QGOTO+IDX / CAF ZERO(0o4755) / TS ALLOWGTS(0o55502) /
    // TCF DONEYET (Z := 0o3426 raw, Q untouched). The fold moves the TS
    // STORE cell: 0o55631 + idx. Landing 0o3426 pinned. 6 steps.
    let words = [0o036010u16, 0o050066, 0o055631, 0o034755, 0o055502, 0o013426];
    let mut chk = win(0o21, 0o3416, &words);
    pin(&mut chk, 0o3426, 0o010066); // landing (NEVER run)
    say("NOTALLOW", &words);
    for idx in [0o000000u16, 0o000001, 0o000002, 0o77777] {
        let mut c = win(0o21, 0o3416, &words);
        c.write(0o66, idx);
        for (cell, v) in [(0o1630, 0o30u16), (0o1631, 0o41), (0o1632, 0o52), (0o1633, 0o63)] {
            c.write(cell, v);
        }
        c.write(0o1502, 0o77777);
        let (cell, st) = notallow(c.read(0o6010), c.read(0o66));
        for _ in 0..6 {
            c.step();
        }
        println!(
            "NOTALLOW idx={} store@{}={} ALLOWGTS'={} A'={} Z'={} Q'={}",
            o(idx as usize),
            o(cell),
            o(st as usize),
            o(c.read(0o1502) as usize),
            o(c.read(REG_A) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(cell) as usize), o(st as usize), "NOTALLOW store idx={idx:o}");
        assert_eq!(o(c.read(0o1502) as usize), o(0), "NOTALLOW ALLOWGTS idx={idx:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(0), "NOTALLOW A idx={idx:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(0o3426), "NOTALLOW Z idx={idx:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "NOTALLOW Q idx={idx:o}");
    }
}

#[test]
fn timqgmbl_diff() {
    // TIMQGMBL @b21:0o3335 — CAF ZERO / TS QRNDXER(0o66) / INDEX /
    // CA ACCDOTQ(0o1507) / EXTEND + BZMF TGOFFNOW / TS NZACCDOT(0o63).
    // BZMF branches unless raw 0 < A < 0x8000. Taken: 6 steps, Z = 0o3412.
    // Fall: 7 steps, NZACCDOT := wr15(A), Z = 0o3344. Q untouched both.
    let words = [0o034755u16, 0o054066, 0o050066, 0o031507, 0o000006, 0o063412, 0o054063];
    let mut chk = win(0o21, 0o3335, &words);
    pin(&mut chk, 0o3412, 0o034755); // TGOFFNOW head (branch land, NEVER run)
    pin(&mut chk, 0o3344, 0o050066); // ALPHATRY head (fall land, NEVER run)
    say("TIMQGMBL", &words);
    for acc in [0o000000u16, 0o000001, 0o000020, 0o77777, 0o20000, 0o40000, 0o77776] {
        let mut c = win(0o21, 0o3335, &words);
        c.write(0o1507, acc);
        c.write(0o66, 0o77777);
        c.write(0o63, 0o70707);
        let (a, took) = timqgmbl(c.read(0o1507));
        for _ in 0..if took { 6 } else { 7 } {
            c.step();
        }
        println!(
            "TIMQGMBL acc={} A'={} took={} Z'={} QRNDXER'={} NZACCDOT'={} Q'={}",
            o(acc as usize),
            o(a as usize),
            took,
            o(c.read(REG_Z) as usize),
            o(c.read(0o66) as usize),
            o(c.read(0o63) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(a as usize), "TIMQGMBL A acc={acc:o}");
        assert_eq!(
            o(c.read(REG_Z) as usize),
            o(if took { 0o3412 } else { 0o3344 } as usize),
            "TIMQGMBL Z acc={acc:o} took={took}"
        );
        assert_eq!(o(c.read(0o66) as usize), o(0), "TIMQGMBL QRNDXER acc={acc:o}");
        if !took {
            assert_eq!(
                o(c.read(0o63) as usize),
                o(wr15(a) as usize),
                "TIMQGMBL NZACCDOT acc={acc:o}"
            );
        } else {
            assert_eq!(o(c.read(0o63) as usize), o(0o70707), "TIMQGMBL NZACCDOT-skipped acc={acc:o}");
        }
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "TIMQGMBL Q acc={acc:o}");
    }
}

#[test]
fn reversal_diff() {
    // REVERSAL @b21:0o3607 — INDEX QRCNTR(0o1747) / TS QACCDOT+IDX /
    // INDEX / CS GMBLBITA+IDX (window ROM) / EXTEND + WAND CHAN12.
    // WAND is the FULL 0x7FFF io form. Landing 0o3615 pinned. 6 steps.
    let words = [0o051747u16, 0o055510, 0o051747, 0o043632, 0o000006, 0o003012];
    let mut chk = win(0o21, 0o3607, &words);
    pin(&mut chk, 0o3615, 0o041262); // ZEROLOUP head (NEVER run)
    say("REVERSAL", &words);
    for idx in [0o000000u16, 0o000001, 0o77777] {
        for ch in [0o77777u16, 0o70000, 0o141414] {
            let mut c = win(0o21, 0o3607, &words);
            c.write(0o1747, idx);
            for (cell, v) in [(0o1510, 0o10u16), (0o1511, 0o21), (0o1507, 0o32)] {
                c.write(cell, v);
            }
            c.write_io(0o12, ch);
            c.write(REG_A, 0);
            let qraw = c.read(0o1747);
            let gm = c.read((s15_idx(0o043632, qraw) & 0o7777) as usize);
            let m = reversal(c.read(REG_A), qraw, gm, c.read_io(0o12));
            for _ in 0..6 {
                c.step();
            }
            println!(
                "REVERSAL idx={} ch={} gm={} A'={} store@{}={} CH12'={} Z'={}",
                o(idx as usize),
                o(ch as usize),
                o(gm as usize),
                o(m.a as usize),
                o(m.store_cell),
                o(c.read(m.store_cell) as usize),
                o(c.read_io(0o12) as usize),
                o(c.read(REG_Z) as usize)
            );
            assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "REVERSAL A idx={idx:o} ch={ch:o}");
            assert_eq!(
                o(c.read(m.store_cell) as usize),
                o(m.qaccdot_st as usize),
                "REVERSAL store idx={idx:o}"
            );
            assert_eq!(
                o(c.read_io(0o12) as usize),
                o(m.chan as usize),
                "REVERSAL CH12 idx={idx:o} ch={ch:o}"
            );
            assert_eq!(o(c.read(REG_Z) as usize), o(0o3615), "REVERSAL Z idx={idx:o}");
        }
    }
}

#[test]
fn negedot_diff() {
    // NEGEDOT @b17:0o3320 — CS E(0o1751) / TS E / CS EDOT(0o1427) / TS
    // EDOT / CAF BIT1(0o4753 live) / ADS ADRSDIF1(0o1745) / TS
    // ADRSDIF2(0o1743) / CS SENSOR (window 0o3757). Landing 0o3330
    // (SETSENSE) pinned. 8 steps.
    let words = [0o041751u16, 0o055751, 0o041427, 0o055427, 0o034753, 0o027745, 0o055743, 0o043757];
    let mut chk = win(0o17, 0o3320, &words);
    pin(&mut chk, 0o3330, 0o055737); // SETSENSE TS ROTSENSE (NEVER run)
    say("NEGEDOT", &words);
    for (e, edot, dif1) in [
        (0o12345u16, 0o24670u16, 0o77776u16),
        (0o77777, 0o00000, 0o00000),
        (0o40000, 0o77776, 0o40000),
        (0o00000, 0o40000, 0o77777),
    ] {
        let mut c = win(0o17, 0o3320, &words);
        c.write(0o1751, e);
        c.write(0o1427, edot);
        c.write(0o1745, dif1);
        c.write(0o1743, 0o70000);
        let m = negedot(c.read(0o1751), c.read(0o1427), c.read(0o1745), c.read(0o4753), c.read(0o3757));
        for _ in 0..8 {
            c.step();
        }
        println!(
            "NEGEDOT e={} edot={} dif1={} A'={} E'={} EDOT'={} DIF1'={} DIF2'={} Z'={}",
            o(e as usize),
            o(edot as usize),
            o(dif1 as usize),
            o(m.a as usize),
            o(c.read(0o1751) as usize),
            o(c.read(0o1427) as usize),
            o(c.read(0o1745) as usize),
            o(c.read(0o1743) as usize),
            o(c.read(REG_Z) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NEGEDOT A e={e:o}");
        assert_eq!(o(c.read(0o1751) as usize), o(m.e_st as usize), "NEGEDOT E e={e:o}");
        assert_eq!(o(c.read(0o1427) as usize), o(m.edot_st as usize), "NEGEDOT EDOT e={e:o}");
        assert_eq!(o(c.read(0o1745) as usize), o(m.dif1_st as usize), "NEGEDOT DIF1 e={e:o}");
        assert_eq!(o(c.read(0o1743) as usize), o(m.dif2_st as usize), "NEGEDOT DIF2 e={e:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(0o3330), "NEGEDOT Z e={e:o}");
    }
}

#[test]
fn glinvert_diff() {
    // GLINVERT @b6:0o2500 (off 0o500) — CS CYR(0o1035) / MASK BIT6(0o4746)
    // / AD BIT15(0o4735) / XCH CYR / MASK ODDMASK(0o2162 ROM 0o37737) /
    // ADS CYR / TCF (Z := 0o5270 raw, Q untouched). COMANCHE SHARED.
    // Landing 0o2510 pinned. 7 steps.
    let words = [0o041035u16, 0o074746, 0o064735, 0o057035, 0o072162, 0o027035, 0o015270];
    let mut chk = win(0o6, 0o2500, &words);
    pin(&mut chk, 0o2510, 0o015270); // landing (NEVER run)
    say("GLINVERT", &words);
    for cyr in [0o000040u16, 0o000000, 0o77777, 0o000020, 0o77776] {
        let mut c = win(0o6, 0o2500, &words);
        c.write(0o1035, cyr);
        let (a, fin) = glinvert(c.read(0o1035), c.read(0o4746), c.read(0o4735), c.read(0o2162));
        for _ in 0..7 {
            c.step();
        }
        println!(
            "GLINVERT CYR={} A'={} CYR'={} Z'={} Q'={}",
            o(cyr as usize),
            o(a as usize),
            o(fin as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(a as usize), "GLINVERT A cyr={cyr:o}");
        assert_eq!(o(c.read(0o1035) as usize), o(fin as usize), "GLINVERT CYR cyr={cyr:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(0o5270), "GLINVERT Z cyr={cyr:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "GLINVERT Q cyr={cyr:o}");
    }
}

#[test]
fn nxtbnk_diff() {
    // NXTBNK @b43(super):0o3660 — CS SKEEP4(0o1374) / AD
    // LSTBNKCH(0o3750 ROM 0o66100) / EXTEND + BZF ENDSUMS / CA SKEEP4 /
    // AD SBIT11(0o4741) / TS SKEEP4 / TC CHKSUPR. Taken: 4 steps, Z :=
    // 0o3152 raw. Fall: 8 steps, SKEEP4 := wr15(A), Q := 0o3670 raw,
    // Z := 0o3673. COMANCHE SHARED. Lands pinned, NEVER run.
    let words = [0o041374u16, 0o063750, 0o000006, 0o013152, 0o031374, 0o064741, 0o055374, 0o003673];
    let mut chk = win(0o43, 0o3660, &words);
    pin(&mut chk, 0o3152, 0o031376); // ENDSUMS head (NEVER run)
    pin(&mut chk, 0o3673, 0o074350); // CHKSUPR head (NEVER run)
    say("NXTBNK", &words);
    for s4 in [0o000000u16, 0o000017, 0o000016, 0o000020, 0o77776, 0o37777, 0o40000, 0o66100] {
        let mut c = win(0o43, 0o3660, &words);
        c.write(0o1374, s4);
        let m = nxtbnk(c.read(0o1374), c.read(0o3750), c.read(0o4741));
        let took = m.skeep4_st.is_none();
        let armed = !took && m.q.is_none();
        for _ in 0..if took { 4 } else if armed { 7 } else { 8 } {
            c.step();
        }
        println!(
            "NXTBNK SKEEP4={} A'={} took={} armed={} Z'={} SKEEP4'={} Q'={}",
            o(s4 as usize),
            o(m.a as usize),
            took,
            armed,
            o(c.read(REG_Z) as usize),
            o(c.read(0o1374) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NXTBNK A s4={s4:o}");
        assert_eq!(
            o(c.read(REG_Z) as usize),
            o(m.z as usize),
            "NXTBNK Z s4={s4:o} took={took}"
        );
        if took {
            assert_eq!(o(c.read(0o1374) as usize), o(s4 as usize), "NXTBNK no-store s4={s4:o}");
        } else {
            assert_eq!(
                o(c.read(0o1374) as usize),
                o(m.skeep4_st.unwrap() as usize),
                "NXTBNK store s4={s4:o}"
            );
        }
        assert_eq!(
            o(c.read(REG_Q) as usize),
            o(m.q.unwrap_or(0) as usize),
            "NXTBNK Q s4={s4:o} took={took} armed={armed}"
        );
    }
}

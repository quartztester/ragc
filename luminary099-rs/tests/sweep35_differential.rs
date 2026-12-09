//! sw-33 REAL-LOGIC batch-4 differential tests: eight self-contained
//! roots (picker size tier 4..8, `scripts/rom_locate.py --symtab`, all
//! SELFCHECK-OK against the .agc opcode classes):
//! * `SURFEND`   @b7:0o2640 AOTMARK: CS BIT14 / MASK MS / AD BIT14 / TS MS
//!   — mask s15 port caps the pattern so the TS clamp is STRUCTURALLY
//!   DEAD (7 probe seeds, no arm); lands 0o2644, never fetched
//! * `GETMKS`    @b7:0o2202 AOTMARK: pool CAF ZERO / TS XYMARK+MARKCNTR /
//!   CAF LOW9 (0o5004 bit11-is-address) / MASK MS / TS MS / CAF MKVB54*
//! * `ENDMARKS`  @b7:0o2317 AOTMARK: CAF FIVE / INHINT / TC WAITLIST (raw
//!   operand 0o5203 = INHINT word, pinned, NEVER executed; Q parks 0o2322)
//! * `LITIT`     @b25:0o3634 P20-P25: EXTEND / QXCH ITEMP6 / TC TRKFLON+1
//!   — ragc qxch swaps Q<->cell (wr15 store); TC overwrites Q with park
//!   0o3637, lands the NDX word 0o4602 (0o61035) NEVER executed
//! * `ONLITES`   @b25:0o3640 P20-P25: ONE-SHOT INDEX fold onto pool
//!   0o4753+idx, MASK+TS FLGWRD11 (TS clamp structurally dead), CA L,
//!   TCF lands in-batch LITIT 0o3634
//! * `RUFLAW1`   @b17:0o3663 TJET_LAW: CS RUFRATE / ADS EDOT / EXT BZMF
//!   SMALRATE (raw A: -0 via EDOT=0o4476 and overflow both TAKE, 4 steps)
//!   / TC RUFSETUP park 0o3670
//! * `SMALRATE`  @b17:0o3707 TJET_LAW: TC RUFSETUP+2 chain over the ragc
//!   TWO-STEP `tc Q` cell-2 hop (lands Q := 3, returns to 0o3710), ccs4
//!   legs on ROTSENSE: pos 13 / zero 12 / neg 12 (CAF NEGONE cell 0o7752
//!   LIVE) / -0 11 steps; TCF lands RUFLAW12 0o3671 (EXTEND word)
//! * `RUFLAW2`   @b17:0o3717 TJET_LAW: full TC RUFSETUP (ROTS := ~se), TS
//!   A self-store leaves A = raw AD sum; EDOT=0o37776 arms the +1 clamp
//!   (skip skips TCF RUFLAW12, TCF FULLTIME runs, 0o3520); -2 band dead
//! ragc quirks mirrored, never patched: EXT BZMF raw-A test, no park; `tc`
//! parks own+1 (chain hop's second decode parks Q := 3); pool/ROM operands
//! read LIVE; ONE-SHOT INDEX fold; TS stores pre-clamp wr15(A); `ts` onto
//! A restores raw A after clamp; get_kaddr_ram 11-bit cells; hex printed
//! next to octal throughout.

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

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {}: want {}",
            o(entry as usize + j),
            o(*w as usize)
        );
    }
}

/// FBANK window for a binsource bank, entry pinned, Q seeded, PC set.
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, bank << 10);
    pin_rom(&mut c, entry, words);
    c.write(REG_Q, 0o05671);
    c.update_pc(entry);
    c
}

#[test]
fn surfend_diff() {
    let words = [0o44736u16, 0o71307, 0o64736, 0o55307, 0o31235];
    for ms in [0u16, 0o20000, 0o30000, 0o10000, 0o60000, 0o77777, 0o7777] {
        let mut c = win(0o7, 0o2640, &words);
        c.write(0o1307, ms);
        let bit14 = c.read(0o4736);
        let exp = surfend(bit14, ms);
        for _ in 0..4 {
            c.step();
        }
        println!(
            "SURFEND ms={}: A={} MS={} (model A={} MS={})",
            o(ms as usize),
            o(c.read(REG_A) as usize),
            o(c.read(0o1307) as usize),
            o(exp.a as usize),
            o(exp.markstat as usize)
        );
        assert_eq!(c.read(REG_A), exp.a, "A ms={}", o(ms as usize));
        assert_eq!(c.read(0o1307), exp.markstat, "MS ms={}", o(ms as usize));
        assert_eq!(c.read(REG_Z), 0o02644, "no TS skip (clamp dead) ms={}", o(ms as usize));
    }
}

#[test]
fn getmks_diff() {
    let words = [0o34755u16, 0o55551, 0o55550, 0o35004, 0o71307, 0o55307, 0o32620, 0o4616];
    for ms in [0u16, 0o7777, 0o77777, 0o60000, 0o40000] {
        let mut c = win(0o7, 0o2202, &words);
        c.write(0o1307, ms);
        c.write(0o1551, 0o12345); // XYMARK junk
        c.write(0o1550, 0o54321); // MARKCNTR junk
        let exp = getmks(c.read(0o4755), c.read(0o5004), ms, c.read(0o2620));
        for _ in 0..7 {
            c.step();
        }
        println!(
            "GETMKS ms={}: XY={} MCN={} MS={} A={} Z={} (model XY={} MCN={} MS={} A={})",
            o(ms as usize),
            o(c.read(0o1551) as usize),
            o(c.read(0o1550) as usize),
            o(c.read(0o1307) as usize),
            o(c.read(REG_A) as usize),
            o(c.read(REG_Z) as usize),
            o(exp.xymark as usize),
            o(exp.markcntr as usize),
            o(exp.markstat as usize),
            o(exp.a as usize)
        );
        assert_eq!(c.read(0o1551), exp.xymark, "XYMARK ms={}", o(ms as usize));
        assert_eq!(c.read(0o1550), exp.markcntr, "MARKCNTR ms={}", o(ms as usize));
        assert_eq!(c.read(0o1307), exp.markstat, "MARKSTAT ms={}", o(ms as usize));
        assert_eq!(c.read(REG_A), exp.a, "A ms={}", o(ms as usize));
        assert_eq!(c.read(REG_Z), 0o02211, "Z ms={}", o(ms as usize));
    }
}

#[test]
fn endmarks_diff() {
    let words = [0o34756u16, 0o4, 0o5203];
    let mut c = win(0o7, 0o2317, &words);
    c.gint = true;
    let five = c.read(0o4756);
    let (a, z, park) = endmarks(five);
    for _ in 0..3 {
        c.step();
    }
    let gint = c.gint;
    let land5203 = c.read(0o5203);
    println!(
        "ENDMARKS: A={} Z={} Q={} gint={} landing5203={} (model A={} Z={} park={})",
        o(c.read(REG_A) as usize),
        o(c.read(REG_Z) as usize),
        o(c.read(REG_Q) as usize),
        gint,
        o(land5203 as usize),
        o(a as usize),
        o(z as usize),
        o(park as usize)
    );
    assert_eq!(c.read(REG_A), a);
    assert_eq!(c.read(REG_Z), z, "TC WAITLIST raw operand");
    assert_eq!(c.read(REG_Q), park, "TC park own+1");
    assert!(!c.gint, "INHINT cleared gint");
    assert_eq!(c.read(0o5203), 0o4, "landing word (INHINT, NEVER executed)");
}

#[test]
fn litit_diff() {
    let words = [0o6u16, 0o22066, 0o4602, 0o66];
    for (t6, qs) in [(0o12321u16, 0o05671u16), (0, 0o77777), (0o77777, 0)] {
        // 2-step mid-state: QXCH swapped Q with the live ITEMP6 word.
        let mut mid = win(0o25, 0o3634, &words);
        mid.write(0o66, t6);
        mid.write(REG_Q, qs);
        for _ in 0..2 {
            mid.step();
        }
        assert_eq!(mid.read(REG_Q), rd15(t6), "qxch Q<-se(cell) t6={}", o(t6 as usize));
        assert_eq!(mid.read(0o66), wr15_pub(qs), "qxch cell<-wr15(Q) t6={}", o(t6 as usize));
        // 3-step full: TC destroys Q with the park, lands TRKFLON+1.
        let mut c = win(0o25, 0o3634, &words);
        c.write(0o66, t6);
        c.write(REG_Q, qs);
        let exp = litit(t6, qs);
        for _ in 0..3 {
            c.step();
        }
        println!(
            "LITIT t6={} q0={}: ITEMP6={} Q={} Z={} (model ITEMP6={} Q={} Z={} park={})",
            o(t6 as usize),
            o(qs as usize),
            o(c.read(0o66) as usize),
            o(c.read(REG_Q) as usize),
            o(c.read(REG_Z) as usize),
            o(exp.itemp6 as usize),
            o(exp.q_mid as usize),
            o(exp.z as usize),
            o(exp.park as usize)
        );
        assert_eq!(c.read(0o66), exp.itemp6, "ITEMP6 store t6={}", o(t6 as usize));
        assert_eq!(c.read(REG_Q), exp.park, "TC park t6={}", o(t6 as usize));
        assert_eq!(c.read(REG_Z), exp.z, "TC lands TRKFLON+1 t6={}", o(t6 as usize));
    }
    let mut c = cpu();
    assert_eq!(c.read(0o4602), 0o61035, "landing word (AD, NEVER executed)");
}

/// Public wrapper check for the harness's own expectation (wr15 is pub in
/// the crate; kept as a local alias for octal-readable assertions).
fn wr15_pub(v: u16) -> u16 {
    agc_sw_support::wr15(v)
}

#[test]
fn onlites_diff() {
    let words = [0o50065u16, 0o44753, 0o70107, 0o54107, 0o30001, 0o13634];
    for idx in [0u16, 1, 2, 3] {
        for flg in [0u16, 0o7777, 0o77777] {
            for ls in [0u16, 0o11223] {
                let mut c = win(0o25, 0o3640, &words);
                c.write(0o65, idx);
                c.write(0o107, flg);
                c.write(REG_L, ls);
                let fold = c.read(0o4753 as usize + idx as usize);
                let exp = onlites(fold, flg, ls);
                for _ in 0..6 {
                    c.step();
                }
                println!(
                    "ONLITES idx={} flg={} L={}: FLG11={} A={} Z={} (model FLG11={} A={})",
                    idx,
                    o(flg as usize),
                    o(ls as usize),
                    o(c.read(0o107) as usize),
                    o(c.read(REG_A) as usize),
                    o(c.read(REG_Z) as usize),
                    o(exp.flgwrds11 as usize),
                    o(exp.a as usize)
                );
                assert_eq!(c.read(0o107), exp.flgwrds11, "FLGWRD11 idx={} flg={}", idx, o(flg as usize));
                assert_eq!(c.read(REG_A), exp.a, "CA L idx={}", idx);
                assert_eq!(c.read(REG_Z), 0o03634, "no TS skip (clamp dead) idx={}", idx);
            }
        }
    }
}

#[test]
fn ruflaw1_diff() {
    let words = [0o43776u16, 0o27427, 0o6, 0o63707, 0o3745, 0o31427];
    for edot in [0o10000u16, 0, 0o4476, 0o70000] {
        let mut c = win(0o17, 0o3663, &words);
        c.write(0o1427, edot);
        let rufrate = c.read(0o3776);
        let exp = ruflaw1(rufrate, edot);
        for _ in 0..exp.steps {
            c.step();
        }
        println!(
            "RUFLAW1 edot={}: A={} EDOT={} Z={} Q={} steps={} (model A={} EDOT={} Z={} park={:?})",
            o(edot as usize),
            o(c.read(REG_A) as usize),
            o(c.read(0o1427) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize),
            exp.steps,
            o(exp.a as usize),
            o(exp.edot as usize),
            o(exp.z as usize),
            exp.park.map(|p| format!("{:06o}", p))
        );
        assert_eq!(c.read(REG_A), exp.a, "A edot={}", o(edot as usize));
        assert_eq!(c.read(0o1427), exp.edot, "EDOT store edot={}", o(edot as usize));
        assert_eq!(c.read(REG_Z), exp.z, "Z edot={}", o(edot as usize));
        assert_eq!(
            c.read(REG_Q),
            exp.park.unwrap_or(0o05671),
            "TC park (fall leg) / untouched (take leg) edot={}",
            o(edot as usize)
        );
    }
}

#[test]
fn smalrate_diff() {
    let words = [0o3747u16, 0o11737, 0o34753, 0o13714, 0o37752, 0o27743, 0o41427, 0o13671];
    // rot seeds: pos (13 steps), zero (12), neg 0o40000 (12, CAF NEGONE),
    // -0 0o177777 (11).
    for (rot, want_steps) in [(0o12345u16, 13u8), (0, 12), (0o40000, 12), (0o177777, 11)] {
        for (adrs, edot) in [(0o13571u16, 0o14242u16), (0, 0)] {
            let mut c = win(0o17, 0o3707, &words);
            c.write(0o1737, rot);
            c.write(0o1743, adrs);
            c.write(0o1427, edot);
            let exp = smalrate(
                c.read(0o1737),
                c.read(0o1743),
                c.read(0o1427),
                c.read(0o4753),
                c.read(0o4751),
                c.read(0o4735),
                c.read(0o7752),
            );
            assert_eq!(exp.steps, want_steps, "model steps rot={}", o(rot as usize));
            for _ in 0..exp.steps {
                c.step();
            }
            println!(
                "SMALRATE rot={} adrs={}: A={} ADRS={} NUMB={} FIREF={} Z={} Q={} (model A={} ADRS={})",
                o(rot as usize),
                o(adrs as usize),
                o(c.read(REG_A) as usize),
                o(c.read(0o1743) as usize),
                o(c.read(0o1742) as usize),
                o(c.read(0o1740) as usize),
                o(c.read(REG_Z) as usize),
                o(c.read(REG_Q) as usize),
                o(exp.a as usize),
                o(exp.adrsdif2 as usize)
            );
            assert_eq!(c.read(REG_A), exp.a, "A rot={}", o(rot as usize));
            assert_eq!(c.read(0o1743), exp.adrsdif2, "ADRS rot={}", o(rot as usize));
            assert_eq!(c.read(0o1742), exp.numbert, "NUMBERT rot={}", o(rot as usize));
            assert_eq!(c.read(0o1740), exp.firefct, "FIREFCT rot={}", o(rot as usize));
            assert_eq!(c.read(REG_Z), 0o03671, "TCF RUFLAW12 rot={}", o(rot as usize));
            assert_eq!(c.read(REG_Q), exp.q, "two-step tc Q hop lands Q=3 rot={}", o(rot as usize));
        }
    }
}

#[test]
fn ruflaw2_diff() {
    let words = [0o3745u16, 0o33776, 0o61427, 0o54000, 0o13671, 0o13520];
    // edot 0: AD stays in band 0 (Z=0o3671); edot 0o37776: sum 0o44476
    // arms the +1 clamp — TCF RUFLAW12 skipped, TCF FULLTIME runs.
    for (rot, edot, want_z) in [(0u16, 0u16, 0o03671u16), (0o40000, 0, 0o03671), (0, 0o37776, 0o03520)] {
        let mut c = win(0o17, 0o3717, &words);
        c.write(0o1737, rot);
        c.write(0o1427, edot);
        let exp = ruflaw2(c.read(0o1737), c.read(0o1427), c.read(0o3776), c.read(0o4751), c.read(0o4735));
        assert_eq!(exp.z, want_z, "model Z rot={} edot={}", o(rot as usize), o(edot as usize));
        for _ in 0..exp.steps {
            c.step();
        }
        println!(
            "RUFLAW2 rot={} edot={}: ROT={} A={} Z={} Q={} (model ROT={} A={} Z={})",
            o(rot as usize),
            o(edot as usize),
            o(c.read(0o1737) as usize),
            o(c.read(REG_A) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize),
            o(exp.rotsense as usize),
            o(exp.a as usize),
            o(exp.z as usize)
        );
        assert_eq!(c.read(0o1737), exp.rotsense, "ROTS flip rot={}", o(rot as usize));
        assert_eq!(c.read(0o1742), exp.numbert, "NUMBERT");
        assert_eq!(c.read(0o1740), exp.firefct, "FIREFCT");
        assert_eq!(c.read(REG_A), exp.a, "TS A self-store: raw A restored rot={} edot={}", o(rot as usize), o(edot as usize));
        assert_eq!(c.read(REG_Z), exp.z, "Z leg rot={} edot={}", o(rot as usize), o(edot as usize));
        assert_eq!(c.read(REG_Q), exp.q, "tc Q hop Q=3");
    }
    let mut c = win(0o17, 0o3717, &words);
    assert_eq!(c.read(0o3671), 0o6, "RUFLAW12 landing word (EXTEND, NEVER executed)");
}

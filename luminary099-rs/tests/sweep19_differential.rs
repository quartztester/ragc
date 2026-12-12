//! sw-19 sweep-8 differential tests: twelve self-contained roots whose
//! entries were resolved by SYMTAB anchoring (`scripts/rom_locate.py
//! --symtab`, SELFCHECK against the .agc opcode classes at the computed
//! rope cell), picked as the smallest self-terminating sections of the
//! 1965 selfcheck-passing unported labels. Skipped by design: NOVAC /
//! FINDVAC / INTPRET tail legs (subsumed by the instruction-decode
//! INDEX-fold machinery), OVERSUB/OVERSUB2/STARTSTO (INDEX A / INDEX
//! ADDRWD fold re-decode, issue #19 class), SYNCT4 (ADS on the packed
//! TIME4/TIME5 timer pair), the P51-P53 chains.
//! ragc quirks mirrored, never patched:
//! * `tc` parks Q := own+1 and lands Z on the RAW operand; `tc` tails to
//!   fixed-bank labels (TASKOVER/JOBWAKE/SPVAC) are asserted as raw lands.
//! * channel 1 IS the L register in ragc's memory map, so `RXOR LCHAN`
//!   XORs against live L, not io_mem (RMODINV, ALTSYST).
//! * `write` SUPERBNK ch7: superbank flag comes from bit 0o100 of the
//!   overflow-corrected A (SUPERSW).
//! * `wor`/`wand` are accumulate-style (OR/AND into A, result also
//!   written to the channel).
//! * yaYUL `DXCH X` assembles operand X+1; ragc `dxch` k = operand - 1:
//!   L swaps with C(k+1) FIRST, then A with C(k) (GOODMANU, MIDORLST,
//!   AVEGOUT).
//! * `ts` stores pre-clamp `wr15(A)` into the operand cell, clamp arms
//!   (A bits15..14 == 01/10) skip only the NEXT instruction (TSL&TCQ;
//!   the other TS legs get se()-shaped A, arms unreachable).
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

/// FBANK window: binsource bank (0/1 are legal fixed window banks here).
fn window(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.write(0o4, bank << 10);
}

/// Superbank (>= 0o40): channel-7 superbunk bit UNSHIFTED + window index.
fn superbank(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.superbank_strap(true);
    cpu.write(0o4, (bank - 0o10) << 10);
}

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {:06o}/0x{:04X}: want {:06o}/0x{:04X} got {:06o}/0x{:04X}",
            entry as usize + j,
            (entry as usize + j) as u16,
            *w,
            *w,
            cpu.read(entry as usize + j),
            cpu.read(entry as usize + j)
        );
    }
}

/// `ZEROOT` @b21:0o3450: CA ZERO / TS SHFTFLAG / TC Q.
#[test]
fn zeroot_diff() {
    for (c1740, q0) in [(0o12345u16, 0o37777u16), (0, 0), (0o77777, 0o1)] {
        let mut c = cpu();
        window(&mut c, 0o21);
        pin_rom(&mut c, 0o3450, &[0o34755, 0o55740, 0o2]);
        let zero = c.read(0o4755);
        c.write(0o1740, c1740);
        c.write(REG_Q, q0);
        c.update_pc(0o3450);
        for _ in 0..3 {
            c.step();
        }
        let (a, s, z, q) = zeroot(zero);
        assert_eq!(c.read(REG_A), a, "A zero={:06o}/0x{:04X}", zero, zero);
        assert_eq!(c.read(0o1740), s, "SHFTFLAG");
        assert_eq!(c.read(REG_Z), z, "Z/PC");
        // sw-111: `TC Q` target == RegQ -> Q inert (agc_engine.c:2628):
        // the seed q0 survives.
        assert_eq!(c.read(REG_Q), q0, "tc q inert");
    }
}

/// `CONTABRT` @b5:0o3413: CAF ABRTJADR / TS BRUPT / RESUME. Word 0o50017
/// is ragc's RESUME OPCODE (Z := C(0o13) - 1, IR reload, InIsr off) — it
/// does NOT run the WAITLIST `RESUME` label shuffle. Note the BBANK trap:
/// writing cell 6 (BBANK) zeroes the FBANK window, so the window is set
/// AFTER the BB seed here (proven by the pin_rom assert still passing).
#[test]
fn contabrt_diff() {
    for (c6, cd) in [(0o000006u16, 0o000271u16), (0o000000, 0o000001), (0o000006, 0o77777)] {
        let mut c = cpu();
        c.write(0o6, c6); // BBANK seeds first: it clobbers FBANK (bank 0)
        window(&mut c, 0o5); // then restore the window
        pin_rom(&mut c, 0o3413, &[0o33416, 0o54017, 0o50017]);
        let abtjad = c.read(0o3416); // live: word 0o13417 = TCF ABRTJASK
        c.write(0x0d, cd); // ragc's ZRUPT shadow is cell 0o13
        c.update_pc(0o3413);
        for _ in 0..2 {
            c.step();
        }
        // RESUME lands Z on C(0o13)-1 for the dispatching step; the NEXT
        // step re-loads Z from IR (cell 0oF), so assert at the landing step.
        c.step();
        let z = c.read(REG_Z);
        let (brupt, zp) = contabrt(abtjad, cd);
        assert_eq!(c.read(0o17), brupt, "BRUPT abtjad={:06o}/0x{:04X}", abtjad, abtjad);
        let se = |x: u16| if x & 0o40000 != 0 { x | 0o100000 } else { x };
        assert_eq!(c.read(REG_A), se(abtjad), "A = CAF live word");
        assert_eq!(z, zp, "RESUME opcode Z = C(0o13)-1 cd={:06o}", cd);
    }
}

/// `TSL&TCQ` @b30:0o3610: TS L / LXCH TEM1 / TC Q. TS clamp arms skip the
/// LXCH; TS stores the PRE-CLAMP wr15(A) into L.
#[test]
fn tsl_tcq_diff() {
    for (a0, tem1) in [
        (0o000001u16, 0o13572u16),
        (0o000000, 0o000000),
        (0o77777, 0o000001),
        (0o40000, 0o000002), // +ovf: clamp A := +1, skip LXCH
        (0o60000, 0o000003), // -ovf: clamp A := -2, skip LXCH
    ] {
        let mut c = cpu();
        window(&mut c, 0o30);
        pin_rom(&mut c, 0o3610, &[0o54001, 0o22141, 0o2]);
        c.write(REG_A, a0);
        c.write(0o141, tem1);
        c.update_pc(0o3610);
        // Clamp legs skip the LXCH: the sequence ends after TC (2 steps);
        // the 3rd word at 0o3613 (EXTEND) must NOT run.
        let steps = if matches!(a0 & 0xC000, 0x8000 | 0x4000) {
            2
        } else {
            3
        };
        for _ in 0..steps {
            c.step();
        }
        let (a, l, t, z, _q) = tsl_tcq(a0, tem1);
        assert_eq!(c.read(REG_A), a, "A a={:06o}/0x{:04X}", a0, a0);
        assert_eq!(c.read(REG_L), l, "L a={:06o}", a0);
        assert_eq!(c.read(0o141), t, "TEM1 a={:06o}", a0);
        assert_eq!(c.read(REG_Z), z, "Z");
        // sw-111: `TC Q` target == RegQ -> Q inert (agc_engine.c:2628).
        assert_eq!(c.read(REG_Q), 0o000000, "tc q inert");
    }
}

/// `SUPERSW` @0o4727: EXTEND / WRITE SUPERBNK / TC Q. Superbank flag from
/// bit 0o100 of oc(A); ch7 read-back masked 0o0160.
#[test]
fn supersw_diff() {
    // ragc remaps ONLY fbank 0o30..=0o33 with the superbunk flag (to
    // rows 0o40..=0o43); lower window banks read straight through.
    let mut plain = cpu();
    window(&mut plain, 0o30);
    let plain0 = plain.read(0o2000);
    let mut sup = cpu();
    superbank(&mut sup, 0o40);
    let sup0 = sup.read(0o2000);
    assert_ne!(plain0, sup0, "test self-check: rows must differ");
    for (a0, expect_sup) in [
        (0o000100u16, true),  // bit 0o100 written -> superbunk
        (0o000060, false),    // bits 6-5 only: io7 = 0o060, super NOT set
        (0o77777, true),      // oc(-0) = 0o37777 -> 0o3777 & 0o0100 set
        (0o000000, false),
    ] {
        let mut c = cpu();
        pin_rom(&mut c, 0o4727, &[0o6, 0o1007, 0o2]);
        window(&mut c, 0o30);
        c.write(REG_A, a0);
        c.update_pc(0o4727);
        for _ in 0..3 {
            c.step();
        }
        let (io7, flag, z, _q) = supersw(a0);
        assert_eq!(c.read_io(0o7), io7, "io7 a={:06o}/0x{:04X}", a0, a0);
        assert_eq!(flag, expect_sup, "super flag a={:06o}", a0);
        // stock: program writes to ch7 never steer the window (no CpuWriteIO
        // ch7 case, agc_engine.c:604-660; retire mirror OutputChannel7 &= 0160,
        // line 3482) — superbank is strap-only, so the window stays plain.
        let _ = sup0;
        assert_eq!(
            c.read(0o2000),
            plain0,
            "window switch a={:06o}/0x{:04X}",
            a0,
            a0
        );
        assert_eq!(c.read(REG_Z), z, "Z");
        // sw-111: `TC Q` target == RegQ -> Q inert (agc_engine.c:2628).
        assert_eq!(c.read(REG_Q), 0o000000, "tc q inert");
    }
}

/// `CA+ECE` @b7:0o3131: CAF BIT6 / EXTEND / WOR CHAN12 / TC TASKOVER.
#[test]
fn ca_ece_diff() {
    for io12 in [0o000000u16, 0o17000u16, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o7);
        pin_rom(&mut c, 0o3131, &[0o34746, 0o6, 0o5012, 0o5261]);
        let bit6 = c.read(0o4746);
        c.write_io(0o12, io12);
        c.update_pc(0o3131);
        for _ in 0..4 {
            c.step();
        }
        let (a, i, z, q) = ca_ece(bit6, io12);
        assert_eq!(c.read(REG_A), a, "A io={:06o}/0x{:04X}", io12, io12);
        assert_eq!(c.read_io(0o12), i, "io12 accumulate-style");
        assert_eq!(c.read(REG_Z), z, "raw land TASKOVER");
        assert_eq!(c.read(REG_Q), q, "tc park 0o3135");
    }
}

/// `RMODINV` @b25:0o2244: LXCH RADMODES / CAF ANTENBIT / EXTEND /
/// RXOR LCHAN / TS RADMODES / TC Q. ch1 = L register in ragc.
#[test]
fn rmodinv_diff() {
    for (c110, l0) in [
        (0o000000u16, 0o000001u16),
        (0o12345, 0o000000),
        (0o77777, 0o000001),
        (0o000011, 0o77777),
    ] {
        let mut c = cpu();
        window(&mut c, 0o25);
        pin_rom(&mut c, 0o2244, &[0o22110, 0o34740, 0o6, 0o6001, 0o54110, 0o2]);
        let antenbit = c.read(0o4740);
        c.write(0o110, c110);
        c.write(REG_L, l0);
        c.update_pc(0o2244);
        for _ in 0..6 {
            c.step();
        }
        let (a, cell, l, z, _q) = rmodinv(c110, l0, antenbit);
        assert_eq!(c.read(REG_A), a, "A c110={:06o}/0x{:04X} l={:06o}", c110, c110, l0);
        assert_eq!(c.read(0o110), cell, "RADMODES");
        assert_eq!(c.read(REG_L), l, "L");
        assert_eq!(c.read(REG_Z), z, "Z");
        // sw-111: `TC Q` target == RegQ -> Q inert (agc_engine.c:2628).
        assert_eq!(c.read(REG_Q), 0o000000, "tc q inert");
    }
}

/// `ALTSYST` @b16:0o3435: CA FLAGWRD5 / TS L / CA AORBSYST / EXTEND /
/// RXOR LCHAN / TS FLAGWRD5 / RELINT / TC Q. RELINT sets ragc gint.
#[test]
fn altsyst_diff() {
    for f5 in [0o000000u16, 0o000001, 0o77777, 0o000101] {
        let mut c = cpu();
        window(&mut c, 0o16);
        pin_rom(&mut c, 0o3435, &[0o30101, 0o54001, 0o34747, 0o6, 0o6001, 0o54101, 0o3, 0o2]);
        let aorbsyst = c.read(0o4747);
        c.write(0o101, f5);
        c.gint = false; // RELINT must flip it
        c.update_pc(0o3435);
        for _ in 0..8 {
            c.step();
        }
        let (a, cell, l, z, _q) = altsyst(f5, aorbsyst);
        assert_eq!(c.read(REG_A), a, "A f5={:06o}/0x{:04X}", f5, f5);
        assert_eq!(c.read(0o101), cell, "FLAGWRD5 f5={:06o}", f5);
        assert_eq!(c.read(REG_L), l, "L f5={:06o}", f5);
        assert_eq!(c.read(REG_Z), z, "Z");
        // sw-111: `TC Q` target == RegQ -> Q inert (agc_engine.c:2628).
        assert_eq!(c.read(REG_Q), 0o000000, "tc q inert");
        assert!(c.gint, "RELINT releases interrupts");
    }
}

/// `CLRADMOD` @b3 (window(3) @0o2011): CS 0o6021 / INHINT / MASK RADMODES
/// / TS RADMODES / CS BIT2 / EXTEND / WAND CHAN12 / TC Q. INHINT clears
/// gint; WAND is accumulate-style.
#[test]
fn clradmod_diff() {
    for radmodes in [0o000000u16, 0o77777, 0o000011, 0o003021] {
        for io12 in [0o000000u16, 0o77777, 0o000012] {
            let mut c = cpu();
            window(&mut c, 3);
            pin_rom(
                &mut c,
                0o2011,
                &[0o46021, 0o4, 0o70110, 0o54110, 0o44752, 0o6, 0o3012, 0o2],
            );
            let c6021 = c.read(0o6021);
            let bit2 = c.read(0o4752);
            c.write(0o110, radmodes);
            c.write_io(0o12, io12);
            c.gint = true; // INHINT must clear it
            c.update_pc(0o2011);
            for _ in 0..8 {
                c.step();
            }
            let (a, cell, i, z, _q) = clradmod(c6021, radmodes, bit2, io12);
            assert_eq!(c.read(REG_A), a, "A rad={:06o}/0x{:04X} io={:06o}", radmodes, radmodes, io12);
            assert_eq!(c.read(0o110), cell, "RADMODES rad={:06o}", radmodes);
            assert_eq!(c.read_io(0o12), i, "io12 rad={:06o} io={:06o}", radmodes, io12);
            assert_eq!(c.read(REG_Z), z, "Z");
            // sw-111: `TC Q` target == RegQ -> Q inert (agc_engine.c:2628).
            assert_eq!(c.read(REG_Q), 0o000000, "tc q inert");
            assert!(!c.gint, "INHINT inhibits");
        }
    }
}

/// `GOODMANU` @b22:0o3234: CA ATTPRIO / TS NEWPRIO / CA ZERO /
/// DXCH ATTCADR / TC SPVAC. DXCH pair (1304,1305) with the L block first.
#[test]
fn goodmanu_diff() {
    for (attpr, c1304, c1305, l0) in [
        (0o000001u16, 0o000010u16, 0o000011u16, 0o000000u16),
        (0o000001, 0o77777, 0o000001, 0o77777),
        (0o000000, 0o000000, 0o000000, 0o000000),
    ] {
        let mut c = cpu();
        window(&mut c, 0o22);
        pin_rom(&mut c, 0o3234, &[0o31306, 0o54063, 0o34755, 0o53305, 0o5116, 0o5261]);
        let zero = c.read(0o4755);
        c.write(0o1306, attpr);
        c.write(0o1304, c1304);
        c.write(0o1305, c1305);
        c.write(REG_L, l0);
        c.update_pc(0o3234);
        for _ in 0..5 {
            c.step();
        }
        let p = goodmanu(attpr, zero, c1304, c1305, l0);
        assert_eq!(c.read(REG_A), p.a, "A attpr={:06o}/0x{:04X}", attpr, attpr);
        assert_eq!(c.read(0o63), p.newprio, "NEWPRIO");
        assert_eq!(c.read(0o1304), p.attcad, "ATTCADR");
        assert_eq!(c.read(0o1305), p.attcad1, "ATTCADR+1");
        assert_eq!(c.read(REG_L), p.l, "L");
        assert_eq!(c.read(REG_Z), p.z, "raw land SPVAC");
        assert_eq!(c.read(REG_Q), p.q, "tc park 0o3241");
    }
}

/// `MIDORLST` @b17:0o3163: AD T6NEXT / EXTEND / BZMF LASTCHG /
/// LXCH T6NEXT+1 / DXCH T6FURTHA / EXTEND / SU TIME6 / DXCH T6NEXT / TC Q.
/// Both BZMF legs: fall (0 < A < 0x8000) and raw land at 0o3174 (no Q
/// park on the branch leg).
#[test]
fn midorlst_diff() {
    for (a0, t6n, t6n1, t6f, t6f1, t6, l0, q0) in [
        (0o000000u16, 0o000001u16, 0o000002, 0o000003, 0o000004, 0o000001, 0o000005, 0o000006), // fall
        (0o77777, 0o000000, 0o000002, 0o000003, 0o000004, 0o000001, 0o000005, 0o000006), // A=-0 -> branch
        (0o000001, 0o77776, 0o000002, 0o000003, 0o000004, 0o000001, 0o000005, 0o000006), // AD -> -0? fall/branch by port
        (0o000001, 0o000002, 0o77777, 0o77777, 0o000001, 0o77777, 0o000010, 0o000011),  // fall, all cells live
        (0o000000, 0o000001, 0o000002, 0o000003, 0o000004, 0o000001, 0o77777, 0o000006), // L raw 0x7FFF: oc(se(L)) store edge
    ] {
        let mut c = cpu();
        window(&mut c, 0o17);
        pin_rom(
            &mut c,
            0o3163,
            &[0o61466, 0o6, 0o63174, 0o23467, 0o53471, 0o6, 0o60031, 0o53467, 0o2],
        );
        c.write(REG_A, a0);
        c.write(0o1466, t6n);
        c.write(0o1467, t6n1);
        c.write(0o1470, t6f);
        c.write(0o1471, t6f1);
        c.write(0o31, t6);
        c.write(REG_L, l0);
        c.write(REG_Q, q0);
        c.update_pc(0o3163);
        let p = {
            // Feed the LIVE timer-shadow read of TIME6 to the port.
            let time6 = c.read(0o31);
            let steps = if midorlst(a0, t6n, t6n1, t6f, t6f1, time6, l0, q0).branched {
                3
            } else {
                9
            };
            for _ in 0..steps {
                c.step();
            }
            midorlst(a0, t6n, t6n1, t6f, t6f1, time6, l0, q0)
        };
        assert_eq!(c.read(REG_A), p.a, "A a={:06o} t6n={:06o}", a0, t6n);
        assert_eq!(c.read(REG_Z), p.z, "Z a={:06o}", a0);
        assert_eq!(c.read(REG_Q), p.q, "Q a={:06o}", a0);
        if !p.branched {
            assert_eq!(c.read(REG_L), p.l, "L");
            assert_eq!(c.read(0o1466), p.t6next, "T6NEXT");
            assert_eq!(c.read(0o1467), p.t6next1, "T6NEXT+1");
            assert_eq!(c.read(0o1470), p.t6furtha, "T6FURTHA");
            assert_eq!(c.read(0o1471), p.t6furthb, "T6FURTHA+1");
        }
    }
}

/// `GOESTIMS` @b37:0o2113: CA ESTICADR / TC JOBWAKE. Tail DEAD.
#[test]
fn goestims_diff() {
    let mut c = cpu();
    window(&mut c, 0o37);
    pin_rom(&mut c, 0o2113, &[0o32116, 0o5137, 0o5261]);
    let esticadr = c.read(0o2116);
    c.update_pc(0o2113);
    for _ in 0..2 {
        c.step();
    }
    let (a, z, q) = goestims(esticadr);
    assert_eq!(c.read(REG_A), a, "A esticadr={:06o}/0x{:04X}", esticadr, esticadr);
    assert_eq!(c.read(REG_Z), z, "raw land JOBWAKE");
    assert_eq!(c.read(REG_Q), q, "tc park 0o2115");
}

/// `AVEGOUT` @b37:0o3515: EXTEND / DCA AVOUTCAD / DXCH AVGEXIT / CA FOUR
/// / TC GNUTFAZ5. DXCH pair (1251,1252), L block first. Tail DEAD.
#[test]
fn avegout_diff() {
    for (a1251, a1252) in [
        (0o000010u16, 0o000011u16),
        (0o000001, 0o77777),
        (0o000000, 0o000000),
        (0o77777, 0o000001),
    ] {
        let mut c = cpu();
        window(&mut c, 0o37);
        pin_rom(&mut c, 0o3515, &[0o6, 0o33534, 0o53252, 0o34751, 0o3523, 0o5261]);
        let four = c.read(0o4751);
        // AVOUTCAD 0o3533/0o3534 are WINDOWED ROM cells (writes are
        // dropped): feed the port the live rope words, as the CPU reads them.
        let avlo = c.read(0o3533);
        let avhi = c.read(0o3534);
        c.write(0o1251, a1251);
        c.write(0o1252, a1252);
        c.update_pc(0o3515);
        for _ in 0..5 {
            c.step();
        }
        let (a, l, c1251, c1252, z, q) = avegout(avlo, avhi, a1251, a1252, four);
        assert_eq!(c.read(REG_A), a, "A avlo={:06o}/0x{:04X}", avlo, avlo);
        assert_eq!(c.read(REG_L), l, "L avhi={:06o}", avhi);
        assert_eq!(c.read(0o1251), c1251, "AVGEXIT");
        assert_eq!(c.read(0o1252), c1252, "AVGEXIT+1");
        assert_eq!(c.read(REG_Z), z, "raw land GNUTFAZ5");
        assert_eq!(c.read(REG_Q), q, "tc park 0o3522");
    }
}

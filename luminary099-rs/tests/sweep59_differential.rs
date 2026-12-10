//! sw-59 real-logic tier batch 28: seven self-contained LUMINARY131 roots
//! (GCOMP1 b6, R29LOKON b32, DISPRSET b21, R77CHECK b25,
//! R10,R11 b21, INDERASE b3, P70NOW? b21), stepped step-by-step against the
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
fn gcomp1_diff() {
    // GCOMP1 @b6:0o3546 — CAF FOUR(0o4751) / TS BUF(k11 0o130) / INDEX
    // BUF / CA (0o1472+IDX) / EXT / MP BIT8(0o4744 single-word k) / INDEX
    // BUF / LXCH (0o1472+IDX) / CCS BUF / AD NEG1(12k 0o7752) / TCF 0o3547.
    // 11 steps, Z := 0o3547 (self-loop), Q untouched. CCS arm engine-fixed
    // positive (pool ROM FOUR). COMANCHE SHARED-VERBATIM.
    let words = [
        0o034751u16, 0o054130, 0o050130, 0o031472, 0o000006, 0o074744, 0o050130,
        0o023472, 0o010130, 0o067752, 0o013547,
    ];
    let mut chk = win(0o6, 0o3546, &words);
    pin(&mut chk, 0o3561, 0o077776); // fall head (NEVER run)
    say("GCOMP1", &words);
    for g in [0o000000u16, 0o000001, 0o77777, 0o40001, 0o37777] {
        let mut c = win(0o6, 0o3546, &words);
        c.write(0o130, 0o7777); // BUF seed (dead: TS stores first)
        let fold = 0o1472 + 4; // C(FOUR)=4 -> idx 4 (engine-fixed)
        c.write(fold, g); // folded CA/LXCH data cell
        let m = gcomp1(c.read(0o4751), c.read(fold), c.read(0o4744), c.read(0o7752));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "GCOMP1 g={} fold={} A'={} L'={} BUF'={} G'={} Z'={} Q'={}",
            o(g as usize),
            o(m.ca_fold as usize),
            o(c.read(REG_A) as usize),
            o(c.read(REG_L) as usize),
            o(c.read(0o130) as usize),
            o(c.read(fold) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(m.ca_fold as usize), o(fold), "GCOMP1 FOLD g={g:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GCOMP1 A g={g:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "GCOMP1 L g={g:o}");
        assert_eq!(o(c.read(0o130) as usize), o(m.buf_st as usize), "GCOMP1 BUF g={g:o}");
        assert_eq!(o(c.read(fold) as usize), o(m.g_st as usize), "GCOMP1 GCELL g={g:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GCOMP1 Z g={g:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "GCOMP1 Q g={g:o}");
    }
}

#[test]
fn r29lokon_diff() {
    // R29LOKON @b32:0o2754 — CS DESIGBIT / MASK RADMODES(0o110) / TS
    // RADMODES / CS BIT2 / EXT WAND CHAN12 / CA READRBIT / ADS
    // FLAGWRD3(k11 0o77) / CCS PIPCTR(0o1055) / [CS SUPER110] / AD
    // 1SEC(0o4777) / TC WAITLIST. TC parks Q 0o2770, Z 0o5203 raw.
    // 12/11 steps; neg/-0 arms (skip past TC into 2CADR data) unported.
    // COMANCHE-ABSENT.
    let words = [
        0o044742u16, 0o070110, 0o054110, 0o044752, 0o000006, 0o003012, 0o034743,
        0o026077, 0o011055, 0o044776, 0o064777, 0o005203,
    ];
    let mut chk = win(0o32, 0o2754, &words);
    pin(&mut chk, 0o5203, 0o000004); // WAITLIST head (terminal land, NEVER run)
    say("R29LOKON", &words);
    for (pipctr, radmodes, flagwrd3, io12) in [
        (0o000001u16, 0o000000u16, 0o000000u16, 0o076543u16),
        (0o000003, 0o77777, 0o77777, 0o000001),
        (0o000000, 0o77777, 0o000020, 0o77777),
        (0o000001, 0o000002, 0o000000, 0o040003),
        (0o000000, 0o000004, 0o77776, 0o000000),
    ] {
        let mut c = win(0o32, 0o2754, &words);
        c.write(0o110, radmodes);
        c.write(0o1055, pipctr);
        c.write(0o77, flagwrd3);
        c.write_io(0o12, io12);
        let m = r29lokon(
            c.read(0o4742),
            c.read(0o110),
            c.read(0o4752),
            c.read_io(0o12),
            c.read(0o4743),
            c.read(0o77),
            c.read(0o1055),
            c.read(0o4776),
            c.read(0o4777),
        );
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "R29LOKON pip={} rad={} f3={} io={} A'={} RAD'={} F3'={} IO'={} Z'={} Q'={}",
            o(pipctr as usize),
            o(radmodes as usize),
            o(flagwrd3 as usize),
            o(io12 as usize),
            o(c.read(REG_A) as usize),
            o(c.read(0o110) as usize),
            o(c.read(0o77) as usize),
            o(c.read_io(0o12) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "R29LOKON A pip={pipctr:o}");
        assert_eq!(o(c.read(0o110) as usize), o(m.radmodes_st as usize), "R29LOKON RAD pip={pipctr:o}");
        assert_eq!(o(c.read(0o77) as usize), o(m.flagwrd3_st as usize), "R29LOKON F3 pip={pipctr:o}");
        assert_eq!(o(c.read_io(0o12) as usize), o(m.io12_st as usize), "R29LOKON IO12 pip={pipctr:o}");
        assert_eq!(o(m.z as usize), o(0o5203), "R29LOKON z-const");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "R29LOKON Z pip={pipctr:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o2770), "R29LOKON Q pip={pipctr:o}");
    }
}

#[test]
fn disprset_diff() {
    // DISPRSET @b21:0o3052 — CS FLAGWRD0(0o74) / MASK R10FLBIT(0o4752) /
    // EXT BZF ABORTON(0o3066) / CAF BIT8(0o4744) / MASK IMODES33(0o1300) /
    // CCS A / [CAF BIT2] / [AD BIT8] / COM(=CS A raw) / EXT WAND CHAN12.
    // Taken 4 steps; fall 12/11 with Z 0o3066 (own+1 == ABORTON head).
    // COMANCHE-ABSENT.
    let words = [
        0o040074u16, 0o074752, 0o000006, 0o013066, 0o034744, 0o071300, 0o010000,
        0o034752, 0o064744, 0o040000, 0o000006, 0o003012,
    ];
    let mut chk = win(0o21, 0o3052, &words);
    pin(&mut chk, 0o3066, 0o043075); // ABORTON head (branch + fall land, NEVER run)
    say("DISPRSET", &words);
    for (flagwrd0, imodes33, io12) in [
        (0o000001u16, 0o000000u16, 0o076543u16), // mask 0 -> BZF taken
        (0o000002, 0o000200, 0o000007),          // BIT8 kept -> CCS pos
        (0o000000, 0o000000, 0o040003),          // CCS zero (mask kills BIT8)
        (0o77777, 0o77777, 0o77777),
        (0o000004, 0o000201, 0o000000),
    ] {
        let mut c = win(0o21, 0o3052, &words);
        c.write(0o74, flagwrd0);
        c.write(0o1300, imodes33);
        c.write_io(0o12, io12);
        let m = disprset(
            c.read(0o74),
            c.read(0o4752),
            c.read(0o4744),
            c.read(0o1300),
            c.read(0o4752),
            c.read_io(0o12),
        );
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DISPRSET f0={} im={} io={} taken={} A'={} IO'={} Z'={} Q'={}",
            o(flagwrd0 as usize),
            o(imodes33 as usize),
            o(io12 as usize),
            m.taken,
            o(c.read(REG_A) as usize),
            o(c.read_io(0o12) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DISPRSET A f0={flagwrd0:o}");
        assert_eq!(o(c.read_io(0o12) as usize), o(m.io12_st as usize), "DISPRSET IO12 f0={flagwrd0:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(0o3066), "DISPRSET Z f0={flagwrd0:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "DISPRSET Q f0={flagwrd0:o}");
    }
}

#[test]
fn r77check_diff() {
    // R77CHECK @b25:0o3365 — CS FLAGWRD5(0o101) / MASK R77FLBIT(0o4741) /
    // CCS A / TC Q (Z raw 2, Q parks 0o3371) / CS BITS5,8(0o3402 window,
    // feed live) / MASK RADMODES(0o110) / TS L / CA BITS5,8 / EXT RAND
    // CHAN33 (hardwired 0o77777, AND into A) / AD L(0o1) / TS RADMODES /
    // TC RGOODEND-2 (Z 0o3556, Q parks 0o3402). COMANCHE-ABSENT.
    let words = [
        0o040101u16, 0o074741, 0o010000, 0o000002, 0o043402, 0o070110, 0o054001,
        0o033402, 0o000006, 0o002033, 0o060001, 0o054110, 0o003556,
    ];
    let mut chk = win(0o25, 0o3365, &words);
    let rg = chk.read(0o3556) as u16; // RGOODEND-2 word (terminal, NEVER run)
    pin(&mut chk, 0o3556, rg);
    println!("R77CHECK landhead 0o3556={}", o(rg as usize));
    say("R77CHECK", &words);
    for (flagwrd5, radmodes) in [
        (0o000000u16, 0o000000u16), // bit 10 clear -> CS sets -> CCS pos -> TC Q
        (0o000000, 0o77777),
        (0o016000, 0o012345),
        (0o002000, 0o000000), // bit 10 set -> mask 0 -> continue leg
        (0o002007, 0o77776),
        (0o002000, 0o77000), // mask survives to bit 14 -> TS clamp eats CA
    ] {
        let mut c = win(0o25, 0o3365, &words);
        c.write(0o101, flagwrd5);
        c.write(0o110, radmodes);
        c.write(REG_L, 0o7777); // dead: TS L stores first
        let m = r77check(
            c.read(0o101),
            c.read(0o4741),
            c.read(0o3402),
            c.read(0o110),
            c.read(REG_L),
            c.read_io(0o33),
        );
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "R77CHECK f5={} rad={} qleg={} A'={} L'={} RAD'={} Z'={} Q'={}",
            o(flagwrd5 as usize),
            o(radmodes as usize),
            m.taken_q,
            o(c.read(REG_A) as usize),
            o(c.read(REG_L) as usize),
            o(c.read(0o110) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "R77CHECK A f5={flagwrd5:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l_st as usize), "R77CHECK L f5={flagwrd5:o}");
        assert_eq!(o(c.read(0o110) as usize), o(m.radmodes_st as usize), "R77CHECK RAD f5={flagwrd5:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "R77CHECK Z f5={flagwrd5:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "R77CHECK Q f5={flagwrd5:o}");
    }
}

#[test]
fn r10r11_diff() {
    // R10,R11 @b21:0o2006 — CS FLAGWRD7(0o103) / MASK AVEGFBIT(0o4747) /
    // CCS A / TCF TASKOVER / CCS PIPCTR(0o1055) / TCF +2(0o2015) / TCF
    // LRHTASK(0o2125) / +2: TS PIPCTR1(k11 0o1714) / CAF OCT31(0o6010) /
    // TC TWIDDLE (Z 0o5173, Q parks 0o2020). Five self-contained legs.
    // COMANCHE-ABSENT.
    let words = [
        0o040103u16, 0o074747, 0o010000, 0o015261, 0o011055, 0o012015, 0o012125,
        0o055714, 0o036010, 0o005173,
    ];
    let mut chk = win(0o21, 0o2006, &words);
    pin(&mut chk, 0o5261, 0o010332); // TASKOVER (terminal, NEVER run)
    pin(&mut chk, 0o2125, 0o040107); // LRHTASK head (terminal, NEVER run)
    pin(&mut chk, 0o5173, 0o000004); // TWIDDLE (terminal, NEVER run)
    say("R10,R11", &words);
    for (flagwrd7, pipctr) in [
        (0o000000u16, 0o000001u16), // bit 5 clear -> mask nonzero -> TASKOVER leg
        (0o000020, 0o000005),       // fan: PIPCTR pos -> TS/CAF/TC (8 steps)
        (0o000020, 0o000000),       // fan: PIPCTR zero -> LRHTASK (5 steps)
        (0o000021, 0o50000),        // fan: PIPCTR negative -> skip 2 TCFs (7)
        (0o000020, 0o77777),        // fan: PIPCTR -0 -> skip 3, CAF start (6)
    ] {
        let mut c = win(0o21, 0o2006, &words);
        c.write(0o103, flagwrd7);
        c.write(0o1055, pipctr);
        c.write(0o1714, 0o1234); // PIPCTR1 seed
        let m = r10r11(c.read(0o103), c.read(0o4747), c.read(0o1055), c.read(0o6010));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "R10,R11 f7={} pip={} A'={} P1'={} Z'={} Q'={}",
            o(flagwrd7 as usize),
            o(pipctr as usize),
            o(c.read(REG_A) as usize),
            o(c.read(0o1714) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "R10,R11 A pip={pipctr:o}");
        match m.pipctr1_st {
            Some(v) => assert_eq!(o(c.read(0o1714) as usize), o(v as usize), "R10,R11 P1 pip={pipctr:o}"),
            None => assert_eq!(o(c.read(0o1714) as usize), o(0o1234), "R10,R11 P1 untouched pip={pipctr:o}"),
        }
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "R10,R11 Z pip={pipctr:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "R10,R11 Q pip={pipctr:o}");
    }
}

#[test]
fn inderase_diff() {
    // INDERASE @b3:0o2211 — CAF OCT1400(0o5007) / XCH ADDRWD(k11 0o116) /
    // TS EBANK(0o3) / MASK LOW8(0o4357) / ADS ADDRWD (reads the just-XCH'd
    // cell: ADDRWD seed live ONLY on the XCH A-side). Falls to 0o2216.
    // COMANCHE SHARED-VERBATIM.
    let words = [
        0o035007u16, 0o056116, 0o054003, 0o074357, 0o026116,
    ];
    let mut chk = win(0o3, 0o2211, &words);
    pin(&mut chk, 0o2216, 0o050020); // fall head (NEVER run)
    say("INDERASE", &words);
    for addrwd0 in [0o000000u16, 0o000377, 0o77777, 0o77400, 0o000001] {
        let mut c = win(0o3, 0o2211, &words);
        c.write(0o116, addrwd0);
        let m = inderase(c.read(0o5007), c.read(0o116), c.read(0o4357));
        for _ in 0..5 {
            c.step();
        }
        println!(
            "INDERASE a0={} A'={} ADDRWD'={} EB3'={} Z'={}",
            o(addrwd0 as usize),
            o(c.read(REG_A) as usize),
            o(c.read(0o116) as usize),
            o(c.read(0o3) as usize),
            o(c.read(REG_Z) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "INDERASE A a0={addrwd0:o}");
        assert_eq!(o(c.read(0o116) as usize), o(m.addrwd_st as usize), "INDERASE CELL a0={addrwd0:o}");
        assert_eq!(o(c.read(0o3) as usize), o(m.eb_st as usize), "INDERASE EB a0={addrwd0:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(0o2216), "INDERASE Z a0={addrwd0:o}");
    }
}

#[test]
fn p70now_diff() {
    // P70NOW? @b21:0o2056 — CS MODREG(0o1010) / AD 1DEC70(0o2103 window,
    // feed live) / EXT BZF LANDISP(0o2145) / CA L / MASK BIT1(0o4753) /
    // CCS A / TCF P70A(0o2070) / TCF LANDISP. Taken 4 steps; fall 9, Q
    // untouched. COMANCHE-ABSENT.
    let words = [
        0o041010u16, 0o062103, 0o000006, 0o012145, 0o030001, 0o074753, 0o010000,
        0o012070, 0o012145,
    ];
    let mut chk = win(0o21, 0o2056, &words);
    let lh = chk.read(0o2145) as u16; // LANDISP head (NEVER run)
    let pa = chk.read(0o2070) as u16; // P70A head (NEVER run)
    pin(&mut chk, 0o2145, lh);
    pin(&mut chk, 0o2070, pa);
    println!("P70NOW? landheads 0o2145={} 0o2070={}", o(lh as usize), o(pa as usize));
    say("P70NOW?", &words);
    for (modreg, l_seed) in [
        (0o000000u16, 0o000000u16),
        (0o000001, 0o000001),
        (0o77777, 0o77777),
        (0o000007, 0o000002),
        (0o77776, 0o40000),
    ] {
        let mut c = win(0o21, 0o2056, &words);
        c.write(0o1010, modreg);
        c.write(REG_L, l_seed);
        let m = p70now(c.read(0o1010), c.read(0o2103), c.read(REG_L), c.read(0o4753));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "P70NOW? mr={} l={} taken={} A'={} Z'={} Q'={}",
            o(modreg as usize),
            o(l_seed as usize),
            m.taken,
            o(c.read(REG_A) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "P70NOW? A mr={modreg:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "P70NOW? Z mr={modreg:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "P70NOW? Q mr={modreg:o}");
    }
}

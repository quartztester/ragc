//! sw-58 real-logic tier batch 27: eight self-contained LUMINARY131 roots
//! (TJCALC b17, SCALLOOP b21, RUFSETUP b17, GETCOMP b41-super, GOODNEG b20,
//! ZEROPLUS b20, CHKLIST b5, SETCTR b21), stepped step-by-step against the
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

#[test]
fn tjcalc_diff() {
    // TJCALC @b17:0o3402 — TS NUMBERT(0o1742) / CS EDOTSQ(0o1736) / EXT /
    // INDEX ADRSDIF2(0o1743) / MP 1/ANET1(0o1566) / INDEX ADRSDIF1(0o1745)
    // / AD FIREDB(0o1600) / EXT / SU E(0o1751) / TS FIREFCT(0o1740) / EXT /
    // BZMF 0o3575. Armed TS0 skips the CS (11 steps); armed TS9 skips the
    // EXTEND -> 0o063575 runs as plain AD 0o3575 (11 steps, Z 0o3416).
    let words = [
        0o055742u16, 0o041736, 0o000006, 0o051743, 0o071566, 0o051745, 0o061600, 0o000006,
        0o061751, 0o055740, 0o000006, 0o063575,
    ];
    let mut chk = win(0o17, 0o3402, &words);
    pin(&mut chk, 0o3416, 0o051745); // fall land (NEVER run)
    pin(&mut chk, 0o3575, 0o003561); // ZON1,2,3 head (branch land, NEVER run)
    say("TJCALC", &words);
    // (a_in, edotsq, idx2, idx1, e)
    for (a_in, edotsq, idx2, idx1, e) in [
        (0o000001u16, 0o000005u16, 0o000000u16, 0o000000u16, 0o000003u16),
        (0o000001, 0o77777, 0o000001, 0o000001, 0o000000),
        (0o77777, 0o000005, 0o77777, 0o000000, 0o000001),
        (0o000021, 0o77776, 0o000000, 0o000001, 0o77777),
        (0o040001, 0o000005, 0o000000, 0o000000, 0o000002), // TS0 armed +1
        (0o100023, 0o000005, 0o000001, 0o000000, 0o000001), // TS0 armed -2
        (0o000001, 0o000000, 0o000000, 0o000000, 0o000000), // push TS9 arm
        (0o000000, 0o000001, 0o000001, 0o000001, 0o000001),
    ] {
        let mut c = win(0o17, 0o3402, &words);
        c.write(0o1742, 0o70000);
        c.write(0o1736, edotsq);
        c.write(0o1743, idx2);
        c.write(0o1745, idx1);
        c.write(0o1566, 0o000020);
        c.write(0o1567, 0o000021);
        c.write(0o1600, 0o000002);
        c.write(0o1601, 0o000004);
        c.write(0o1751, e);
        c.write(REG_A, a_in);
        // Fold cells derived independently in the harness via pub s15_idx,
        // then their LIVE values fed to the port.
        let mp_cell = s15_idx(0o071566, c.read(0o1743)) & 0o7777;
        let ad_fold = s15_idx(0o061600, c.read(0o1745)) & 0o7777;
        let m = tjcalc(
            c.read(REG_A),
            c.read(0o1736),
            c.read(0o1743),
            c.read(mp_cell as usize),
            c.read(0o1745),
            c.read(ad_fold as usize),
            c.read(0o1751),
        );
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "TJCALC ain={} mp@{} ad@={} A'={} L'={} NUMBERT'={} FIREFCT'={} Z'={} Q'={}",
            o(a_in as usize),
            o(m.mp_cell as usize),
            o(m.ad_cell_idx as usize),
            o(c.read(REG_A) as usize),
            o(c.read(REG_L) as usize),
            o(c.read(0o1742) as usize),
            o(c.read(0o1740) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TJCALC A ain={a_in:o}");
        // Fold cells reported by the port must equal the engine INDEX fold
        // (independently derived above): mp_cell feeds the MP operand read.
        assert_eq!(o(m.mp_cell as usize), o(mp_cell as usize), "TJCALC MPCELL ain={a_in:o}");
        assert_eq!(o(m.ad_cell_idx as usize), o(ad_fold as usize), "TJCALC ADCELL ain={a_in:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "TJCALC L ain={a_in:o}");
        assert_eq!(o(c.read(0o1742) as usize), o(m.numbert_st as usize), "TJCALC NUMBERT ain={a_in:o}");
        assert_eq!(o(c.read(0o1740) as usize), o(m.firefct_st as usize), "TJCALC FIREFCT ain={a_in:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "TJCALC Z ain={a_in:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "TJCALC Q ain={a_in:o}");
    }
}

#[test]
fn scalloop_diff() {
    // SCALLOOP @b21:0o3472 — CS FUNCTION(0o1750, pending index unarmed)
    // / INDEX ININDEX(0o1743) / AD k 0o735+IDX (RAM k of 0o064735 —
    // symtab BIT15@0o4735 names the pool word, not the k-field) / EXT
    // BZMF MULBUSH(0o3466) / INDEX / CA 0o4735+IDX / XCH HALFARG(0o1746,
    // op-5 extrabits XCH) / EXT DCA(0o1750/51) / EXT DV 0o1746. Engine
    // AD carries out of bit15 WITHOUT end-around; pool C(0o735) -0
    // pattern keeps idx=0 permanently taken, C(0o736)=0o20001 makes
    // idx=1 fall through the full CA/XCH/DCA/DV tail. COMANCHE-ABSENT.
    let words = [
        0o041750u16, 0o051743, 0o064735, 0o000006, 0o063466, 0o051743, 0o034735, 0o057746,
        0o000006, 0o031751, 0o000006, 0o011746,
    ];
    let mut chk = win(0o21, 0o3472, &words);
    pin(&mut chk, 0o3466, 0o037751); // MULBUSH head (branch land, NEVER run)
    pin(&mut chk, 0o3506, 0o000006); // fall head (NEVER run)
    say("SCALLOOP", &words);
    for idx in [0o000000u16, 0o000001, 0o77777] {
        for f0 in [0o000020u16, 0o77777, 0o000000, 0o40000, 0o000001] {
            let mut c = win(0o21, 0o3472, &words);
            c.write(0o1743, idx);
            c.write(0o1750, f0);
            c.write(0o1751, 0o000021);
            c.write(0o1746, 0o12345);
            let ad_fold = s15_idx(0o04735, c.read(0o1743)) & 0o7777;
            let ca_fold = s15_idx(0o04735, c.read(0o1743)) & 0o7777;
            let m = scalloop(
                c.read(0o1750),
                c.read(ad_fold as usize),
                c.read(0o1743),
                c.read(ca_fold as usize),
                c.read(0o1746),
                c.read(0o1750),
                c.read(0o1751),
            );
            for _ in 0..m.steps {
                c.step();
            }
            println!(
                "SCALLOOP idx={} f0={} ad@{} ca@={} A'={} L'={} HALFARG'={} Z'={} Q'={} taken={}",
                o(idx as usize),
                o(f0 as usize),
                o(m.ad_cell_idx as usize),
                o(m.ca_cell_idx as usize),
                o(c.read(REG_A) as usize),
                o(c.read(REG_L) as usize),
                o(c.read(0o1746) as usize),
                o(c.read(REG_Z) as usize),
                o(c.read(REG_Q) as usize),
                m.taken
            );
            assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SCALLOOP A idx={idx:o} f0={f0:o}");
            assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "SCALLOOP L idx={idx:o} f0={f0:o}");
            assert_eq!(o(c.read(0o1746) as usize), o(m.halfarg_st as usize), "SCALLOOP HALFARG idx={idx:o} f0={f0:o}");
            assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SCALLOOP Z idx={idx:o} f0={f0:o}");
            assert_eq!(o(c.read(REG_Q) as usize), o(0), "SCALLOOP Q idx={idx:o} f0={f0:o}");
        }
    }
}

#[test]
fn rufsetup_diff() {
    // RUFSETUP @b17:0o3745 — CS ROTSENSE(0o1737) / TS ROTSENSE / CAF
    // FOUR(0o4751) / TS NUMBERT(0o1742) / CAF NEGMAX(0o4735) / TS
    // FIREFCT(0o1740) / TC Q (Q parks 0o3754, Z raw 2). 7 steps.
    let words = [0o041737u16, 0o055737, 0o034751, 0o055742, 0o034735, 0o055740, 0o000002];
    let mut chk = win(0o17, 0o3745, &words);
    pin(&mut chk, 0o3754, 0o077757); // DEC -16 data cell (NEVER run)
    say("RUFSETUP", &words);
    for rot in [0o000000u16, 0o77777, 0o12345, 0o40000] {
        let mut c = win(0o17, 0o3745, &words);
        c.write(0o1737, rot);
        c.write(0o1742, 0o70000);
        c.write(0o1740, 0o70001);
        let m = rufsetup(c.read(0o1737), c.read(0o4751), c.read(0o4735));
        for _ in 0..7 {
            c.step();
        }
        println!(
            "RUFSETUP rot={} A'={} ROTSENSE'={} NUMBERT'={} FIREFCT'={} Z'={} Q'={}",
            o(rot as usize),
            o(c.read(REG_A) as usize),
            o(c.read(0o1737) as usize),
            o(c.read(0o1742) as usize),
            o(c.read(0o1740) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "RUFSETUP A rot={rot:o}");
        assert_eq!(o(c.read(0o1737) as usize), o(m.rotst as usize), "RUFSETUP ROTSENSE rot={rot:o}");
        assert_eq!(o(c.read(0o1742) as usize), o(m.numbert_st as usize), "RUFSETUP NUMBERT rot={rot:o}");
        assert_eq!(o(c.read(0o1740) as usize), o(m.firefct_st as usize), "RUFSETUP FIREFCT rot={rot:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(2), "RUFSETUP Z rot={rot:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o00000), "RUFSETUP Q inert rot={rot:o}");
    }
}

#[test]
fn getcomp_diff() {
    // GETCOMP @b41(super):0o2517 — INDEX MIXBR(0o140) / CAF 0o2514 /
    // INDEX A / CA 0 / MASK HI5(0o1350) / TC Q (Q parks 0o2525, Z raw 2).
    // mixbr=0 drives the INDEX-A fold past class-3 (re-decode, #19/#20
    // class) and -0 drives it to 0o37777 — BOTH OUT of the vector space;
    // asserted: class-stable folds only. 6 steps. COMANCHE SHARED.
    let words = [0o050140u16, 0o032514, 0o050000, 0o030000, 0o074350, 0o000002];
    let chk = win(0o41, 0o2517, &words);
    drop(chk);
    say("GETCOMP", &words);
    for mixbr in [0o000001u16, 0o000002] {
        let mut c = win(0o41, 0o2517, &words);
        c.write(0o140, mixbr);
        c.write(0o147, 0o42424);
        c.write(0o146, 0o51515);
        let caf = s15_idx(0o032514, c.read(0o140)) & 0o7777;
        let compick = c.read(caf as usize);
        let fold2 = s15_idx(0o030000, rd15(compick)) & 0o7777;
        // MASK word 0o074350: k field = 0o4350 (fixed-bank pool ROM, live).
        let m = getcomp(c.read(0o140), compick, c.read(fold2 as usize), c.read(0o4350));
        for _ in 0..6 {
            c.step();
        }
        println!(
            "GETCOMP mixbr={} caf@{} cafold@={} A'={} Z'={} Q'={}",
            o(mixbr as usize),
            o(m.caf_cell as usize),
            o(m.ca_fold_cell as usize),
            o(c.read(REG_A) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GETCOMP A mixbr={mixbr:o}");
        assert_eq!(o(m.ca_fold_cell as usize), o(fold2 as usize), "GETCOMP FOLD mixbr={mixbr:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(2), "GETCOMP Z mixbr={mixbr:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o00000), "GETCOMP Q inert mixbr={mixbr:o}");
    }
}

#[test]
fn goodneg_diff() {
    // GOODNEG @b20:0o3024 — AD SCRATCHY(0o161) / EXT BZMF MAKEMAX(0o3033)
    // / CA SCRATCHX(0o160) / EXT DV SCRATCHZ(0o162) / TC Q.
    // Taken: 3 steps Z=0o3033 Q untouched. Fall: 7 steps Q parks 0o3033,
    // Z raw 2.
    let words = [0o060161u16, 0o000006, 0o063033, 0o030160, 0o000006, 0o010162, 0o000002];
    let mut chk = win(0o20, 0o3024, &words);
    pin(&mut chk, 0o3033, 0o010160); // MAKEMAX head (branch land, NEVER run)
    say("GOODNEG", &words);
    for (a_in, l_in, scratchy, scratchx, scratchz) in [
        (0o000000u16, 0o000000u16, 0o000000u16, 0o000000u16, 0o000000u16),
        (0o000010, 0o000004, 0o000020, 0o000030, 0o000040),
        (0o77777, 0o77777, 0o000001, 0o77776, 0o000002),
        (0o000001, 0o000000, 0o77777, 0o000010, 0o000002),
        (0o40000, 0o000002, 0o000002, 0o40000, 0o000010),
    ] {
        let mut c = win(0o20, 0o3024, &words);
        c.write(REG_A, a_in);
        c.write(REG_L, l_in);
        c.write(0o161, scratchy);
        c.write(0o160, scratchx);
        c.write(0o162, scratchz);
        let m = goodneg(c.read(REG_A), c.read(REG_L), c.read(0o161), c.read(0o160), c.read(0o162));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "GOODNEG ain={} lin={} A'={} L'={} Z'={} Q'={} taken={}",
            o(a_in as usize),
            o(l_in as usize),
            o(c.read(REG_A) as usize),
            o(c.read(REG_L) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize),
            m.taken
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GOODNEG A ain={a_in:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "GOODNEG L ain={a_in:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GOODNEG Z ain={a_in:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q.unwrap_or(0) as usize), "GOODNEG Q ain={a_in:o}");
    }
}

#[test]
fn zeroplus_diff() {
    // ZEROPLUS @b20:0o3020 — XCH SCRATCHY(0o161) / EXT BZMF GOODNEG(0o3024)
    // / CS A. Both legs land 0o3024; taken 3 steps (A = rd15 swap), fall
    // 4 steps (A = !A raw). Q untouched.
    let words = [0o056161u16, 0o000006, 0o063024, 0o040000];
    let mut chk = win(0o20, 0o3020, &words);
    pin(&mut chk, 0o3024, 0o060161); // GOODNEG head (NEVER run)
    say("ZEROPLUS", &words);
    for (a_in, scratchy) in [
        (0o022222u16, 0o000000u16),
        (0o022222, 0o77777),
        (0o022222, 0o000001),
        (0o77777, 0o000002),
        (0o000001, 0o40000),
    ] {
        let mut c = win(0o20, 0o3020, &words);
        c.write(REG_A, a_in);
        c.write(0o161, scratchy);
        let m = zeroplus(c.read(REG_A), c.read(0o161));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ZEROPLUS ain={} sc={} A'={} SCRATCHY'={} Z'={} Q'={} taken={}",
            o(a_in as usize),
            o(scratchy as usize),
            o(c.read(REG_A) as usize),
            o(c.read(0o161) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize),
            m.taken
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ZEROPLUS A ain={a_in:o} sc={scratchy:o}");
        assert_eq!(o(c.read(0o161) as usize), o(m.scratchy_st as usize), "ZEROPLUS SCRATCHY ain={a_in:o} sc={scratchy:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(0o3024), "ZEROPLUS Z ain={a_in:o} sc={scratchy:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "ZEROPLUS Q ain={a_in:o} sc={scratchy:o}");
    }
}

#[test]
fn chklist_diff() {
    // CHKLIST @b5:0o3537 — CA CTLIST(0o334) / EXT BZMF NEWLIST(0o3543) /
    // TCF NEXTINCL(0o3550). COMANCHE SHARED.
    let words = [0o030334u16, 0o000006, 0o063543, 0o013550];
    let mut chk = win(0o5, 0o3537, &words);
    pin(&mut chk, 0o3543, 0o050333); // NEWLIST head (NEVER run)
    pin(&mut chk, 0o3550, 0o050334); // NEXTINCL head (NEVER run)
    say("CHKLIST", &words);
    for ctl in [0o000000u16, 0o77777, 0o000001, 0o40000, 0o000020] {
        let mut c = win(0o5, 0o3537, &words);
        c.write(0o334, ctl);
        let m = chklist(c.read(0o334));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "CHKLIST ctl={} A'={} Z'={} Q'={} taken={}",
            o(ctl as usize),
            o(c.read(REG_A) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize),
            m.taken
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CHKLIST A ctl={ctl:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "CHKLIST Z ctl={ctl:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "CHKLIST Q ctl={ctl:o}");
    }
}

#[test]
fn setctr_diff() {
    // SETCTR @b21:0o3672 — INDEX k-field 0o1505 (NOT symtab AXISCTR@0o505) / CA UTIME(0o3714) /
    // INDEX / TS UJETCTR(0o1767, RAM op k 11-bit). Fold rides C(0o1505) twice; the
    // CA-fed TS clamp is unarmable. Fall 0o3676 pinned. 4 steps.
    let words = [0o051505u16, 0o033714, 0o051505, 0o055767];
    let mut chk = win(0o21, 0o3672, &words);
    pin(&mut chk, 0o3676, 0o034755); // CAF ZERO head (NEVER run)
    say("SETCTR", &words);
    for idx in [0o000000u16, 0o000001, 0o77777] {
        let mut c = win(0o21, 0o3672, &words);
        c.write(0o1505, idx);
        c.write(0o1766, 0o11111);
        c.write(0o1767, 0o22222);
        c.write(0o1770, 0o33333);
        let ca_fold = s15_idx(0o033714, c.read(0o1505)) & 0o7777;
        let m = setctr(c.read(0o1505), c.read(ca_fold as usize));
        for _ in 0..4 {
            c.step();
        }
        println!("SETCTR idx={} ts@={} store={} Z'={}", o(c.read(0o1505) as usize), o(m.ts_cell_idx as usize), o(c.read(m.ts_cell_idx as usize) as usize), o(c.read(REG_Z) as usize));
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SETCTR A idx={idx:o}");
        assert_eq!(
            o(c.read(m.ts_cell_idx as usize) as usize),
            o(wr15(m.a) as usize),
            "SETCTR UJETCTR idx={idx:o}"
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(0o3676), "SETCTR Z idx={idx:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "SETCTR Q idx={idx:o}");
    }
}

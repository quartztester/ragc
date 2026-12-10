//! sw-55 real-logic tier batch 24: seven self-contained LUMINARY131 roots
//! (RNDREFDR b7, ABORTON b21, REQEX1 b41, THROTUP b32, ITURNON2 b6,
//! ENDIMU b7, CNTRLOOP b43), stepped step-by-step against the ragc engine,
//! differential vs the `agc-sw-support` ports. Landing words pinned (NEVER
//! executed). Every literal prints hex beside octal.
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
fn rndrefdr_diff() {
    // RNDREFDR @b7:0o3166 — CS TRACKBIT(0o4747 pool) / MASK FLAGWRD1(0o0075)
    // / TS FLAGWRD1 / CS DRFTBIT(0o4735) / MASK FLAGWRD2(0o0076) / TS
    // FLAGWRD2 / CS REFSMBIT(0o4737) / MASK FLAGWRD3(0o0077) / TS FLAGWRD3
    // / TC Q (raw-land Z=2, Q parks own+1=0o3200). 10 steps.
    let words = [0o044747u16, 0o070075, 0o054075, 0o044735, 0o070076, 0o054076, 0o044737, 0o070077, 0o054077, 0o000002];
    let mut chk = win(0o7, 0o3166, &words);
    say("RNDREFDR", &words);
    let mut pv = win(0o7, 0o3166, &words);
    println!(
        "RNDREFDR live TRACKBIT={} DRFTBIT={} REFSMBIT={}",
        o(pv.read(0o4747) as usize), o(pv.read(0o4735) as usize), o(pv.read(0o4737) as usize)
    );
    drop(pv);
    // (FLAGWRD1, FLAGWRD2, FLAGWRD3) seeds
    for (f1, f2, f3) in [
        (0o00000u16, 0o77777u16, 0o00001u16),
        (0o40020u16, 0o00001u16, 0o37777u16),
        (0o12345u16, 0o12345u16, 0o12345u16),
        (0o77777u16, 0o77777u16, 0o77777u16),
    ] {
        let mut c = win(0o7, 0o3166, &words);
        c.write(0o0075, f1);
        c.write(0o0076, f2);
        c.write(0o0077, f3);
        let m = rndrefdr(
            c.read(0o4747), c.read(0o4735), c.read(0o4737),
            rd15(c.read(0o0075)), rd15(c.read(0o0076)), rd15(c.read(0o0077)),
        );
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "RNDREFDR f1={f1:o} f2={f2:o} f3={f3:o} -> A'={} Z'={} Q'={} fw=[{},{},{}] steps={}",
            o(m.a as usize), o(m.z as usize), o(m.q as usize),
            o(m.fw1_st as usize), o(m.fw2_st as usize), o(m.fw3_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "RNDREFDR Z f1={f1:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "RNDREFDR A f1={f1:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "RNDREFDR Q f1={f1:o}");
        assert_eq!(o(c.read(0o0075) as usize), o(m.fw1_st as usize), "RNDREFDR FW1");
        assert_eq!(o(c.read(0o0076) as usize), o(m.fw2_st as usize), "RNDREFDR FW2");
        assert_eq!(o(c.read(0o0077) as usize), o(m.fw3_st as usize), "RNDREFDR FW3");
    }
}

#[test]
fn aborton_diff() {
    // ABORTON @b21:0o3066 — CS BITS8/7(b21 window 0o3075 LIVE) / MASK
    // IMODES33(0o1300) / TS IMODES33 / CS DIDFLBIT(0o4736 pool) / MASK
    // FLAGWRD1(0o0075) / TS FLAGWRD1 / TCF TASKOVER(0o5261 fixed raw-land).
    let words = [0o043075u16, 0o071300, 0o055300, 0o044736, 0o070075, 0o054075, 0o015261];
    let mut chk = win(0o21, 0o3066, &words);
    say("ABORTON", &words);
    let mut pv = win(0o21, 0o3066, &words);
    println!(
        "ABORTON live BITS8/7={} DIDFLBIT={} TASKOVER-head={}",
        o(pv.read(0o3075) as usize), o(pv.read(0o4736) as usize), o(pv.read(0o5261) as usize)
    );
    drop(pv);
    for (im, fw) in [
        (0o00000u16, 0o77777u16),
        (0o1300u16, 0o00001u16),
        (0o77777u16, 0o40020u16),
        (0o12345u16, 0o12345u16),
    ] {
        let mut c = win(0o21, 0o3066, &words);
        c.write(0o1300, im); // IMODES33 poison
        c.write(0o0075, fw); // FLAGWRD1 poison
        let m = aborton(c.read(0o3075), rd15(c.read(0o1300)), c.read(0o4736), rd15(c.read(0o0075)));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ABORTON im={im:o} fw={fw:o} -> A'={} Z'={} im'={} fw'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.imodes33_st as usize), o(m.fw1_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ABORTON Z im={im:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ABORTON A im={im:o}");
        assert_eq!(o(c.read(0o1300) as usize), o(m.imodes33_st as usize), "ABORTON IMODES33");
        assert_eq!(o(c.read(0o0075) as usize), o(m.fw1_st as usize), "ABORTON FW1");
    }
}

#[test]
fn reqex1_diff() {
    // REQEX1 @b41:0o3506 — TS MPAC(0o0154) / CS BIT1(0o4753 pool) / MASK
    // DSPTEM1(0o1044) / TS MPAC+4(0o0160). Raw-A TS clamp LIVE: armed clamp
    // clamps A, stores wr15(pre), skips the CS inside its own step (3 steps,
    // MASK runs on the clamped A). Fall land Z=0o3512 pinned, NEVER run.
    let words = [0o054154u16, 0o044753, 0o071044, 0o054160];
    let mut chk = win(0o41, 0o3506, &words);
    pin(&mut chk, 0o3512, 0o004457); // fall land (NEVER run)
    say("REQEX1", &words);
    let mut pv = win(0o41, 0o3506, &words);
    println!("REQEX1 live BIT1={}", o(pv.read(0o4753) as usize));
    drop(pv);
    for (a_seed, dsp) in [
        (0o12345u16, 0o1044u16),      // no clamp
        (0o40020u16, 0o77777u16),     // clamp band 0x4000 -> +1, skip CS
        (0x8010u16, 0o00001u16),      // clamp band 0x8000 -> -2, skip CS
        (0o77777u16, 0o40020u16),     // -0: no clamp, MASK against -0 pool-view
    ] {
        let mut c = win(0o41, 0o3506, &words);
        c.write(REG_A, a_seed);
        c.write(0o1044, dsp); // DSPTEM1 poison
        c.write(0o0154, 0o0666); // MPAC poison
        c.write(0o0160, 0o0777); // MPAC+4 poison
        let m = reqex1(c.read(REG_A), c.read(0o4753), rd15(c.read(0o1044)));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "REQEX1 a={a_seed:o} dsp={dsp:o} -> A'={} Z'={} mpac'={} mpac4'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.mpac_st as usize), o(m.mpac4_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "REQEX1 Z a={a_seed:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "REQEX1 A a={a_seed:o}");
        assert_eq!(o(c.read(0o0154) as usize), o(m.mpac_st as usize), "REQEX1 MPAC a={a_seed:o}");
        assert_eq!(o(c.read(0o0160) as usize), o(m.mpac4_st as usize), "REQEX1 MPAC+4 a={a_seed:o}");
    }
}

#[test]
fn throtup_diff() {
    // THROTUP @b32:0o3725 — CAF BIT13(0o4737 pool) / TS THRUST(0o0055,
    // ragc special-window INVISIBLE store, sw-40, NOT asserted) / CAF
    // BIT4(0o4750 pool) / EXTEND / WOR CHAN14 (io_mem FULL 0x7FFF mask,
    // sw-49) / TC Q (Z=2 raw-land, Q := own+1 = 0o3733). 6 steps.
    let words = [0o034737u16, 0o054055, 0o034750, 0o000006, 0o005014, 0o000002];
    let mut chk = win(0o32, 0o3725, &words);
    say("THROTUP", &words);
    let mut pv = win(0o32, 0o3725, &words);
    println!(
        "THROTUP live BIT13={} BIT4={}",
        o(pv.read(0o4737) as usize), o(pv.read(0o4750) as usize)
    );
    drop(pv);
    for io14 in [0o00000u16, 0o77777u16, 0o40020u16, 0o00012u16] {
        let mut c = win(0o32, 0o3725, &words);
        c.write_io(0o14, io14);
        let m = throtup(c.read(0o4737), c.read(0o4750), c.read_io(0o14));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "THROTUP io={io14:o} -> A'={} Z'={} Q'={} ch14'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.q as usize), o(m.chan14 as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "THROTUP Z io={io14:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "THROTUP A io={io14:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "THROTUP Q io={io14:o}");
        assert_eq!(o(c.read_io(0o14) as usize), o(m.chan14 as usize), "THROTUP ch14 io={io14:o}");
    }
}

#[test]
fn iturnon2_diff() {
    // ITURNON2 @b6:0o2556 — CS IMODES30(0o1277) / MASK BIT7(0o4745 pool) /
    // ADS IMODES30 (ragc `ads`: reads AND stores the SINGLE 0o1277 cell) /
    // CAF RRINIT(b6 window 0o2564 LIVE ROM) / TS RADMODES(0o0110) / TCF
    // NXTIFAIL (Z=0o2225 raw-land, pinned, NEVER run). 6 steps.
    let words = [0o041277u16, 0o074745, 0o027277, 0o032564, 0o054110, 0o012225];
    let mut chk = win(0o6, 0o2556, &words);
    say("ITURNON2", &words);
    let mut pv = win(0o6, 0o2556, &words);
    println!(
        "ITURNON2 live BIT7={} RRINIT-word={} NXTIFAIL-head={}",
        o(pv.read(0o4745) as usize), o(pv.read(0o2564) as usize), o(pv.read(0o2225) as usize)
    );
    pin(&mut pv, 0o2225, 0o010071); // NXTIFAIL head (NEVER run)
    drop(pv);
    for im in [0o00012u16, 0o77777u16, 0o40020u16, 0o37777u16] {
        let mut c = win(0o6, 0o2556, &words);
        c.write(0o1277, im); // IMODES30 poison
        c.write(0o0110, 0o0666); // RADMODES poison
        let m = iturnon2(rd15(c.read(0o1277)), c.read(0o4745), c.read(0o2564));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ITURNON2 im={im:o} -> A'={} Z'={} im'={} radmodes'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.imodes30_st as usize), o(m.radmodes_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ITURNON2 Z im={im:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ITURNON2 A im={im:o}");
        assert_eq!(o(c.read(0o1277) as usize), o(m.imodes30_st as usize), "ITURNON2 IMODES30 im={im:o}");
        assert_eq!(o(c.read(0o0110) as usize), o(m.radmodes_st as usize), "ITURNON2 RADMODES");
    }
}

#[test]
fn endimu_diff() {
    // ENDIMU @b7:0o3622 — EXTEND / READ DSALMOUT(ch 0o11 plain io_mem) /
    // MASK BIT1(0o4753 pool) / CCS A / TCF IMUBAD(0o3630). CCS zero skips
    // the TCF inside its own step (4 steps, A:=0, Z=0o3630 = SAME cell as
    // the TCF target!); non-zero runs TCF (5 steps, A := a-1). Pool BIT1 is
    // a fixed small constant: the CCS -0 / negative bands are structurally
    // DEAD in the LIVE window (documented, unasserted).
    let words = [0o000006u16, 0o000011, 0o074753, 0o010000, 0o013630];
    let mut chk = win(0o7, 0o3622, &words);
    pin(&mut chk, 0o3630, 0o034755); // IMUBAD-side head, both lands, NEVER run
    pin(&mut chk, 0o3627, 0o013656); // next-section head (NEVER run)
    say("ENDIMU", &words);
    let mut pv = win(0o7, 0o3622, &words);
    println!("ENDIMU live BIT1={}", o(pv.read(0o4753) as usize));
    drop(pv);
    for io11 in [0o00000u16, 0o40001u16, 0o77777u16, 0o00012u16] {
        let mut c = win(0o7, 0o3622, &words);
        c.write_io(0o11, io11);
        let m = endimu(c.read_io(0o11), c.read(0o4753));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ENDIMU io={io11:o} -> A'={} Z'={} steps={}",
            o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ENDIMU Z io={io11:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ENDIMU A io={io11:o}");
    }
}

#[test]
fn cntrloop_diff() {
    // CNTRLOOP @b43:0o3514 — TS SKEEP2(0o1372) / AD SBIT4(0o4750 pool, AD
    // reads through get_kaddr, 12-bit k) / INDEX A (RAW A fold, sw-42) /
    // CS 0000 (folded addr = s15_add(0o40000, A) & 0o7777) / CCS SKEEP2
    // (ragc cf.rs: A OVERWRITTEN from the CELL arm) / TC CNTRLOOP.
    // Arms: 0 -> skip TC, Z=0o3522; positive -> TC, Z=0o3514 Q=0o3522;
    // negative (stored bit14 set) -> Z=0o3523; -0 -> Z=0o3524. Armed TS
    // clamp (A=0x4000) skips the AD inside its own step: 4 base steps and
    // fold = 0o40001 -> CS reads the L-reg cell (0o1)!
    let words = [0o055372u16, 0o064750, 0o050000, 0o040000, 0o011372, 0o003514];
    let mut chk = win(0o43, 0o3514, &words);
    pin(&mut chk, 0o3522, 0o033266); // zero-arm fall land (NEVER run)
    pin(&mut chk, 0o3523, 0o054020); // negative-arm land (NEVER run)
    pin(&mut chk, 0o3524, 0o054022); // -0-arm land (NEVER run)
    say("CNTRLOOP", &words);
    let mut pv = win(0o43, 0o3514, &words);
    println!("CNTRLOOP live SBIT4={}", o(pv.read(0o4750) as usize));
    drop(pv);
    for a_seed in [0o00000u16, 0o00011u16, 0o12345u16, 0xFFFFu16, 0x8010u16, 0x4000u16] {
        let mut c = win(0o43, 0o3514, &words);
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o0052); // L seed (armed-fold reads cell 0o1)
        c.write(0o1372, 0o0666); // SKEEP2 poison
        for i in 0o10usize..0o60 {
            c.write(i, 0o1234); // poison low era cells the fold may visit
        }
        let pre: Vec<u16> = (0usize..0o10000).map(|i| c.read(i)).collect();
        let m = cntrloop(c.read(REG_A), c.read(0o4750), &|i| pre[i as usize]);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "CNTRLOOP a={:o} -> A'={} Z'={} Q'={} skeep'={} fold={} ccell={} steps={}",
            a_seed, o(m.a as usize), o(m.z as usize), o(m.q as usize),
            o(m.skeep2_st as usize), o(m.fold as usize), o(m.cs_cell), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "CNTRLOOP Z a={a_seed:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CNTRLOOP A a={a_seed:o}");
        assert_eq!(o(c.read(0o1372) as usize), o(m.skeep2_st as usize), "CNTRLOOP SKEEP2 a={a_seed:o}");
        if m.q != 0 {
            assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "CNTRLOOP Q a={a_seed:o}");
        }
    }
}

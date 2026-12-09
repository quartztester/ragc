//! sw-41 real-logic tier batch 12: eight self-contained LUMINARY131 roots
//! (KALCMANU b22, IMU_PERF b37, P20-P25 b25 x3 + b33, Q,R-AXES b17,
//! LUNAR_LAND b20), stepped step-by-step against the ragc engine,
//! differential vs the `agc-sw-support` ports. Landing words pinned
//! (NEVER executed). Every literal prints hex next to octal.
use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::timer::TimerType;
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

/// Fresh CPU, FBANK window on `bank`, words SELFCHECK-pinned at `entry`.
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
fn timechk_diff() {
    // TIMECHK @b22:0o3075 — EXTEND / DCS TIME2(0o24 pair) / DXCH TTEMP(0o1707
    // field pair) / EXTEND / DCA TM(0o1733 field pair) / DAS TTEMP / CCS TTEMP
    // / TC Q / TCF +2 / TCF 2NDRETRN / CCS TTEMP+1 / TC Q / TCF MANUOFF / COM.
    let words = [
        0o000006u16, 0o040025, 0o053707, 0o000006, 0o031733, 0o021707, 0o011706, 0o000002,
        0o013107, 0o013117, 0o011707, 0o000002, 0o013113, 0o040000,
    ];
    let mut chk = win(0o22, 0o3075, &words);
    pin(&mut chk, 0o3113, 0o063166); // MANUOFF head (landing, never executed)
    pin(&mut chk, 0o3117, 0o024002); // 2NDRETRN head (landing, never executed)
    println!(
        "TIMECHK SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    // (ttemp0, ttemp1, tm0, tm1, timer1 packed)
    for (t0, t1, tm0, tm1, timer) in [
        (0o000001u16, 0o000001u16, 0o012345u16, 0o000001u16, 0x0001_2345u32), // CCS1 pos -> TC Q
        (0o040001, 0o000001, 0o000001, 0o077777, 0x0000_0000),                // CCS1 neg -> 2NDRETRN
        (0o000000, 0o000002, 0o000001, 0o000001, 0x3FFF_FFFF),                // zero -> CCS2 pos -> TC Q
        (0o000000, 0o040001, 0o012345, 0o077777, 0x0000_0001),                // zero -> CCS2 neg -> MANUOFF
        (0o000000, 0o077777, 0o000001, 0o000001, 0x0000_0000),                // zero -> CCS2 -0 stop
        (0o077777, 0o000003, 0o077777, 0o000001, 0x0001_0000),                // -0 -> CCS2 direct pos
        (0o077777, 0o077777, 0o000001, 0o000001, 0x0000_0000),                // -0 -> CCS2 -0 stop
    ] {
        let mut c = win(0o22, 0o3075, &words);
        c.fetch_timers().set_timer1_packed(timer);
        c.fetch_timers().set_time_value(TimerType::TIME1, 0o12345);
        c.fetch_timers().set_time_value(TimerType::TIME2, 0o24670);
        let time2 = c.read(0o24);
        let time1 = c.read(0o25);
        c.write(0o1706, t0);
        c.write(0o1707, t1);
        c.write(0o1732, tm0);
        c.write(0o1733, tm1);
        let m = timechk(time2, time1, t0, t1, tm0, tm1);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "TIMECHK t0={} t1={} timer={} -> A'={} L'={} ttemp'={},{} Q'={} Z'={} steps={} time={},{}",
            o(t0 as usize), o(t1 as usize), o(timer as usize), o(m.a as usize), o(m.l as usize),
            o(m.t0 as usize), o(m.t1 as usize), o(m.q as usize), o(m.z as usize), m.steps,
            o(time2 as usize), o(time1 as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TIMECHK A t0={t0:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "TIMECHK L t0={t0:o}");
        assert_eq!(o(c.read(0o1706) as usize), o(m.t0 as usize), "TIMECHK TTEMP t0={t0:o}");
        assert_eq!(o(c.read(0o1707) as usize), o(m.t1 as usize), "TIMECHK TTEMP+1 t0={t0:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "TIMECHK Q t0={t0:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "TIMECHK Z t0={t0:o}");
    }
}

#[test]
fn sleepie_diff() {
    // SLEEPIE @b37:0o3034 — TS LENGTHOT(0o1412 slot) / CCS TORQNDX(0o1440
    // slot) / TC EARTHR*(0o2447) / TC ENDOFJOB(0o5155).
    let words = [0o055412u16, 0o011440, 0o002447, 0o005155];
    let mut chk = win(0o37, 0o3034, &words);
    pin(&mut chk, 0o2447, 0o000006); // EARTHR* head
    pin(&mut chk, 0o5155, 0o035163); // ENDOFJOB head (exec)
    println!(
        "SLEEPIE SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    for (seed, tndx) in [
        (0o55555u16, 0o000001u16), // TS L clamp skips CCS -> EARTHR*
        (0o000010, 0o000001),      // CCS pos -> EARTHR*
        (0o000010, 0o000000),      // CCS zero -> ENDOFJOB
        (0o000010, 0o040001),      // CCS neg -> stop 0o3040
        (0o000010, 0o077777),      // CCS -0 -> stop 0o3041
        (0o25555, 0o000001),       // TS clamp (pos-overflow) -> EARTHR*
    ] {
        let mut c = win(0o37, 0o3034, &words);
        c.write(0o1412, 0o000000);
        c.write(0o1440, tndx);
        c.write(REG_A as usize, seed);
        let m = sleepie(seed, tndx);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "SLEEPIE seed={} tndx={} -> A'={} LENGTHTOT'={} Q'={} Z'={} steps={}",
            o(seed as usize), o(tndx as usize), o(m.a as usize), o(m.lengthot as usize),
            o(m.q as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SLEEPIE A seed={seed:o}");
        assert_eq!(o(c.read(0o1412) as usize), o(m.lengthot as usize), "SLEEPIE LENGTHOT");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "SLEEPIE Q seed={seed:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SLEEPIE Z seed={seed:o}");
    }
}

#[test]
fn reposrpt_diff() {
    // REPOSRPT @b25:0o2155 — CS REPOSBIT(0o4741 pool) / MASK RADMODES(0o110)
    // / TS RADMODES / MASK DESIGBIT(0o4742 pool) / CCS A / TCF BEGDES(0o2604)
    // / CS BIT2(0o4752 pool) / EXTEND / WAND CHAN12(0o3012) / TCF
    // TASKOVER(0o5261).
    let words = [
        0o044741u16, 0o070110, 0o054110, 0o074742, 0o010000, 0o012604, 0o044752, 0o000006,
        0o003012, 0o015261,
    ];
    let mut chk = win(0o25, 0o2155, &words);
    pin(&mut chk, 0o2604, 0o040110); // BEGDES head
    pin(&mut chk, 0o5261, 0o010332); // TASKOVER head (fixed bank)
    let reposbit = chk.read(0o4741);
    let desigbit = chk.read(0o4742);
    let bit2 = chk.read(0o4752);
    println!(
        "REPOSRPT SELFCHECK-OK words={} reposbit0o4741={} desigbit0o4742={} bit20o4752={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(reposbit as usize), o(desigbit as usize), o(bit2 as usize)
    );
    for rm in [0o000001u16, 0o000004u16, 0o077777u16] {
        let mut c = win(0o25, 0o2155, &words);
        c.write(0o110, rm);
        c.write_io(0o12, 0o077777);
        let m = reposrpt(rm, reposbit, desigbit, bit2, 0o077777);
        for _ in 0..m.steps {
            c.step();
        }
        let chan12 = c.read_io(0o12);
        println!(
            "REPOSRPT rm={} -> A'={} RADMODES'={} chan12'={} Q'={} Z'={} steps={}",
            o(rm as usize), o(m.a as usize), o(m.radmodes as usize), o(m.chan12 as usize),
            o(m.q as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "REPOSRPT A rm={rm:o}");
        assert_eq!(o(c.read(0o110) as usize), o(m.radmodes as usize), "REPOSRPT TS rm={rm:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "REPOSRPT Z rm={rm:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "REPOSRPT Q rm={rm:o}");
        assert_eq!(o(chan12 as usize), o(m.chan12 as usize), "REPOSRPT chan12 rm={rm:o}");
    }
}

#[test]
fn nomore_diff() {
    // NOMORE @b25:0o3206 — CA FLGWRD11(0o107) / MASK LRBYBIT(0o4735 pool) /
    // EXTEND / BZF BADRAD(0o3220) / CS FLAGWRD3(0o77) / MASK R04FLBIT(0o4743
    // pool) / EXTEND / BZF BADRAD / TC ALARM(0o5567) / OCT 521.
    let words = [
        0o030107u16, 0o074735, 0o000006, 0o013220, 0o040077, 0o074743, 0o000006, 0o013220,
        0o005567, 0o000521,
    ];
    let mut chk = win(0o25, 0o3206, &words);
    pin(&mut chk, 0o3220, 0o044753); // BADRAD head
    pin(&mut chk, 0o5567, 0o000004); // ALARM head (exec)
    let lrby = chk.read(0o4735);
    let r04 = chk.read(0o4743);
    println!(
        "NOMORE SELFCHECK-OK words={} lrby0o4735={} r040o4743={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(lrby as usize), o(r04 as usize)
    );
    // (FLGWRD11, FLAGWRD3) — legs picked relative to the live pool masks.
    for (f11, f3) in [
        (0o000000u16, 0o000000u16), // first BZF taken
        (0o077777, 0o077777),       // first not taken (lrby bits), second taken
        (0o077777, 0o000000),       // alarm fall-through
    ] {
        let mut c = win(0o25, 0o3206, &words);
        c.write(0o107, f11);
        c.write(0o77, f3);
        let m = nomore(f11, f3, lrby, r04);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "NOMORE f11={} f3={} -> A'={} Q'={} Z'={} steps={}",
            o(f11 as usize), o(f3 as usize), o(m.a as usize), o(m.q as usize),
            o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NOMORE A f11={f11:o} f3={f3:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "NOMORE Q f11={f11:o} f3={f3:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "NOMORE Z f11={f11:o} f3={f3:o}");
    }
}

#[test]
fn negxtrans_diff() {
    // -XTRANS @b17:0o2201 — AD FOUR(0o4751) / TS ROTINDEX(slot 0o1743) / AD
    // NEG3(0o7750) / TS SENSETYP(slot 0o1500) / CA DAPBOOLS(0o111) / MASK
    // ACC4OR2X(0o4741) / CCS A / TCF TRANS4(0o2352) / CA DAPBOOLS / MASK
    // AORBTRAN(0o4742) / CCS A / CA ONE(0o4753) / AD TWO(0o4752) + fall
    // into pinned head 0o2216.
    let words = [
        0o064751u16, 0o055743, 0o067750, 0o055500, 0o030111, 0o074741, 0o010000, 0o012352,
        0o030111, 0o074742, 0o010000, 0o034753, 0o064752,
    ];
    let mut chk = win(0o17, 0o2201, &words);
    pin(&mut chk, 0o2352, 0o034751); // TRANS4 head
    pin(&mut chk, 0o2216, 0o055742); // next section head (sibling TS ROTINDEX)
    let four = chk.read(0o4751);
    let neg3 = chk.read(0o7750);
    let acc4 = chk.read(0o4741);
    let aorb = chk.read(0o4742);
    let one = chk.read(0o4753);
    let two = chk.read(0o4752);
    println!(
        "-XTRANS SELFCHECK-OK words={} four={} neg3@0o7750={} acc4={} aorb={} one={} two={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(four as usize), o(neg3 as usize), o(acc4 as usize), o(aorb as usize),
        o(one as usize), o(two as usize)
    );
    for (seed, dapbools) in [
        (0o000001u16, 0o000001u16),
        (0o012345, 0o077777),
        (0o55555, 0o000001), // double clamp chain
        (0o000001, 0o000000),
        (0o000000, 0o077777),
    ] {
        let mut c = win(0o17, 0o2201, &words);
        c.write(0o1743, 0o000000); // ROTINDEX slot
        c.write(0o1500, 0o000000); // SENSETYP slot
        c.write(0o111, dapbools);
        c.write(REG_A as usize, seed);
        let m = negxtrans(seed, four, neg3, dapbools, acc4, aorb, one, two);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "-XTRANS seed={} dapbools={} -> A'={} ROT'={} SENSE'={} Z'={} steps={}",
            o(seed as usize), o(dapbools as usize), o(m.a as usize), o(m.rotindex as usize),
            o(m.sensetyp as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "-XTRANS A seed={seed:o}");
        assert_eq!(o(c.read(0o1743) as usize), o(m.rotindex as usize), "-XTRANS ROT");
        assert_eq!(o(c.read(0o1500) as usize), o(m.sensetyp as usize), "-XTRANS SENSE");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "-XTRANS Z seed={seed:o}");
    }
}

#[test]
fn r297_diff() {
    // R297 @b33:0o2552 — CA FLAGWRD3(0o77) / MASK NR29&RDR(0o5014 pool) /
    // CCS A / TCF R29NODES(0o2567) / CA RADMODES(0o110) / MASK OCT10002
    // (window cell 0o2250) / CCS A / TCF R29NODES / CA RADMODES / MASK
    // PRIO22(0o7713) / CCS A / TCF NOR29NOW(0o2573) / TCF R29(0o2045).
    let words = [
        0o030077u16, 0o075014, 0o010000, 0o012567, 0o030110, 0o072250, 0o010000, 0o012567,
        0o030110, 0o077713, 0o010000, 0o012573, 0o012045,
    ];
    let mut chk = win(0o33, 0o2552, &words);
    pin(&mut chk, 0o2567, 0o000004); // R29NODES head
    pin(&mut chk, 0o2573, 0o006042); // NOR29NOW head
    pin(&mut chk, 0o2045, 0o040110); // R29 head
    let nr29 = chk.read(0o5014);
    let oct10002 = chk.read(0o2250);
    let prio22 = chk.read(0o7713);
    println!(
        "R297 SELFCHECK-OK words={} nr29rdr0o5014={} oct10002@0o2250={} prio22@0o7713={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(nr29 as usize), o(oct10002 as usize), o(prio22 as usize)
    );
    // (FLAGWRD3, RADMODES) — PRIO22 is the live bank-33 window cell 0o7713.
    for (f3, rm) in [
        (0o077777u16, 0o000001u16),
        (0o000000, 0o000000),
        (0o000001, 0o040001),
        (0o077777, 0o040000),
        (0o000001, 0o041777),
        (0o000001, 0o073777),
        (0o000000, 0o000001),
    ] {
        let mut c = win(0o33, 0o2552, &words);
        c.write(0o77, f3);
        c.write(0o110, rm);
        let m = r297(f3, rm, nr29, oct10002, prio22);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "R297 f3={} rm={} -> A'={} Z'={} steps={}",
            o(f3 as usize), o(rm as usize), o(m.a as usize),
            o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "R297 A f3={f3:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "R297 Z f3={f3:o} rm={rm:o}");
    }
}

#[test]
fn notmuch_diff() {
    // NOTMUCH @b20:0o3436 — TS L / CA 1/.03(0o4733 pool) / TS 1/ACOSTT(0o127)
    // / TS 1/ACOSTT+1(0o130) / CCS FLATEMP(0o151) / TCF SKIPDB2(0o3462) / CA
    // .023R/S2(window cell 0o3771) / AD L / EXTEND / BZMF NOAOS(0o3457) +
    // fall into pinned head 0o3450.
    let words = [
        0o054001u16, 0o034733, 0o054127, 0o054130, 0o010151, 0o013462, 0o033771, 0o060001,
        0o000006, 0o063457,
    ];
    let mut chk = win(0o20, 0o3436, &words);
    pin(&mut chk, 0o3457, 0o031343); // NOAOS head
    pin(&mut chk, 0o3450, 0o030115); // next section head (fall landing)
    pin(&mut chk, 0o3462, 0o030162); // SKIPDB2 head
    let one_over_03 = chk.read(0o4733);
    let o023 = chk.read(0o3771);
    println!(
        "NOTMUCH SELFCHECK-OK words={} 1/.03@0o4733={} .023RS2@0o3771={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(one_over_03 as usize), o(o023 as usize)
    );
    for (seed, flatemp, lseed) in [
        (0o000010u16, 0o000001u16, 0o000001u16), // CCS pos -> SKIPDB2
        (0o000010, 0o000000, 0o000002),          // CCS zero -> CA/AD, BZMF by sum
        (0o000010, 0o040001, 0o077777),          // CCS neg -> AD L only
        (0o000010, 0o077777, 0o000001),          // CCS -0 -> EXTEND only, taken
        (0o55555, 0o000001, 0o000004),           // TS L clamp skips CA
        (0o000010, 0o000000, 0o000000),          // zero leg, BZMF fall
    ] {
        let mut c = win(0o20, 0o3436, &words);
        c.write(REG_L as usize, lseed);
        c.write(0o127, 0o000000);
        c.write(0o130, 0o000000);
        c.write(0o151, flatemp);
        c.write(REG_A as usize, seed);
        let m = notmuch(seed, flatemp, one_over_03, o023);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "NOTMUCH seed={} flat={} lseed={} -> A'={} L'={} ac0={} ac1={} Z'={} steps={}",
            o(seed as usize), o(flatemp as usize), o(lseed as usize), o(m.a as usize),
            o(m.l as usize), o(m.acostt as usize), o(m.acostt1 as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NOTMUCH A seed={seed:o}");
        assert_eq!(o(c.read(REG_L as usize) as usize), o(m.l as usize), "NOTMUCH L");
        assert_eq!(o(c.read(0o127) as usize), o(m.acostt as usize), "NOTMUCH ACOSTT");
        assert_eq!(o(c.read(0o130) as usize), o(m.acostt1 as usize), "NOTMUCH ACOSTT+1");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "NOTMUCH Z seed={seed:o}");
    }
}

#[test]
fn lrsck_diff() {
    // LRSCK @b25:0o3420 — EXTEND / DCA ITEMP3(pair 0o63,0o64) / DDOUBL /
    // DDOUBL / TCF DASAMPL(0o3345).
    let words = [0o000006u16, 0o030064, 0o020001, 0o020001, 0o013345];
    let mut chk = win(0o25, 0o3420, &words);
    pin(&mut chk, 0o3345, 0o020064); // DASAMPL head
    println!(
        "LRSCK SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    for (i0, i1) in [
        (0o000001u16, 0o000001u16),
        (0o012345, 0o077777),
        (0o077777, 0o040001),
        (0o000000, 0o000000),
    ] {
        let mut c = win(0o25, 0o3420, &words);
        c.write(0o63, i0);
        c.write(0o64, i1);
        let m = lrsck(i0, i1);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "LRSCK i0={} i1={} -> A'={} L'={} Z'={} steps={}",
            o(i0 as usize), o(i1 as usize), o(m.a as usize), o(m.l as usize),
            o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "LRSCK A i0={i0:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "LRSCK L i0={i0:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "LRSCK Z i0={i0:o}");
    }
}


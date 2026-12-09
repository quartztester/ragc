//! sw-35 real-logic tier batch 6: eight self-contained LUMINARY131 roots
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
fn setsense_diff() {
    // SETSENSE @b17:0o3330 — TS ROTSENSE(0o1737) / CAE E(0o1751) / EXT /
    // MP BIT5(0o4747 windowed LIVE) / CCS A / TCF RUFLAW2 / TCF SCALEE /
    // TCF RUFLAW1
    let words = [0o55737u16, 0o31751, 0o6, 0o74747, 0o10000, 0o13717, 0o13340, 0o13663];
    let mut chk = win(0o17, 0o3330, &words);
    println!("SETSENSE SELFCHECK-OK words={} pool0o4747={} land0o3717={} land0o3340={} land0o3663={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4747) as usize), o(chk.read(0o3717) as usize),
        o(chk.read(0o3340) as usize), o(chk.read(0o3663) as usize));
    for (a, e) in [
        (0o12345u16, 0o2000u16),   // MP product positive -> TCF RUFLAW2
        (0o2170, 0o2170),          // bigger product, still positive
        (0, 0),                    // A=0 -> CCS zero -> TCF SCALEE
        (0o40001, 0o12345),        // raw-A clamp (01 band): CAE skipped, A:=1
        (0o100000, 0o12345),       // raw-A clamp (10 band): A:=0xFFFE -> -0 -> CCS direct land 0o3340
        (0o40000, 0),              // clamp band, E=0
    ] {
        let mut c = win(0o17, 0o3330, &words);
        c.write(REG_A, a);
        c.write(0o1751, e);
        let bit5 = c.read(0o4747);
        let m = setsense(a, e, bit5);
        for _ in 0..m.steps {
            c.step();
        }
        println!("SETSENSE A={} E={} P0o4747={} -> ROTSENSE={} A'={} Z={} steps={}",
            o(a as usize), o(e as usize), o(bit5 as usize), o(m.rotstore as usize), o(m.a as usize), o(m.z as usize), m.steps);
        assert_eq!(o(c.read(0o1737) as usize), o(m.rotstore as usize), "SETSENSE ROTSENSE a={a}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SETSENSE A a={a}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SETSENSE Z a={a}");
        pin(&mut c, 0o3717, 0o3745); // RUFLAW2, NEVER executed
        pin(&mut c, 0o3340, 0o34737); // SCALEE entry (ported this batch)
        pin(&mut c, 0o3663, 0o43776); // RUFLAW1, NEVER executed
    }
}

#[test]
fn scalee_diff() {
    // SCALEE @b17:0o3340 — CAF BIT13(0o4737 win LIVE) / EXT / MP L /
    // TS E(0o1751) / CAE EDOT(0o1427) / EXT / MP BIT4(0o4750 win LIVE) /
    // EXT / BZF SCALEDOT(0o3352) / TCF RUFLAW3(0o3725)
    let words = [0o34737u16, 0o6, 0o70001, 0o55751, 0o31427, 0o6, 0o74750, 0o6, 0o13352, 0o13725];
    let mut chk = win(0o17, 0o3340, &words);
    println!("SCALEE SELFCHECK-OK words={} pool0o4737={} pool0o4750={} land0o3352={} land0o3725={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4737) as usize), o(chk.read(0o4750) as usize),
        o(chk.read(0o3352) as usize), o(chk.read(0o3725) as usize));
    for (l, edot) in [
        (0o1234u16, 0o2170u16),  // second MP nonzero -> TCF RUFLAW3
        (0, 0o2170),             // first MP zero product -> E store 0
        (0o77777, 0),            // EDOT=0 -> raw-A 0 -> BZF SCALEDOT taken
        (0o77777, 0o40001),      // negative product -> TCF
        (0o77777, 0o77777),      // -0 x nonzero -> raw A 0xFFFF -> BZF taken
        (0o50000, 0o1),
    ] {
        let mut c = win(0o17, 0o3340, &words);
        c.write(REG_L, l);
        c.write(0o1427, edot);
        let bit13 = c.read(0o4737);
        let bit4 = c.read(0o4750);
        let m = scalee(bit13, l, edot, bit4);
        for _ in 0..m.steps {
            c.step();
        }
        println!("SCALEE L={} EDOT={} P13={} P4={} -> E={} A'={} L'={} Z={} steps={}",
            o(l as usize), o(edot as usize), o(bit13 as usize), o(bit4 as usize),
            o(m.e_store as usize), o(m.a as usize), o(m.l as usize), o(m.z as usize), m.steps);
        assert_eq!(o(c.read(0o1751) as usize), o(m.e_store as usize), "SCALEE E l={l}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SCALEE A l={l}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "SCALEE L l={l}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SCALEE Z l={l}");
        pin(&mut c, 0o3352, 0o23427); // SCALEDOT LXCH, NEVER executed
        pin(&mut c, 0o3725, 0o3745); // RUFLAW3 CAF, NEVER executed
    }
}

#[test]
fn zone44_diff() {
    // ZONE4,4 @b17:0o3416 — INDEX ADRSDIF1(0o1745) / CAE 1/ACOAST(0o1572+) /
    // EXT / MP EDOTSQ(0o1736) / AD E(0o1751) / INDEX ADRSDIF1 / AD
    // COASTDB(0o1602+) / EXT / BZMF ZONE5(0o3461)
    let words = [0o51745u16, 0o31572, 0o6, 0o71736, 0o61751, 0o51745, 0o61602, 0o6, 0o63461];
    let mut chk = win(0o17, 0o3416, &words);
    println!("ZONE4,4 SELFCHECK-OK words={} land0o3425={} land0o3461={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3425) as usize), o(chk.read(0o3461) as usize));
    // (idx, acoast base, coastdb base, edotsq, e)
    for (idx, ac0, cd0, esq, e) in [
        (0u16, 0o2000u16, 0o1000u16, 0o2000u16, 0o200u16), // positive sum -> fall 0o3425
        (0, 0o1000, 0o40000, 0o2000, 0),                   // negative sum -> BZMF 0o3461
        (1, 0o2000, 0o1000, 0o2000, 0o200),                // fold picks the +1 cells
        (2, 0o4000, 0o7777, 0o1000, 0o2000),               // fold picks the +2 cells
        (0, 0, 0, 0o1234, 0),                              // MP zero product, zero sum -> BZMF
    ] {
        let mut c = win(0o17, 0o3416, &words);
        c.write(0o1745, idx);
        for (j, delta) in [0i32, 1, 2].iter().enumerate() {
            c.write(0o1572 + *delta as usize, (ac0 as i32 + delta) as u16);
            c.write(0o1602 + *delta as usize, (cd0 as i32 + delta) as u16);
            let _ = j;
        }
        c.write(0o1736, esq);
        c.write(0o1751, e);
        let mut acoast = [0u16; 3];
        let mut coastdb = [0u16; 3];
        for (j, delta) in [0i32, 1, 2].iter().enumerate() {
            acoast[j] = c.read(0o1572 + *delta as usize);
            coastdb[j] = c.read(0o1602 + *delta as usize);
        }
        let m = zone44(idx, acoast, esq, e, coastdb);
        for _ in 0..9 {
            c.step();
        }
        println!("ZONE4,4 idx={} ac0={} cd0={} esq={} e={} -> A'={} L'={} Z={}",
            o(idx as usize), o(ac0 as usize), o(cd0 as usize), o(esq as usize), o(e as usize),
            o(m.a as usize), o(m.l as usize), o(m.z as usize));
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ZONE4,4 A idx={idx}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "ZONE4,4 L idx={idx}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ZONE4,4 Z idx={idx}");
        pin(&mut c, 0o3427, 0o51505); // own+11 fall word (BZMF @0o3426), NEVER executed
        pin(&mut c, 0o3461, 0o54001); // ZONE5 TS A, NEVER executed
    }
}

#[test]
fn formula1_diff() {
    // FORMULA1 @b17:0o3536 — CS -.025AT4(0o1766) / AD TTOAXIS(0o1741) /
    // DXCH HH(0o1747 word, pair 0o1746/0o1747) / EXT / DV HH(0o1746) /
    // EXT / MP BIT14(0o4736 win LIVE) / TCF CHKMINTJ(0o3656 ported)
    let words = [0o43766u16, 0o61741, 0o53747, 0o6, 0o11746, 0o6, 0o74736, 0o13656];
    let mut chk = win(0o17, 0o3536, &words);
    println!("FORMULA1 SELFCHECK-OK words={} pool0o4736={} land0o3656={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4736) as usize), o(chk.read(0o3656) as usize));
    // (m025, ttoaxis, hh0, hh1, l)
    for (m025, tt, hh0, hh1, l) in [
        (0o2170u16, 0o200u16, 0o1234u16, 0o10u16, 0o77u16), // main divide arm
        (0, 0, 0o1234, 0, 0),       // zero dividend, nonzero divisor -> DV zero arm
        (0, 0o77777, 0o1234, 0o567, 0), // -0 dividend lower -> sign arm
        (0o2170, 0, 0o37776, 0, 0o5000), // equal-magnitude arm via wr15 sum
        (0o1, 0o100, 0o33333, 0o777, 0o40000), // negative dividend (oc band)
    ] {
        let mut c = win(0o17, 0o3536, &words);
        let m025 = c.read(0o3766); // ragc 11-bit CS field: live window word
        c.write(0o1741, tt);
        c.write(0o1746, hh0);
        c.write(0o1747, hh1);
        c.write(REG_L, l);
        let bit14 = c.read(0o4736);
        let m = formula1(m025, tt, hh0, hh1, l, bit14);
        for _ in 0..8 {
            c.step();
        }
        println!("FORMULA1 m025={} tt={} HH={}/{} L={} P14={} -> HH'={}/{} A'={} L'={} Z=0o3656/0x0EEE",
            o(m025 as usize), o(tt as usize), o(hh0 as usize), o(hh1 as usize), o(l as usize),
            o(bit14 as usize), o(m.hh as usize), o(m.hh1 as usize), o(m.a as usize), o(m.l as usize));
        assert_eq!(o(c.read(0o1746) as usize), o(m.hh as usize), "FORMULA1 HH m025={m025}");
        assert_eq!(o(c.read(0o1747) as usize), o(m.hh1 as usize), "FORMULA1 HH1 m025={m025}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "FORMULA1 A m025={m025}");
        assert_eq!(o(c.read(REG_L) as usize) , o(m.l as usize), "FORMULA1 L m025={m025}");
        assert_eq!(c.read(REG_Z), 0o3656, "FORMULA1 Z m025={m025}");
        pin(&mut c, 0o3656, 0o63775); // CHKMINTJ AD (ported sw-32), NEVER executed
    }
}

#[test]
fn turnoffr_diff() {
    // TURNOFFR @b16:0o2724 — TS NEGUR(0o1503) / TS RACCDOT(0o1512) /
    // CS RGIMBITS(0o5020 win LIVE) / EXT / WAND CHAN12 / CAF NEGMAX(0o4735
    // win LIVE) / TS RGIMTIMR(0o1633) / TCF CHKRTIMR+3(0o2675)
    let words = [0o55503u16, 0o55512, 0o45020, 0o6, 0o3012, 0o34735, 0o55633, 0o12675];
    let mut chk = win(0o16, 0o2724, &words);
    println!("TURNOFFR SELFCHECK-OK words={} win0o5020={} pool0o4735={} land0o2675={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o5020) as usize), o(chk.read(0o4735) as usize), o(chk.read(0o2675) as usize));
    for (a, rgimb, io12, racc) in [
        (0o12345u16, 0o40000u16, 0o1234u16, 0o1u16), // no clamp: both TS stores
        (0o40000, 0o2000, 0o7777, 0o5555),           // clamp -> second TS skipped
        (0o100000, 0o40000, 0, 0o2222),              // clamp 10 band, io12=0
        (0o177777, 0, 0o17, 0),                      // dead band, RGIMBITS=0
        (0, 0o60000, 0o40, 0o700),
    ] {
        let mut c = win(0o16, 0o2724, &words);
        c.write(REG_A, a);
        c.write(0o1512, racc);
        c.write_io(0o12, io12);
        let rgimb_word = c.read(0o5020);
        let negmax = c.read(0o4735);
        let m = turnoffr(a, rgimb_word, io12, negmax, racc);
        for _ in 0..m.steps {
            c.step();
        }
        println!("TURNOFFR A={} RGIMBITS={} IO12={} RACCseed={} NEGMAX={} -> NEGUR={} RACCDOT={} A'={} IO12'={} RGIMTIMR={} Z=0o2675/0x05AD steps={}",
            o(a as usize), o(rgimb_word as usize), o(io12 as usize), o(racc as usize),
            o(negmax as usize), o(m.negur as usize), o(m.raccdot as usize), o(m.a as usize),
            o(m.chan12 as usize), o(m.rgimtimr as usize), m.steps);
        assert_eq!(o(c.read(0o1503) as usize), o(m.negur as usize), "TURNOFFR NEGUR a={a}");
        assert_eq!(o(c.read(0o1512) as usize), o(m.raccdot as usize), "TURNOFFR RACCDOT a={a}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TURNOFFR A a={a}");
        assert_eq!(o(c.read_io(0o12) as usize), o(m.chan12 as usize), "TURNOFFR IO12 a={a}");
        assert_eq!(o(c.read(0o1633) as usize), o(m.rgimtimr as usize), "TURNOFFR RGIMTIMR a={a}");
        assert_eq!(c.read(REG_Z), 0o2675, "TURNOFFR Z a={a}");
        pin(&mut c, 0o2675, 0o6); // CHKRTIMR+3 EXTEND, NEVER executed
    }
}

#[test]
fn ruth_diff() {
    // RUTH @b16:0o3120 — CA RCSFLAGS(0o1262) / MASK PBIT(0o4742 win) / EXT /
    // BZF +2(0o3125) / TCF RATEDAMP(0o3220) / CA RCSFLAGS / MASK
    // QRBIT(0o4741 win) / EXT / BZF RATEDONE(0o3134) / TCF RATEDAMP
    let words = [0o31262u16, 0o74742, 0o6, 0o13125, 0o13220, 0o31262, 0o74741, 0o6, 0o13134, 0o13220];
    let mut chk = win(0o16, 0o3120, &words);
    println!("RUTH SELFCHECK-OK words={} win0o4742={} win0o4741={} land0o3125={} land0o3134={} land0o3220={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4742) as usize), o(chk.read(0o4741) as usize),
        o(chk.read(0o3125) as usize), o(chk.read(0o3134) as usize), o(chk.read(0o3220) as usize));
    let pbit = chk.read(0o4742);
    let qrbit = chk.read(0o4741);
    for rs in [0u16, pbit, qrbit, pbit | qrbit, 0o12345, qrbit | 0o40000] {
        let mut c = win(0o16, 0o3120, &words);
        c.write(0o1262, rs);
        let m = ruth(rs, pbit, qrbit);
        for _ in 0..m.steps {
            c.step();
        }
        println!("RUTH RCS={} PBIT={} QRBIT={} -> A'={} Z={} steps={}",
            o(rs as usize), o(pbit as usize), o(qrbit as usize), o(m.a as usize), o(m.z as usize), m.steps);
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "RUTH A rs={rs}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "RUTH Z rs={rs}");
        pin(&mut c, 0o3125, 0o31262); // own+2 CA RCSFLAGS, NEVER fetched
        pin(&mut c, 0o3134, 0o44740); // RATEDONE CS, NEVER executed
        pin(&mut c, 0o3220, 0o34755); // RATEDAMP CAF, NEVER executed
    }
}

#[test]
fn tsnextp_diff() {
    // TSNEXTP @b16:0o3014 — TS NEXTP(0o1472) / CA BIT13(0o4737 win) / EXT /
    // RAND CHAN31 / EXT / BZF MANMODE(0o3027) / CA DAPBOOLS(0o1111) / MASK
    // XOVINHIB(0o4743 win) / CCS A / TCF PURGENCY(0o3467) / TCF
    // DETENTCK(0o3071)
    let words = [0o55472u16, 0o34737, 0o6, 0o2031, 0o6, 0o13027, 0o30111, 0o74743, 0o10000, 0o13467, 0o13071];
    let mut chk = win(0o16, 0o3014, &words);
    println!("TSNEXTP SELFCHECK-OK words={} win0o4737={} win0o4743={} land0o3027={} land0o3467={} land0o3071={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4737) as usize), o(chk.read(0o4743) as usize),
        o(chk.read(0o3027) as usize), o(chk.read(0o3467) as usize), o(chk.read(0o3071) as usize));
    let bit13 = chk.read(0o4737);
    let xov = chk.read(0o4743);
    // ragc `AgcIoSpace::read` HARDWIRES channel 31 to 0o77777 (all DAP-alarm
    // inputs "set"), so the RAND never zeroes A and the MANMODE landing
    // (0o3027) is unreachable in ragc — documented dead arm.
    for (a, dap) in [
        (0o12345u16, 0o12345u16), // nonzero, CCS band by MASK
        (0, 0),                   // MASK result zero -> CCS zero -> DETENTCK
        (0o40000, 0),             // clamp skips the CAF (A := 1)
        (0o100000, xov),          // clamp 10 band (A := -2 -> RAND 0xFFFE nonzero)
        (0o177777, xov),          // dead band, nonzero MASK -> CCS positive -> PURGENCY
    ] {
        let mut c = win(0o16, 0o3014, &words);
        c.write(REG_A, a);
        c.write(0o111, dap); // ragc CA 11-bit field: DAPBOOLS = cell 0o111
        let dapv = c.read(0o111);
        let io31 = c.read_io(0o31);
        assert_eq!(io31, 0o77777, "ragc CHAN31 read hardwired 0o77777");
        let m = tsnextp(a, bit13, io31, dapv, xov);
        for _ in 0..m.steps {
            c.step();
        }
        println!("TSNEXTP A={} DAP={} BIT13={} XOV={} -> NEXTP={} A'={} Z={} steps={}",
            o(a as usize), o(dapv as usize), o(bit13 as usize), o(xov as usize),
            o(m.nextp as usize), o(m.a as usize), o(m.z as usize), m.steps);
        assert_eq!(o(c.read(0o1472) as usize), o(m.nextp as usize), "TSNEXTP NEXTP a={a}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TSNEXTP A a={a}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "TSNEXTP Z a={a}");
        pin(&mut c, 0o3027, 0o34735); // MANMODE CAF, NEVER executed
        pin(&mut c, 0o3467, 0o3452); // PURGENCY TC, NEVER executed
        pin(&mut c, 0o3071, 0o6); // DETENTCK EXTEND, NEVER executed
    }
}

#[test]
fn zatteror_diff() {
    // ZATTEROR @b20:0o2154 — CAF EBANK6(0o5015 win) / XCH EBANK(0o6003 ->
    // cell 3) / TS L / CAE CDUX(0o32 SPECIAL reg) / TS CDUXD(0o1634) / CAE
    // CDUY / TS CDUYD / CAE CDUZ / TS CDUZD / TCF STOPRATE+3(0o2171)
    let words = [0o35015u16, 0o56003, 0o54001, 0o30032, 0o55634, 0o30033, 0o55635, 0o30034, 0o55636, 0o12171];
    let mut chk = win(0o20, 0o2154, &words);
    println!("ZATTEROR SELFCHECK-OK words={} win0o5015={} special0o32={} land0o2171={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o5015) as usize), o(chk.read(0o32) as usize), o(chk.read(0o2171) as usize));
    for eb_seed in [0u16, 0o3000, 0o5000, 0o700, 0o1200] {
        let mut c = win(0o20, 0o2154, &words);
        c.write(0o3, eb_seed);
        let ebank6 = c.read(0o5015);
        let (cdux, cduy, cduz) = (c.read(0o32), c.read(0o33), c.read(0o34));
        let m = zatteror(ebank6, eb_seed, cdux, cduy, cduz);
        for _ in 0..10 {
            c.step();
        }
        println!("ZATTEROR EBseed={} E6win={} -> EB'={} L={} CDU{}{}{} -> CDUXD/Y/Z={}/{}/{} A'={} Z=0o2171/0x0279",
            o(eb_seed as usize), o(ebank6 as usize), o(m.ebank as usize), o(m.l as usize),
            o(cdux as usize), o(cduy as usize), o(cduz as usize),
            o(m.cduxd as usize), o(m.cduyd as usize), o(m.cduzd as usize), o(m.a as usize));
        assert_eq!(o(c.read(0o3) as usize), o((m.ebank << 8) as usize), "ZATTEROR EB eb={eb_seed}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "ZATTEROR L eb={eb_seed}");
        // CDUX/Y/Z are ragc SPECIAL peripheral cells (0o32..=0o34): reads
        // return the CDU reg (0 after reset), writes are ignored — the CAE
        // legs are constant-zero through ragc's read-only reg.
        assert_eq!(c.read(0o32), 0, "ZATTEROR ragc special CDU read");
        assert_eq!(o(c.read(0o1634) as usize), o(m.cduxd as usize), "ZATTEROR CDUXD eb={eb_seed}");
        assert_eq!(o(c.read(0o1635) as usize), o(m.cduyd as usize), "ZATTEROR CDUYD eb={eb_seed}");
        assert_eq!(o(c.read(0o1636) as usize), o(m.cduzd as usize), "ZATTEROR CDUZD eb={eb_seed}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ZATTEROR A eb={eb_seed}");
        assert_eq!(c.read(REG_Z), 0o2171, "ZATTEROR Z eb={eb_seed}");
        pin(&mut c, 0o2171, 0o34755); // STOPRATE+3 CAF ZERO, NEVER executed
    }
}

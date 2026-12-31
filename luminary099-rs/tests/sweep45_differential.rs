//! sw-43 real-logic tier batch 14: seven self-contained LUMINARY131 roots
//! (SKIPSIM b5, VOPENED b6, DSPOUTSB b6, 1/ACCONT b20, OK2DELAY b0,
//! TORQUE b37, DISPRATE b20), stepped step-by-step against the ragc engine,
//! differential vs the `agc-sw-support` ports. Landing words pinned (NEVER
//! executed). Every literal prints hex next to octal.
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

/// Fresh CPU, FBANK window on `bank`, words SELFCHECK-pinned at `entry`.
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, bank << 10);
    c.write(0o3, 1 << 8); // EB=1: window seeds off the Erasable[0] planes
                          // (fix5 stock aliasing at EB=0).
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
fn skipsim_diff() {
    // SKIPSIM @b5:0o2456 — CA DSPTAB+11D / MASK BITS4&6(0o4771) / AD
    // BIT15(0o4735) / TS DSPTAB+11D / CA ZERO / 5x TS / CS PRIO12(0o4644) /
    // TS DSRUPTSW. BIT15 pool 0o40000 arms the TS clamp always (ragc
    // bit14-sign): CA ZERO skipped, clamped +1 feeds all five TS stores.
    let words = [
        0o031035u16, 0o074771, 0o064735, 0o055035, 0o034755, 0o055365, 0o054375, 0o054376,
        0o054377, 0o054320, 0o044644, 0o055310,
    ];
    let mut chk = win(0o5, 0o2456, &words);
    pin(&mut chk, 0o2472, 0o034736); // DOFSTART head (landing, never executed)
    println!(
        "SKIPSIM SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    for seed in [0o77777u16, 0o000000, 0o013577] {
        let mut c = win(0o5, 0o2456, &words);
        c.write(0o1035, seed); // DSPTAB+11D
        c.write(0o1365, 0o12345); // ERCOUNT poison (also FAILREG x3, REDOCTR)
        let dsptab = c.read(0o1035);
        let m = skipsim(dsptab, c.read(0o4771), c.read(0o4735), c.read(0o4755), c.read(0o4644));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "SKIPSIM seed={} -> A'={} Z'={} steps={} dsptab'={} fails'={} dsruptsw'={}",
            o(seed as usize),
            o(m.a as usize),
            o(m.z as usize),
            m.steps,
            o(m.dsptab_st as usize),
            o(m.fails_st as usize),
            o(m.dsruptsw_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SKIPSIM Z seed={seed:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SKIPSIM A seed={seed:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "SKIPSIM Q seed={seed:o}");
        assert_eq!(o(c.read(0o1035) as usize), o(m.dsptab_st as usize), "SKIPSIM DSPTAB seed={seed:o}");
        for cell in [0o1365usize, 0o375, 0o376, 0o377, 0o320] {
            assert_eq!(o(c.read(cell) as usize), o(m.fails_st as usize), "SKIPSIM fails cell={cell:o} seed={seed:o}");
        }
        assert_eq!(o(c.read(0o1310) as usize), o(m.dsruptsw_st as usize), "SKIPSIM DSRUPTSW seed={seed:o}");
    }
}

#[test]
fn vopened_diff() {
    // VOPENED @b6:0o3231 — INDEX L / CS 5FAILTAB(+L) / MASK CH5MASK(0o1257)
    // / TS CH5MASK / INDEX L / CS 6FAILTAB(+L) / MASK CH6MASK(0o1260) /
    // TS CH6MASK / CS Q / MASK PVALVEST(0o1273) / TS PVALVEST.
    let words = [
        0o050001u16, 0o043250, 0o071257, 0o055257, 0o050001, 0o043260, 0o071260, 0o055260,
        0o040002, 0o071273, 0o055273,
    ];
    let mut chk = win(0o6, 0o3231, &words);
    pin(&mut chk, 0o3244, 0o037720); // 1/ACCFIX head (landing, never executed)
    println!(
        "VOPENED SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    // (L raw, Q raw)
    for (lraw, qraw) in [(0o00002u16, 0o011000u16), (0o00000, 0o77777), (0o00004, 0o00000)] {
        let mut c = win(0o6, 0o3231, &words);
        c.write(REG_L, lraw);
        c.write(REG_Q, qraw);
        c.write(0o1257, 0o077777); // CH5MASK poison
        c.write(0o1260, 0o040404); // CH6MASK poison
        c.write(0o1273, 0o012000); // PVALVEST poison
        let k5 = (idx_fold(0o043250, c.read(REG_L)) & 0o7777) as usize;
        let k6 = (idx_fold(0o043260, c.read(REG_L)) & 0o7777) as usize;
        let m = vopened(c.read(k5), c.read(k6), c.read(0o1257), c.read(0o1260), c.read(REG_Q), c.read(0o1273));
        for _ in 0..11 {
            c.step();
        }
        println!(
            "VOPENED L={} Q={} k5={} k6={} -> A'={} Z'={} ch5'={} ch6'={} pv'={}",
            o(lraw as usize),
            o(qraw as usize),
            o(k5),
            o(k6),
            o(m.a as usize),
            o(m.z as usize),
            o(m.ch5_st as usize),
            o(m.ch6_st as usize),
            o(m.pv_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "VOPENED Z L={lraw:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "VOPENED A L={lraw:o} Q={qraw:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(qraw as usize), "VOPENED Q L={lraw:o}");
        assert_eq!(o(c.read(0o1257) as usize), o(m.ch5_st as usize), "VOPENED CH5MASK L={lraw:o}");
        assert_eq!(o(c.read(0o1260) as usize), o(m.ch6_st as usize), "VOPENED CH6MASK L={lraw:o}");
        assert_eq!(o(c.read(0o1273) as usize), o(m.pv_st as usize), "VOPENED PVALVEST Q={qraw:o}");
    }
}

#[test]
fn dspoutsb_diff() {
    // DSPOUTSB @b6:0o2024 — TS NOUT(0o1015) / CS ZERO / TS DSRUPTEM(0o0073)
    // / XCH DSPCNT(0o0775) / AD NEG0(0o4754) / TS DSPCNT.
    let words = [0o055015u16, 0o044755, 0o054073, 0o056775, 0o064754, 0o054775];
    let mut chk = win(0o6, 0o2024, &words);
    pin(&mut chk, 0o2032, 0o050775); // DSPSCAN head (landing, never executed)
    println!(
        "DSPOUTSB SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    // (entry A, DSPCNT seed)
    for (ain, cnt) in [(0o010000u16, 0o000010u16), (0o77777, 0o77777), (0o000001, 0o000001)] {
        let mut c = win(0o6, 0o2024, &words);
        c.write(REG_A, ain);
        c.write(0o775, cnt);
        let m = dspoutsb(c.read(REG_A), c.read(0o4755), c.read(0o775), c.read(0o4754));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DSPOUTSB A={} DSPCNT={} -> A'={} Z'={} nout'={} dsrup'={} cnt'={}",
            o(ain as usize),
            o(cnt as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.nout_st as usize),
            o(m.dsrup_st as usize),
            o(m.dspcnt_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DSPOUTSB Z ain={ain:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DSPOUTSB A ain={ain:o} cnt={cnt:o}");
        assert_eq!(o(c.read(0o1015) as usize), o(m.nout_st as usize), "DSPOUTSB NOUT ain={ain:o}");
        assert_eq!(o(c.read(0o73) as usize), o(m.dsrup_st as usize), "DSPOUTSB DSRUPTEM");
        assert_eq!(o(c.read(0o775) as usize), o(m.dspcnt_st as usize), "DSPOUTSB DSPCNT cnt={cnt:o}");
    }
}

#[test]
fn onepccont_diff() {
    // 1/ACCONT @b20:0o3235 — CA DB(0o1343) / EXTEND / MP BIT13(0o4737) /
    // TS L / AD A / TS DBVAL3(0o0115) / CS DBVAL1(=0o1343 alias) / AD L /
    // TS DBVAL2(0o0114).
    let words = [
        0o031343u16, 0o000006, 0o074737, 0o054001, 0o060000, 0o054115, 0o041343, 0o060001,
        0o054114,
    ];
    let mut chk = win(0o20, 0o3235, &words);
    pin(&mut chk, 0o3246, 0o000004); // GETAOSUV (INHINT) landing, never executed
    println!(
        "1/ACCONT SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    for db in [0o10000u16, 0o77777, 0o000000, 0o000003] {
        let mut c = win(0o20, 0o3235, &words);
        c.write(0o1343, db);
        c.write(REG_L, 0o12345); // dead seed: MP overwrites L
        let dbv = c.read(0o1343);
        let b13 = c.read(0o4737);
        let m = onepccont(dbv, b13);
        for _ in 0..9 {
            c.step();
        }
        println!(
            "1/ACCONT DB={} BIT13={} -> A'={} L'={} Z'={} v3'={} v2'={}",
            o(dbv as usize),
            o(b13 as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.z as usize),
            o(m.dbval3_st as usize),
            o(m.dbval2_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "1/ACCONT Z db={db:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "1/ACCONT A db={db:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "1/ACCONT L db={db:o}");
        assert_eq!(o(c.read(0o115) as usize), o(m.dbval3_st as usize), "1/ACCONT DBVAL3 db={db:o}");
        assert_eq!(o(c.read(0o114) as usize), o(m.dbval2_st as usize), "1/ACCONT DBVAL2 db={db:o}");
    }
}

#[test]
fn ok2delay_diff() {
    // OK2DELAY @b0:0o3753 — CA TCSLEEP(0o3773) / TS WAITEXIT(0o0061) /
    // CA FBANK(4) / AD RUPTREG1(0o0070) / TS L / CAF WAKECAD(0o3774) /
    // TCF DLY2-1(0o5211, DLY2 ported).
    let words = [0o033773u16, 0o054061, 0o030004, 0o060070, 0o054001, 0o033774, 0o015211];
    let mut chk = win(0o0, 0o3753, &words);
    pin(&mut chk, 0o5211, 0o054063); // DLY2-1 head (engine word, landing, never executed)
    println!(
        "OK2DELAY SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    for r1 in [0o000000u16, 0o000004, 0o00010] {
        let mut c = win(0o0, 0o3753, &words);
        c.write(0o70, r1);
        c.write(0o61, 0o12345); // WAITEXIT poison
        let m = ok2delay(c.read(0o3773), c.read(4), c.read(0o70), c.read(0o3774));
        for _ in 0..7 {
            c.step();
        }
        println!(
            "OK2DELAY RUPTREG1={} FB={} -> A'={} L'={} Z'={} waitexit'={}",
            o(r1 as usize),
            o(c.read(4) as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.z as usize),
            o(m.waitexit_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "OK2DELAY Z r1={r1:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "OK2DELAY A r1={r1:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "OK2DELAY L r1={r1:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "OK2DELAY Q");
        assert_eq!(o(c.read(0o61) as usize), o(m.waitexit_st as usize), "OK2DELAY WAITEXIT");
    }
}

#[test]
fn torque_diff() {
    // TORQUE @b37:0o2117 — CA ZERO / TS DSPTEM2(0o1047) / CA DRIFTI(0o1504)
    // / TS DSPTEM2+1(0o1050) / INDEX POSITON(0o1416) / TS 0o5420(+idx,
    // 11-bit) / TC SHOW(0o2457 parks Q=0o2126).
    let words = [0o034755u16, 0o055047, 0o031504, 0o055050, 0o051416, 0o055420, 0o002457];
    let mut chk = win(0o37, 0o2117, &words);
    pin(&mut chk, 0o2457, 0o000006); // SHOW head EXTEND (landing, never executed)
    println!(
        "TORQUE SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    for (pos, dr) in [(0o000000u16, 0o012345u16), (0o000003, 0o000001), (0o77777, 0o000002)] {
        let mut c = win(0o37, 0o2117, &words);
        c.write(0o1416, pos);
        c.write(0o1504, dr);
        c.write(0o1420, 0o12345); // SOUTHDR-1 poison (fold base)
        let m = torque(c.read(0o4755), c.read(0o1504), c.read(0o1416));
        for _ in 0..7 {
            c.step();
        }
        println!(
            "TORQUE POSITON={} DRIFTI={} -> A'={} Z'={} Q'={} cell'={} st'={}",
            o(pos as usize),
            o(dr as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.q as usize),
            o(m.store_cell as usize),
            o(m.store_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "TORQUE Z pos={pos:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TORQUE A pos={pos:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "TORQUE Q park pos={pos:o}");
        assert_eq!(o(c.read(m.store_cell as usize) as usize), o(m.store_st as usize), "TORQUE fold store pos={pos:o}");
    }
}

#[test]
fn disprate_diff() {
    // DISPRATE @b20:0o2257 — CS OMEGAQ(0o1422) / TS AK+1(0o1761) /
    // CS OMEGAR(0o1423) / TS AK+2(0o1762) / CS OMEGAP(0o1421) /
    // XCH AK(0o1760) / TCF RETNMORE(0o2456).
    let words = [0o041422u16, 0o055761, 0o041423, 0o055762, 0o041421, 0o057760, 0o012456];
    let mut chk = win(0o20, 0o2257, &words);
    pin(&mut chk, 0o2456, 0o000006); // RETNMORE head EXTEND (landing, never executed)
    println!(
        "DISPRATE SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    for ak in [0o000027u16, 0o77777, 0o000000] {
        let mut c = win(0o20, 0o2257, &words);
        c.write(0o1760, ak);
        let m = disprate(c.read(0o1421), c.read(0o1422), c.read(0o1423), c.read(0o1760));
        for _ in 0..7 {
            c.step();
        }
        println!(
            "DISPRATE AK={} -> A'={} Z'={} ak'={} ak1'={} ak2'={}",
            o(ak as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.ak_st as usize),
            o(m.ak1_st as usize),
            o(m.ak2_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DISPRATE Z ak={ak:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DISPRATE A ak={ak:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "DISPRATE Q (TCF no park)");
        assert_eq!(o(c.read(0o1760) as usize), o(m.ak_st as usize), "DISPRATE AK ak={ak:o}");
        assert_eq!(o(c.read(0o1761) as usize), o(m.ak1_st as usize), "DISPRATE AK+1");
        assert_eq!(o(c.read(0o1762) as usize), o(m.ak2_st as usize), "DISPRATE AK+2");
    }
}

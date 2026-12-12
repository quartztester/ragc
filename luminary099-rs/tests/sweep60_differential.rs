//! sw-60 real-logic tier batch 29: six self-contained LUMINARY131 roots
//! (PRIOCH2 b1, END29DOD b32, CONTDES2 b26, SOMEERRR b37, NVSUBCOM b2
//! fixed, DVOVSUB b20), stepped step-by-step against the ragc engine,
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

#[allow(dead_code)]
fn pin(c: &mut AgcCpu<'static>, cell: usize, want: u16) {
    assert_eq!(c.read(cell), want, "PIN {} want {}", o(cell), o(want as usize));
}

fn pinprint(c: &mut AgcCpu<'static>, cell: usize, note: &str) {
    println!("PIN {} = {} ({}, NEVER run)", o(cell), o(c.read(cell) as usize), note);
}

fn say(name: &str, words: &[u16]) {
    println!(
        "{name} SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
}

#[test]
fn prioch2_diff() {
    // PRIOCH2 @b1:0o3073 — TS 0o164 / CAF ZERO / TS BUF / CAF 0o5004 /
    // MASK PRIORITY(0o167) / AD NEWPRIO(0o63) / TS PRIORITY / COM / TCF
    // 0o3010. 9 steps, Q never parked (TCF). COM executes as ^A.
    let words = [
        0o054164u16, 0o034755, 0o054130, 0o035004, 0o070167, 0o060063, 0o054167,
        0o040000, 0o013010,
    ];
    let mut chk = win(0o1, 0o3073, &words);
    pinprint(&mut chk, 0o3010, "PRIOCH2 TCF land");
    say("PRIOCH2", &words);
    let low9 = {
        let mut c = win(0o1, 0o3073, &words);
        c.read(0o5004)
    };
    for (a_seed, prio, newprio) in [
        (0o000020u16, 0o000041u16, 0o000000u16),
        (0o177777, 0o77777, 0o000010),
        (0o000001, 0o020010, 0o77777),
    ] {
        let mut c = win(0o1, 0o3073, &words);
        c.write(REG_A as usize, a_seed);
        c.write(0o167, prio);
        c.write(0o63, newprio);
        let m = prioch2(c.read(REG_A as usize), low9, c.read(0o167), c.read(0o63));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "PRIOCH2 a={} prio={} np={} A'={} Z'={} Q'={} c164'={} c130'={} c167'={}",
            o(a_seed as usize),
            o(prio as usize),
            o(newprio as usize),
            o(c.read(REG_A) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize),
            o(c.read(0o164) as usize),
            o(c.read(0o130) as usize),
            o(c.read(0o167) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "PRIOCH2 A a={a_seed:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "PRIOCH2 Z a={a_seed:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "PRIOCH2 Q a={a_seed:o}");
        assert_eq!(o(c.read(0o164) as usize), o(m.st164 as usize), "PRIOCH2 164 a={a_seed:o}");
        assert_eq!(o(c.read(0o130) as usize), o(m.st130 as usize), "PRIOCH2 BUF a={a_seed:o}");
        assert_eq!(o(c.read(0o167) as usize), o(m.st167 as usize), "PRIOCH2 PRIO a={a_seed:o}");
    }
}

#[test]
fn end29dod_diff() {
    // END29DOD @b32:0o2772 — CS 0o740 / MASK 0o76 / TS 0o76 / TCF 0o5155.
    // 4 steps, Q untouched, TS clamp unarmable (se-shaped MASK).
    let words = [0o044740u16, 0o070076, 0o054076, 0o015155];
    let mut chk = win(0o32, 0o2772, &words);
    pinprint(&mut chk, 0o5155, "ENDOFJOB head");
    say("END29DOD", &words);
    // LOSCMBIT pool cell 0o4740 is ROM-backed (harness writes invisible —
    // seed DEAD): live-read only.
    for w76 in [0o000000u16, 0o40010, 0o77777] {
        let mut c = win(0o32, 0o2772, &words);
        let w740 = c.read(0o4740);
        c.write(0o76, w76);
        let m = end29dod(c.read(0o4740), c.read(0o76));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "END29DOD w740={} w76={} A'={} c76'={} Z'={} Q'={}",
            o(w740 as usize),
            o(w76 as usize),
            o(c.read(REG_A) as usize),
            o(c.read(0o76) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "END29DOD A w={w76:o}");
        assert_eq!(o(c.read(0o76) as usize), o(m.st76 as usize), "END29DOD 76 w={w76:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "END29DOD Z w={w76:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "END29DOD Q w={w76:o}");
    }
}

#[test]
fn contdes2_diff() {
    // CONTDES2 @b26:0o3576 — CS CDESBIT(0o735 pool) / MASK RADMODES / AD
    // CDESBIT / TS RADMODES / TC 0o6042. TC parks Q 0o3603, Z raw 0o6042.
    let words = [0o044735u16, 0o070110, 0o064735, 0o054110, 0o006042];
    let mut chk = win(0o26, 0o3576, &words);
    pinprint(&mut chk, 0o6042, "CONTDES2 TC land");
    say("CONTDES2", &words);
    let cdesbit = {
        let mut c = win(0o26, 0o3576, &words);
        c.read(0o4735)
    };
    for rm in [0o000000u16, 0o77777, 0o40010] {
        let mut c = win(0o26, 0o3576, &words);
        c.write(0o110, rm);
        let m = contdes2(cdesbit, c.read(0o110));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "CONTDES2 rm={} A'={} RAD'={} Z'={} Q'={}",
            o(rm as usize),
            o(c.read(REG_A) as usize),
            o(c.read(0o110) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CONTDES2 A rm={rm:o}");
        assert_eq!(o(c.read(0o110) as usize), o(m.st110 as usize), "CONTDES2 RAD rm={rm:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "CONTDES2 Z rm={rm:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "CONTDES2 Q rm={rm:o}");
    }
}

#[test]
fn someerrr_diff() {
    // SOMEERRR @b37:0o3040 — CA 0o5014 / TS EBANK / CAF ONE / TS 0o5576
    // (ROM-region store, dropped) / TC ALARM(0o5567). TC parks Q 0o3045.
    let words = [0o035014u16, 0o054003, 0o034753, 0o055576, 0o005567];
    let mut chk = win(0o37, 0o3040, &words);
    pinprint(&mut chk, 0o5567, "ALARM head");
    say("SOMEERRR", &words);
    let rom5014 = {
        let mut c = win(0o37, 0o3040, &words);
        c.read(0o5014)
    };
    let one4753 = {
        let mut c = win(0o37, 0o3040, &words);
        c.read(0o4753)
    };
    assert_eq!(o(rom5014 as usize), o(0o002400), "SOMEERRR ROM5014");
    let mut c = win(0o37, 0o3040, &words);
    let m = someerrr(rom5014, one4753);
    for _ in 0..m.steps {
        c.step();
    }
    println!(
        "SOMEERRR A'={} EB'={} Z'={} Q'={}",
        o(c.read(REG_A) as usize),
        o(c.read(0o3) as usize),
        o(c.read(REG_Z) as usize),
        o(c.read(REG_Q) as usize)
    );
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SOMEERRR A");
    assert_eq!(o(c.read(0o3) as usize), o(m.eb_st as usize), "SOMEERRR EB");
    assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SOMEERRR Z");
    assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "SOMEERRR Q");
}

#[test]
fn nvsubcom_diff() {
    // NVSUBCOM @b2:0o4170 fixed — CAF PINSUPBT / XCH BBANK / EXT WOR ch7 /
    // TS 0o5037 (dropped) / CAF / EXT WOR ch7 / TC 0o2000 (class-0 park:
    // Q 0o4201, Z raw 0o2000). SUPERBNK channel re-encode opaque: engine
    // state asserted verbatim, not modeled.
    let words = [
        0o034201u16, 0o056006, 0o000006, 0o004007, 0o055037, 0o034201, 0o000006,
        0o001007, 0o002000,
    ];
    let mut chk = win(0o2, 0o4170, &words);
    pinprint(&mut chk, 0o2000, "NVSUBCOM TC land");
    say("NVSUBCOM", &words);
    for io7 in [0o040000u16, 0o000001] {
        let mut c = win(0o2, 0o4170, &words);
        c.write_io(0o7, io7);
        let pinsupbt = c.read(0o4201);
        let bb0 = c.read(0o6);
        let m = nvsubcom(pinsupbt, bb0, c.read_io(0o7));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "NVSUBCOM io7={} A'={} BB'={} EB'={} Z'={} Q'={} IO7'={}",
            o(io7 as usize),
            o(c.read(REG_A) as usize),
            o(c.read(0o6) as usize),
            o(c.read(0o3) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize),
            o(c.read_io(0o7) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NVSUBCOM A io={io7:o}");
        assert_eq!(o(c.read(0o6) as usize), o(m.bb_st as usize), "NVSUBCOM BB io={io7:o}");
        assert_eq!(o(c.read(0o3) as usize), o(m.eb_st as usize), "NVSUBCOM EB io={io7:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "NVSUBCOM Z io={io7:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "NVSUBCOM Q io={io7:o}");
        // sw-111 re-pin: stock wipes InputChannel[7] from the latch at
        // every retire boundary (agc_engine.c:3482
        // `InputChannel[7] = OutputChannel7 &= 0160`) and nothing ever
        // writes OutputChannel7 but the reset strap — the ch7 seed above
        // is dead; the read-back is 0.
        assert_eq!(o(c.read_io(0o7) as usize), o(0o000000), "NVSUBCOM IO7 latch read-back");
    }
}

#[test]
fn dvoovsub_diff() {
    // DVOVSUB @b20:0o3002 — TS/TS / INDEX Q / CA / INCR Q / INDEX A / CA /
    // EXT BZF MAXPLUS(0o3041 pinned) / TS SCRATCHZ / CCS A / AD ONE / TCF
    // 0o3020 (ZEROPLUS head word, pinned). Second INDEX-A fold rides the
    // d1 value: fold cell = (0o30000 + rd15(d1)) & 0o7777.
    let words = [
        0o054161u16, 0o054160, 0o050002, 0o030000, 0o024002, 0o050000, 0o030000,
        0o000006, 0o013041, 0o054162, 0o010000, 0o064753, 0o013020,
    ];
    let mut chk = win(0o20, 0o3002, &words);
    pinprint(&mut chk, 0o3020, "ZEROPLUS head");
    pinprint(&mut chk, 0o3041, "MAXPLUS head");
    pinprint(&mut chk, 0o3017, "post-CCS-skip land");
    say("DVOVSUB", &words);
    let one4753 = {
        let mut c = win(0o20, 0o3002, &words);
        c.read(0o4753)
    };
    let qs = 0o001700u16;
    let d1cell = 0o001700usize;
    for d2 in [0o000444u16, 0o77776, 0o000000, 0o177777] {
        let mut c = win(0o20, 0o3002, &words);
        c.write(0o161, 0o177777); // decoy (TS stores first)
        c.write(0o160, 0o177776);
        c.write(0o162, 0o177775);
        c.write(REG_A as usize, 0o000020);
        c.write(REG_Q as usize, qs);
        c.write(d1cell, 0o000246);
        let a_after = {
            // second fold rides rd15(div1): cell = (0o30000 + 0o246) & 0o7777
            let k = (0o30000 + 0o000246usize) & 0o7777;
            c.write(k, d2);
            k
        };
        let m = dvoovsub(
            c.read(REG_A as usize),
            c.read(REG_Q as usize),
            c.read(d1cell),
            c.read(a_after),
            c.read(0o162),
            one4753,
        );
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DVOVSUB d2={} A'={} Q'={} Z'={} c161'={} c160'={} c162'={} L'={}",
            o(d2 as usize),
            o(c.read(REG_A) as usize),
            o(c.read(REG_Q) as usize),
            o(c.read(REG_Z) as usize),
            o(c.read(0o161) as usize),
            o(c.read(0o160) as usize),
            o(c.read(0o162) as usize),
            o(c.read(REG_L) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DVOVSUB A d2={d2:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "DVOVSUB Q d2={d2:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DVOVSUB Z d2={d2:o}");
        assert_eq!(o(c.read(0o161) as usize), o(m.st161 as usize), "DVOVSUB SX d2={d2:o}");
        assert_eq!(o(c.read(0o160) as usize), o(m.st160 as usize), "DVOVSUB SY d2={d2:o}");
        assert_eq!(o(c.read(0o162) as usize), o(m.st162 as usize), "DVOVSUB SZ d2={d2:o}");
    }
}

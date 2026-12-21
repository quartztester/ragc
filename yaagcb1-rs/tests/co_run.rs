//! sw-142 gate: byte-diff of the Rust Block 1 engine's co-run stream
//! against stock-C goldens captured by `oracle/b1_probe.c` (stock
//! executeOneInstruction.c + loadYul.c + loadPads.c + fromYaAGC.c
//! VERBATIM; probe-provided ChannelOutput/logAGC stubs — see
//! oracle/build.sh).  Stream = engine printfs (pad-load, CH-channel
//! writes, implementation errors, KEYRUPT) in order + one dump line
//! per step:
//!   S step Z A Q LP X BK IH IP T3o T4o UL DL IN0 IN2 B ZR BR MCT TM OC CK EK
//! CK/EK are fold-sums (& 0o777777) of erasable 0-01777 (&077777) and
//! fixed 02000-MEMORY_SIZE, pinning every store.
//!
//! ROMs: fixtures/Validation-Block1.bin (stock Validation-Block1 suite
//! via `yaYUL --block1`) + fixtures/test.agc.bin (stock yaAGCb1 test
//! exerciser) + hand decks exercising the implementationError paths.
//! Determinism was verified by running the probe twice and cmp'ing.

use std::fmt::Write as _;
use yaagcb1_rs::*;

/// Mirror of b1_probe.c main(): same argv semantics, same stream.
fn run(
    rom: &[u8],
    pads: Option<&str>,
    uninit: bool,
    go: u16,
    steps: u32,
    keys: bool,
    until: Option<(u16, u32)>,
) -> String {
    let mut cpu = Block1::new();
    if uninit {
        cpu.default_erasable = 0o166666;
    }
    cpu.load_yul(rom);
    let mut out = String::new();
    if let Some(p) = pads {
        cpu.load_pads(p, &mut out);
    }
    cpu.memory[REG_Z] = go;
    let mut until_hits = 0u32;
    for step in 1..=steps {
        // stock-probe virtual ENTER key state machine
        if keys {
            if cpu.memory[REG_Z] == 0o6050 {
                cpu.memory[REG_IN0] = 0;
            } else if cpu.memory[REG_Z] == 0o6046 {
                cpu.memory[REG_IN0] = 0o74;
            }
        }
        cpu.execute_one_instruction(&mut out);
        let mut ck: u32 = 0;
        for w in &cpu.memory[..0o2000] {
            ck = (ck + (*w as u32 & 0o77777)) & 0o777777;
        }
        let mut ek: u32 = 0;
        for w in &cpu.memory[0o2000..MEMORY_SIZE] {
            ek = (ek + *w as u32) & 0o777777;
        }
        let m = |i: usize| cpu.memory[i];
        let _ = write!(
            out,
            "S {step:05o} Z={:06o} A={:06o} Q={:06o} LP={:06o} X={:06o} BK={:06o} \
             IH={} IP={} T3o={} T4o={} UL={} DL={} \
             IN0={:06o} IN2={:06o} B={:06o} ZR={:06o} BR={:06o} \
             MCT={} TM={:05o},{:05o},{:05o},{:05o} OC={:06o} \
             CK={:06o} EK={:06o}\n",
            m(REG_Z),
            m(REG_A),
            m(REG_Q),
            m(REG_LP),
            cpu.index,
            m(REG_BANK),
            m(REG_INHINT),
            cpu.interrupted,
            cpu.overflowed_time3,
            cpu.overflowed_time4,
            cpu.uplink_ready,
            cpu.downlink_ready,
            m(REG_IN0),
            m(REG_IN2),
            cpu.b,
            m(REG_ZRUPT),
            m(REG_BRUPT),
            cpu.count_mct,
            m(REG_TIME1),
            m(REG_TIME2),
            m(REG_TIME3),
            m(REG_TIME4),
            m(REG_OVCTR),
            ck,
            ek,
        );
        if let Some((u, ct)) = until {
            if m(REG_Z) == u {
                until_hits += 1;
                if until_hits >= ct {
                    let _ = write!(out, "UNTIL HIT step={step:05o}\n");
                    break;
                }
            }
        }
    }
    out
}

fn golden(name: &str) -> String {
    let path = format!(
        "{}/tests/golden/{}",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("golden {name}: {e} (regenerate, see NOTES.md)"))
}

macro_rules! difftest {
    ($fnname:ident, $golden:expr, $body:expr) => {
        #[test]
        fn $fnname() {
            let mine = $body;
            let theirs = golden($golden);
            if mine != theirs {
                // first divergent line for the failure message
                let mm: Vec<&str> = mine.lines().collect();
                let tt: Vec<&str> = theirs.lines().collect();
                let idx = mm
                    .iter()
                    .zip(tt.iter())
                    .position(|(a, b)| a != b)
                    .unwrap_or(mm.len().min(tt.len()));
                panic!(
                    "{}: {} lines vs {} lines; first diff at line {}:\n rust: {}\nstock: {}",
                    stringify!($fnname),
                    mm.len(),
                    tt.len(),
                    idx + 1,
                    mm.get(idx).unwrap_or(&"<eof>"),
                    tt.get(idx).unwrap_or(&"<eof>"),
                );
            }
        }
    };
}

const TEST_ROM: &[u8] = include_bytes!("../fixtures/test.agc.bin");
const VAL_ROM: &[u8] = include_bytes!("../fixtures/Validation-Block1.bin");
// sw-178: TRIVIUM-repaired (upstream TRIVIUM-repaired/, stock
// `yaYUL --unpound-page --block1 --honeywell --no-checksums MAIN.agc`;
// --no-checksums because the stock Makefile.inc never assembles BASENAME
// =TRIVIUM and bank 02 is full, so automatic bugger-word insertion is a
// stock fatal — see NOTES.md).  Entry = WERNER = 05510 (listing symbol).
// Program: count 1-bits of HUNTSVIL (era cell 15) into HOUSTON (ch 14
// write CH14=...) then fall off the end into the zero NOOP spin.
const TRIV_ROM: &[u8] = include_bytes!("../fixtures/TRIVIUM-repaired.bin");
const DECK: &[u8] = include_bytes!("../fixtures/decks/deck.bin");
const CCSFIX: &[u8] = include_bytes!("../fixtures/decks/ccsfix.bin");
const HALTTS: &[u8] = include_bytes!("../fixtures/decks/haltts.bin");
const RNAKED: &[u8] = include_bytes!("../fixtures/decks/rnaked.bin");

difftest!(
    test_rom_s100,
    "test_s100.out",
    run(TEST_ROM, None, false, 0o2030, 100, false, None)
);
difftest!(
    deck_erupt_s120,
    "deck_erupt_s120.out",
    run(DECK, Some(include_str!("../fixtures/decks/erupt.pad")), false, 0o2030, 120, false, None)
);
difftest!(
    deck_dsrupt_s5000,
    "deck_dsrupt_s5000.out",
    run(DECK, Some(include_str!("../fixtures/decks/dsrupt.pad")), false, 0o2030, 5000, false, None)
);
difftest!(
    deck_keyrupt_s50,
    "deck_keyrupt_s50.out",
    run(DECK, Some(include_str!("../fixtures/decks/keyrupt.pad")), false, 0o2030, 50, false, None)
);
difftest!(
    deck_dv_s40,
    "deck_dv_s40.out",
    run(DECK, Some(include_str!("../fixtures/decks/dv.pad")), false, 0o2030, 40, false, None)
);
difftest!(
    halt_ccs_fixed_s8,
    "halt_ccs_s8.out",
    run(CCSFIX, Some(include_str!("../fixtures/decks/ccsfix.pad")), false, 0o2030, 8, false, None)
);
difftest!(
    halt_ts_fixed_s8,
    "halt_ts_s8.out",
    run(HALTTS, None, false, 0o2030, 8, false, None)
);
difftest!(
    halt_resume_naked_s12,
    "halt_rnaked_s12.out",
    run(RNAKED, None, false, 0o2030, 12, false, None)
);
difftest!(
    validation_s32000,
    "validation_s32000.out",
    run(VAL_ROM, None, false, 0o2030, 32000, true, None)
);
difftest!(
    trivium_repaired_s200,
    "trivium_repaired_s200.out",
    run(TRIV_ROM, None, false, 0o5510, 200, false, None)
);
difftest!(
    trivium_repaired_uninit_s400,
    "trivium_repaired_uninit_s400.out",
    run(TRIV_ROM, None, true, 0o5510, 400, false, None)
);
difftest!(
    validation_uninit_s2000,
    "validation_uninit_s2000.out",
    run(VAL_ROM, None, true, 0o2030, 2000, false, None)
);

/// Deep-suite endpoint gate: run to the 6th PRONWAIT checkpoint park
/// (Z=06046, 6th time).  Expected endpoint recorded from the stock
/// probe: `b1_probe Validation-Block1.bin --keys --steps=8000000
/// --until=06046,6` -> step 0o143557, full dump line below.  Any
/// mid-window divergence changes CK/EK/MCT/registers and fails this.
#[test]
fn validation_deep_endpoint_gate() {
    struct Null;
    impl std::fmt::Write for Null {
        fn write_str(&mut self, _: &str) -> std::fmt::Result {
            Ok(())
        }
    }
    let mut cpu = Block1::new();
    cpu.load_yul(VAL_ROM);
    cpu.memory[REG_Z] = 0o2030;
    let mut sink = Null;
    let mut step = 0u32;
    let mut hits = 0;
    loop {
        step += 1;
        if cpu.memory[REG_Z] == 0o6050 {
            cpu.memory[REG_IN0] = 0;
        } else if cpu.memory[REG_Z] == 0o6046 {
            cpu.memory[REG_IN0] = 0o74;
        }
        cpu.execute_one_instruction(&mut sink);
        if cpu.memory[REG_Z] == 0o6046 {
            hits += 1;
            if hits >= 6 {
                break;
            }
        }
        assert!(step < 8_000_000, "suite never re-reached PRONWAIT");
    }
    let mut ck: u32 = 0;
    for w in &cpu.memory[..0o2000] {
        ck = (ck + (*w as u32 & 0o77777)) & 0o777777;
    }
    let mut ek: u32 = 0;
    for w in &cpu.memory[0o2000..MEMORY_SIZE] {
        ek = (ek + *w as u32) & 0o777777;
    }
    let m = |i: usize| cpu.memory[i];
    // stock: S 143557 Z=006046 A=000020 Q=000072 LP=145252 X=000000
    //        BK=06000 MCT=77168 TM=00132,0,00132,00132 OC=077772
    //        CK=515576 EK=407607
    assert_eq!(step, 0o143557, "6th PRONWAIT step");
    assert_eq!(m(REG_Z), 0o6046);
    assert_eq!(m(REG_A), 0o20);
    assert_eq!(m(REG_Q), 0o72);
    assert_eq!(m(REG_LP), 0o145252);
    assert_eq!(m(REG_BANK), 0o6000);
    assert_eq!(cpu.count_mct, 77168);
    assert_eq!(m(REG_TIME1), 0o132);
    assert_eq!(m(REG_OVCTR), 0o77772);
    assert_eq!(ck, 0o515576, "era-fold at endpoint");
    assert_eq!(ek, 0o407607, "fixed-fold at endpoint");
}

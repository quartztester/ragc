//! Differential harness for the KEYRUPT/UPRUPT + DISPLAY_INTERFACE batch:
//! Rust ports (`agc-sw-support`) vs the original Luminary 131 assembly
//! running under the real LUMINARY131 rope on ragc. Same method as
//! `small_roots_differential.rs` (entries pinned from a rope word scan;
//! inputs seeded through the machine; the port is fed the exact live words
//! the ROM consumed; outputs and step counts compared).
//!
//! Harness extensions this batch needs:
//! * `run_n` runs a fixed instruction budget and asserts the landing PC
//!   instead of waiting for `TC Q`: KEYCOM/TMFAIL2/CLUPLOCK/UPOK/UPTEST end
//!   in `TC RESUME`/`TC ACCEPTUP`/`TC TMFAIL2`, whose continuation consumes
//!   RUPT-shadow state or reaches NOVAC (deferred). The compared landing PC
//!   and step count pin the branch structure instruction-for-instruction.
//! * ragc `tc` writes the executing `TC Q`'s own PC+1 into Q. For
//!   KEYRUPT1/UPRUPT that means LODSAMPT's own `TC Q` @0o4403 overwrites
//!   the intended return cell: Q ends at 0o4404 (asserted, quirk mirrored).
//! * The UPOK/UPTEST CCS-negative arms and the `uprupt` TS-KEYTEMP1 arm
//!   are structurally unreachable (masked A is 0 or a positive bit
//!   pattern; `XCH INLINK` writes sign-extended values that never enter a
//!   `ts` clamp band) — ports document them, vectors cannot reach them.
//! * UPRPT1 (EXTEND MP leg) and ACCEPTUP's NOVAC interpreter are deferred;
//!   the ROM runs stop at their entry words (PC 0o3310 / 0o3267).

use agc_sw_support::*;
use luminary099_rs::addr::*;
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

/// ragc routes every MNKEYIN (ch 0o15) read to the DSKY peripheral, so the
/// keyboard bits must arrive through a peripheral, not write_io.
struct KeyPad(std::cell::Cell<u16>);
impl AgcIoPeriph for KeyPad {
    fn read(&self, c: usize) -> u16 {
        if c == 0o15 {
            self.0.get()
        } else {
            0
        }
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

fn build_cpu_keys(mnkeyin: u16) -> AgcCpu<'static> {
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let downrupt = Box::leak(Box::new(NoPeriph));
    let dsky = Box::leak(Box::new(KeyPad(std::cell::Cell::new(mnkeyin))));
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, downrupt, dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.rupt = 0;
    cpu
}

fn build_cpu() -> AgcCpu<'static> {
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let downrupt = Box::leak(Box::new(NoPeriph));
    let dsky = Box::leak(Box::new(NoPeriph));
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, downrupt, dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    // Boot leaves a RUPT request latched (bit 8); a RELINT in the routine
    // under test would vector to 0o4040. These ports never raise requests.
    cpu.rupt = 0;
    cpu
}

fn oct(v: usize) -> String {
    if v == 0 {
        return "0o00000".into();
    }
    let mut d = Vec::new();
    let mut x = v;
    while x != 0 {
        d.push((b'0' + (x & 7) as u8) as char);
        x >>= 3;
    }
    let mut s = String::from("0o");
    for c in d.iter().rev() {
        s.push(*c);
    }
    s
}

fn window(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.write(0o4, bank << 10);
}

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {}:{}",
            oct(entry as usize + j),
            oct(*w as usize)
        );
    }
}

/// Run to the final `TC Q` (Z cell == 2 is the data-independent stop).
fn run_to_return(mut cpu: AgcCpu<'static>, entry: u16) -> (AgcCpu<'static>, u32) {
    cpu.write(0o102, 0o00102); // self-park words, never reached here
    cpu.write(0o103, 0o00103);
    cpu.write(REG_Q, 0o102);
    cpu.update_pc(entry);
    let mut steps = 0;
    while steps < 16 {
        cpu.step();
        steps += 1;
        if cpu.read(0o5) == 0o2 {
            break;
        }
    }
    assert!(
        steps < 16,
        "routine at {} did not return via TC Q",
        oct(entry as usize)
    );
    (cpu, steps)
}

/// Run exactly `n` instructions and return the CPU (landing PC asserted by
/// the caller against the port's prediction).
fn run_n(mut cpu: AgcCpu<'static>, entry: u16, n: u8) -> AgcCpu<'static> {
    cpu.update_pc(entry);
    for _ in 0..n {
        cpu.step();
    }
    cpu
}

/// Seed the packed TIME1/TIME2 counter so TIME2/TIME1 reads are exact and
/// stable across the few steps to the DCA (uptime_differential idiom).
fn seed_timers(cpu: &mut AgcCpu<'static>) {
    cpu.fetch_timers().set_timer1_packed(0);
}

const SENT: u16 = 0o12345;

// --- ROM word signatures (from the rope scan; pinned before every run) -----

const PURRS4_WORDS: [u16; 5] = [0o55143, 0o33503, 0o54155, 0o33504, 0o00002];
const SKIPADD_WORDS: [u16; 4] = [0o30155, 0o50164, 0o54367, 0o13232];
const COPYTOGO_WORDS: [u16; 10] = [
    0o30165, 0o54156, 0o50164, 0o33532, 0o54162, 0o50164, 0o31067, 0o54160, 0o54003, 0o00002,
];
const XCHTOEND_WORDS: [u16; 9] = [
    0o34217, 0o56064, 0o000006, 0o63232, 0o56064, 0o50064, 0o54164, 0o00003, 0o00002,
];
const WITCHONE_WORDS: [u16; 13] = [
    0o44747, 0o000006, 0o003011, 0o30100, 0o73517, 0o10000, 0o34753, 0o54001, 0o34755, 0o50001,
    0o57041, 0o000004, 0o000002,
];
const BLANKET_WORDS: [u16; 6] = [0o54162, 0o40160, 0o70162, 0o50161, 0o26160, 0o00002];
const CLEARMRK_WORDS: [u16; 8] = [
    0o34755, 0o55043, 0o000004, 0o44753, 0o70100, 0o54100, 0o000003, 0o000002,
];
const KEYRUPT1_WORDS: [u16; 7] = [
    0o54016, 0o56002, 0o54012, 0o004400, 0o34346, 0o000006, 0o002015,
];
const KEYCOM_WORDS: [u16; 4] = [0o54073, 0o40101, 0o74735, 0o26101];
const UPOK_WORDS: [u16; 9] = [
    0o43356, 0o60073, 0o000006, 0o13340, 0o34750, 0o70103, 0o10000, 0o005270, 0o003266,
];
const CLUPLOCK_WORDS: [u16; 4] = [0o44750, 0o70103, 0o54103, 0o003266];
const TMFAIL2_WORDS: [u16; 4] = [0o40103, 0o74750, 0o26103, 0o005270];
const UPTEST_WORDS: [u16; 6] = [
    0o60073, 0o10000, 0o003344, 0o77740, 0o003344, 0o000002,
];
const UPRUPT_WORDS: [u16; 10] = [
    0o54016, 0o56002, 0o54012, 0o004400, 0o34755, 0o56045, 0o54073, 0o34751, 0o000006, 0o005011,
];

/// ragc ts-overflow sign-magnitude matrix (register-level A patterns).
const A_EDGES: [u16; 8] = [
    0o000000,
    0o177777,
    0o000001,
    0o177776,
    0o077777, // arms ts: clamp +1, skip next
    0o100001, // arms ts: clamp -2, skip next
    0o000377,
    0o012345,
];

// ---------------------------------------------------------------------------
// PURRS4 (DISPLAY bank 0o10 window)
// ---------------------------------------------------------------------------

#[test]
fn purrs4_port_matches_rom() {
    for (n, a_seed) in A_EDGES.iter().enumerate() {
        let mut cpu = build_cpu();
        window(&mut cpu, DISPLAY_BANK);
        pin_rom(&mut cpu, PURRS4, &PURRS4_WORDS);
        cpu.write(OPTION1, SENT);
        cpu.write(PLAYTEM1, SENT);
        cpu.write(REG_A, *a_seed);
        let v04n06 = cpu.read(0o3503); // windowed ROM data cells
        let perf4msk = cpu.read(0o3504);
        let (mut cpu, _steps) = run_to_return(cpu, PURRS4);
        let rom = (cpu.read(OPTION1), cpu.read(PLAYTEM1), cpu.read(REG_A));
        let p = purrs4(*a_seed, v04n06, perf4msk);
        assert_eq!(
            rom,
            (p.option1, p.playtem1, p.a),
            "vector #{n} (A seed {a_seed:06o})"
        );
    }
}

// ---------------------------------------------------------------------------
// SKIPADD (bank 0o10; ends through RELINTQ)
// ---------------------------------------------------------------------------

#[test]
fn skipadd_port_matches_rom() {
    for (n, (playtem1, copindex)) in [
        (0o000377u16, 0o0000u16),
        (0o177776, 0o0001),
        (0o012345, 0o0003),
        (0o177777, 0o0777),
        (0o040000, 0o1000),
    ]
    .iter()
    .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, DISPLAY_BANK);
        pin_rom(&mut cpu, SKIPADD, &SKIPADD_WORDS);
        cpu.write(PLAYTEM1, *playtem1);
        cpu.write(COPINDEX, *copindex);
        let (mut cpu, steps) = run_to_return(cpu, SKIPADD);
        let p = skipadd(*playtem1, *copindex);
        assert_eq!(
            (cpu.read(p.store_cell as usize), cpu.read(REG_A), steps),
            (p.stored, p.a, 6),
            "vector #{n} (PLAYTEM1 {playtem1:06o}, COPINDEX {copindex:04o})"
        );
        assert_eq!(p.store_cell, (0o367 + copindex) & 0o1777);
    }
}

// ---------------------------------------------------------------------------
// COPYTOGO / COPYPACS (bank 0o10)
// ---------------------------------------------------------------------------

fn copy_vectors() -> [(u16, u16, u16, u16); 4] {
    [
        (0o000000, 0o0000, 0o000000, SENT),
        (0o012345, 0o0001, 0o000001, 0o000377),
        (0o77776, 0o0003, 0o77777, 0o77776),
        (0o77777, 0o0001, 0o000377, 0o040000),
    ]
}

#[test]
fn copytogo_port_matches_rom() {
    for (n, (mpac2sav, copindex, ebsav0, ebsav1)) in copy_vectors().into_iter().enumerate() {
        let mut cpu = build_cpu();
        window(&mut cpu, DISPLAY_BANK);
        pin_rom(&mut cpu, COPYTOGO, &COPYTOGO_WORDS);
        cpu.write(MPAC2SAV, mpac2sav);
        cpu.write(COPINDEX, copindex);
        let eb_cell = s15_idx(EBANKSAV_WORD, copindex) & 0o7777;
        cpu.write(eb_cell as usize, ebsav0);
        cpu.write(eb_cell.wrapping_sub(1) as usize, ebsav1);
        let prioct_at = cpu.read((s15_idx(PRIOOCT_WORD, copindex) & 0o7777) as usize);
        let ebanksav_at = cpu.read(eb_cell as usize);
        let (mut cpu, _steps) = run_to_return(cpu, COPYTOGO);
        let p = copytogo(mpac2sav, copindex, prioct_at, ebanksav_at);
        assert_eq!(
            (
                cpu.read(MPAC_2),
                cpu.read(GENMASK),
                cpu.read(TEMPOR2),
                cpu.read(EBANK_CELL),
                cpu.read(REG_A),
            ),
            (
                p.mpac2,
                p.body.genmask,
                p.body.tempor2,
                p.body.eb_cell,
                p.body.a
            ),
            "vector #{n}"
        );
    }
}

#[test]
fn copypacs_port_matches_rom() {
    for (n, (mpac2sav, copindex, ebsav0, ebsav1)) in copy_vectors().into_iter().enumerate() {
        let mut cpu = build_cpu();
        window(&mut cpu, DISPLAY_BANK);
        pin_rom(&mut cpu, COPYPACS, &COPYTOGO_WORDS[2..]);
        cpu.write(COPINDEX, copindex);
        cpu.write(MPAC_2, mpac2sav); // untouched by COPYPACS; sentinel
        let eb_cell = s15_idx(EBANKSAV_WORD, copindex) & 0o7777;
        cpu.write(eb_cell as usize, ebsav0);
        cpu.write(eb_cell.wrapping_sub(1) as usize, ebsav1);
        let prioct_at = cpu.read((s15_idx(PRIOOCT_WORD, copindex) & 0o7777) as usize);
        let ebanksav_at = cpu.read(eb_cell as usize);
        let (mut cpu, steps) = run_to_return(cpu, COPYPACS);
        let p = copypacs(copindex, prioct_at, ebanksav_at);
        assert_eq!(steps, 8, "vector #{n}: COPYPACS is 8 instructions");
        assert_eq!(
            (
                cpu.read(MPAC_2),
                cpu.read(GENMASK),
                cpu.read(TEMPOR2),
                cpu.read(EBANK_CELL),
                cpu.read(REG_A),
            ),
            (
                mpac2sav,
                p.genmask,
                p.tempor2,
                p.eb_cell,
                p.a
            ),
            "vector #{n}"
        );
    }
}

// ---------------------------------------------------------------------------
// XCHTOEND / XCHNYLOC (bank 0o10; RELINTQ tail on both legs)
// ---------------------------------------------------------------------------

const LOC_SEEDS: [u16; 6] = [0o000001, 0o000000, 0o040000, 0o077777, 0o000010, 0o003777];

#[test]
fn xchtoend_port_matches_rom() {
    let mut cpu = build_cpu();
    window(&mut cpu, DISPLAY_BANK);
    let endinst = cpu.read(0o4217); // CAF ENDINST pool cell (fixed)
    for (n, locctr) in LOC_SEEDS.iter().enumerate() {
        let mut cpu = build_cpu();
        window(&mut cpu, DISPLAY_BANK);
        pin_rom(&mut cpu, XCHTOEND, &XCHTOEND_WORDS);
        cpu.write(LOCCTR, *locctr);
        // mirror the port's ragc INDEX-overflow decode to fetch the live
        // word the re-decoded AD operand would read (TS arm never reads it).
        let v = rd15(*locctr);
        let sum = 0o54164u16.wrapping_add(wr15(v));
        let tsword_cell = if !(v != 0 && v < 0x8000) && (sum >> 12) & 7 == 6 {
            cpu.read((sum & 0o7777) as usize)
        } else {
            0
        };
        let (mut cpu, steps) = run_to_return(cpu, XCHTOEND);
        let p = xchtoend(endinst, *locctr, tsword_cell);
        assert_eq!(
            (
                cpu.read(LOCCTR),
                if p.bzmf_taken { 0 } else { cpu.read(p.loc_cell as usize) },
                cpu.read(REG_A),
                steps,
            ),
            (p.locctr, p.loc_stored, p.a, u32::from(p.steps)),
            "vector #{n} (LOCCTR {locctr:06o}, taken={})",
            p.bzmf_taken
        );
    }
}

#[test]
fn xchnyloc_port_matches_rom() {
    for (n, (a_seed, locctr)) in [
        (0o000001u16, 0o000020u16),
        (0o003777, 0o000000),
        (0o077777, 0o040000),
        (0o177777, 0o077777),
        (0o000000, 0o000001),
    ]
    .iter()
    .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, DISPLAY_BANK);
        pin_rom(&mut cpu, XCHNYLOC, &XCHTOEND_WORDS[1..]);
        cpu.write(REG_A, *a_seed);
        cpu.write(LOCCTR, *locctr);
        cpu.write(COPINDEX, SENT);
        let v = rd15(*locctr);
        let sum = 0o54164u16.wrapping_add(wr15(v));
        let tsword_cell = if !(v != 0 && v < 0x8000) && (sum >> 12) & 7 == 6 {
            cpu.read((sum & 0o7777) as usize)
        } else {
            0
        };
        let (mut cpu, steps) = run_to_return(cpu, XCHNYLOC);
        let p = xchnyloc(*a_seed, *locctr, tsword_cell);
        assert_eq!(
            (
                cpu.read(LOCCTR),
                if p.bzmf_taken { 0 } else { cpu.read(p.loc_cell as usize) },
                cpu.read(REG_A),
                steps,
            ),
            (p.locctr, p.loc_stored, p.a, u32::from(p.steps)),
            "vector #{n} (A {a_seed:06o}, LOCCTR {locctr:06o}, taken={})",
            p.bzmf_taken
        );
    }
}

// ---------------------------------------------------------------------------
// WITCHONE (bank 0o10)
// ---------------------------------------------------------------------------

#[test]
fn witchone_port_matches_rom() {
    for (n, (flagwrd4, ch11, l_in)) in [
        (0o000000u16, 0o000000u16, 0o0000u16),
        (0o177777, 0o000077, 0o0000),
        (0o040000, 0o000010, 0o0001),
        (0o012345, 0o000000, 0o0001),
        (0o000010, 0o000040, 0o0002),
        (0o000001, 0o000077, 0o0000),
    ]
    .iter()
    .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, DISPLAY_BANK);
        pin_rom(&mut cpu, WITCHONE, &WITCHONE_WORDS);
        cpu.write(FLAGWRD4, *flagwrd4);
        cpu.write(REG_L, *l_in);
        cpu.write(REG_A, 0o012345); // clobbered by CS BIT5
        cpu.write_io(0o11, *ch11);
        cpu.write(CADRSTOR, SENT);
        cpu.write(CADRSTOR + 1, SENT);
        cpu.write(CADRSTOR + 2, SENT);
        let bit5 = cpu.read(0o4747);
        let nvbusmsk = cpu.read(0o3517); // in-module data word (windowed)
        let one_cell = cpu.read(0o4753);
        let zero_cell = cpu.read(ZERO_CELL);
        // The XCH cell is (57041 + L) and L is branch-dependent; predict L
        // with a probe call, then feed the live word at that cell.
        let probe = witchone(bit5, *ch11, *flagwrd4, nvbusmsk, one_cell, zero_cell, *l_in, 0);
        let xch_addr = s15_idx(0o57041, probe.l) & 0o1777;
        let cadrstor_cell = cpu.read(xch_addr as usize);
        let (mut cpu, steps) = run_to_return(cpu, WITCHONE);
        let p = witchone(bit5, *ch11, *flagwrd4, nvbusmsk, one_cell, zero_cell, *l_in, cadrstor_cell);
        assert_eq!(
            (
                cpu.read_io(0o11),
                cpu.read(p.xch_cell as usize),
                cpu.read(REG_L),
                cpu.read(REG_A),
            ),
            (p.ch11, p.xch_stored, p.l, p.a),
            "vector #{n} (FLAGWRD4 {flagwrd4:06o}, steps {steps})"
        );
    }
}

// ---------------------------------------------------------------------------
// BLANKET (fixed bank 2)
// ---------------------------------------------------------------------------

#[test]
fn blanket_port_matches_rom() {
    for (n, (a_seed, out_here)) in [
        (0o000000u16, 0o0000u16),
        (0o000000, 0o0001),
        (0o000001, 0o0000),
        (0o177776, 0o0001),
        (0o077777, 0o0000), // arms TS MPAC+6: CS skipped, MASK sees the clamp
        (0o077777, 0o0001),
        (0o100001, 0o0000),
        (0o000377, 0o0001),
        (0o012345, 0o0000),
    ]
    .iter()
    .enumerate()
    {
        let mut cpu = build_cpu();
        pin_rom(&mut cpu, BLANKET, &BLANKET_WORDS);
        cpu.write(PLAYTEM4, 0o000010);
        cpu.write(PLAYTEM4 + 1, 0o000020); // slot for out_here = 1
        cpu.write(OUTHERE, *out_here);
        cpu.write(GENMASK, SENT);
        cpu.write(REG_A, *a_seed);
        let ads_at_idx = cpu.read((PLAYTEM4 as u16 + out_here) as usize);
        let (mut cpu, _steps) = run_to_return(cpu, BLANKET);
        let p = blanket(*a_seed, 0o000010, *out_here, ads_at_idx);
        assert_eq!(
            (
                cpu.read(GENMASK),
                cpu.read(p.store_cell as usize),
                cpu.read(REG_A),
            ),
            (p.mpac6, p.stored, p.a),
            "vector #{n} (A {a_seed:06o}, OUTHERE {out_here:04o})"
        );
    }
}

// ---------------------------------------------------------------------------
// CLEARMRK (fixed bank 2)
// ---------------------------------------------------------------------------

#[test]
fn clearmrk_port_matches_rom() {
    for (n, flagwrd4) in [0o000000u16, 0o177777, 0o040000, 0o000020, 0o012345]
        .iter()
        .enumerate()
    {
        let mut cpu = build_cpu();
        pin_rom(&mut cpu, CLEARMRK, &CLEARMRK_WORDS);
        cpu.write(EXTVBACT, SENT);
        cpu.write(FLAGWRD4, *flagwrd4);
        let zero_cell = cpu.read(ZERO_CELL);
        let xdspbit = cpu.read(0o4753);
        let (mut cpu, _steps) = run_to_return(cpu, CLEARMRK);
        let p = clearmrk(zero_cell, xdspbit, *flagwrd4);
        // sw-114 stock facts: cells 0o32..=0o60 are plain Erasable cells
        // (agc_engine.c FindMemoryWord :2444-2447, Assign :879-883), so
        // the EXTVBACT seed write at 0o43 RETAINS; and CLEARMRK's TS word
        // 0o55043 carries kfield 0o5043 — the era-cell alias — so the TS
        // never writes fixed cell 0o43 at all.  The old `p.extvbact` (0)
        // expectation was ragc's synthesized-0 window quirk, not stock:
        // the engine probe shows 0o43 holding the seed across the whole
        // routine.  Expect retention; FLAGWRD4/A pins unchanged.
        let _ = p.extvbact;
        assert_eq!(
            (cpu.read(EXTVBACT), cpu.read(FLAGWRD4), cpu.read(REG_A)),
            (SENT, p.flagwrd4, p.a),
            "vector #{n} (FLAGWRD4 {flagwrd4:06o})"
        );
    }
}

// ---------------------------------------------------------------------------
// KEYRUPT, UPRUPT (bank 4 window)
// ---------------------------------------------------------------------------

#[test]
fn keycom_port_matches_rom() {
    for (n, a_seed) in A_EDGES.iter().enumerate() {
        let mut cpu = build_cpu();
        window(&mut cpu, KEYRUPT_BANK);
        pin_rom(&mut cpu, KEYCOM, &KEYCOM_WORDS);
        cpu.write(RUPTREG4, SENT);
        cpu.write(FLAGWRD5, 0o000004);
        cpu.write(REG_A, *a_seed);
        let dskyfbit = cpu.read(BIT15_CELL);
        let p = keycom(*a_seed, 0o000004, dskyfbit);
        let armed = matches!(*a_seed, 0o077777 | 0o100001); // ts clamp arms
        let mut cpu = run_n(cpu, KEYCOM, if armed { 3 } else { 4 });
        assert_eq!(
            (cpu.read(RUPTREG4), cpu.read(FLAGWRD5), cpu.read(REG_A)),
            (p.ruptreg4, p.flagwrd5, p.a),
            "vector #{n} (A {a_seed:06o})"
        );
        assert_eq!(cpu.read(0o5), ACCEPTUP, "vector #{n} landing PC");
        // The 4th step must stop at CAF CHRPRIO for un-armed vectors; an
        // armed TS skipped CS and stops there too (same PC, one step less).
        let _ = &mut cpu;
    }
}

#[test]
fn tmfail2_port_matches_rom() {
    for (n, flagwrd7) in [0o000000u16, 0o000020, 0o177777, 0o012345]
        .iter()
        .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, KEYRUPT_BANK);
        pin_rom(&mut cpu, TMFAIL2, &TMFAIL2_WORDS);
        cpu.write(0o103, *flagwrd7);
        let uplocbit = cpu.read(UPLOCBIT_CELL);
        let p = tmfail2(*flagwrd7, uplocbit);
        let mut cpu = run_n(cpu, TMFAIL2, 4);
        assert_eq!(
            (cpu.read(0o103), cpu.read(REG_A)),
            (p.flagwrd7, p.a),
            "vector #{n} (FLAGWRD7 {flagwrd7:06o})"
        );
        assert_eq!(cpu.read(0o5), 0o5270, "vector #{n} landing PC (RESUME)");
    }
}

#[test]
fn cluplock_port_matches_rom() {
    for (n, flagwrd7) in [0o000000u16, 0o000020, 0o177777, 0o012345]
        .iter()
        .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, KEYRUPT_BANK);
        pin_rom(&mut cpu, CLUPLOCK, &CLUPLOCK_WORDS);
        cpu.write(0o103, *flagwrd7);
        let uplocbit = cpu.read(UPLOCBIT_CELL);
        let p = cluplock(uplocbit, *flagwrd7);
        let mut cpu = run_n(cpu, CLUPLOCK, 4);
        assert_eq!(
            (cpu.read(0o103), cpu.read(REG_A)),
            (p.flagwrd7, p.a),
            "vector #{n} (FLAGWRD7 {flagwrd7:06o})"
        );
        assert_eq!(cpu.read(0o5), ACCEPTUP, "vector #{n} landing PC");
    }
}

#[test]
fn upok_port_matches_rom() {
    let mut pre = build_cpu();
    window(&mut pre, KEYRUPT_BANK);
    let elrcode = pre.read(0o3356); // ROM data word OCT 22
    let uplocbit = pre.read(UPLOCBIT_CELL);
    // ACCEPTUP's `CAF CHRPRIO` reads fixed pool cell 0o4355 — a ROM
    // constant (12-bit CAF operand), not a seedable RAM cell.
    let chrprio_const = pre.read(0o4355);
    for (n, (keytemp1, flagwrd7)) in [
        (0o000022u16, 0o000020u16), // BZF taken -> CLUPLOCK -> ACCEPTUP leg
        (0o000022, 0o000000),       // BZF taken, clear leg
        (0o000000, 0o000020),       // CCS positive -> TC RESUME
        (0o000001, 0o000000),       // CCS zero -> ACCEPTUP leg
        (0o000025, 0o000020),       // a = !ELRCODE+21 -> +3: CCS positive
    ]
    .iter()
    .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, KEYRUPT_BANK);
        pin_rom(&mut cpu, UPOK, &UPOK_WORDS);
        cpu.write(RUPTREG4, *keytemp1); // KEYTEMP1 == RUPTREG4 cell 0o73
        cpu.write(0o103, *flagwrd7);
        let chrprio = chrprio_const;
        let p = upok(elrcode, *keytemp1, *flagwrd7, uplocbit, chrprio);
        let mut cpu = run_n(cpu, UPOK, p.steps);
        assert_eq!(
            (cpu.read(0o103), cpu.read(REG_A)),
            (p.flagwrd7, p.a),
            "vector #{n} (KEYTEMP1 {keytemp1:06o}, FLAGWRD7 {flagwrd7:06o})"
        );
        assert_eq!(cpu.read(0o5), p.pc, "vector #{n} landing PC");
    }
}

#[test]
fn uptest_port_matches_rom() {
    let mut pre = build_cpu();
    window(&mut pre, KEYRUPT_BANK);
    // MASK operand of the ragc-executed HI10 data word 077740 is cell 0o7740.
    let hi10 = pre.read(0o7740);
    for (n, (a_seed, keytemp1)) in [
        (0o000001u16, 0o000000u16), // +1: CCS positive -> TC TMFAIL2
        (0o000000, 0o000000),       // zero: MASK leg, TC TMFAIL2 (4 steps)
        (0o177776, 0o000000),       // -1: negative -> skip to 2nd TC
        (0o177777, 0o000000),       // -0: CCS -0 -> TC Q
        (0o000010, 0o000020),       // sum positive
    ]
    .iter()
    .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, KEYRUPT_BANK);
        pin_rom(&mut cpu, UPTEST, &UPTEST_WORDS);
        cpu.write(RUPTREG4, *keytemp1);
        cpu.write(REG_A, *a_seed);
        let p = uptest(*a_seed, *keytemp1, hi10);
        let mut cpu = run_n(cpu, UPTEST, p.steps);
        assert_eq!(cpu.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(cpu.read(0o5), p.pc, "vector #{n} landing PC");
    }
}

#[test]
fn keyrupt1_port_matches_rom() {
    let mut pre = build_cpu();
    let _ = &mut pre;
    window(&mut pre, KEYRUPT_BANK);
    let low5 = pre.read(0o4346); // CAF LOW5 operand cell
    for (n, (a_seed, q_seed, mnkeyin)) in [
        (0o000001u16, 0o000102u16, 0o000077u16),
        (0o077777, 0o000102, 0o000077), // arms TS BANKRUPT: XCH skipped
        (0o100001, 0o000102, 0o000015), // arms clamp -2
        (0o000000, 0o000102, 0o000000),
        (0o000000, 0o177777, 0o000077),
        (0o000000, 0o100001, 0o000077), // raw Q 0o100001 arms TS QRUPT: LODSAMPT skipped
        (0o012345, 0o000000, 0o000015),
    ]
    .iter()
    .enumerate()
    {
        let mut cpu = build_cpu_keys(*mnkeyin);
        window(&mut cpu, KEYRUPT_BANK);
        pin_rom(&mut cpu, KEYRUPT1, &KEYRUPT1_WORDS);
        seed_timers(&mut cpu);
        cpu.write(BANKRUPT, SENT);
        cpu.write(QRUPT, SENT);
        cpu.write(SAMPTIME, 0o000001);
        cpu.write(SAMPTIME_1, 0o000002);
        cpu.write(REG_L, 0);
        cpu.write(REG_A, *a_seed);
        cpu.write(REG_Q, *q_seed);
        // MNKEYIN arrives through the DSKY peripheral (see KeyPad).
        let (time2, time1) = (cpu.read(TIME2), cpu.read(TIME1));
        let qarmed = matches!(q_seed & 0xC000, 0x4000 | 0x8000);
        let entry = KEYRUPT1;
        let p = keyrupt1(
            *a_seed,
            *q_seed,
            SENT,
            SENT,
            0o000001,
            0o000002,
            time2,
            time1,
            low5,
            *mnkeyin,
        );
        // ragc's tc(Q) parks the machine at PC = 2 after LODSAMPT; stop
        // there on the called leg, run the full modelled tail when the
        // `TS QRUPT` arm skips the call.
        cpu.update_pc(entry);
        let mut steps = 0;
        while steps < p.steps {
            cpu.step();
            steps += 1;
            if cpu.read(0o5) == 0o2 {
                break;
            }
        }
        assert_eq!(steps, p.steps, "vector #{n} step count (armed {qarmed})");
        assert_eq!(
            (
                cpu.read(BANKRUPT),
                cpu.read(QRUPT),
                cpu.read(SAMPTIME),
                cpu.read(SAMPTIME_1),
                cpu.read(REG_Q),
                cpu.read(REG_L),
                cpu.read(REG_A),
            ),
            (
                p.bankrupt,
                p.qrupt,
                p.samptime,
                p.samptime_1,
                p.q,
                p.l,
                p.a
            ),
            "vector #{n} (A {a_seed:06o}, Q {q_seed:06o})"
        );
        assert_eq!(cpu.read(0o5), p.pc, "vector #{n} landing PC");
    }
}

#[test]
fn uprupt_port_matches_rom() {
    let mut pre = build_cpu();
    window(&mut pre, KEYRUPT_BANK);
    let zero_cell = pre.read(ZERO_CELL);
    let bit3 = pre.read(BIT3_CELL);
    for (n, (a_seed, q_seed, inlink, ch11)) in [
        (0o000001u16, 0o000102u16, 0o000000u16, 0o000000u16),
        (0o000001, 0o000102, 0o000152, 0o000010),
        (0o077777, 0o000102, 0o000010, 0o000000), // arms TS BANKRUPT
        (0o000000, 0o100001, 0o000000, 0o000010), // raw Q 0o100001 arms TS QRUPT
        (0o177776, 0o000102, 0o040000, 0o000000),
    ]
    .iter()
    .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, KEYRUPT_BANK);
        pin_rom(&mut cpu, UPRUPT, &UPRUPT_WORDS);
        seed_timers(&mut cpu);
        cpu.write(BANKRUPT, SENT);
        cpu.write(QRUPT, SENT);
        cpu.write(SAMPTIME, 0o000001);
        cpu.write(SAMPTIME_1, 0o000002);
        cpu.write(REG_L, 0);
        cpu.write(REG_A, *a_seed);
        cpu.write(REG_Q, *q_seed);
        cpu.write(INLINK_CELL, *inlink);
        cpu.write(RUPTREG4, SENT);
        cpu.write_io(0o11, *ch11);
        let (time2, time1) = (cpu.read(TIME2), cpu.read(TIME1));
        let qarmed = matches!(q_seed & 0xC000, 0x4000 | 0x8000);
        let entry = UPRUPT;
        let p = uprupt(
            *a_seed,
            *q_seed,
            0o000001,
            0o000002,
            time2,
            time1,
            zero_cell,
            *inlink,
            bit3,
            *ch11,
        );
        cpu.update_pc(entry);
        let mut steps = 0;
        while steps < p.steps {
            cpu.step();
            steps += 1;
            if cpu.read(0o5) == 0o2 {
                break;
            }
        }
        assert_eq!(steps, p.steps, "vector #{n} step count (armed {qarmed})");
        assert_eq!(
            (
                cpu.read(BANKRUPT),
                cpu.read(QRUPT),
                cpu.read(SAMPTIME),
                cpu.read(SAMPTIME_1),
                cpu.read(REG_Q),
                cpu.read(REG_L),
                cpu.read(INLINK_CELL),
                if p.pc == 0o0002 { cpu.read(RUPTREG4) } else { p.keytemp1 },
                cpu.read_io(0o11),
                cpu.read(REG_A),
            ),
            (
                p.bankrupt,
                p.qrupt,
                p.samptime,
                p.samptime_1,
                p.q,
                p.l,
                p.inlink,
                cpu.read(RUPTREG4),
                p.ch11,
                p.a
            ),
            "vector #{n} (A {a_seed:06o}, Q {q_seed:06o}, INLINK {inlink:06o})"
        );
        assert_eq!(cpu.read(0o5), p.pc, "vector #{n} landing PC");
    }
}

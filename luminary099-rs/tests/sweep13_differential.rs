//! Differential harness, sw-13 sweep-2 batch (branch sw-13-sweep2): the
//! twelve smallest self-contained unported roots —
//! INTERPRETER leftovers (SETOVF2, ARGZERO2, FIXROOT, TCQBNK00),
//! WAITLIST leftover (SVCT3), DISPLAY leftover (RELINTQ),
//! PINBALL helpers (SETNADD, FALTON, FALTOF, RELDSPON, FLASHON, FLASHOFF).
//!
//! Method identical to `small_roots_differential.rs` / `interpreter_
//! differential.rs`: entries located by word-signature scan of the rope
//! (`scripts/rom_locate.py` idiom), every test re-pins the ROM words
//! through the machine first, seeds inputs through the machine, runs the
//! real words, compares against the pure-Rust ports in `agc-sw-support`.
//!
//! ragc quirks mirrored, never patched:
//! * `tc` lands PC on the *operand*; Q receives the return address EXCEPT when
//!   the target cell is 2 — the stock `if (ValueK != RegQ)` guard
//!   (agc_engine.c:2628, `RegQ` = 0o2, agc_engine.h:218): `TC L` (ARGZERO2)
//!   sets `Z := 1`, re-reads the L cell as the next instruction; the trailing
//!   `TC Q` (word 0o00002, target == RegQ) jumps to cell 2 and leaves Q
//!   INERT (sw-111 re-pin: the old unconditional park was a ragc bug the
//!   oracle co-run exposed, issue #44).
//! * `ccs` is a jump table (+ -> own+1, +0 -> own+2, - -> own+3,
//!   -0 -> own+4) and perturbs A on every arm (+ -> A-1, - -> ^A-1,
//!   ±0 -> 0) on the read_s16 image of the operand cell — SVCT3's four
//!   arms land on TASKOVER / TASKOVER / `TCF +1`→0o5244 / the CKIMUSE
//!   `CCS IMUCADR` word executed as an instruction (IR pre-loaded, not
//!   stepped for that arm).
//! * `wor`/`wand` are accumulate-style: `n = read_s15(A) op (io & 0o7777)`,
//!   `A := sign_extend(n)`, and the channel cell takes `n & 0o7777` — the
//!   ch-11 lamp roots OR/AND into channel 11 (plain io_mem cell in ragc,
//!   readable with `read_io`), they do not overwrite A blindly.
//! * CA/CS read the operand word *including* the 0o4000 bit position as
//!   part of the k value (ragc has no F flag) — the PINBALL pool cells
//!   0o4745/0o4746/0o4747 are read live.
//! * ragc `ts` overflow arms clamp A and skip the following word; every
//!   TS-first root is vectored inside the non-overflow bands (A_SAFE).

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

fn window(cpu: &mut AgcCpu<'static>, bank: Option<u16>) {
    if let Some(b) = bank {
        cpu.write(0o4, b << 10);
    }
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

fn run_n(mut cpu: AgcCpu<'static>, entry: u16, n: u8) -> AgcCpu<'static> {
    cpu.update_pc(entry);
    for _ in 0..n {
        cpu.step();
    }
    cpu
}

/// Run to the ragc `tc(Q)` stop (`Z == 2`); returns cpu + step count.
fn run_to_return(mut cpu: AgcCpu<'static>, entry: u16) -> (AgcCpu<'static>, u32) {
    cpu.write(0o102, 0o00102); // self-park word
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

/// A matrix inside ragc's non-ts-overflow bands (bit14 sign patterns only
/// where they land on 0xC000/0x0000 after sign extension).
const A_SAFE: [u16; 6] = [
    0o000000, // +0
    0o177777, // -0
    0o000001, // +1
    0o177776, // -1
    0o000377,
    0o012345,
];

// --- sw-13 entry cells (located by rope word scan, re-pinned below) --------
pub const SETOVF2_ENTRY: u16 = 0o3155; // window bank 3 (INTERPRETER)
pub const ARGZERO2_ENTRY: u16 = 0o3305; // window bank 3
pub const FIXROOT_ENTRY: u16 = 0o3453; // window bank 0 (TCQBNK00 tail @+2)
pub const SVCT3_ENTRY: u16 = 0o5240; // fixed bank 2
pub const RELINTQ_ENTRY: u16 = 0o3232; // window bank 0o10
pub const SETNADD_ENTRY: u16 = 0o4311; // fixed
pub const FALTON_ENTRY: u16 = 0o4364; // fixed
pub const FALTOF_ENTRY: u16 = 0o4370; // fixed
pub const RELDAPON_ENTRY: u16 = 0o4374; // fixed
pub const FLASHON_ENTRY: u16 = 0o4427; // fixed
pub const FLASHOFF_ENTRY: u16 = 0o4433; // fixed
pub const OVFIND: usize = 0o121; // ERASABLE, right after FIXLOC 0o120
pub const MPAC: usize = 0o154;
pub const FLAGWRD2: usize = 0o76;
pub const BIT7_CELL: usize = 0o4745;
pub const CHAN11: usize = 0o11;

// ---------------------------------------------------------------------------
// SETOVF2 (INTERPRETER, window b3): TS OVFIND / TC Q
// ---------------------------------------------------------------------------

#[test]
fn setovf2_diff() {
    for (n, a_seed) in A_SAFE.iter().enumerate() {
        let mut c = cpu();
        window(&mut c, Some(3));
        pin_rom(&mut c, SETOVF2_ENTRY, &[0o54121, 0o00002]);
        c.write(OVFIND, 0o12345);
        c.write(REG_A, *a_seed);
        let (mut c, steps) = run_to_return(c, SETOVF2_ENTRY);
        let p = setovf2(*a_seed);
        assert_eq!(c.read(OVFIND), p.ovfind, "vector #{n}");
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(steps, 2, "vector #{n} steps");
        // `TC Q` (target cell == RegQ): stock leaves Q INERT (:2628);
        // run_to_return seeds Q = 0o102, so the seed survives untouched.
        assert_eq!(c.read(REG_Q), 0o102, "vector #{n} Q inert");
    }
}

// ---------------------------------------------------------------------------
// ARGZERO2 (INTERPRETER, window b3): TS MPAC / TS MPAC+1 / TC L
// ---------------------------------------------------------------------------

#[test]
fn argzero2_diff() {
    for (n, a_seed) in A_SAFE.iter().enumerate() {
        let mut c = cpu();
        window(&mut c, Some(3));
        pin_rom(
            &mut c,
            ARGZERO2_ENTRY,
            &[0o54154, 0o54155, 0o00001],
        );
        c.write(MPAC, 0o12345);
        c.write(MPAC + 1, 0o54321);
        c.write(REG_L, 0o00002); // L cell = the word TC Q
        c.write(REG_A, *a_seed);
        let (mut c, steps) = run_to_return(c, ARGZERO2_ENTRY);
        let p = argzero2(*a_seed);
        assert_eq!(c.read(MPAC), p.mpac, "vector #{n} MPAC");
        assert_eq!(c.read(MPAC + 1), p.mpac_1, "vector #{n} MPAC+1");
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(steps, 4, "vector #{n}: TS TS TC-L TCQ");
        // ragc parks on the `TC L` step (target cell 1 != RegQ): stock Q :=
        // c(RegZ)+1 = executing pc + 1 = ARGZERO2_ENTRY+3 (agc_engine.c
        // :2628-2633). The final `TC Q` (target == RegQ) then leaves Q
        // inert (:2628 guard).
        assert_eq!(c.read(REG_L), 0o00002, "vector #{n} L untouched");
        assert_eq!(c.read(REG_Q), ARGZERO2_ENTRY + 3, "vector #{n} Q park");
    }
}

// ---------------------------------------------------------------------------
// FIXROOT (INTERPRETER tail, window b0) + TCQBNK00 fall-through
// ---------------------------------------------------------------------------

#[test]
fn fixroot_diff() {
    for (n, a_seed) in A_SAFE.iter().enumerate() {
        let mut c = cpu();
        window(&mut c, Some(0));
        pin_rom(
            &mut c,
            FIXROOT_ENTRY,
            &[0o54154, 0o54155, 0o00002],
        );
        c.write(MPAC, 0o12345);
        c.write(MPAC + 1, 0o54321);
        c.write(REG_A, *a_seed);
        let (mut c, steps) = run_to_return(c, FIXROOT_ENTRY);
        let p = fixroot(*a_seed);
        assert_eq!(c.read(MPAC), p.mpac, "vector #{n} MPAC");
        assert_eq!(c.read(MPAC + 1), p.mpac_1, "vector #{n} MPAC+1");
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(steps, 3, "vector #{n}");
        // trailing `TC Q`: target cell == RegQ -> Q inert (agc_engine.c:2628);
        // run_to_return seeded Q = 0o102.
        assert_eq!(c.read(REG_Q), 0o102, "vector #{n} Q inert");
    }
}

#[test]
fn tcqbnk00_diff() {
    for (n, a_seed) in A_SAFE.iter().enumerate() {
        let mut c = cpu();
        window(&mut c, Some(0));
        pin_rom(&mut c, FIXROOT_ENTRY + 2, &[0o00002]);
        c.write(REG_A, *a_seed);
        let mut c = run_n(c, FIXROOT_ENTRY + 2, 1);
        assert_eq!(tcqbnk00(*a_seed), c.read(REG_A), "vector #{n} A");
        assert_eq!(c.read(0o5), 0o2, "vector #{n} Z");
        // run_n path: no Q seed; `TC Q` target == RegQ -> Q inert (:2628).
        assert_eq!(c.read(REG_Q), 0, "vector #{n} Q inert");
    }
}

// ---------------------------------------------------------------------------
// SVCT3 (WAITLIST, fixed): CCS FLAGWRD2 / TCF TASKOVER x2 / TCF +1
// ---------------------------------------------------------------------------

#[test]
fn svct3_diff() {
    // FLAGWRD2 seeds covering all four ragc ccs arms on the se() image.
    let seeds = [
        0o000000u16, // +0  -> own+2 leg  -> TASKOVER
        0o000001,    // +1  -> own+1 leg  -> TASKOVER, A := 0
        0o000123,    // +   -> own+1 leg  -> TASKOVER, A := A-1
        0o40123,     // -   -> own+3 leg  -> TCF +1 -> 0o5244, A := ^A-1
        0o47777,     // -max -> same - arm
        0o77777,     // -0  -> own+4 (CKIMUSE head), A := 0
    ];
    for (n, seed) in seeds.iter().enumerate() {
        let mut c = cpu();
        pin_rom(
            &mut c,
            SVCT3_ENTRY,
            &[0o10076, 0o15261, 0o15261, 0o15244],
        );
        c.write(FLAGWRD2, *seed);
        let p = svct3(*seed);
        let mut c = run_n(c, SVCT3_ENTRY, p.steps);
        assert_eq!(c.read(0o5), p.z, "vector #{n} Z got {}", oct(c.read(0o5) as usize));
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
    }
}

// ---------------------------------------------------------------------------
// RELINTQ (DISPLAY_INTERFACE, window b10): RELINT / TC Q
// ---------------------------------------------------------------------------

#[test]
fn relintq_diff() {
    for (n, a_seed) in A_SAFE.iter().enumerate() {
        let mut c = cpu();
        window(&mut c, Some(0o10));
        pin_rom(&mut c, RELINTQ_ENTRY, &[0o00003, 0o00002]);
        c.write(REG_A, *a_seed);
        let (mut c, steps) = run_to_return(c, RELINTQ_ENTRY);
        assert_eq!(c.read(REG_A), relintq(*a_seed), "vector #{n} A");
        assert_eq!(steps, 2, "vector #{n}");
        // `TC Q` target == RegQ -> Q inert (agc_engine.c:2628); seed survives.
        assert_eq!(c.read(REG_Q), 0o102, "vector #{n} Q inert");
    }
}

// ---------------------------------------------------------------------------
// SETNADD (PINBALL, fixed): CA NOUNCADR / TCF SETNCADR+1
// ---------------------------------------------------------------------------

#[test]
fn setnadd_diff() {
    // NOUNCADR cell seeds kept inside the non-ts-overflow bands after
    // ragc's CA sign-extension (bit-14 cells clamp the TS EBANK leg).
    for (n, nc) in [0o00000u16, 0o00001, 0o01777, 0o01234, 0o02042, 0o00377]
        .iter()
        .enumerate()
    {
        let mut c = cpu();
        pin_rom(&mut c, SETNADD_ENTRY, &[0o31016, 0o14304]);
        c.write(NOUNCADR, *nc);
        c.write(NOUNADD, 0o12345);
        let low8 = c.read(LOW8_CELL);
        let oct1400 = c.read(OCT1400_CELL);
        let (mut c, steps) = run_to_return(c, SETNADD_ENTRY);
        let p = setnadd(*nc, low8, oct1400);
        assert_eq!(c.read(EBANK_CELL), p.ebank, "vector #{n} EB port");
        assert_eq!(c.read(NOUNADD), p.nounadd, "vector #{n} NOUNADD");
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        // the skipped word is TS NOUNCADR itself — cell must read its seed.
        assert_eq!(c.read(NOUNCADR), *nc, "vector #{n} NOUNCADR stable");
        assert_eq!(steps, 7, "vector #{n}");
    }
}

// ---------------------------------------------------------------------------
// Channel-11 lamp roots (PINBALL, fixed): CA/CS/CAF BITn / EXTEND /
// WOR|WAND DSALMOUT / TC Q
// ---------------------------------------------------------------------------

fn lamp_case(
    name: &'static str,
    entry: u16,
    words: [u16; 4],
    bit_cell: usize,
    port: fn(u16, u16) -> DskyLampOut,
) {
    for (n, ch) in [0o00000u16, 0o00200, 0o077777 & 0o7777, 0o00001, 0o07400]
        .iter()
        .enumerate()
    {
        let mut c = cpu();
        pin_rom(&mut c, entry, &words);
        c.write_io(CHAN11, *ch);
        c.write(REG_A, 0o123456); // clobbered by the CA/CS/CAF
        let bit_word = c.read(bit_cell);
        let (mut c, steps) = run_to_return(c, entry);
        let p = port(bit_word, *ch);
        assert_eq!(c.read(REG_A), p.a, "{name} vector #{n} A");
        assert_eq!(c.read_io(CHAN11), p.chan11, "{name} vector #{n} ch11");
        assert_eq!(steps, 4, "{name} vector #{n} steps");
        // `TC Q` target == RegQ -> Q inert (agc_engine.c:2628); seed survives.
        assert_eq!(c.read(REG_Q), 0o102, "{name} vector #{n} Q inert");
    }
}

#[test]
fn falton_diff() {
    lamp_case(
        "FALTON",
        FALTON_ENTRY,
        [0o34745, 0o00006, 0o05011, 0o00002],
        BIT7_CELL,
        falton,
    );
}

#[test]
fn faltof_diff() {
    lamp_case(
        "FALTOF",
        FALTOF_ENTRY,
        [0o44745, 0o00006, 0o03011, 0o00002],
        BIT7_CELL,
        faltof,
    );
}

#[test]
fn reldspon_diff() {
    lamp_case(
        "RELDSPON",
        RELDAPON_ENTRY,
        [0o34747, 0o00006, 0o05011, 0o00002],
        BIT5_CELL,
        reldspon,
    );
}

#[test]
fn flashon_diff() {
    lamp_case(
        "FLASHON",
        FLASHON_ENTRY,
        [0o34746, 0o00006, 0o05011, 0o00002],
        BIT6_CELL,
        flashon,
    );
}

#[test]
fn flashoff_diff() {
    lamp_case(
        "FLASHOFF",
        FLASHOFF_ENTRY,
        [0o44746, 0o00006, 0o03011, 0o00002],
        BIT6_CELL,
        flashoff,
    );
}

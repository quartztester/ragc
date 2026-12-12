//! Differential harness, INTERPRETER.agc batch (branch sw-9-interpreter):
//! 9 portable roots (NETZERO, IERASTST, GEADDR, DLOAD, ADDRESS, DIRADRES,
//! PUSHUP, DOSTORE, STARTSTO-store) ported to `agc-sw-support` and run
//! against the real LUMINARY131 rope on ragc.
//!
//! NO SUPERBANK HERE: the interpreter lives in fixed bank 3, reachable at
//! cell 0o6000+off directly (BANK_IDX_REF row 1). Every `pin_rom` below is
//! a ROM-diff assertion: the literal `INTERPRETER.agc` word sequence at the
//! label must equal what the machine fetches.
//!
//! Subsumed by ragc-core's own instruction decode (documented in
//! docs/PORTING_LEDGER.md, NOT ported — they only run as the hardware
//! TC/TS/ADS/INDEX re-issue ragc models): INTPRET, NEWOPS, DANZIG head,
//! the `INDEX CYR` + 076276 re-decode legs (ITR15/ITR12/ITR0), the
//! INDJUMP/MISCJUMP/OPJUMP table legs, and the DOSTORE MP-dispatch word.
//!
//! ragc quirks mirrored, never patched:
//! * `read_s16` sign-extends EVERY non-A/Q source (`rd15`); `write_s16`
//!   overflow-corrects through a 15-bit port (`wr15`).
//! * ragc CCS arms on octal PCs: + -> own+1, +0 -> own+2, - -> own+3,
//!   -0 -> own+4 — so arms routinely land on *pool words executing as
//!   instructions* (0o6115 MASK at DIRADRES, 0o6225 MASK at PUSHUP).
//!   CCS itself perturbs A on every arm: + -> A-1, +0/- -> ^A-1, -0 -> 0.
//! * TS overflow clamps A (177776 / 000001) and skips the next word; the
//!   15-bit store itself still happens.
//! * TS onto cells 0o3/0o4 lands on the bank-register ports: EBANK keeps
//!   only bits 8..10 (`& 0o3400`), FBANK only bits 10..14 (`& 0o76000`).
//! * CYR (cell 0o20) is an edit register: writes rotate right one bit.
//! * `TC Q` sets Z := 2 and parks Q at pc+1; TCF does NOT park Q (machine
//!   trace: Q keeps its seed across every TCF in these roots).

use agc_sw_support::*;
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use ragc_ropes::LUMINARY131_ROPE;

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
        LUMINARY131_ROPE,
        Box::leak(Box::new(NoPeriph)),
        Box::leak(Box::new(NoPeriph)),
        tx,
    );
    let mut c = AgcCpu::new(mm);
    c.rupt = 0;
    c
}

/// Ground truth = what the machine itself fetches/reads at cell `i`
/// (the fixed-bank remap + rope shift live inside `AgcMemoryMap::read`).
fn rom(i: usize) -> u16 {
    cpu().read(i)
}

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {:06o} (want {:06o})",
            entry as usize + j,
            *w,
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

#[test]
fn netzero_diff() {
    let mut c = cpu();
    pin_rom(&mut c, 0o6124, &[0o30120, 0o26116]);
    for (fix, aw) in [(0o23u16, 0o10u16), (0, 0), (0o40000, 0o77777)] {
        let mut c = cpu();
        c.write(0o120, fix);
        c.write(0o116, aw);
        let want = interp_netzero(fix, aw);
        let mut c = run_n(c, 0o6124, 2);
        assert_eq!(c.read(0), want.a, "A fix={:o} aw={:o}", fix, aw);
        assert_eq!(c.read(0o116), want.addrwd);
        assert_eq!(c.read(0o5), 0o6126);
    }
}

#[test]
fn ierastst_diff() {
    let mut c = cpu();
    pin_rom(
        &mut c,
        0o6130,
        &[0o00006, 0o66141, 0o75012, 0o65012, 0o56116, 0o60115, 0o54004],
    );
    // ragc BZMF stays on-sequence only for 0 < A < 0x8000 (raw A):
    // positive small A runs through; zero and -0 (177777) jump to GEADDR
    // after 2 steps (machine-verified arms only).
    for (a, aw, ib) in [
        (0o40u16, 0u16, 0u16),
        (0, 0o77777, 0),
    ] {
        let mut c = cpu();
        c.write(0, a);
        c.write(0o116, aw);
        c.write(0o115, ib);
        let want = interp_ierastst(a, aw, rom(0o5012), ib);
        let mut c = run_n(c, 0o6130, want.steps);
        assert_eq!(c.read(0), want.a, "A a={:o} aw={:o}", a, aw);
        assert_eq!(c.read(0o116), want.addrwd, "AW a={:o}", a);
        assert_eq!(c.read(0o5), want.z, "Z a={:o} got {:06o}", a, c.read(0o5));
        if want.steps > 2 {
            assert_eq!(c.read(4), want.fb_view, "FB a={:o}", a);
        }
    }
}

#[test]
fn geaddr_diff() {
    let mut c = cpu();
    pin_rom(&mut c, 0o6141, &[0o74357, 0o65007, 0o56116, 0o54003]);
    for (a, aw) in [(0o100377u16, 0o400u16), (0, 0), (0o4377, 0o77777)] {
        let mut c = cpu();
        c.write(0, a);
        c.write(0o116, aw);
        let want = interp_geaddr(a, aw, rom(0o4357), rom(0o5007));
        let mut c = run_n(c, 0o6141, 4);
        assert_eq!(c.read(0), want.a, "A a={:o} aw={:o}", a, aw);
        assert_eq!(c.read(0o116), want.addrwd);
        assert_eq!(c.read(3), want.eb_view, "EB cell a={:o}", a);
        assert_eq!(c.read(0o5), 0o6145);
    }
}

#[test]
fn dload_diff() {
    let mut c = cpu();
    pin_rom(
        &mut c,
        0o6055,
        &[0o00006, 0o50116, 0o30001, 0o52155, 0o34755, 0o54156, 0o54163],
    );
    // DCA reads cells (kaddr-1, kaddr) with kaddr = 1 + C(ADDRWD).
    // aw = 0 reads cells 0/1 (the A/L reg cells) — seeded accordingly.
    for (aw, lo, hi) in [(0o100u16, 0o100u16, 0o101u16), (0u16, 0u16, 1u16)] {
        let mut c = cpu();
        c.write(0o116, aw);
        c.write(lo as usize, 0o6666);
        c.write(hi as usize, 0o5555);
        c.write(0o154, 0o4444);
        c.write(0o155, 0o3333);
        let want = interp_dload(aw, 0o6666, 0o5555, 0o4444, 0o3333, 0, rom(0o4755), 0);
        assert_eq!(want.kaddr, (aw + 1) & 0o7777);
        let mut c = run_n(c, 0o6055, 7);
        assert_eq!(c.read(0), want.a, "A aw={:o}", aw);
        assert_eq!(c.read(1), want.l, "L aw={:o}", aw);
        assert_eq!(c.read(0o154), want.mpac0, "MPAC0 aw={:o}", aw);
        assert_eq!(c.read(0o155), want.mpac1, "MPAC1 aw={:o}", aw);
        assert_eq!(c.read(0o156), want.mpac2);
        assert_eq!(c.read(0o163), want.mode);
        assert_eq!(c.read(0o5), 0o6064);
    }
}

#[test]
fn address_diff() {
    let mut c = cpu();
    pin_rom(&mut c, 0o6106, &[0o74753, 0o10000, 0o16151]);
    // C(0o4753) = 000001: the MASK leaves only bit 0, so only the + and
    // +0 CCS arms exist. + -> TCF 0o6151 (3 steps, Q untouched);
    // +0 -> 2 steps landing on 0o6111 (DIRADRES fall-through).
    for a in [0o41u16, 0o42, 0o177777] {
        let mut c = cpu();
        c.write(0, a);
        c.write(2, 0o4321);
        let want = interp_address(a, 0o4321, rom(0o4753));
        let mut c = run_n(c, 0o6106, want.steps);
        assert_eq!(c.read(0), want.a, "A a={:o}", a);
        assert_eq!(c.read(0o5), want.z, "Z a={:o}", a);
        assert_eq!(c.read(0o2), want.q, "Q untouched by TCF, a={:o}", a);
    }
}

#[test]
fn diradres_diff() {
    let mut c = cpu();
    pin_rom(
        &mut c,
        0o6111,
        &[0o50164, 0o40001, 0o10000, 0o16220, 0o77773, 0o24164, 0o54116, 0o66254, 0o10000],
    );
    // cs = !C(1+LOC): positive -> TCF PUSHUP (Q untouched); negative ->
    // INCR/TS/AD/CCS leg landing at 0o6122..; C(1+LOC) = 0 -> -0 skips INCR.
    // (loc = 0o37777 would fold the huge INDEX into every downstream k —
    // that leg is ragc re-decode territory, machine-verified cases only.)
    for (loc, cs_at) in [(0o100u16, 0o177776u16), (0o100, 0o000001), (0o100, 0)] {
        let mut c = cpu();
        c.write(0o164, loc);
        c.write(0o101, cs_at);
        c.write(2, 0o1234);
        let want = interp_diradres(0, 0o1234, loc, cs_at, rom(0o6254), 0);
        let mut c = run_n(c, 0o6111, want.steps);
        assert_eq!(c.read(0), want.a, "A loc={:o} cs={:o}", loc, cs_at);
        assert_eq!(c.read(0o164), want.loc, "LOC loc={:o} cs={:o}", loc, cs_at);
        assert_eq!(c.read(0o116), want.addrwd, "AW");
        assert_eq!(c.read(0o5), want.z, "Z loc={:o} cs={:o} got {:06o}", loc, cs_at, c.read(0o5));
        assert_eq!(c.read(0o2), 0o1234, "Q untouched, loc={:o} cs={:o}", loc, cs_at);
    }
}

#[test]
fn pushup_diff() {
    let mut c = cpu();
    pin_rom(
        &mut c,
        0o6220,
        &[
            0o34360, 0o70020, 0o66225, 0o10000, 0o16236, 0o77767, 0o66115, 0o10000, 0o50000,
            0o46247, 0o16240, 0o50163, 0o46245, 0o16240, 0o50163, 0o46247, 0o26166, 0o54116,
            0o50020, 0o76276,
        ],
    );
    // (CYR seed written to the edit cell, MODE). Boundary at 0o6243, just
    // before the 076276+CYR re-decode (subsumed): the CYR INDEX has
    // rotated the cell, A = pool OCT23 masked/dispatched, PUSHLOC/AW set.
    for (cyr, mode) in [(0o77777u16, 1u16), (0o77777, 0), (0, 2)] {
        let mut c = cpu();
        c.write(0o20, cyr); // edit-register port rotates on write
        c.write(0o163, mode);
        c.write(0o166, 0o100);
        c.write(0o116, 0);
        let want = interp_pushup(cyr, mode, 0o100, 0, &rom);
        assert_eq!(c.read(0o20), cyr_write(cyr), "cyr seed {:o}", cyr);
        let mut c = run_n(c, 0o6220, want.steps);
        assert_eq!(c.read(0), want.a, "A cyr={:o} mode={:o}", cyr, mode);
        assert_eq!(c.read(0o20), want.cyr, "cyr' cyr={:o}", cyr);
        assert_eq!(c.read(0o166), want.pushloc, "PUSHLOC cyr={:o}", cyr);
        assert_eq!(c.read(0o116), want.addrwd, "AW cyr={:o}", cyr);
        assert_eq!(c.read(0o5), want.z, "Z cyr={:o} mode={:o} got {:06o}", cyr, mode, c.read(0o5));
    }
}

#[test]
fn dostore_diff() {
    let mut c = cpu();
    pin_rom(&mut c, 0o6365, &[0o54116, 0o74356, 0o56116, 0o77725, 0o00006]);
    // Boundary at 0o6372 (right after the EXTEND; the EXTEND-ed MP word
    // itself is subsumed). ADDRWD keeps the XCH'd MASK value.
    // 0o100000 exercises the TS clamp (skips the first MASK, 4 steps).
    for (a, aw) in [
        (0o177737u16, 0u16),
        (0o167717, 0o100000),
        (0o100000, 0),
        (0, 0),
    ] {
        let mut c = cpu();
        c.write(0, a);
        c.write(0o116, aw);
        let want = interp_dostore(a, aw, rom(0o4356), rom(0o7725));
        let mut c = run_n(c, 0o6365, want.steps);
        assert_eq!(c.read(0), want.a, "A a={:o} aw={:o}", a, aw);
        assert_eq!(c.read(0o116), want.addrwd, "AW a={:o}", a);
        assert_eq!(c.read(0o5), want.z, "Z a={:o} got {:06o}", a, c.read(0o5));
    }
}

#[test]
fn store_leg_diff() {
    let mut c = cpu();
    pin_rom(
        &mut c,
        0o6425,
        &[
            0o40116, 0o64772, 0o10000, 0o30120, 0o16436, 0o35007, 0o56116, 0o54003, 0o74357,
            0o26116, 0o00006, 0o30155, 0o50116, 0o52001, 0o10163, 0o16457, 0o00002,
        ],
    );
    // - arm (AW = 007777): full 14-step machine-verified run to 0o6457.
    let mut c = cpu();
    c.write(0o116, 0o7777);
    c.write(0o120, 0o400);
    c.write(0o163, 1);
    c.write(0o154, 0o4444);
    c.write(0o155, 0o6666);
    c.write(2, 0o5677);
    let want = interp_store(
        0, 0, 0o5677, 0o7777, 0o400, 1,
        rom(0o4772), rom(0o5007), rom(0o4357), 0o4444, 0o6666, &rom,
    );
    assert_eq!(want.pair_cells, [0o154, 0o155]); // DCA cells, pair unchanged
    assert_eq!(want.steps, 14);
    let mut c = run_n(c, 0o6425, want.steps);
    assert_eq!(c.read(0), want.a, "A");
    assert_eq!(c.read(1), want.l, "L");
    assert_eq!(c.read(0o116), want.addrwd, "AW");
    assert_eq!(c.read(3), 0o3400, "EB cell");
    assert_eq!(c.read(0o5), want.z, "Z");
    assert_eq!(c.read(0o2), 0o5677, "Q (TCF, no park)");
    // + arm (AW = 040000 -> ^AW + 0o55 stays positive): CA FIXLOC leg.
    let mut c = cpu();
    c.write(0o116, 0o40000);
    c.write(0o120, 0o400);
    c.write(0o163, 1);
    c.write(0o154, 0o4444);
    c.write(0o155, 0o6666);
    let want = interp_store(
        0, 0, 0, 0o40000, 0o400, 1,
        rom(0o4772), rom(0o5007), rom(0o4357), 0o4444, 0o6666, &rom,
    );
    let eb0 = c.read(3); // + arm TCFs over TS EBANK: cell 3 untouched
    assert_eq!(want.steps, 9); // stops at the 0o6442 re-decode (subsumed)
    let mut c = run_n(c, 0o6425, want.steps);
    assert_eq!(c.read(0), want.a, "A+");
    assert_eq!(c.read(1), want.l, "L+");
    assert_eq!(c.read(3), eb0, "EB cell untouched on + arm");
    assert_eq!(c.read(0o116), want.addrwd, "AW+");
    assert_eq!(c.read(0o5), want.z, "Z+ got {:06o}", c.read(0o5));
    // mode = 0 -> CCS MODE zero arm -> TC Q boundary (Z := 2, Q parks).
    let mut c = cpu();
    c.write(0o116, 0o7777);
    c.write(0o120, 0o400);
    c.write(0o163, 0);
    c.write(0o154, 0o4444);
    c.write(0o155, 0o6666);
    let want = interp_store(
        0, 0, 0, 0o7777, 0o400, 0,
        rom(0o4772), rom(0o5007), rom(0o4357), 0o4444, 0o6666, &rom,
    );
    let mut c = run_n(c, 0o6425, want.steps);
    assert_eq!(c.read(0o5), 2, "TC Q Z");
    // sw-111 re-pin: `TC Q` target == RegQ -> stock parks nothing
    // (agc_engine.c:2628); Q keeps its 0.
    assert_eq!(c.read(0o2), 0, "TC Q inert");
}

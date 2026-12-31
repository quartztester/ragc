//! sw-87 batch-56 differential: GOODEND-tail slab + GSELECT
//! (IMU_MODE_SWITCHING_ROUTINES.agc b0o7).
//! Pool hygiene: GOODEND-tail has NO symtab label (resolved by rom PATS +
//! the GOODEND wake-chain `TC JOBWAKE` park Q=0o3673 as entry proof);
//! GSELECT is not a PORTED dict key in scripts/porting_ledger.py (MIN+/MIN-
//! are data-label-culled neighbours, never entered here). Comanche055:
//! GOODEND-tail word-verbatim; GSELECT section SHARED VERBATIM (25 words,
//! zero diff). No-op EXIT masked-leg rule honored: every leg asserts Z.

use agc_sw_support::{goodendtail, gselect};
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 { 0 }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 { 0 }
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
    c.write(0o4, bank << 10);
    for (j, w) in words.iter().enumerate() {
        assert_eq!(c.read(entry as usize + j), *w,
            "SELFCHECK ROM cell 0o{:o}", entry as usize + j);
    }
    c.update_pc(entry);
    c
}
/// Independent INDEX-fold mirror (engine-verified s15_add form).
fn s15f(ir: u16, idx: u16) -> u16 {
    let mut r = ir as u32 + idx as u32;
    if r & 0o100000 != 0 { r += 1; }
    (r & 0o77777) as u16
}
macro_rules! ck {
    ($tag:expr, $name:expr, eng $e:expr, port $p:expr) => {
        assert_eq!($e, $p, "{} {}: eng {:06o}/{:04X} port {:06o}/{:04X}",
            $tag, $name, $e, $e, $p, $p);
    };
}

// ---------------------------------------------------------------------------
// GOODEND-tail slab @b0o7:0o3673..0o3676 (COMANCHE SHARED VERBATIM):
// CS RUPTREG3 / INDEX LOCCTR / ADS LOC(0o164+fold) / TCF TASKOVER.
// Entry proof: TC JOBWAKE at 0o3672 parks Q=0o3673 -> JOBWAKE TC Q
// return-dispatch raw-lands here. 4 steps, Z = 0o5261 raw land.
// ---------------------------------------------------------------------------
const SLAB_W: [u16; 4] = [0o040072, 0o050064, 0o026164, 0o015261];

#[test]
fn goodendtail_diff() {
    // (tag, RUPTREG3 seed, LOCCTR raw seed, LOC base)
    for (tag, ru3, lc) in [("s0", 0o000000u16, 0o000000u16),
                           ("s1", 0o012345u16, 0o000002u16),
                           ("s2", 0o077777u16, 0o077776u16)] {
        let mut c = win(0o7, 0o3673, &SLAB_W);
        c.write(0o072, ru3);
        c.write(0o064, lc);
        // skew-pattern LOC window so a fold-address slip dies on loc.
        for off in 0..8u16 { c.write(0o0160 + off as usize, 0o0040 + off); }
        c.write(REG_A, 0o44444); c.write(REG_L, 0o05555);
        c.write(REG_Q, 0o06666);
        let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let locv = c.read(p_k(lc) as usize); // PRE-run cell (ADS writes it)
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o3673..=0o3676).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 8, "{tag}: runaway");
        }
        let p = goodendtail(l0, q0, ru3, lc, locv);
        ck!(tag, "k",  eng s15f(0o26164, lc) & 0o1777, port p.ads_k);
        ck!(tag, "a",  eng c.read(REG_A), port p.a);
        ck!(tag, "l",  eng c.read(REG_L), port p.l);
        ck!(tag, "q",  eng c.read(REG_Q), port p.q);
        ck!(tag, "z",  eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "loc", eng c.read(p.ads_k as usize), port p.loc);
        assert_eq!(p.z, 0o5261, "{tag}: TASKOVER raw land");
    }
}
// Port-side address used only to fetch the pre-run cell for the port call.
fn p_k(lc: u16) -> u16 {
    let mut r = 0o26164u32 + lc as u32;
    if r & 0o100000 != 0 { r += 1; }
    (r & 0o77777) as u16 & 0o1777
}

// ---------------------------------------------------------------------------
// GSELECT @b0o7:0o3424..0o3454 (COMANCHE SHARED VERBATIM): INDEX Q / CAF 0
// (reg-index load) / TS ITEMP4 / MASK SEVEN / AD BIT13 / ADS LGYRO /
// TS EBANK / MASK LOW8 / TS ITEMP1 / CS SEVEN / MASK ITEMP1 / TS ITEMP4 /
// EXTEND / INDEX ITEMP1 / DCA(1400+it1 pair) / DXCH RUPTREG1 /
// CCS RUPTREG1 arm table (pos->TCF MAJ+ 0o3460; zero->skip TCF, run TCF +2
// landing CCS RUPTREG2; neg->TCF MAJ- 0o3600; -0->CCS RUPTREG2) then
// MIN+ 0o3455 / STRTGYR2 0o3402 / MIN- 0o3575 / STRTGYR2 raw lands.
// ---------------------------------------------------------------------------
const GS_W: [u16; 25] = [0o050002, 0o030000, 0o054064, 0o074757, 0o064737,
                         0o027311, 0o054003, 0o074357, 0o054061, 0o044757,
                         0o070064, 0o054064, 0o000006, 0o050061, 0o031401,
                         0o052071, 0o010070, 0o013460, 0o013450, 0o013600,
                         0o010071, 0o013455, 0o013402, 0o013575, 0o013402];

/// pre-seed value into all 8 EBANK window slots (sw-41 trick).
fn seed_win8(c: &mut AgcCpu<'static>, cell: usize, v: u16) {
    for e in 0..8u16 {
        c.write(3, e);
        c.write(3, e << 8);
        // At EB=0 the window is the Erasable[0] array itself (fix5 stock
        // aliasing), so cells 0o00-0o37 there are the register/edit/timer
        // plane -- seeding those would clobber FB/BB/Z.  The rope never
        // reads them through the window (DCA/INDEX/RUPTREG are direct
        // cells >= 0o40), so skip that leg.
        if e != 0 || (cell & 0o377) >= 0o40 {
            c.write(cell, v);
        }
    }
    c.write(3, 0);
}

#[test]
fn gselect_diff() {
    let seeds = [
        // (tag, q, a0, lseed, r70, r71, r72, lgyro)
        ("g-pos",  0u16, 0o04000u16, 0o12345u16, 0o00020u16, 0o00010u16, 0o00005u16, 0o10000u16),
        ("g-zero", 0, 0o04000, 0o12345, 0o00020, 0o00000, 0o00005, 0o10000),
        ("g-neg",  0, 0o04000, 0o12345, 0o00020, 0o04010, 0o00005, 0o10000),
        ("g-m0",   0, 0o04000, 0o12345, 0o00020, 0o077777, 0o00005, 0o10000),
        ("g-zz",   0, 0o04000, 0o12345, 0o00020, 0o00000, 0o00000, 0o10000),
        ("g-zneg", 0, 0o04000, 0o12345, 0o00020, 0o00000, 0o04010, 0o10000),
        ("g-zm0",  0, 0o04000, 0o12345, 0o00020, 0o00000, 0o077777, 0o10000),
        ("g-m0p",  0, 0o04000, 0o12345, 0o00020, 0o077777, 0o00005, 0o10000),
        ("g-m0n",  0, 0o04000, 0o12345, 0o00020, 0o077777, 0o04010, 0o10000),
        ("g-m0m",  0, 0o04000, 0o12345, 0o00020, 0o077777, 0o077777, 0o10000),
        ("g-l",    1, 0o44444, 0o05555, 0o00020, 0o00010, 0o00005, 0o10000),
        ("g-q",    2, 0o44444, 0o05555, 0o00020, 0o00010, 0o00005, 0o10000),
        // TS ITEMP4 clamp arm (CA-of-A raw A in 0o40000 band): MASK skipped.
        ("g-cl2",  0, 0o45000, 0o12345, 0o00020, 0o00010, 0o00005, 0o10000),
        // TS EBANK clamp arm via LGYRO AD into 0o40000 band: MASK LOW8 skip.
        ("g-cl6",  0, 0o04000, 0o12345, 0o00020, 0o00010, 0o00005, 0o37760),
    ];
    let (seven, bit13, low8) = {
        let mut c = cpu();
        (c.read(0o4757), c.read(0o4737), c.read(0o4357))
    };
    for (tag, q, a0, ls, r70s, r71s, r72s, lgy) in seeds {
        let mut c = win(0o7, 0o3424, &GS_W);
        // uniform DCA-pair seed across the reachable EB window FIRST:
        // AgcRam writes alias the ebank-base-0 window onto low era cells.
        c.write(0o1377, 0o25000);
        for off in 0..0o200u16 { seed_win8(&mut c, 0o1400 + off as usize, 0o25000); }
        for off in 0o200..0o400u16 { c.write(0o1400 + off as usize, 0o25000); }
        c.write(0o070, r70s); c.write(0o071, r71s); c.write(0o072, r72s);
        c.write(0o1311, lgy);
        c.write(REG_A, a0); c.write(REG_L, ls); c.write(REG_Q, q);
        let a0v = c.read(REG_A); let l0v = c.read(REG_L); let q0v = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o3424..=0o3454).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 30, "{tag}: runaway");
        }
        let k_eng = (s15f(0o31401, c.read(0o061)) & 0o7777) - 1;
        // r72s seeds cell 0o072 with per-vector-different values: the
        // WORD-TRUTH second-CCS reads cell 0o071, so r72 is invisible
        // (engine agrees across all g-z*/g-m0* vectors, asserted by a/l/z).
        let p = gselect(a0v, l0v, q0v, r70s, r71s, lgy,
                        seven, bit13, low8, 0o25000, 0o25000);
        ck!(tag, "k",  eng k_eng, port p.dca_k);
        ck!(tag, "a",  eng c.read(REG_A), port p.a);
        ck!(tag, "l",  eng c.read(REG_L), port p.l);
        ck!(tag, "q",  eng c.read(REG_Q), port p.q);
        ck!(tag, "z",  eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "it4", eng c.read(0o064), port p.it4b);
        ck!(tag, "it1", eng c.read(0o061), port p.it1);
        ck!(tag, "lgy", eng c.read(0o1311), port p.lgyro);
        ck!(tag, "r70", eng c.read(0o070), port p.r70);
        ck!(tag, "r71", eng c.read(0o071), port p.r71);
        assert!(matches!(p.z, 0o3460 | 0o3600 | 0o3455 | 0o3402 | 0o3575),
                "{tag}: unexpected Z {:o}", p.z);
    }
}

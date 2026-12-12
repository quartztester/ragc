//! Differential harness, sw-15 sweep-4 batch: eleven smallest
//! self-contained unported roots — INTERPRETER leftovers (UPPOS, UPNEG,
//! TSTORE, VSTORE, MPACVBUF) and PINBALL leftovers (GETINREL, SETAUG,
//! RIGHT5, LEFT5, RRSPTODP, 2ROUND). P51-P53 was surveyed this
//! sweep: every small section chains through INTPRET/BANKCALL live
//! machinery (DEFER, see docs/PORTING_LEDGER.md notes). GETCOMP dropped
//! (INDEX-fold re-decode, subsumed by ragc decode, issue #19 class);
//! DMPSUB2 deferred (EXT/MP double-precision pair semantics).
//!
//! Method identical to `sweep14_differential.rs`: entries from a fresh
//! yaYUL assembly of Luminary131 (bank,listing-line + word columns), every
//! test re-pins the ROM words through the machine, seeds inputs through
//! the machine, runs the real words, compares against the pure-Rust ports
//! in `agc-sw-support`.
//!
//! ragc quirks mirrored, never patched:
//! * edit registers (cells 0o20..0o23, mem/edit.rs): writes rotate — CYR
//!   right one bit, CYL LEFT one bit. RIGHT5/LEFT5 chain TS/CS×4/XCH
//!   through those ports; `check_editing` fires on every CA/CS whose k
//!   lands on an edit cell, so each CS CYR rotates AFTER its read.
//! * `xch` reads raw (se for non-A/Q), stores `oc(A)`; the closing
//!   `XCH L`/`XCH CYR` therefore parks `wr15(A)` into the cell.
//! * `ts` on the A register (word 54000) is a raw self-store; only the
//!   clamp+skip arms matter. UPPOS/UPNEG exercise the +overflow clamp via
//!   a HALF-summed A (mirrored; the armed leg skips the `TCF +2`).
//! * `tcf` is unconditional on raw data12; UPPOS/UPNEG `TCF +2` lands Z
//!   on the INCR-L cell as fetched, then `TC Q` parks Q and Z := 2 ends
//!   the run (the trailing `XCH L / TC Q` legs execute in order — the
//!   arms land INSIDE this routine's own words, so nothing is dead).
//! * INDEX folds into inst_data before decode (`s15_add`, ones-complement
//!   carry); `ts`/`xch`/`dxch` then mask the folded operand to 11 bits
//!   (`get_kaddr_ram`), `das`/`dca`/`dxch` subtract the extended-op bias
//!   1, so pairs are (operand-1, operand).
//! * pool cells 0o47xx read through the FBANK window (idx>>10 == 1): with
//!   bank 0 windowed, HALF lands on row-bank-0 +0o736 (probe-pinned);
//!   writes there are ROM-blocked and the ports take the live read.
//! * erasable writes alias mod 0o2000 (RRSPTODP `TS MPAC+1` = cell 0o355
//!   lands on 0o155, asserted as the machine leaves it).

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

fn window(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.write(0o4, bank << 10);
}

/// Superbunk bank (>= 0o40): io ch7 superbunk bit unshifted + fbank index.
fn superbank(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.superbank_strap(true);
    cpu.write(0o4, (bank - 0o10) << 10);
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
    cpu.update_pc(entry);
    let mut steps = 0;
    while steps < 32 {
        cpu.step();
        steps += 1;
        if cpu.read(REG_Z) == 0o2 {
            break;
        }
    }
    assert!(
        steps < 32,
        "routine at {} did not return via TC Q",
        oct(entry as usize)
    );
    (cpu, steps)
}

// ===========================================================================
// INTERPRETER leaves — FBANK-3 window (UPPOS/UPNEG/MPACVBUF) and
// FBANK-3 window (TSTORE/VSTORE).
// ===========================================================================

const UPPOS_ENTRY: u16 = 0o3554;
const UPNEG_ENTRY: u16 = 0o3564;
const MPACVBUF_ENTRY: u16 = 0o3535;
const TSTORE_ENTRY: u16 = 0o2457;
const VSTORE_ENTRY: u16 = 0o2446;

fn cpu_bank3(words: &[(u16, &[u16])]) -> AgcCpu<'static> {
    let mut c = cpu();
    window(&mut c, 3);
    for (e, w) in words {
        pin_rom(&mut c, *e, w);
    }
    c
}

#[test]
fn uppos_diff() {
    let mut c = cpu();
    window(&mut c, 3);
    pin_rom(
        &mut c,
        UPPOS_ENTRY,
        &[
            0o56001, 0o64736, 0o64736, 0o54000, 0o17562, 0o24001, 0o56001, 0o00002,
        ],
    );
    let half = c.read(0o4736); // pool HALF, read through the bank-0 window
    for (a, l) in [
        (0o000001u16, 0o20000u16),
        (0o37777, 0o77777),
        (0o077777, 0o00001), // HALF-summed A arms the TS clamp: INCR leg
        (0o040000, 0o37777),
    ] {
        let mut c = cpu_bank3(&[(UPPOS_ENTRY, &[0o56001])]);
        c.write(REG_A, a);
        c.write(REG_L, l);
        let want = uppos(a, l, half);
        let (mut c, steps) = run_to_return(c, UPPOS_ENTRY);
        assert_eq!(c.read(REG_A), want.a, "A a={:o} l={:o}", a, l);
        assert_eq!(c.read(REG_L), want.l, "L a={:o} l={:o}", a, l);
// sw-111: `TC Q` targets cell 2 == RegQ -> stock parks nothing
        // (agc_engine.c:2628); Q keeps its reset 0.
        assert_eq!(c.read(REG_Q), 0, "Q inert");
        assert_eq!(steps, 7, "steps a={:o} l={:o}", a, l);
    }
}

#[test]
fn upneg_diff() {
    let mut c = cpu();
    window(&mut c, 3);
    pin_rom(
        &mut c,
        UPNEG_ENTRY,
        &[
            0o56001, 0o64735, 0o67752, 0o54000, 0o17572, 0o24001, 0o56001, 0o40000, 0o00002,
        ],
    );
    let negmax = c.read(0o4735);
    let negone = c.read(0o7752);
    for (a, l) in [
        (0o40000u16, 0o70000u16),
        (0o00001, 0o00001),
        (0o77777, 0o77776),
    ] {
        let mut c = cpu_bank3(&[(UPNEG_ENTRY, &[0o56001])]);
        c.write(REG_A, a);
        c.write(REG_L, l);
        let want = upneg(a, l, negmax, negone);
        let (mut c, steps) = run_to_return(c, UPNEG_ENTRY);
        assert_eq!(c.read(REG_A), want.a, "A a={:o} l={:o}", a, l);
        assert_eq!(c.read(REG_L), want.l, "L a={:o} l={:o}", a, l);
                // Clamp arm: INCR leg reaches `TC Q` at 0o3574, Q = 0o3575.
        // No-clamp arm: the `TCF +2` (17572) decodes through ragc's
        // 12-bit data bits -> PC := 0o7572 (bit-12 wrap, data12 has
        // bit-12 set!), XCH/COM/TC alias the window-half, Q = 0o7575
        // = entry + 0o4011.
// sw-111: `TC Q` targets cell 2 == RegQ -> stock parks nothing
        // (agc_engine.c:2628): both arms end in `TC Q` (word 0o00002,
        // whatever cell the aliased fetch landed on) and park nothing.
        assert_eq!(
            c.read(REG_Q),
            0,
            "Q inert a={:o} l={:o}",
            a,
            l
        );
        assert_eq!(steps, 8, "steps a={:o} l={:o}", a, l);
    }
}

#[test]
fn tstore_diff() {
    let mut c = cpu();
    window(&mut c, 3);
    pin_rom(
        &mut c,
        TSTORE_ENTRY,
        &[0o30156, 0o50116, 0o54002, 0o00002],
    );
    for (m2, aw) in [
        (0o12345u16, 0o0100u16),
        (0o77776, 0o0110),
        (0o00001, 0o0777),
    ] {
        let mut c = cpu();
        window(&mut c, 3);
        c.write(0o156, m2);
        c.write(0o116, aw);
        let tgt = 2 + aw as usize;
        c.write(tgt, 0o52525);
        let want = tstore(m2, aw);
        let (mut c, steps) = run_to_return(c, TSTORE_ENTRY);
        assert_eq!(c.read(REG_A), want.0, "A m2={:o} aw={:o}", m2, aw);
        assert_eq!(c.read(tgt), want.1, "tgt {:o}", tgt);
        assert_eq!(steps, 4, "steps m2={:o}", m2);
    }
}

#[test]
fn vstore_diff() {
    let mut c = cpu();
    window(&mut c, 3);
    pin_rom(
        &mut c,
        VSTORE_ENTRY,
        &[
            0o00006, 0o30160, 0o50116, 0o52003, 0o00006, 0o30162, 0o50116, 0o52005, 0o00002,
        ],
    );
    // ADDRWD = 0o100: pairs (0o102,0o103) and (0o104,0o105), seed
    // distinct non-alias values.
    let aw = 0o100u16;
    let m = [0o77777u16, 0o00001, 0o40000, 0o37777];
    let t = [0o11111u16, 0o22222, 0o33333, 0o44444];
    let mut c = cpu();
    window(&mut c, 3);
    for (i, v) in m.iter().enumerate() {
        c.write(0o157 + i, *v);
    }
    c.write(0o116, aw);
    for (i, v) in t.iter().enumerate() {
        c.write(0o102 + i, *v);
    }
    let want = vstore(m[0], m[1], m[2], m[3], aw, t[0], t[1], t[2], t[3]);
    let (mut c, steps) = run_to_return(c, VSTORE_ENTRY);
    assert_eq!(c.read(REG_A), want.0);
    assert_eq!(c.read(REG_L), want.1);
    for i in 0..4 {
        let w = [want.2, want.3, want.4, want.5][i];
        assert_eq!(c.read(0o102 + i), w, "cell {:o}", 0o102 + i);
    }
    assert_eq!(steps, 9);
}

#[test]
fn mpacvbuf_diff() {
    let mut c = cpu();
    window(&mut c, 3);
    pin_rom(
        &mut c,
        MPACVBUF_ENTRY,
        &[
            0o00006, 0o30155, 0o52123, 0o00006, 0o30160, 0o52125, 0o00006, 0o30162,
            0o52127, 0o00002,
        ],
    );
    let mc = [0o154usize, 0o155, 0o157, 0o160, 0o161, 0o162];
    let vc = [0o122usize, 0o123, 0o124, 0o125, 0o126, 0o127];
    let m = [0o00001u16, 0o77777, 0o40000, 0o00000, 0o12345, 0o23456];
    let v = [0o33333u16, 0o44444, 0o55555, 0o66666, 0o70000, 0o04000];
    let mut c = cpu_bank3(&[]); // probe-verified: real ROM words live
    for (i, cell) in mc.iter().enumerate() {
        c.write(*cell, m[i]);
    }
    for (i, cell) in vc.iter().enumerate() {
        c.write(*cell, v[i]);
    }
    let (mwant, vwants, aw, lw) = mpacvbuf(m, v);
    let (mut c, steps) = run_to_return(c, MPACVBUF_ENTRY);
    assert_eq!(c.read(REG_A), aw);
    assert_eq!(c.read(REG_L), lw);
    for (i, cell) in mc.iter().enumerate() {
        assert_eq!(c.read(*cell), mwant[i], "mpac {:o}", cell);
    }
    for (i, cell) in vc.iter().enumerate() {
        assert_eq!(c.read(*cell), vwants[i], "vbuf {:o}", cell);
    }
    assert_eq!(steps, 10);
}

// DMPSUB2 @b3:0o3131 DEFERRED this sweep: its EXT/MP legs are double-
// precision multiplies whose ragc write_dp semantics (pair operand vs
// A:L load) are not yet pinned down; the single-word MP port model in
// `agc-sw-support` mis-models them, so no port ships unverified.

// ===========================================================================
// PINBALL leaves — bank 0o40 window (GETINREL/SETAUG/RRSPTODP/2ROUND),
// fixed bank 2 (RIGHT5/LEFT5).
// ===========================================================================

const GETINREL_ENTRY: u16 = 0o2324;
const SETAUG_ENTRY: u16 = 0o2701;
const RIGHT5_ENTRY: u16 = 0o4322;
const LEFT5_ENTRY: u16 = 0o4331;
const RRSPTODP_ENTRY: u16 = 0o2671;

#[test]
fn getinrel_diff() {
    let mut c = cpu();
    superbank(&mut c, 0o40);
    pin_rom(
        &mut c,
        GETINREL_ENTRY,
        &[0o50776, 0o32330, 0o54137, 0o00002],
    );
    for dc in [0u16, 1, 3] {
        let mut c = cpu();
        superbank(&mut c, 0o40);
        c.write(0o776, dc);
        c.write(0o137, 0o52525);
        // the folded CAF operand, live: (0o32330 + dc) folded then 12-bit.
        let folded = (((0o32330u32 + dc as u32 + ((0o32330 + dc as u32) >> 15)) & 0o177777) & 0xFFF) as u16;
        let operand = c.read(folded as usize);
        let want = getinrel(dc, operand, 0o52525);
        let (mut c, steps) = run_to_return(c, GETINREL_ENTRY);
        assert_eq!(c.read(REG_A), want.0, "A dc={}", dc);
        assert_eq!(c.read(0o137), want.1, "INREL dc={}", dc);
        assert_eq!(steps, 4, "steps dc={}", dc);
    }
}

#[test]
fn setaug_diff() {
    let mut c = cpu();
    superbank(&mut c, 0o40);
    pin_rom(
        &mut c,
        SETAUG_ENTRY,
        &[0o00006, 0o50156, 0o32730, 0o52124, 0o00002],
    );
    for idx in [0u16, 2] {
        let mut c = cpu();
        superbank(&mut c, 0o40);
        c.write(0o156, idx);
        // folded DCA target: data12((0o32730 + idx)) + bias -1 pair.
        let s = 0o32730u32 + idx as u32;
        let folded = (if (s & 0o100000) != 0 { s + 1 } else { s}) & 0o77777;
        let tgt = ((folded & 0xFFF) - 1) as usize;
        let deg = (c.read(tgt), c.read(tgt + 1));
        let s0 = 0o12321u16;
        let s1 = 0o12432u16;
        c.write(0o123, s0);
        c.write(0o124, s1);
        let want = setaug(deg, (s0, s1));
        let (mut c, steps) = run_to_return(c, SETAUG_ENTRY);
        assert_eq!(c.read(REG_A), want.0, "A idx={}", idx);
        assert_eq!(c.read(REG_L), want.1, "L idx={}", idx);
        assert_eq!(c.read(0o123), want.2);
        assert_eq!(c.read(0o124), want.3);
        assert_eq!(steps, 5, "steps idx={}", idx);
    }
}

const TWROUND_ENTRY: u16 = 0o3217;

#[test]
fn twround_diff() {
    // GETCOMP @b41 was dropped: its INDEX A leg folds raw C(A) = 0o12373
    // into the `CA 0` word (0o30000 + idx crosses the opcode nibble), so
    // ragc re-decodes the folded word into another group — subsumed by
    // ragc decode (issue #19 class), no faithful port. 2ROUND takes its
    // slot: three chained TS clamp arms.
    for (a, c155, mpac) in [
        (0o00002u16, 0o10000u16, 0o00001u16), // TS1 clean: early TC Q
        (0o00002, 0o20000, 0o01000),          // TS1 clamp -> AD/TS2 leg
        (0o00001, 0o37777, 0o77777),          // TS1+TS2 clamp -> TS MPAC+6
    ] {
        let mut c = cpu();
        superbank(&mut c, 0o40);
        pin_rom(
            &mut c,
            TWROUND_ENTRY,
            &[
                0o56155, 0o60000, 0o54155, 0o00002, 0o60154, 0o54154, 0o00002, 0o54162,
                0o00002,
            ],
        );
        c.write(REG_A, a);
        c.write(0o154, mpac);
        c.write(0o155, c155);
        c.write(0o162, 0o52525);
        let want = twround(a, c155, mpac, 0o52525);
        let (mut c, steps) = run_to_return(c, TWROUND_ENTRY);
        assert_eq!(c.read(REG_A), want.0, "A a={:o} c155={:o}", a, c155);
        assert_eq!(c.read(0o155), want.1, "c155 a={:o}", a);
        assert_eq!(c.read(0o154), want.2, "c154 a={:o}", a);
        assert_eq!(c.read(0o162), want.3, "c162 a={:o}", a);
        assert_eq!(steps, want.4, "steps a={:o} c155={:o}", a, c155);
// sw-111: `TC Q` targets cell 2 == RegQ -> stock parks nothing
        // (agc_engine.c:2628): every leg ends in `TC Q` -> Q inert.
        assert_eq!(c.read(REG_Q), 0, "Q inert");
    }
}

#[test]
fn right5_diff() {
    let mut c = cpu();
    pin_rom(
        &mut c,
        RIGHT5_ENTRY,
        &[0o54020, 0o40020, 0o40020, 0o40020, 0o40020, 0o56020, 0o00002],
    );
    for a in [0o00001u16, 0o12345, 0o40000, 0o77777] {
        let mut c = cpu();
        c.write(REG_A, a);
        // Seed the CYR edit cell THROUGH the rotate port; the live cell
        // value after the harness write is the port's seed input.
        c.write(0o20, 0o00002);
        let cyr_seed = c.read(0o20);
        let want = right5(a, cyr_seed);
        let (mut c, steps) = run_to_return(c, RIGHT5_ENTRY);
        assert_eq!(c.read(REG_A), want.0, "A a={:o}", a);
        assert_eq!(c.read(0o20), want.1, "CYR a={:o}", a);
        assert_eq!(steps, want.2, "steps a={:o}", a);
    }
}

#[test]
fn left5_diff() {
    let mut c = cpu();
    pin_rom(
        &mut c,
        LEFT5_ENTRY,
        &[0o54022, 0o40022, 0o40022, 0o40022, 0o40022, 0o56022, 0o00002],
    );
    for a in [0o00001u16, 0o12345, 0o40000, 0o77776] {
        let mut c = cpu();
        c.write(REG_A, a);
        c.write(0o22, 0o00002);
        let cyl_seed = c.read(0o22);
        let want = left5(a, cyl_seed);
        let (mut c, steps) = run_to_return(c, LEFT5_ENTRY);
        assert_eq!(c.read(REG_A), want.0, "A a={:o}", a);
        assert_eq!(c.read(0o22), want.1, "CYL a={:o}", a);
        assert_eq!(steps, want.2, "steps a={:o}", a);
    }
}

#[test]
fn rrsptodp_diff() {
    let mut c = cpu();
    superbank(&mut c, 0o40);
    pin_rom(
        &mut c,
        RRSPTODP_ENTRY,
        &[
            0o34733, 0o70154, 0o54155, 0o30154, 0o60000, 0o74753, 0o54154, 0o00002,
        ],
    );
    let posmax = c.read(0o4733); // windowed POSMAX read
    let bit1 = c.read(0o4753); // windowed BIT1 read
    for mpac in [0o00001u16, 0o37777, 0o40000, 0o77777] {
        let mut c = cpu();
        superbank(&mut c, 0o40);
        c.write(0o154, mpac);
        c.write(0o155, 0o52525);
        let want = rrsptodp(posmax, mpac, bit1);
        let (mut c, steps) = run_to_return(c, RRSPTODP_ENTRY);
        assert_eq!(c.read(REG_A), want.0, "A mpac={:o}", mpac);
        assert_eq!(c.read(0o154), want.1, "MPAC mpac={:o}", mpac);
        assert_eq!(c.read(0o155), want.2, "MPAC+1 alias mpac={:o}", mpac);
        assert_eq!(steps, 8, "steps mpac={:o}", mpac);
    }
}

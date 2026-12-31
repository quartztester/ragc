//! Differential harness, WAITLIST.agc THIRD wave (branch sw-10-executive3):
//! the bank-01 waitlist machine — WAIT2, WTLST4, WTLST5, WTLST2, WTABORT,
//! FILLED, T3RUPT, T3RUPT2, LNGCALL2, LASTTIME, LONGRTRN, MUCHTIME,
//! LVWTLIST — each run against the real LUMINARY131 rope on ragc.
//!
//! Rope decode facts (from `scripts/rom_locate.py`-style row sweep, row order
//! == binsource [2,3,1,0,4..35], ragc word = be_u16 >> 1):
//! * bank-01 window fetch is 0o2000 + off, so WAIT2 @0o3232 is bank 01 row
//!   offset 0o1232; the "0o30006/0o00006/0o63524" signature the sw-7 notes
//!   looked for is WRONG — the actual head is `054062 030002 000006 063524`
//!   (TS 0o62, CA Q, EXTEND, BZMF WAITPOOH) followed by `CS TIME3 / AD BIT8`.
//! * pool/constant operands in these bodies are live cell reads, never
//!   seedable constants: BIT8 0o4744, OCT40001 0o6112, OCT40201 0o3371,
//!   POS1/2 0o4736 (LASTTIME/MUCHTIME BIT14), NEGMAX 0o4735, NEG1/2 0o4734,
//!   POSMAX 0o4733, ONE 0o4753, TWO 0o4752, ZERO 0o4755. The code-image
//!   cells 0o3371/0o3500/0o3501/0o3521 read whatever the erasable bank holds.
//! * `WTLST5` is a 6-word-per-arm ladder (`010000 06140n 0133xx 064753
//!   003375 00000n`), the eighth arm @0o3363 is `010000 003372 013366 064753
//!   003375 000010`; the TCF next-arm targets are 0o3317/0o3325/0o3333/
//!   0o3341/0o3347/0o3355/0o3363.
//! * `WTLST4`'s `INDEX Q / TCF +1` folds the FULL word: the target becomes
//!   0o3274 + C(Q), so a folded TCF enters the DXCH cascade at pair C(Q)
//!   (words 053411..053431 = pairs (0o1410,0o1411)..(0o1430,0o1431)).
//! * ragc `DAS` (arith.rs:135) guards the pair decrement, `TC` parks Q :=
//!   pc+1 while TCF (op1) parks nothing, and DTCB is DXCH of reg cells 5/6
//!   (PC/BBANK) — A afterwards reads the incremented-PC alias.

use agc_sw_support::*;
use luminary099_rs::addr::*;
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
static LAST_IO_CH: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static LAST_IO_V: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, c: usize, v: u16) {
        LAST_IO_CH.store(c, std::sync::atomic::Ordering::Relaxed);
        LAST_IO_V.store(v, std::sync::atomic::Ordering::Relaxed);
    }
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

fn o(v: usize) -> String {
    format!("{:06o}", v)
}

fn win1(cpu: &mut AgcCpu<'static>) {
    cpu.write(0o4, 1 << 10);
    // EB=1, as LVWTLIST pins for the lists: at EB=0 the LST1/LST2 window
    // cells 0o1400+ alias the Erasable[0] register plane (fix5 stock
    // aliasing), so seeds/runs would land in A/L/Q/... instead of list
    // slots.  Bank 1 slots are plain cells, matching the port's model.
    cpu.write(0o3, 1 << 8);
}

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {}:{}",
            o(entry as usize + j),
            o(*w as usize)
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
const LASTTIME_ROPE: [u16; 5] = [0o34736, 0o27153, 0o05203, 0o03517, 0o02063];
const LONGRTRN_ROPE: [u16; 5] = [0o33521, 0o53435, 0o52006, 0o34736, 0o05203];
const LVWTLIST_ROPE: [u16; 3] = [0o52062, 0o64752, 0o52006];
const WAIT2_ROPE: [u16; 14] = [0o054062, 0o030002, 0o000006, 0o063524, 0o040026, 0o064744, 0o010000, 0o066112, 0o040000, 0o063371, 0o060002, 0o010000, 0o061400, 0o013311];
const WTLST5_ROPE: [u16; 6] = [0o010000, 0o061401, 0o013317, 0o064753, 0o003375, 0o000001];
const WTLST2_ROPE: [u16; 4] = [0o054064, 0o050002, 0o030000, 0o054002];
const WTABORT_ROPE: [u16; 4] = [0o003372, 0o013366, 0o064753, 0o003375];
const FILLED_ROPE: [u16; 5] = [0o052062, 0o005706, 0o031203, 0o054064, 0o050002];
const T3RUPT_ROPE: [u16; 5] = [0o000006, 0o004007, 0o054016, 0o000006, 0o022012];
const T3RUPT2_ROPE: [u16; 12] = [0o034734, 0o057407, 0o057406, 0o057405, 0o057404, 0o057403, 0o057402, 0o057401, 0o057400, 0o064733, 0o026026, 0o054332];
const LNGCALL2_ROPE: [u16; 12] = [0o023435, 0o034752, 0o026002, 0o055434, 0o031152, 0o010000, 0o013467, 0o013464, 0o013522, 0o031153, 0o000006, 0o063522];

/// Seed the erasable list banks with a distinct value per slot so any slot
/// write shows up in the comparison.
fn seed_lists(c: &mut AgcCpu<'static>, base: usize, n: usize, tag: u16) {
    for i in 0..n {
        c.write(base + i, tag + i as u16);
    }
}

fn read_list(c: &mut AgcCpu<'static>, base: usize, n: usize) -> Vec<u16> {
    (0..n).map(|i| c.read(base + i)).collect()
}

// ---------------------------------------------------------------------------
// WAIT2 @b01 0o3232 — list scan head, three legs
// ---------------------------------------------------------------------------

#[test]
fn wait2_port_matches_rom() {
    // (a_in, q_in, time3, note) — the three legs are picked by TIME3/BIT8 so
    // the first CCS arms into: BZMF WAITPOOH, TCF WTLST5, or the fall-through.
    for (a_in, q_in, time3, l_in) in [
        (0o000123u16, 0o000044u16, 0o000000u16, 0o000001u16),
        (0o077777, 0o000000, 0o000001, 0o000002),
        (0o000010, 0o000020, 0o000003, 0o000004),
        (0o000001, 0o012345, 0o000000, 0o000001), // mid-band A via CA Q @ BZMF
        (0o12345, 0o000001, 0o000000, 0o000001),  // mid-band A via TS skip
    ] {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, WAIT2, &WAIT2_ROPE);
        c.write(REG_A, a_in);
        c.write(REG_Q, q_in);
        c.write(REG_L, l_in);
        c.write(TIME3, time3);
        c.write(WAITBANK, 0o000063);
        c.write(7, 0o000007);
        let (bit8, oct40001, oct40201, pos12, negmax, cell7, lst1_0, time3_live, q_live) = (
            c.read(0o4744),
            c.read(0o6112),
            c.read(0o3371),
            c.read(0o4736),
            c.read(0o4735),
            c.read(7),
            c.read(LST1),
            c.read(TIME3),
            c.read(REG_Q),
        );
        let p = wait2(
            a_in,
            q_live,
            time3_live,
            bit8,
            oct40001,
            oct40201,
            pos12,
            negmax,
            cell7,
            lst1_0,
        );
        let mut c = run_n(c, WAIT2, p.steps);
        let tag = format!(
            "wait2 a {} q {} t3 {}",
            o(a_in as usize),
            o(q_in as usize),
            o(time3 as usize)
        );
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q", tag);
        assert_eq!(c.read(WAITBANK), p.waitbank, "{}: WAITBANK", tag);
        assert_eq!(c.read(TIME3), p.time3, "{}: TIME3", tag);
        assert_eq!(c.read(7), p.cell7, "{}: cell 7", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
        assert_eq!(c.read(REG_L), l_in, "{}: L untouched", tag);
    }
}

// ---------------------------------------------------------------------------
// WTLST4 @b01 0o3261 — XCH shuffle + folded DXCH entry, both tails
// ---------------------------------------------------------------------------

#[test]
fn wtlst4_port_matches_rom() {
    // ENDTASK 0o5236 is a fixed-pool cell: ragc reads the ROM row, NOT the
    // erasable shadow, so it is consumed live.  The BZF jump leg uses c_q =
    // 0o10 (folded TCF lands on the EXTEND itself, no AD) with WAITADR 0.
    for (c_q, entry, waitadr) in [
        (0u16, 0u8, 0o000070u16),
        (1, 0, 0o000070),
        (3, 2, 0o000070),
        (9, 7, 0o000070),
        (0o10, 0, 0o000000),
    ] {
        let mut c = cpu();
        win1(&mut c);
        seed_lists(&mut c, LST1, 8, 0o000100);
        seed_lists(&mut c, LST2, 18, 0o000200);
        c.write(REG_Q, c_q);
        c.write(REG_A, 0o000050);
        c.write(REG_L, 0o000060);
        c.write(WAITADR, waitadr);
        let lst1_in = read_list(&mut c, LST1, 8);
        let lst2_in = read_list(&mut c, LST2, 18);
        let p = wtlst4(
            c.read(REG_A),
            c.read(REG_L),
            c.read(REG_Q),
            entry,
            lst1_in.try_into().unwrap(),
            lst2_in.try_into().unwrap(),
            c.read(WAITADR),
            c.read(ENDTASK_CELL),
        );
        // entry models the folded WTLST2 landing: the ROM enters there too.
        let mut c = run_n(c, WTLST4 + entry as u16, p.steps);
        let tag = format!("wtlst4 q {} entry {} wa {}", o(c_q as usize), entry, o(waitadr as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_L), p.l, "{}: L", tag);
        assert_eq!(read_list(&mut c, LST1, 8), p.lst1, "{}: LST1", tag);
        assert_eq!(read_list(&mut c, LST2, 18), p.lst2, "{}: LST2", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
    }
}

// ---------------------------------------------------------------------------
// WTLST5 @b01 0o3311 — 8-arm insertion ladder, every exit shape
// ---------------------------------------------------------------------------

#[test]
fn wtlst5_port_matches_rom() {
    // lst1 slots are set so the ladder walks n arms then inserts; ONE is the
    // live pool cell the ladder adds on the insert leg.
    for (a_in, walk) in [
        (0o000001u16, 1usize),
        (0o000002, 3),
        (0o000000, 7), // +0 at every arm: straight to the eighth
        (0o77777, 0), // negative on arm 1
    ] {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, WTLST5, &WTLST5_ROPE);
        // Each arm compares A against C(LST1+n); slots n > walk force a stop.
        for n in 1..8usize {
            c.write(LST1 + n, if n <= walk { 0o070000 } else { 0o000001 });
        }
        c.write(REG_A, a_in);
        c.write(REG_Q, 0o000700);
        let lst1 = read_list(&mut c, LST1, 8);
        let p = wtlst5(a_in, lst1.try_into().unwrap(), c.read(0o4753));
        let mut c = run_n(c, WTLST5, p.steps);
        let tag = format!("wtlst5 a {} walk {}", o(a_in as usize), walk);
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q (OCT park)", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
    }
}

// ---------------------------------------------------------------------------
// WTLST2 @b01 0o3375 — insert leg through the parked OCT constant
// ---------------------------------------------------------------------------

#[test]
fn wtlst2_port_matches_rom() {
    // Q is parked on the WTLST5 arm's OCT cell; the slot cell is 0o1377 + n.
    for (a_in, q_park) in [(0o000100u16, 0o003316u16), (0o000001, 0o003324), (0o77777, 0o003332)] {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, WTLST2, &WTLST2_ROPE);
        c.write(REG_A, a_in);
        c.write(REG_Q, q_park);
        c.write(WAITTEMP, 0o000333);
        // The CAF reads the CELL Q was parked on (RAM/EBANK view) — seed it
        // with the list index the code-image OCT word carries.
        c.write(q_park as usize, (q_park as u16 - 0o3311) / 6 + 1);
        let n = c.read(q_park as usize);
        c.write(0o1377 + n as usize, 0o000400 + n);
        let p = wtlst2(a_in, c.read(q_park as usize), c.read(0o4753), c.read(0o1377 + n as usize));
        let mut c = run_n(c, WTLST2, p.steps);
        let tag = format!("wtlst2 a {} q {} n {}", o(a_in as usize), o(q_park as usize), o(n as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q (= OCT value)", tag);
        assert_eq!(c.read(WAITTEMP), p.waittemp, "{}: WAITTEMP", tag);
        assert_eq!(c.read(0o1377 + n as usize), p.slot, "{}: slot (ADS)", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z (folded TCF)", tag);
    }
}

// ---------------------------------------------------------------------------
// WTABORT @b01 0o3364 + FILLED @b01 0o3372 — the abort tail
// ---------------------------------------------------------------------------

#[test]
fn wtabort_filled_ports_match_rom() {
    for a_in in [0o000123u16, 0o000000, 0o077777] {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, WTABORT, &WTABORT_ROPE);
        c.write(REG_A, a_in);
        c.write(REG_Q, 0o000700);
        let p = wtabort(a_in, c.read(0o4753), false);
        let mut c = run_n(c, WTABORT, p.steps);
        let tag = format!("wtabort a {}", o(a_in as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q park", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z = FILLED", tag);

        // The `+2` leg re-enters at AD ONE (0o3366) and parks OCT 10.
        let mut c = cpu();
        win1(&mut c);
        c.write(REG_A, a_in);
        let p = wtabort(a_in, c.read(0o4753), true);
        let mut c = run_n(c, WTABORT + 2, p.steps);
        assert_eq!(c.read(REG_A), p.a, "{}: A (+2 leg)", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q = OCT 10", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z = WTLST2", tag);
    }
    for (a_in, l_in) in [(0o000123u16, 0o000456u16), (0o077777, 0o000000)] {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, FILLED, &FILLED_ROPE);
        c.write(REG_A, a_in);
        c.write(REG_L, l_in);
        c.write(WAITEXIT, 0o000011);
        c.write(WAITBANK, 0o000022);
        let p = filled(a_in, l_in, c.read(WAITEXIT), c.read(WAITBANK));
        let mut c = run_n(c, FILLED, p.steps);
        let tag = format!("filled a {} l {}", o(a_in as usize), o(l_in as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_L), p.l, "{}: L", tag);
        assert_eq!(c.read(WAITEXIT), p.pair[0], "{}: WAITEXIT", tag);
        assert_eq!(c.read(WAITBANK), p.pair[1], "{}: WAITBANK", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z = NOQRSM", tag);
    }
}

// ---------------------------------------------------------------------------
// T3RUPT @b01 0o3410 + T3RUPT2 @b01 0o3415 — the list commit
// ---------------------------------------------------------------------------

#[test]
fn t3rupt_port_matches_rom() {
    // io7 stays 0: setting the SUPERBNK latch would re-index the very
    // window these bodies fetch from (sw-7 harness note); the ROR OR-leg is
    // covered port-side, the ROM leg runs with the latch clear.
    for (a_in, io7) in [(0o000123u16, 0u16), (0o077777, 0), (0o040000, 0)] {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, T3RUPT, &T3RUPT_ROPE);
        c.write(REG_A, a_in);
        c.write(REG_Q, 0o000321);
        c.write(QRUPT, 0o000654);
        c.write(BANKRUPT, 0o000777);
        let p = t3rupt(a_in, c.read(REG_Q), c.read_io(0o7), c.read(QRUPT));
        let mut c = run_n(c, T3RUPT, p.steps);
        let tag = format!("t3rupt a {} sb {}", o(a_in as usize), io7 != 0);
        assert_eq!(c.read(REG_A), p.a, "{}: A (ROR|TS)", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q (QXCH QRUPT)", tag);
        assert_eq!(c.read(BANKRUPT), p.bankrupt, "{}: BANKRUPT", tag);
        assert_eq!(c.read(QRUPT), p.qrupt, "{}: QRUPT", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z (falls into T3RUPT2)", tag);
    }
}

#[test]
fn t3rupt2_port_matches_rom() {
    // The LST2 pairs are the 2CADRs the DXCH cascade rotates; slot 0's lo
    // cell seeds an executable word so the DTCB's IR re-arm is observable.
    for (l_seed, rupt_seed) in [(0o000011u16, 0o000000u16), (0o077777, 0o040000)] {
        let mut c = cpu();
        win1(&mut c);
        c.write(BBANK, 0o000041);
        win1(&mut c);
        seed_lists(&mut c, LST1, 8, 0o000500);
        seed_lists(&mut c, LST2, 18, 0o000600);
        c.write(LST2, 0o000150); // cadr lo: becomes PC/Z
        c.write(0o150, 0o55006); // IR word at the DTCB target
        c.write(LST2 + 1, 0o002001);
        c.write(REG_L, l_seed);
        c.write(TIME3, rupt_seed);
        let lst1_in = read_list(&mut c, LST1, 8);
        let lst2_in = read_list(&mut c, LST2, 18);
        let endtask = [c.read(ENDTASK_CELL), c.read(ENDTASK_CELL + 1)];
        let p = t3rupt2(
            lst1_in.try_into().unwrap(),
            lst2_in.try_into().unwrap(),
            c.read(REG_L),
            c.read(0o4734),
            c.read(0o4733),
            c.read(0o4755),
            c.read(TIME3),
            endtask,
            c.read(BBANK),
            { let t = c.read(LST2); c.read(t as usize) },
        );
        let mut c = run_n(c, T3RUPT2, p.steps);
        let tag = format!("t3rupt2 l {} t3 {}", o(l_seed as usize), o(rupt_seed as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A (PC alias)", tag);
        assert_eq!(c.read(REG_L), p.l, "{}: L", tag);
        assert_eq!(read_list(&mut c, LST1, 8), p.lst1, "{}: LST1", tag);
        assert_eq!(read_list(&mut c, LST2, 18), p.lst2, "{}: LST2", tag);
        assert_eq!(c.read(TIME3), p.time3, "{}: TIME3 (ADS)", tag);
        assert_eq!(c.read(RUPTAGN), p.ruptagn, "{}: RUPTAGN", tag);
        // ragc WRITE -> write_io(7, oc(A) & 0o77777) latches io_mem[7];
        // read_io(7) hands back io_mem[7] & 0o00160 (AgcIoSpace mask).
        assert_eq!(
            c.read_io(0o7),
            p.io7 & 0o00160,
            "{}: SUPERBNK ch7 latch",
            tag
        );
        assert_eq!(c.read(BBANK), p.bbank, "{}: BBANK (DTCB)", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z = cadr", tag);
        assert_eq!(c.ir, p.next_ir, "{}: IR re-armed", tag);
    }
}

// ---------------------------------------------------------------------------
// LONGCALL legs @b01: LNGCALL2, LONGCYCL, LASTTIME, MUCHTIME, LONGRTRN
// ---------------------------------------------------------------------------

#[test]
fn lngcall2_port_matches_rom() {
    // (lt hi, lt lo) picks the leg: hi>0 -> LONGCYCL, hi=0 & lo>0 -> LONGCYCL
    // through the BZMF fall, hi=0 & lo<=0 -> LONGPOOH, hi<0 -> LONGPOOH.
    for (q_in, lt_hi, lt_lo) in [
        (0o003505u16, 0o000100u16, 0o000200u16),
        (0o003505, 0o000000, 0o000001),
        (0o003505, 0o000000, 0o77777),
        (0o003505, 0o040000, 0o000000),
    ] {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, LNGCALL2, &LNGCALL2_ROPE);
        c.write(REG_L, 0o000077);
        c.write(REG_Q, q_in);
        c.write(LONGEXIT + 1, 0o002001);
        c.write(LONGEXIT, 0o000000);
        c.write(LONGTIME, lt_hi);
        c.write(LONGTIME + 1, lt_lo);
        let p = lngcall2(
            c.read(REG_L),
            c.read(REG_Q),
            c.read(LONGEXIT + 1),
            c.read(0o4752),
            c.read(LONGTIME),
            c.read(LONGTIME + 1),
        );
        let mut c = run_n(c, LNGCALL2, p.steps);
        let tag = format!(
            "lngcall2 lt {}.{}",
            o(lt_hi as usize),
            o(lt_lo as usize)
        );
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_L), p.l, "{}: L (LXCH)", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q (ADS)", tag);
        assert_eq!(c.read(LONGEXIT), p.longexit[0], "{}: LONGEXIT", tag);
        assert_eq!(c.read(LONGEXIT + 1), p.longexit[1], "{}: LONGEXIT+1", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
    }
}

#[test]
fn lasttime_muchtime_longrtrn_ports_match_rom() {
    for lt_lo_in in [0o000001u16, 0o040000] {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, LASTTIME, &LASTTIME_ROPE);
        c.write(LONGTIME + 1, lt_lo_in);
        let p = lasttime(c.read(0o4736), c.read(LONGTIME + 1));
        let mut c = run_n(c, LASTTIME, p.steps);
        let tag = format!("lasttime lt1 {}", o(lt_lo_in as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(LONGTIME + 1), p.lt_lo, "{}: LONGTIME+1", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q = 2CADR cell", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z = WAITLIST", tag);

        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, MUCHTIME, &[0o34736, 0o05203]);
        let p = muchtime(c.read(0o4736));
        let mut c = run_n(c, MUCHTIME, p.steps);
        assert_eq!(c.read(REG_A), p.a, "muchtime A");
        assert_eq!(c.read(REG_Q), p.q, "muchtime Q");
        assert_eq!(c.read(REG_Z), p.z, "muchtime Z");
    }
    for (l_in, le0) in [(0o000011u16, 0o000150u16), (0o077777, 0o000260)] {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, LONGRTRN, &LONGRTRN_ROPE);
        c.write(BBANK, 0o000041);
        win1(&mut c);
        c.write(0o3521, TASKOVER); // TSKOVCDR GENADR TASKOVER
        c.write(LONGEXIT, le0);
        c.write(LONGEXIT + 1, 0o002001);
        c.write(0o150, 0o55006);
        c.write(0o260, 0o55006);
        c.write(REG_L, l_in);
        let le = [c.read(LONGEXIT), c.read(LONGEXIT + 1)];
        let p = longrtrn(
            l_in,
            c.read(0o3521),
            le,
            c.read(BBANK),
            { let t = c.read(LONGEXIT); c.read(t as usize) },
        );
        let mut c = run_n(c, LONGRTRN, p.steps);
        let tag = format!("longrtrn l {} le {}", o(l_in as usize), o(le0 as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A (PC alias)", tag);
        assert_eq!(c.read(REG_L), p.l, "{}: L (from BB)", tag);
        assert_eq!(c.read(LONGEXIT), p.pair[0], "{}: LONGEXIT", tag);
        assert_eq!(c.read(LONGEXIT + 1), p.pair[1], "{}: LONGEXIT+1", tag);
        assert_eq!(c.read(BBANK), p.bbank, "{}: BBANK", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z = TSKOVCDR", tag);
        assert_eq!(c.ir, p.next_ir, "{}: IR", tag);
    }
}

// ---------------------------------------------------------------------------
// LVWTLIST @fixed 0o5215 — live-list re-entry
// ---------------------------------------------------------------------------

#[test]
fn lvwtlist_port_matches_rom() {
    for (a_in, l_in) in [(0o000150u16, 0o000456u16), (0o000000, 0o077777)] {
        let mut c = cpu();
        pin_rom(&mut c, LVWTLIST, &LVWTLIST_ROPE);
        c.write(WAITEXIT, 0o000150);
        c.write(WAITBANK, 0o000151);
        // DTCB lands on cadr + TWO (the AD TWO in LVWTLIST skips the cadr's
        // first two words), so the IR word goes at 0o150 + C(0o4752).
        let zcell = (c.read(WAITEXIT) + c.read(0o4752)) as usize;
        c.write(zcell, 0o55006);
        c.write(BBANK, 0o000041);
        c.write(REG_A, a_in);
        c.write(REG_L, l_in);
        let p = lvwtlist(
            a_in,
            l_in,
            c.read(WAITEXIT),
            c.read(WAITBANK),
            c.read(0o4752),
            c.read(BBANK),
            c.read(zcell),
        );
        let mut c = run_n(c, LVWTLIST, p.steps);
        let tag = format!("lvwtlist a {} l {}", o(a_in as usize), o(l_in as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A (PC alias)", tag);
        assert_eq!(c.read(REG_L), p.l, "{}: L (from BB)", tag);
        assert_eq!(c.read(WAITEXIT), p.pair[0], "{}: WAITEXIT", tag);
        assert_eq!(c.read(WAITBANK), p.pair[1], "{}: WAITBANK", tag);
        assert_eq!(c.read(BBANK), p.bbank, "{}: BBANK", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z = cadr", tag);
        assert_eq!(c.ir, p.next_ir, "{}: IR", tag);
    }
}

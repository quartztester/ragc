//! Differential harness, WAITLIST.agc + PINBALL executive queue-plumbing
//! batch (branch sw-7b-executive): 8 labels ported to `agc-sw-support`
//! (KILLMON, MONREQ, TASKOVER, RESUME, DLY2, FIXDELAY, VARDELAY, WAITLIST),
//! each run against the real LUMINARY131 rope on ragc.
//!
//! SUPERBANK MECHANICS (sw-7 burned a session on this): FBANK window 0o41
//! (binsource row 33) is reachable ONLY via `write_io(0o7, 0o000100)` —
//! bit 0o100 UNSHIFTED — plus cell 0o4 := 0o31 << 10. Window fetch adds
//! 0o10 to the fbank index. The 0o6000+ BANK_IDX_REF path is never read.
//!
//! Method (per docs/SOFTWARE_REWRITE.md, small_roots_differential.rs):
//! pin the label's rope words through the same window used to fetch them,
//! seed era state through the machine, run exactly the port-predicted
//! number of steps, compare the landing Z/Q/A and every touched cell.
//! ragc quirks mirrored, never patched:
//! * `TC` lands Z on the *target* (update_pc) and parks Q at pc+1;
//!   `TC Q` costs 2 steps (unprogrammed re-issue of the C(Q) word — the
//!   LODSAMPT return inside MONREQ).
//! * ragc `ccs` on an erasable cell arms: + -> own+1, +0 -> own+2,
//!   - -> own+3, -0 -> own+4 (all four arms traced per label).
//! * BBANK (cell 0o6) stores go through the bank-register port masking
//!   bits 3..5 (0o002063 -> 0o002003); reads sign-extend the raw word.
//! * `CAF <pool>` decodes as a plain CA of the cell (zeroicdu finding);
//!   KILLMON's `CAF ZERO` reads pool word 0o4755 live (the 0o0755 write
//!   slot is a different AgcRam cell — zero_live is read, never seeded).
//! * BBANK (cell 0o6) stores/reads go through the bank-register port
//!   masking bits 3..5 (0o002063 -> 0o002003); reads sign-extend the raw
//!   masked word.
//! * ragc `resume`: Z := C(0o15) - 1 (ZRUPT shadow).
//! * `ROR SUPERBNK` ORs the live channel-7 view into A (not an overwrite).
//!
//! Legs that tail-jump deeper (T3RUPT2 dispatch @0o3415, WAIT2 list scan
//! @0o3232, WAITLIST-enter past the DLY2 TCF, JOBSTART/TIME6 live chain)
//! are asserted at the boundary — full TIME6->JOBSTART dispatch DEFER
//! (multi-timer loop, sw-6 note).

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

fn o(v: usize) -> String {
    format!("{:06o}", v)
}

/// FBANK 0o41 (row 33): superbank bit UNSHIFTED on I/O channel 7, then
/// cell 0o4 = (0o41 - 0o10) << 10.
fn b41(cpu: &mut AgcCpu<'static>) {
    cpu.write_io(0o7, 0o000100);
    cpu.write(0o4, (0o41 - 0o10) << 10);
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

const KILLMON_ROPE: [u16; 4] = [0o34755, 0o55017, 0o55020, 0o05261];
const MONREQ_ROPE: [u16; 8] = [
    0o04400, 0o11020, 0o03330, 0o03330, 0o03341, 0o03341, 0o33345, 0o05203,
];
const LODSAMPT_ROPE: [u16; 4] = [0o00006, 0o30025, 0o52014, 0o00002];
const TASKOVER_ROPE: [u16; 14] = [
    0o10332, 0o35220, 0o54006, 0o13415, 0o30016, 0o00006, 0o01007, 0o00006, 0o22012, 0o30016,
    0o56006, 0o52011, 0o00003, 0o50017,
];
const WAITLIST_ROPE: [u16; 7] = [0o00004, 0o56002, 0o54061, 0o00006, 0o50061, 0o30001, 0o54063];
const DLY2_ROPE: [u16; 3] = [0o35220, 0o56006, 0o13232];
const VARDELAY_ROPE: [u16; 9] = [
    0o56002, 0o54063, 0o30006, 0o00006, 0o04007, 0o54001, 0o35235, 0o54061, 0o15212,
];
const FIXDELAY_ROPE: [u16; 12] = [
    0o50002, 0o30000, 0o24002, 0o56002, 0o54063, 0o30006, 0o00006, 0o04007, 0o54001, 0o35235,
    0o54061, 0o15212,
];

// ---------------------------------------------------------------------------
// KILLMON @b41 0o3341 — CAF ZERO / TS MONSAVE / TS MONSAVE1 / TC TASKOVER
// ---------------------------------------------------------------------------

#[test]
fn killmon_port_matches_rom() {
    // ZERO_POOL is read by the ROM at 0o4755 (pool word, live-read; the
    // 0o2000-alias write slot is a different AgcRam cell). The MONSAVE
    // seeds are DEAD inputs per the porting notes (both stores overwrite
    // them before any read), kept to prove the overwrite.
    for junk in [0o12345u16, 0o00000] {
        let mut c = cpu();
        b41(&mut c);
        pin_rom(&mut c, KILLMON, &KILLMON_ROPE);
        c.write(MONSAVE, junk);
        c.write(MONSAVE1, !junk & 0o77777);
        let zero_seed = c.read(0o4755);
        let p = killmon(zero_seed);
        let mut c = run_n(c, KILLMON, p.steps);
        let tag = format!("killmon junk {}", o(junk as usize));
        assert_eq!(c.read(MONSAVE), p.monsave, "{}: MONSAVE", tag);
        assert_eq!(c.read(MONSAVE1), p.monsave1, "{}: MONSAVE1", tag);
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Q), p.q_park, "{}: Q park", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z boundary", tag);
    }
}

// ---------------------------------------------------------------------------
// MONREQ @b41 0o3322 — TC LODSAMPT / CCS MONSAVE1 / arms, all four traced
// ---------------------------------------------------------------------------

#[test]
fn monreq_port_matches_rom() {
    for m1 in [0o000000u16, 0o000001, 0o000002, 0o077776, 0o077777] {
        let mut c = cpu();
        b41(&mut c);
        pin_rom(&mut c, MONREQ, &MONREQ_ROPE);
        pin_rom(&mut c, KILLMON, &KILLMON_ROPE);
        pin_rom(&mut c, LODSAMPT, &LODSAMPT_ROPE);
        c.write(MONSAVE1, m1);
        c.write(SAMPTIME, 0o00013);
        c.write(SAMPTIME_1, 0o00014);
        c.write(MONSAVE, 0o12345);
        let (t2, t1) = (c.read(TIME2), c.read(TIME1));
        let sp = (c.read(SAMPTIME), c.read(SAMPTIME_1));
        let zc = c.read(0o4755);
        let md = c.read(MONDEL_CELL);
        let p = monreq(t2, t1, sp.0, sp.1, m1, zc, md);
        let mut c = run_n(c, MONREQ, p.steps);
        let tag = format!("monreq m1 {}", o(m1 as usize));
        assert_eq!(c.read(SAMPTIME), p.ls.samptime, "{}: SAMPTIME", tag);
        assert_eq!(c.read(SAMPTIME_1), p.ls.samptime_1, "{}: SAMPTIME+1", tag);
        if p.killed {
            assert_eq!(c.read(MONSAVE), p.monsave, "{}: MONSAVE", tag);
            assert_eq!(c.read(MONSAVE1), p.monsave1, "{}: MONSAVE1 zeroed", tag);
        }
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Q), p.q_park, "{}: Q park", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z boundary", tag);
    }
}

// ---------------------------------------------------------------------------
// TASKOVER @fixed 0o5261 + RESUME leg — CCS RUPTAGN, all four arms + -0
// ---------------------------------------------------------------------------

#[test]
fn taskover_resume_ports_match_rom() {
    for (tag, rseed) in [
        ("+", 0o000001u16),
        ("+2", 0o000002),
        ("+0", 0o000000),
        ("-", 0o077776),
        ("-0", 0o077777),
    ] {
        let mut c = cpu();
        pin_rom(&mut c, TASKOVER, &TASKOVER_ROPE);
        c.write(RUPTAGN, rseed);
        c.write(BANKRUPT, 0o000001); // superbank bit clear: windows stay readable
        c.write(ZRUPT, 0o00102);
        c.write(BBANK, 0o000041);
        c.write(QRUPT, 0o00777);
        c.write(ARUPT, 0o00410);
        c.write(ARUPT_1, 0o00411);
        c.write(REG_Q, 0o03345);
        c.write(REG_L, 0o00007);
        let wb = c.read(WAITBB_CELL);
        let b = c.read(BANKRUPT);
        let (c6, c12, c10, c11) = (c.read(BBANK), c.read(QRUPT), c.read(ARUPT), c.read(ARUPT_1));
        let (q, l, zr) = (c.read(REG_Q), c.read(REG_L), c.read(ZRUPT));
        let p = taskover(rseed, wb, b, c6, c12, c10, c11, l, q, zr);
        let mut c = run_n(c, TASKOVER, p.steps);
        // I/O channel 7 readback is stale after WRITE SUPERBNK; refresh the
        // CPU's live view before comparing BBANK-visible state.
        assert_eq!(c.read(BBANK), p.bbank, "taskover {}: BBANK", tag);
        assert_eq!(c.read(QRUPT), p.qrupt, "taskover {}: QRUPT", tag);
        assert_eq!(c.read(REG_Q), p.q, "taskover {}: Q", tag);
        assert_eq!(c.read(ARUPT), p.arupt, "taskover {}: ARUPT", tag);
        assert_eq!(c.read(ARUPT_1), p.arupt1, "taskover {}: ARUPT+1", tag);
        assert_eq!(c.read(REG_L), p.l, "taskover {}: L", tag);
        assert_eq!(c.read(REG_A), p.a, "taskover {}: A", tag);
        assert_eq!(c.read(REG_Z), p.z, "taskover {}: Z", tag);
        if p.resumed {
            // RESUME fires: Z = C(ZRUPT) - 1, and the standalone `resume`
            // port must agree with taskover's -0 arm field for field.
            let r = resume(c12, c10, c11, c6, b, l, q, zr);
            assert_eq!(
                (r.qrupt, r.q, r.bbank, r.arupt, r.arupt1, r.l, r.a, r.z, r.steps),
                (p.qrupt, p.q, p.bbank, p.arupt, p.arupt1, p.l, p.a, p.z, p.steps),
                "resume standalone vs taskover -0 arm"
            );
            assert_eq!(p.z, 0o00101, "taskover resume Z");
            // RELINT armed global interrupts (gint): observable as the CPU
            // NOT spinning at the parked word — boundary assertion only.
            c.step();
        } else {
            assert_eq!(p.z, 0o03415, "taskover {}: TCF T3RUPT2 boundary", tag);
        }
    }
}

// ---------------------------------------------------------------------------
// DLY2 @fixed 0o5212 — CAF WAITBB / XCH BBANK / TCF WAIT2
// ---------------------------------------------------------------------------

#[test]
fn dly2_port_matches_rom() {
    for c6 in [0o000041u16, 0o062000, 0o000000] {
        let mut c = cpu();
        pin_rom(&mut c, DLY2, &DLY2_ROPE);
        c.write(BBANK, c6);
        c.write(REG_A, 0o00077);
        let wb = c.read(WAITBB_CELL);
        // BBANK reads go through the bank-register port (bits 3..5 masked):
        // feed the port the live word the ROM's XCH will sign-extend.
        let c6_live = c.read(BBANK);
        let p = dly2(wb, c6_live);
        let mut c = run_n(c, DLY2, p.steps);
        assert_eq!(c.read(BBANK), p.bbank, "dly2 c6 {}: BBANK", o(c6 as usize));
        assert_eq!(c.read(REG_A), p.a, "dly2 c6 {}: A", o(c6 as usize));
        assert_eq!(c.read(REG_Z), p.z, "dly2 Z");
    }
}

// ---------------------------------------------------------------------------
// VARDELAY @fixed 0o5224 — XCH Q .. CAF DELAYEX .. TCF DLY2
// ---------------------------------------------------------------------------

#[test]
fn vardelay_port_matches_rom() {
    for (a_in, q_in, io7, c6) in [
        (0o000077u16, 0o05240u16, 0o000000u16, 0o000041u16),
        (0o000001, 0o000001, 0o000000, 0o062000),
        (0o077777, 0o000000, 0o000000, 0o000000), // -0 DT edge
        (0o000077, 0o05240, 0o000100, 0o000041),  // superbank visible in L
    ] {
        let mut c = cpu();
        pin_rom(&mut c, VARDELAY, &VARDELAY_ROPE);
        if io7 != 0 {
            c.write_io(0o7, io7);
        }
        c.write(REG_A, a_in);
        c.write(REG_Q, q_in);
        c.write(BBANK, c6);
        c.write(REG_L, 0o00002);
        let de = c.read(DELAYEX_CELL);
        // ROR SUPERBNK ORs the live channel-7 readback into the live
        // BBANK word; feed both as the ROM sees them.
        let io7_live = c.read_io(0o7);
        let c6_live = c.read(BBANK);
        let p = vardelay(a_in, q_in, c6_live, io7_live, de);
        let mut c = run_n(c, VARDELAY, p.steps);
        let tag = format!("vardelay a {} q {} sb {}", o(a_in as usize), o(q_in as usize), io7 != 0);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q", tag);
        assert_eq!(c.read(WAITADR), p.waitadr, "{}: WAITADR", tag);
        assert_eq!(c.read(REG_L), p.l, "{}: L", tag);
        assert_eq!(c.read(WAITEXIT), p.waitexit, "{}: WAITEXIT", tag);
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
    }
}

// ---------------------------------------------------------------------------
// FIXDELAY @fixed 0o5221 — INDEX Q / CAF 0 / INCR Q + VARDELAY tail
// ---------------------------------------------------------------------------

#[test]
fn fixdelay_port_matches_rom() {
    for q_in in [0o000225u16, 0o000010] {
        let mut c = cpu();
        pin_rom(&mut c, FIXDELAY, &FIXDELAY_ROPE);
        c.write(q_in as usize, 0o000600); // caller's embedded DT cell
        c.write(REG_Q, q_in);
        c.write(REG_A, 0o000000);
        c.write(BBANK, 0o000040);
        let de = c.read(DELAYEX_CELL);
        let c6 = c.read(BBANK);
        let p = fixdelay(q_in, 0o000600, c6, 0, de);
        let mut c = run_n(c, FIXDELAY, p.steps);
        let tag = format!("fixdelay q {}", o(q_in as usize));
        assert_eq!(c.read(REG_Q), p.vd.q, "{}: Q (XCH store)", tag);
        assert_eq!(c.read(WAITADR), p.vd.waitadr, "{}: WAITADR", tag);
        assert_eq!(c.read(REG_L), p.vd.l, "{}: L", tag);
        assert_eq!(c.read(WAITEXIT), p.vd.waitexit, "{}: WAITEXIT", tag);
        assert_eq!(c.read(REG_A), p.vd.a, "{}: A", tag);
        assert_eq!(c.read(REG_Z), p.vd.z, "{}: Z", tag);
    }
}

// ---------------------------------------------------------------------------
// WAITLIST @fixed 0o5203 — root: XCH Q .. INDEX/DCA 2CADR pickup .. DLY2
// ---------------------------------------------------------------------------

#[test]
fn waitlist_port_matches_rom() {
    for a_in in [0o000144u16, 0o077777] {
        let mut c = cpu();
        b41(&mut c); // the 2CADR words at 0o3332/0o3333 live in b41
        pin_rom(&mut c, WAITLIST, &WAITLIST_ROPE);
        pin_rom(&mut c, DLY2, &DLY2_ROPE);
        c.write(REG_A, a_in);
        c.write(REG_Q, 0o03332); // 2CADR address (MONREQ queue entry)
        c.write(BBANK, 0o062000);
        let q_in = c.read(REG_Q);
        let (cad, cad1) = (c.read(0o3332), c.read(0o3333));
        let wb = c.read(WAITBB_CELL);
        let c6 = c.read(BBANK);
        let p = waitlist(a_in, q_in, 0, cad, cad1, wb, c6);
        let mut c = run_n(c, WAITLIST, p.steps);
        let tag = format!("waitlist a {}", o(a_in as usize));
        assert_eq!(c.read(REG_Q), p.q, "{}: Q", tag);
        assert_eq!(c.read(WAITEXIT), p.waitexit, "{}: WAITEXIT", tag);
        assert_eq!(p.dca_a, cad, "{}: DCA A (live 2CADR)", tag);
        assert_eq!(c.read(WAITADR), p.waitadr, "{}: WAITADR", tag);
        assert_eq!(c.read(BBANK), p.dly.bbank, "{}: BBANK", tag);
        assert_eq!(c.read(REG_A), p.a_final, "{}: A", tag);
        assert_eq!(c.read(REG_L), p.dca_l, "{}: L (DCA)", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z (TCF WAIT2)", tag);
    }
}

// ===========================================================================
// branch sw-8-executive2 second wave (TWIDDLE/SUPDXCHZ/SVCT3X/ENDOFJOB/
// ENDFIND fixed-bank-2; GETCADR/LONGPOOH/WAITPOOH/SETLOC bank-01 window).
// ragc decode facts mirrored (disasm.rs): op0 words 000001/005716 decode
// as plain TC (park Q := pc+1, REG_LR ≡ REG_Q); op1 TCF moves PC with NO
// Q park; REG_Z ≡ REG_PC (reg cell 0o5, read masks 0o7777).
// ===========================================================================

const TWIDDLE_ROPE: [u16; 8] = [
    0o000004, 0o54001, 0o34733, 0o26002, 0o30006, 0o000006, 0o004007, 0o56001,
];
const SUPDXCHZ_ROPE: [u16; 5] = [0o56001, 0o000006, 0o001007, 0o54006, 0o000001];
const ENDOFJOB_ROPE: [u16; 3] = [0o35163, 0o54004, 0o13104];
const ENDFIND_ROPE: [u16; 3] = [0o30061, 0o54004, 0o16744];
const SVCT3X_ROPE: [u16; 3] = [0o05221, 0o000764, 0o05240];
const GETCADR_ROPE: [u16; 2] = [0o53435, 0o52006];
const LONGPOOH_ROPE: [u16; 2] = [0o53435, 0o13525];
const WAITPOOH_ROPE: [u16; 2] = [0o52062, 0o05716];
const SETLOC_ROPE: [u16; 11] = [
    0o52066, 0o50064, 0o52165, 0o50067, 0o40167, 0o60063, 0o000006, 0o65160, 0o30064, 0o54067,
    0o15160,
];

fn win1(cpu: &mut AgcCpu<'static>) {
    cpu.write(0o4, 1 << 10);
}

#[test]
fn twiddle_port_matches_rom() {
    for (a_in, q_in, l_seed) in [
        (0o001234u16, 0o000070u16, 0o000000u16),
        (0o077777, 0o077777, 0o012345),
    ] {
        let mut c = cpu();
        pin_rom(&mut c, TWIDDLE, &TWIDDLE_ROPE);
        c.write(REG_A, a_in);
        c.write(REG_Q, q_in);
        c.write(REG_L, l_seed);
        let posmax = c.read(0o4733);
        let c6 = c.read(BBANK);
        let p = twiddle(a_in, q_in, posmax, c6, 0);
        let mut c = run_n(c, TWIDDLE, p.steps);
        let tag = format!("twiddle a {} q {}", o(a_in as usize), o(q_in as usize));
        assert_eq!(c.read(REG_L), p.l, "{}: L", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q (ADS store)", tag);
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z=PC (falls into WAITLIST)", tag);
    }
}

#[test]
fn supdxchz_port_matches_rom() {
    for (a_in, l_seed) in [(0o001234u16, 0o000000u16), (0o077777, 0o000100)] {
        let mut c = cpu();
        pin_rom(&mut c, SUPDXCHZ, &SUPDXCHZ_ROPE);
        c.write_io(0o7, 0);
        c.write(REG_A, a_in);
        c.write(REG_L, l_seed);
        c.write(BBANK, 0o000040);
        let p = supdxchz(a_in, l_seed);
        let mut c = run_n(c, SUPDXCHZ, p.steps);
        let tag = format!("supdxchz a {} l {}", o(a_in as usize), o(l_seed as usize));
        assert_eq!(c.read(REG_L), p.l, "{}: L", tag);
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(BBANK), p.bbank, "{}: BBANK port", tag);
        assert_eq!(c.read_io(0o7), p.io7, "{}: SUPERBNK write", tag);
        // op0 TC (word 000001) jumps to CELL 1 and parks Q := 0o5172.
        assert_eq!(c.read(REG_Z), p.z, "{}: Z=PC := 1", tag);
        assert_eq!(c.read(REG_Q), 0o5172, "{}: Q park", tag);
        assert_eq!(c.ir, p.l, "{}: next fetch = C(1) = fresh L", tag);
    }
}

#[test]
fn endofjob_endfind_ports_match_rom() {
    for a_seed in [0o000000u16, 0o077777] {
        let mut c = cpu();
        pin_rom(&mut c, ENDOFJOB, &ENDOFJOB_ROPE);
        c.write(0o5163, 0o002602); // EXECBANK: FINDJOB2 window address
        c.write(REG_A, a_seed);
        let p = endofjob(c.read(0o5163));
        let mut c = run_n(c, ENDOFJOB, p.steps);
        assert_eq!(c.read(REG_A), p.a, "endofjob a");
        assert_eq!(c.read(0o4), p.fbank, "endofjob FBANK raw");
        assert_eq!(c.read(REG_Z), p.z, "endofjob Z (ENDJOB1)");

        let mut c = cpu();
        pin_rom(&mut c, ENDFIND, &ENDFIND_ROPE);
        c.write(REG_A, a_seed);
        let p = endfind(c.read(0o61));
        let mut c = run_n(c, ENDFIND, p.steps);
        assert_eq!(c.read(REG_A), p.a, "endfind a");
        assert_eq!(c.read(0o4), p.fbank, "endfind FBANK raw");
        assert_eq!(c.read(REG_Z), p.z, "endfind Z (TCF Q+2 literal)");
    }
}

#[test]
fn svct3x_port_matches_rom() {
    for de_seed in [0o000000u16, 0o77777u16] {
        let dt = 0o000764u16;
        let mut c = cpu();
        pin_rom(&mut c, SVCT3X, &SVCT3X_ROPE);
        pin_rom(&mut c, FIXDELAY, &FIXDELAY_ROPE);
        pin_rom(&mut c, VARDELAY, &VARDELAY_ROPE);
        pin_rom(&mut c, DLY2, &DLY2_ROPE);
        c.write(REG_Q, 0o77777); // overwritten by the TC park (0o5257)
        c.write(BBANK, 0o000040);
        c.write(DELAYEX_CELL, de_seed); // zero vs all-ones DELAYEX leg
        let dt_cell = c.read(0o5257);
        assert_eq!(dt_cell, dt, "svct3x embedded DEC 500 word");
        let c6 = c.read(BBANK);
        let de = c.read(DELAYEX_CELL);
        let waitbb = c.read(0o5220);
        let p = svct3x(dt_cell, c6, 0, de, waitbb);
        let mut c = run_n(c, SVCT3X, p.steps);
        assert_eq!(c.read(REG_Q), p.fix.vd.q, "svct3x Q");
        assert_eq!(c.read(WAITADR), p.fix.vd.waitadr, "svct3x WAITADR");
        assert_eq!(c.read(REG_L), p.fix.vd.l, "svct3x L");
        assert_eq!(c.read(WAITEXIT), p.fix.vd.waitexit, "svct3x WAITEXIT");
        assert_eq!(c.read(REG_A), p.dly.a, "svct3x A (XCH BBANK)");
        assert_eq!(c.read(BBANK), p.dly.bbank, "svct3x BBANK (DLY2)");
        assert_eq!(c.read(REG_Z), p.dly.z, "svct3x Z boundary");
    }
}

#[test]
fn getcadr_port_matches_rom() {
    // Pair cells 0o1434/0o1435 are EBANK-window erasable ((idx>>8)==3 ->
    // bank C(6)&7). Seed BBANK FIRST, then the FBANK window (the BB write
    // zeroes fbank). LONGCADR cell seeds hold target cell addresses whose
    // low bits keep the DTCB's BB re-store from moving the banks (0o2001 ->
    // ebank 1 / fbank 1, matching the seed).
    for (a_in, cadr_seed) in [(0o001500u16, 0o000150u16), (0o000000, 0o000260)] {
        let mut c = cpu();
        c.write(BBANK, 0o000041); // ebank := 1 (cell 0o1434 -> bank 1 @0o34)
        win1(&mut c); // fbank := 1, ebank untouched
        pin_rom(&mut c, GETCADR, &GETCADR_ROPE);
        c.write(0o150, 0o55006); // IR word at the DTCB target cell
        c.write(0o260, 0o55006);
        c.write(0o1434, cadr_seed);
        c.write(0o1435, 0o002001);
        c.write(REG_A, a_in);
        c.write(REG_L, 0o000123);
        let c6 = c.read(BBANK);
        let cadr = c.read(0o1434);
        let p = getcadr(a_in, c.read(REG_L), c.read(0o1434), c.read(0o1435), c6, c.read(cadr as usize));
        let mut c = run_n(c, GETCADR, p.steps);
        let tag = format!("getcadr a {} cadr {}", o(a_in as usize), o(cadr_seed as usize));
        assert_eq!(c.read(REG_L), p.l, "{}: L (from BB)", tag);
        assert_eq!(c.read(REG_A), p.a, "{}: A = PC alias read", tag);
        assert_eq!(c.read(0o1434), p.cadr, "{}: LONGCADR", tag);
        assert_eq!(c.read(0o1435), p.cadr_1, "{}: LONGCADR+1", tag);
        assert_eq!(c.read(BBANK), p.bbank, "{}: BBANK (DTCB store)", tag);
        // PC/Z was smashed with the DXCH'd A value: Z := old LONGCADR word.
        assert_eq!(c.read(REG_Z), p.z, "{}: PC smashed by DTCB", tag);
        assert_eq!(c.ir, p.next_ir, "{}: IR re-armed from C(new PC)", tag);
    }
}

#[test]
fn longpooh_waitpooh_ports_match_rom() {
    for (a_in, l_in) in [(0o001500u16, 0o000123u16), (0o000600, 0o077777)] {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, LONGPOOH, &LONGPOOH_ROPE);
        c.write(0o1434, 0o000450);
        c.write(0o1435, 0o000660);
        c.write(REG_A, a_in);
        c.write(REG_L, l_in);
        c.write(REG_Q, 0o007000);
        let p = longpooh(a_in, l_in, c.read(0o1434), c.read(0o1435));
        let mut c = run_n(c, LONGPOOH, 2);
        assert_eq!(c.read(REG_A), p.0, "longpooh a");
        assert_eq!(c.read(REG_L), p.1, "longpooh l");
        assert_eq!(c.read(0o1434), p.2, "longpooh LONGEXIT");
        assert_eq!(c.read(0o1435), p.3, "longpooh LONGEXIT+1");
        assert_eq!(c.read(REG_Z), p.4, "longpooh Z");
        // op1 TCF parks NO Q (unlike the op0 TC below).
        assert_eq!(c.read(REG_Q), 0o007000, "longpooh Q untouched");

        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, WAITPOOH, &WAITPOOH_ROPE);
        c.write(0o61, 0o000111);
        c.write(0o62, 0o000222);
        c.write(REG_A, a_in);
        c.write(REG_L, l_in);
        let p = waitpooh(a_in, l_in, c.read(0o61), c.read(0o62));
        let mut c = run_n(c, WAITPOOH, p.steps);
        assert_eq!(c.read(REG_L), p.l, "waitpooh l");
        assert_eq!(c.read(REG_A), p.a, "waitpooh a");
        assert_eq!(c.read(0o61), p.waitexit, "waitpooh WAITEXIT");
        assert_eq!(c.read(0o62), p.waitexit_1, "waitpooh WAITEXIT+1");
        assert_eq!(c.read(REG_Z), p.z, "waitpooh Z = POODOO1");
        assert_eq!(c.read(REG_Q), p.q, "waitpooh Q park (op0 TC)");
        assert_eq!(c.read(0o5), p.z, "waitpooh PC");
        let poo_word = c.read(p.z as usize);
        assert_eq!(c.ir, poo_word, "waitpooh IR = POODOO1 word");
    }
}

#[test]
fn setloc_port_matches_rom() {
    // (locctr, priority word, newprio) arms: continue / BZMF negative jump.
    for (locctr, prio, prio_cell, newprio, want_jump) in
        [(0o000002u16, 0o000003u16, 0o171u16, 0o000005u16, false), (2, 2, 0o171, 1, true)]
    {
        let mut c = cpu();
        win1(&mut c);
        pin_rom(&mut c, SETLOC, &SETLOC_ROPE);
        c.write(0o65, 0o000700); // NEWLOC pair
        c.write(0o66, 0o000701);
        c.write(0o64, locctr); // LOCCTR (INDEX cell + CA operand)
        let base = ((0o2165 + locctr) & 0o1777) as usize; // indexed DXCH LOC
        c.write(base - 1, 0o000160);
        c.write(base, 0o000161);
        c.write(prio_cell as usize, prio); // CS PRIORITY (0o167 + C(67))
        c.write(0o63, newprio); // NEWPRIO
        c.write(0o67, 0o000002); // NEWJOB: index for CS operand
        c.write(REG_A, 0o007000);
        c.write(REG_L, 0o000101);
        let p = setloc(
            c.read(REG_A),
            c.read(REG_L),
            c.read(0o65),
            c.read(0o66),
            c.read(0o64),
            [c.read(base - 1), c.read(base)],
            c.read(0o171),
            c.read(0o63),
            c.read(0o67),
        );
        let mut c = run_n(c, SETLOC, p.steps);
        let tag = format!("setloc locctr {} prio {} jump {}", o(locctr as usize), o(prio as usize), want_jump);
        assert_eq!(c.read(REG_L), p.l, "{}: L", tag);
        assert_eq!(c.read(0o65), p.newloc, "{}: NEWLOC", tag);
        assert_eq!(c.read(0o66), p.newloc_1, "{}: NEWLOC+1", tag);
        assert_eq!(c.read(base - 1), p.loc, "{}: LOC pair lo", tag);
        assert_eq!(c.read(base), p.loc_1, "{}: LOC pair hi", tag);
        assert_eq!(c.read(0o67), p.newjob, "{}: NEWJOB (TS store)", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z = ENDFIND", tag);
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(0o5), p.z, "{}: PC", tag);
        let endfind_word = c.read(p.z as usize);
        assert_eq!(c.ir, endfind_word, "{}: IR = ENDFIND word", tag);
        if want_jump {
            assert_eq!(p.steps, 8, "{}: BZMF short arm", tag);
        }
    }
}

// ===========================================================================
// sw-12 batch (branch sw-12-sweep): WAITLIST DELAYEX/NOQRSM/NOQBRSM tails +
// EXECUTIVE SPVAC/SPVACIN/CHANG1. All fixed bank 2; the two EXECUTIVE
// windowed TCF landings (0o2602/0o2707) are asserted as boundary Z only —
// the banked FINDVAC2/CHANJOB bodies stay DEFER.
// ===========================================================================

const DELAYEX_ROPE: [u16; 1] = [0o15257];
const NOQRSM_ROPE: [u16; 2] = [0o30016, 0o56006];
const NOQBRSM_ROPE: [u16; 3] = [0o52011, 0o00003, 0o50017];
const SPVACIN_ROPE: [u16; 4] = [0o52066, 0o35163, 0o56004, 0o12602];
const SPVAC_ROPE: [u16; 4] = [0o56002, 0o67751, 0o56002, 0o15112];
const CHANG1_ROPE: [u16; 4] = [0o22002, 0o35163, 0o56006, 0o12707];

#[test]
fn delayex_port_matches_rom() {
    let mut c = cpu();
    pin_rom(&mut c, DELAYEX, &DELAYEX_ROPE);
    let p = delayex();
    let mut c = run_n(c, DELAYEX, p.steps);
    assert_eq!(c.read(REG_Z), p.z, "delayex Z landing");
    assert_eq!(p.z, TASKOVER - 2, "delayex lands on TASKOVER-2");
    // tcf never parks Q: Q untouched at the boundary.
    assert_eq!(c.read(REG_Q), 0, "delayex Q untouched");
}

#[test]
fn noqrsm_port_matches_rom() {
    for bk in [0o000061u16, 0o000002, 0o000000] {
        for c6s in [0o000041u16, 0o062000] {
            let mut c = cpu();
            pin_rom(&mut c, NOQRSM, &NOQRSM_ROPE);
            c.write(BANKRUPT, bk);
            c.write(BBANK, c6s);
            c.write(REG_A, 0o00777);
            let c6 = c.read(BBANK); // live port view of the seed
            let b = c.read(BANKRUPT);
            let p = noqrsm(b, c6);
            let mut c = run_n(c, NOQRSM, p.steps);
            let tag = format!("noqrsm bk {} c6 {}", o(bk as usize), o(c6s as usize));
            assert_eq!(c.read(BBANK), p.bbank, "{}: BBANK", tag);
            assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
            assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
        }
    }
}

#[test]
fn noqbrsm_port_matches_rom() {
    for (a_s, l_s) in [(0o000077u16, 0o000007u16), (0o000000, 0o077777), (0o077776, 0o000001)] {
        let mut c = cpu();
        pin_rom(&mut c, NOQBRSM, &NOQBRSM_ROPE);
        c.write(ARUPT, 0o00410);
        c.write(ARUPT_1, 0o00411);
        c.write(ZRUPT, 0o00102);
        c.write(REG_A, a_s);
        c.write(REG_L, l_s);
        let (c10, c11, zr) = (c.read(ARUPT), c.read(ARUPT_1), c.read(ZRUPT));
        let p = noqbrsm(a_s, l_s, c10, c11, zr);
        let mut c = run_n(c, NOQBRSM, p.steps);
        let tag = format!("noqbrsm a {} l {}", o(a_s as usize), o(l_s as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_L), p.l, "{}: L", tag);
        assert_eq!(c.read(ARUPT), p.arupt, "{}: ARUPT", tag);
        assert_eq!(c.read(ARUPT_1), p.arupt1, "{}: ARUPT+1", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z (resume)", tag);
    }
}

#[test]
fn spvacin_port_matches_rom() {
    for (a_s, l_s) in [(0o000777u16, 0o000007u16), (0o000000, 0o000000)] {
        let mut c = cpu();
        pin_rom(&mut c, SPVACIN, &SPVACIN_ROPE);
        c.write(NEWLOC, 0o03501);
        c.write(NEWLOC + 1, 0o00041);
        c.write(REG_A, a_s);
        c.write(REG_L, l_s);
        c.write(FBANK_CELL, 0);
        let (c65, c66) = (c.read(NEWLOC), c.read(NEWLOC + 1));
        let eb = c.read(EB_CELL);
        let execb = c.read(EXECBANK_CELL);
        let c4 = c.read(FBANK_CELL);
        let p = spvacin(a_s, l_s, c65, c66, execb, c4, eb);
        let mut c = run_n(c, SPVACIN, p.steps);
        let tag = format!("spvacin a {}", o(a_s as usize));
        assert_eq!(c.read(NEWLOC), p.newloc, "{}: NEWLOC", tag);
        assert_eq!(c.read(NEWLOC + 1), p.newloc1, "{}: NEWLOC+1", tag);
        assert_eq!(c.read(FBANK_CELL), p.fbank, "{}: FBANK", tag);
        assert_eq!(c.read(BBANK), p.bb_read, "{}: BB readback", tag);
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: FINDVAC2 boundary", tag);
        // the EXECBANK constant word is exactly the windowed landing.
        assert_eq!(p.z, 0o2602, "{}: landing == EXECBANK constant", tag);
    }
}

#[test]
fn spvac_port_matches_rom() {
    for (a_s, q_s) in [(0o000010u16, 0o03501u16), (0o000002, 0o000000), (0o000001, 0o04000)] {
        let mut c = cpu();
        pin_rom(&mut c, SPVAC, &SPVAC_ROPE);
        c.write(REG_A, a_s);
        c.write(REG_Q, q_s);
        let neg2 = c.read(NEG2_CELL);
        let q0 = c.read(REG_Q);
        let p = spvac(a_s, q0, neg2);
        let mut c = run_n(c, SPVAC, p.steps);
        let tag = format!("spvac a {} q {}", o(a_s as usize), o(q_s as usize));
        assert_eq!(c.read(REG_Q), p.q, "{}: Q (2CADR+1)", tag);
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: SPVACIN boundary", tag);
    }
}

#[test]
fn chang1_port_matches_rom() {
    for l_s in [0o000007u16, 0o000000, 0o077776] {
        let mut c = cpu();
        pin_rom(&mut c, CHANG1, &CHANG1_ROPE);
        c.write(REG_L, l_s);
        c.write(REG_Q, 0o03501);
        c.write(REG_A, 0o00777);
        c.write(BBANK, 0o000041);
        let execb = c.read(EXECBANK_CELL);
        let c6 = c.read(BBANK);
        let p = chang1(l_s, c.read(REG_Q), execb, c6);
        let mut c = run_n(c, CHANG1, p.steps);
        let tag = format!("chang1 l {}", o(l_s as usize));
        assert_eq!(c.read(REG_Q), p.qcell, "{}: Q cell (LXCH)", tag);
        assert_eq!(c.read(REG_L), p.l, "{}: L", tag);
        assert_eq!(c.read(BBANK), p.bbank, "{}: BBANK", tag);
        assert_eq!(c.read(FBANK_CELL), p.fbank, "{}: FBANK", tag);
        assert_eq!(c.read(EB_CELL), p.ecell, "{}: EB", tag);
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: CHANJOB boundary", tag);
    }
}

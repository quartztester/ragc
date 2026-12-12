// sw-107 (issue #41): whole-program instruction-trace golden regression for
// the RETREAD50 rope (Block-2 CM module, Apollo 11 backup DSKY program).
//
// Companion to ragc-core/tests/retread50_golden_trace.rs, which pins the
// MCT-sampled Z-register trace. This test pins the FULL instruction trace:
// every executed step records (pc, raw IR word, A, L, Q, EBANK, FBANK) and
// the whole trace is pinned by its SHA-256 digest plus inline excerpt
// segments. A mutation probe (rom_flip mutation gate below) flips one boot
// ROM word and requires the pinned digest to change: if the engine's
// instruction semantics drift, this file fails loudly.
//
// Loader: ragc-ropes/res/RETREAD50.ROM is byte-identical to upstream
// Retread50/Retread50vb.bin (36 rows x 1024 big-endian 16-bit words, value
// = (word >> 1) & 0o77777, bit 0 = parity). Only rows 0o00-0o11 carry code;
// rom.rs BANK_IDX_REF permutes logical banks 0-3 (logical 2, the fixed bank
// at window 0o4000+, is file row 0). reset() latches PC = 0o4000, so the
// first executed word is row 0 word 0: INTHOLD (value 0o00004), the entry of
// FRESH_START_AND_RESTART.agc.
//
// Stop criterion: a FIXED budget of STEP_BUDGET step() calls. No wall clock,
// no external I/O: both peripherals are NoPeriph stubs that read 0o00000
// deterministically (same fixture as the Z-trace golden). The CH77 watchdog
// latches (TC-trap, RUPT-lock, night-watchman) are asserted clear every
// step: they are the only engine paths that could silently mask drift.
use ragc_core::consts::cpu::{REG_A, REG_L, REG_PC, REG_Q};
use std::convert::TryInto;
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

/// Fixed deterministic budget: number of cpu.step() calls in the window.
const STEP_BUDGET: usize = 65_536;
/// CH77 watchdog latch bits (TC_TRAP | RUPT_LOCK | NIGHT_WATCHMAN).
const CH77_WATCHDOGS: u16 = 0o00004 | 0o00010 | 0o00020;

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

/// Run STEP_BUDGET steps on `rope` and return the instruction trace, one
/// line per step(): "{n} {pc} {ir} {A} {L} {Q} {EB} {FB}" (octal). pc/ir are
/// the engine's latched state at the step() entry; A/L/Q/EB/FB the register
/// cells after the step. pc = read(REG_PC), ir = cpu.ir, EB = read(3),
/// FB = read(4). With `strict`, a CH77 watchdog latch trip fails the test;
/// without it the trace simply stops at the trip (used by the mutation
/// probe, whose poisoned boot is *expected* to hit the TC-trap watchdog).
fn instr_trace(rope: &[[u16; 1024]; 36], strict: bool) -> String {
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(rope, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();

    let mut out = String::with_capacity(STEP_BUDGET * 40);
    for n in 0..STEP_BUDGET {
        let pc = cpu.read(REG_PC);
        let ir = cpu.ir;
        let mct = cpu.step();
        let ch77 = cpu.read_io(0o77);
        if strict {
            assert_eq!(
                ch77 & CH77_WATCHDOGS,
                0,
                "watchdog latch fired at step {n} (pc=0o{pc:05o} ir=0o{ir:06o} mct={mct}): \
                 CH77=0o{ch77:06o}"
            );
        } else if ch77 & CH77_WATCHDOGS != 0 {
            out.push_str(&format!("WATCHDOG-TRIP step {n}\n"));
            break;
        }
        out.push_str(&format!(
            "{n:06} {pc:05o} {ir:06o} {:06o} {:06o} {:06o} {:04o} {:04o}\n",
            cpu.read(REG_A),
            cpu.read(REG_L),
            cpu.read(REG_Q),
            cpu.read(3),
            cpu.read(4),
        ));
    }
    out
}

// ---------------------------------------------------------------------------
// Minimal SHA-256 (FIPS 180-4), stdlib-only. Self-checked against the NIST
// "abc" vector by sha256_selfcheck below, so the pinned digest is trustworthy.
// ---------------------------------------------------------------------------
const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(msg: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bitlen = (msg.len() as u64) * 8;
    let mut data = msg.to_vec();
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bitlen.to_be_bytes());
    for chunk in data.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(v);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn hex32(d: &[u8; 32]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// Golden digest of the STEP_BUDGET-step instruction trace (regenerate only
/// with an explicit engine-semantics change, reviewed as a behavior change).
// Re-pinned sw-108 (issue #42 engine adjudication): the boot-pending
// DOWNRUPT seed `rupt: 1 << RUPT_DOWNRUPT` in AgcCpu::new was a phantom
// request (yaAGC boots with InterruptRequests[] all zero; DOWNRUPT is
// event-driven only, agc_engine.c:665-676/:1894-1898). Removing it
// extended the Retread50 yaAGC-oracle co-run match from 179 to 238
// instructions: the FRESH `CS 0o7645` at 0o4220 now executes and reads
// fixed-bank-3 word 0o2 (A=0o77775) exactly as yaAGC instead of being
// replaced by a phantom RUPT8 vector at 0o4040 (first_diff 179 -> 238,
// sw107_oracle/cmp.py). Old digest: 650ad0961c60cd4554a9cf4422f77160
// a2ab816f5316719a1f3594f0ac2e121d.
//
// Re-pinned sw-109 (issue #43 timer/RUPT event model): three oracle-faithful
// changes moved the Retread50 co-run first_diff 238 -> 2900:
//   1. The 1706-MCT periodic DOWNRUPT approximator is gone; RUPT8 now comes
//      only from a CH34+CH35-armed 20 ms one-shot (agc_engine.c:665-676,
//      :1894-1898).
//   2. Scaler ticks now bill yaAGC ExtraDelay stall cycles (TIME5 +1 at
//      :2171, TIME4 +1 at :2183, TIME1+TIME3 +2 at :2158/:2164, TIME2 carry
//      +1 at :2161, TIME6 +1 at :2191; the stall early-out at :1964-1967
//      runs AFTER ScalerCounter += SCALER_DIVIDER at :1933, so stalls are
//      real hardware cycles). The MCT ledger now counts real cycles, as
//      yaAGC CycleCounter does.
//   3. Timer prescan rephasing + disassembler MCT table pinned to the
//      execute() costs (CCS/CA/DV/MP/DCA/DCS/DAS/DXCH = 2/2/6/3/3/3/3/3,
//      instr::arith & instr::cf return values): the @238 `CCS 1050` at
//      0o5012 is now replaced by RUPT3 exactly like yaAGC (A keeps 0o21273),
//      and boot TCs at 0o4234/0o1043 retire with Q <- Z+1 (agc_engine.c:
//      2629) as in the oracle.
// Remaining known divergence (next batch lead): @2900 RUPT4 delivery phase,
// see docs or tests/sw109_timer_rupt_semantics.rs header notes.
// Old digest: 25a5a2caf238d3f0d615b91fef7a319bd648c36dff764358865100ea3f9d551b.
//
// Re-pinned sw-110 (issue #43 FULL ORACLE PARITY): the scaler-tick PINC/
// DINC unprogrammed steps are gone. yaAGC bills timer register increments
// as ExtraDelay cycles only and NEVER queues an unprogrammed step for them
// (agc_engine.c:2002-2003 "incrementing a timer register takes 1 machine
// cycle", :2158-2191 ExtraDelay++ sites, no unprog push anywhere). The
// per-step trace loses one line per in-window tick (stream otherwise
// identical), the prescan replacement window is one cycle for every MCT
// class (check :2489 precedes setup :2550; PendFlag :2490 protects later
// cycles), and prescan charges exactly the pumped cycles. Verified against
// the stock yaAGC oracle on this exact rope: instruction stream AND
// per-event real-cycle ledger match 0 diffs across 19,749 retire/replace
// events (30k cycles, sw107_oracle/cyc_dump + cmp). Determinism 2/2 before
// re-pinning. Old digest: d7f8c2bf8b5f8d728467690944bed3d58da7a8c0d37ea7e6785db3964ecb6d4e.
const GOLDEN_SHA256: &str = "31e6ac3c3728847db43db59c42ee1a76fc8dff409ed6d1aa41246ebb0f935580";

/// Inline excerpt pins: first 12 trace lines (boot into FRESH_START at
/// 0o4000) and last 4 lines of the window. If the digest drifts, these lines
/// say where.
const GOLDEN_HEAD: [&str; 12] = [
    "000000 04000 000004 000000 000000 000000 0000 0000",
    "000001 04001 034054 002003 000000 000000 0000 0000",
    "000002 04002 056006 000000 000000 000000 1400 2000",
    "000003 04003 012721 000000 000000 000000 1400 2000",
    "000004 02721 002715 000000 000000 002722 1400 2000",
    "000005 02715 037653 000000 000000 002722 1400 2000",
    "000006 02716 055050 000000 000000 002722 1400 2000",
    "000007 02717 002723 000000 000000 002720 1400 2000",
    "000008 02723 056002 002720 000000 000000 1400 2000",
    "000009 02724 054114 002720 000000 000000 1400 2000",
    "000010 02725 037626 037777 000000 000000 1400 2000",
    "000011 02726 054026 037777 000000 000000 1400 2000",
];
const GOLDEN_TAIL: [&str; 4] = [
    "065532 01043 005012 021273 000000 001044 1400 20000",
    "065533 05012 011050 000000 000000 001044 1400 20000",
    "065534 05014 005011 000000 000000 005015 1400 20000",
    "065535 05011 004224 000000 000000 005012 1400 20000",
];

#[test]
fn sha256_selfcheck() {
    // NIST FIPS 180-4 example: SHA-256("abc")
    assert_eq!(
        hex32(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn retread50_instr_trace_is_deterministic() {
    let a = instr_trace(ragc_ropes::RETREAD50_ROPE, true);
    let b = instr_trace(ragc_ropes::RETREAD50_ROPE, true);
    assert_eq!(a.len(), b.len(), "trace lengths differ across runs");
    assert!(a == b, "instruction trace differs byte-for-byte across runs");
}

#[test]
fn retread50_instr_trace_matches_golden() {
    let t = instr_trace(ragc_ropes::RETREAD50_ROPE, true);
    let got = hex32(&sha256(t.as_bytes()));
    let lines: Vec<&str> = t.lines().collect();
    assert_eq!(lines.len(), STEP_BUDGET);
    for (i, pin) in GOLDEN_HEAD.iter().enumerate() {
        assert_eq!(&lines[i], pin, "head excerpt mismatch at line {i}");
    }
    let n = lines.len();
    for (i, pin) in GOLDEN_TAIL.iter().enumerate() {
        assert_eq!(&lines[n - 4 + i], pin, "tail excerpt mismatch at {i}");
    }
    assert_eq!(
        got, GOLDEN_SHA256,
        "full-trace digest mismatch (head line 0 was {:?}) — instruction \
         semantics drifted",
        lines[0]
    );
}

/// Mutation gate: flip one value-bit of ROM word row0+1 (0o4001, the second
/// word of the boot segment). rope rows hold raw big-endian file words, so
/// flipping stored bit 1 (= BE raw bit 9 = value bit 8) turns CA 0o4054 into
/// CA 0o4454. The pinned digest MUST change — proof this golden actually
/// guards boot-path semantics.
#[test]
fn retread50_rom_flip_kills_golden() {
    let mut rope = Box::new(*ragc_ropes::RETREAD50_ROPE);
    rope[0][1] ^= 0o2; // stored bit 1: CA 0o4054 -> CA 0o4454 (value bit 8)
    let t = instr_trace(&rope, false);
    let clean = instr_trace(ragc_ropes::RETREAD50_ROPE, true);
    let clean_digest = hex32(&sha256(clean.as_bytes()));
    let mut_digest = hex32(&sha256(t.as_bytes()));
    // The poisoned trace also ends in a watchdog trip line: the bogus CA
    // desynchronises FRESH_START init and the program eventually TC-traps.
    assert!(
        t.lines().last().map_or(false, |l| l.starts_with("WATCHDOG-TRIP step ")),
        "poisoned boot expected to trip a CH77 watchdog, trace tail: {:?}",
        t.lines().last()
    );
    assert_eq!(clean_digest, GOLDEN_SHA256);
    assert_ne!(
        mut_digest, GOLDEN_SHA256,
        "MUTATION SURVIVED: flipping boot word row0+1 left the golden digest intact"
    );
    // and it must diverge, not just hash differently: find the first diff.
    let (i, (cl, ml)) = clean
        .lines()
        .zip(t.lines())
        .enumerate()
        .find(|(_, (a, b))| a != b)
        .expect("digests differ but line stream identical (impossible unless hasher broken)");
    println!("KILLED: first divergence at step {i}\n  clean: {cl}\n  poison: {ml}");
}


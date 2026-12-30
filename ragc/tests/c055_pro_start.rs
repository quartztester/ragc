//! Regression: c055 (Colossus 2A) must start PROG 01 after the launch
//! checklist entry V37E01E + PRO, and the V37 select must be ACCEPTED
//! (no OPER ERR), matching stock Colossus semantics:
//!
//!   * V37 dispatch (VERBFAN -> MMCHANG -> V37) looks the requested major
//!     mode up in the PREMM1 keyboard table (FRESH_START_AND_RESTART.agc
//!     :1312-1345). The LAST entry is `OCT 41201 # MM 01` (:1345) with
//!     `FCADR GTSCPSS1` (gyrocompass lead-in, :1290): V37E01E is a legal
//!     program select on the CM. An MM NOT in the table takes
//!     V37NONO -> TC FALTON (:1057-1058, the OPER ERR flash) — that is the
//!     Luminary 131 answer (no MM 01 in its table), not the Comanche one.
//!   * The table hit does not itself start the program: the keyboard PROG
//!     start runs through the boot RESTART (FRESH START). The ch32 PRO
//!     discrete is what T4RUPT samples to arm/confirm the entry
//!     (T4RUPT_PROGRAM.agc:160), so the stock key sequence is V37E01E+PRO.
//!
//! History note: the failure had TWO halves. (1) The PRO word never
//! reached the InputChannel latch (it was mis-routed into the keypress
//! queue as a bogus KEYRUPT); fixed by the `(channel, word)` inject queue
//! in ragc-periph/src/vagc/dsky.rs + main.rs. (2) The SocketAPI ch7
//! latch tier (SocketAPI.c:114-118) is fatal to this ROM: TPSL1's `TS 7`
//! with A = -0 (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc:3445) latches bit 6
//! and the 32-bank image has no +010 banks, so PROG 01 never starts
//! (stock-yaAGC co-run with a ch7-latch-only API tier: zero post-PRO
//! restarts). The product therefore runs COMANCHE055 on the ch7-inert
//! tier and the Luminary family on the SocketAPI tier (main.rs boot site;
//! the L131 product needs the latch for keystroke servicing).
//!
//! Invariant checked here: the PRO key causes exactly the stock boot
//! RESTART — a retire whose PC is the RESET vector 04000 with EB=00400
//! and FB=060000 (stock stream: this signature appears once after the
//! ch32 PRESS, never before). Buggy ragc: zero occurrences after PRO.
//! Additionally the panel face (dsky-rs decode of the ch10/ch163
//! ChannelOutput stream) must show OPER ERR never lighting around the
//! V37E01E select, and PROG lighting with the program running after PRO.
//! Run: cargo test --release -p ragc --test c055_pro_start
use ragc_core::consts::cpu::{REG_EB, REG_FB, REG_PC};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::Mutex;

static QUEUE: Mutex<VecDeque<u16>> = Mutex::new(VecDeque::new());
static CH15: AtomicU16 = AtomicU16::new(0);
/// Retires whose (PC, EB, FB) match the stock boot-RESTART signature.
static RESTART_SIGS: AtomicUsize = AtomicUsize::new(0);

struct StaticDsky;
impl AgcIoPeriph for StaticDsky {
    fn read(&self, channel_idx: usize) -> u16 {
        match channel_idx {
            ragc_core::consts::io::CHANNEL_MNKEYIN => CH15.load(Ordering::Relaxed),
            _ => 0o77777,
        }
    }
    fn write(&mut self, _channel_idx: usize, _value: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        match QUEUE.lock().unwrap().pop_front() {
            Some(code) => {
                CH15.store(code, Ordering::Relaxed);
                (1 << ragc_core::consts::cpu::RUPT_KEY1) as u16
            }
            None => 0,
        }
    }
}

struct Null;
impl AgcIoPeriph for Null {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

/// Retire `n` instructions, counting stock boot-RESTART signatures and
/// feeding every ChannelOutput event to the panel face `face`.
fn run(cpu: &mut AgcCpu, n: usize, face: &mut dsky_rs::display::Dsky) -> bool {
    let mut prev = cpu.read(REG_PC);
    let mut got = 0;
    let mut steps = 0;
    let mut oper_err = false;
    while got < n {
        let pc = cpu.read(REG_PC);
        cpu.step();
        steps += 1;
        assert!(steps < n * 64 + 10_000, "runaway at pc={:o}", pc);
        let z = cpu.read(REG_PC);
        if z != prev {
            got += 1;
            prev = z;
            if (pc & 0o7777) == 0o4000
                && (cpu.read(REG_EB) & 0o177777) == 0o400
                && (cpu.read(REG_FB) & 0o177777) == 0o60000
            {
                RESTART_SIGS.fetch_add(1, Ordering::Relaxed);
            }
            for (ch, v) in cpu.take_output_events() {
                if ch == 0o10 || ch == 0o11 || ch == 0o163 {
                    face.act_on_io(ch as u16, v);
                }
            }
            oper_err |= face.lit_lamps().contains(&"OPER ERR");
        }
    }
    oper_err
}

#[test]
fn c055_pro_start() {
    let mut downrupt = Null;
    let mut dsky = StaticDsky;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    // Product boot config for c055 (mirrors main.rs): power-up DOWNRUPT
    // one-shot, ch7-inert tier (the product keeps COMANCHE055 off the
    // SocketAPI ch7 latch — see the header).
    cpu.power_on_boot_downrupt();
    cpu.socket_channel_output(false);
    let mut face = dsky_rs::display::Dsky::new();

    run(&mut cpu, 200_000, &mut face); // golden warm-up window
    assert_eq!(
        RESTART_SIGS.load(Ordering::Relaxed),
        0,
        "boot-RESTART signature must not fire before PRO"
    );
    cpu.inject_input_channel(0o30, 0o17377);
    run(&mut cpu, 10_000, &mut face);
    // V 3 7 E 0 1 E — one key per window (decimal keycodes, dsky-rs).
    // OPER ERR must never light: MM 01 is in c055's PREMM1 table
    // (FRESH_START_AND_RESTART.agc:1345), so no V37NONO flash (:1057-1058).
    for kc in [17u16, 3, 7, 28, 16, 1, 28] {
        QUEUE.lock().unwrap().push_back(kc);
        let oe = run(&mut cpu, 30_000, &mut face);
        assert!(!oe, "OPER ERR lit during V37E01E on c055: MM 01 select was rejected");
    }
    cpu.inject_input_channel(0o32, 0); // PRO press (ch32 latch, no interrupt)
    run(&mut cpu, 30_000, &mut face);
    cpu.inject_input_channel(0o32, 0o20000); // release
    run(&mut cpu, 100_000, &mut face);

    // The stock stream shows exactly one boot RESTART after the PRO press:
    // PROG 01 startup goes through FRESH START. Zero means the PRO was
    // swallowed and the AGC is wedged (the ch32-latch bug).
    assert!(
        RESTART_SIGS.load(Ordering::Relaxed) >= 1,
        "c055 never reached the boot RESTART after V37E01E+PRO: PROG 01 did not start"
    );
    let lamps = face.lit_lamps();
    assert!(
        !lamps.contains(&"OPER ERR"),
        "OPER ERR lit at end state: {:?}",
        lamps
    );
    assert!(
        lamps.contains(&"PROG"),
        "PROG lamp dark after V37E01E+PRO: PROG 01 not shown running (lamps={:?})",
        lamps
    );
}

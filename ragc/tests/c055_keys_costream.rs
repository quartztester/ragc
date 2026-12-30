//! Deterministic ragc co-run of the c055 launch-checklist key sequence,
//! byte-comparable with the stock-yaAGC stream produced by
//! `ragc-core/tests/harness/c055_key_harness.c` (same retire-dump contract
//! as sw-111). Keys ride a static-queue DSKY peripheral (is_interrupt →
//! RUPT_KEY1 exactly like `DskyDisplay`); PRO is a raw ch32 bus latch write
//! (stock WriteIO, no interrupt — SocketAPI.c:242-245 raises one for ch015
//! only).
//! Run: cargo test --release -p ragc --test c055_keys_costream -- --ignored --nocapture
use ragc_core::consts::cpu::{REG_A, REG_EB, REG_FB, REG_L, REG_PC, REG_Q};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Mutex;

static QUEUE: Mutex<VecDeque<u16>> = Mutex::new(VecDeque::new());
static CH15: AtomicU16 = AtomicU16::new(0);
/// Last ch10 display write observed by the peripheral (for CH10 events).
static CH10: AtomicU16 = AtomicU16::new(0x8000);

struct StaticDsky;
impl AgcIoPeriph for StaticDsky {
    fn read(&self, channel_idx: usize) -> u16 {
        match channel_idx {
            ragc_core::consts::io::CHANNEL_MNKEYIN => CH15.load(Ordering::Relaxed),
            _ => 0o77777,
        }
    }
    fn write(&mut self, channel_idx: usize, value: u16) {
        if channel_idx == ragc_core::consts::io::CHANNEL_DSKY {
            CH10.store(value, Ordering::Relaxed);
        }
    }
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

/// Retire `n` instructions, printing the sw-111 dump lines plus CH10
/// change events, exactly like the stock harness's `run()`.
fn run(cpu: &mut AgcCpu, n: usize) {
    let mut prev = cpu.read(REG_PC);
    let mut got = 0;
    let mut steps = 0;
    let mut prev_ch10: u16 = 0x8000;
    while got < n {
        let pc = cpu.read(REG_PC);
        cpu.step();
        steps += 1;
        assert!(steps < n * 64 + 10_000, "runaway at pc={:o}", pc);
        let z = cpu.read(REG_PC);
        if z != prev {
            got += 1;
            prev = z;
            println!(
                "{:05o} {:05o} {:05o} {:05o} {:05o} {:05o}",
                pc & 0o7777,
                cpu.read(REG_A) & 0o77777,
                cpu.read(REG_L) & 0o77777,
                cpu.read(REG_Q) & 0o77777,
                cpu.read(REG_EB) & 0o177777,
                cpu.read(REG_FB) & 0o177777
            );
            let v = CH10.load(Ordering::Relaxed);
            if v != prev_ch10 {
                println!("CH10 {:05o}", v);
                prev_ch10 = v;
            }
            for _ev in cpu.take_output_events() {}
        }
    }
}

#[test]
#[ignore = "ragc co-run stream for stock diff (c055_key_harness.c)"]
fn c055_keys_costream() {
    let mut downrupt = Null;
    let mut dsky = StaticDsky;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    // Product boot config (mirrors main.rs): power-up DOWNRUPT one-shot,
    // ch7 superbank latch OFF (NullAPI tier).
    cpu.power_on_boot_downrupt();

    run(&mut cpu, 200_000); // golden warm-up window
    cpu.inject_input_channel(0o30, 0o17377);
    println!("CH30 17377");
    run(&mut cpu, 10_000);
    // V 3 7 E 0 1 E — one key per window (decimal keycodes, dsky-rs).
    for kc in [17u16, 3, 7, 28, 16, 1, 28] {
        QUEUE.lock().unwrap().push_back(kc);
        println!("KEY {:03o}", kc);
        run(&mut cpu, 30_000);
    }
    cpu.inject_input_channel(0o32, 0);
    println!("CH32 PRESS");
    run(&mut cpu, 30_000);
    cpu.inject_input_channel(0o32, 0o20000);
    println!("CH32 REL");
    run(&mut cpu, 3_000_000);
}

//! sw-111 (issue #44): ragc-side retire-stream dump for the stock-yaAGC
//! oracle co-run. Emits ONE line per retired instruction in the exact
//! `sw111_oracle/rope_dump.c` format:
//!   "pc A L Q EB FB"  — pc = entry Z & 0o7777 (window form, like the
//!   oracle's `c(RegZ) & 07777` after stock 12-bit truncation),
//!   A/L/Q & 0o77777, EB/FB & 0o177777, all `%05o`.
//! Writes /tmp/r50_ragc.txt (RETREAD50, adjudicates the batch-80 engine
//! fixes against the Retread50 0-diff contract) and /tmp/l131_ragc.txt
//! (LUMINARY131 co-run, issue #44). Run: cargo test -p ragc-core
//! --release --test l131_oracle_dump -- --nocapture
use ragc_core::consts::cpu::{REG_A, REG_L, REG_PC, REG_Q};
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

fn dump(rope: &[[u16; 1024]; 36], n: usize) -> String {
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(rope, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    let mut out = String::with_capacity(n * 34);
    // Mirror the stock harness gate exactly (sw111_oracle/rope_dump.c):
    // a line is a RETIRE, emitted only when the step changed Z, and the
    // line counter advances only on those.  Non-retire steps (RUPT
    // fill/ExtraDelay drain, agc_engine.c:2539 ExtraDelay consumed with
    // Z untouched) must not emit or count, or the stream gains a phantom
    // retire at every interrupt entry.
    let mut prev_z = cpu.read(REG_PC);
    let mut emitted = 0usize;
    let mut steps = 0usize;
    while emitted < n {
        let pc = cpu.read(REG_PC);
        cpu.step();
        steps += 1;
        assert!(steps < n * 64 + 1000, "dump not finite");
        let z = cpu.read(REG_PC);
        if z != prev_z {
            out.push_str(&format!(
                "{:05o} {:05o} {:05o} {:05o} {:05o} {:05o}\n",
                pc & 0o7777,
                cpu.read(REG_A) & 0o77777,
                cpu.read(REG_L) & 0o77777,
                cpu.read(REG_Q) & 0o77777,
                cpu.read(3) & 0o177777,
                cpu.read(4) & 0o177777,
            ));
            prev_z = z;
            emitted += 1;
        }
    }
    out
}

#[test]
fn dump_both_ropes() {
    const N: usize = 200_000;
    std::fs::write("/tmp/r50_ragc.txt", dump(ragc_ropes::RETREAD50_ROPE, N)).unwrap();
    std::fs::write(
        "/tmp/l131_ragc.txt",
        dump(ragc_ropes::LUMINARY131_ROPE, N),
    )
    .unwrap();
    println!("wrote /tmp/r50_ragc.txt /tmp/l131_ragc.txt");
}

/// Retire-indexed instruction-word trace (pc + latched IR) for localizing
/// co-run divergences: one line per step: "n pc ir".
#[test]
fn dump_ir() {
    const N: usize = 6000;
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    let mut out = String::new();
    for n in 0..N {
        let pc = cpu.read(REG_PC);
        let ir = cpu.ir;
        cpu.step();
        out.push_str(&format!("{n:06} {:05o} {:06o}\n", pc & 0o7777, ir));
    }
    std::fs::write("/tmp/l131_ragc_ir.txt", out).unwrap();
    println!("wrote /tmp/l131_ragc_ir.txt");
}

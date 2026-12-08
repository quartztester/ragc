use crate::cpu;
use crate::cpu::AgcCpu;
use crate::mem;
use heapless::spsc::Queue;
use std::boxed::Box;

#[allow(dead_code)]
pub fn init_agc<'a>() -> AgcCpu<'a> {
    // The SPSC producer inside AgcMemoryMap borrows the queue, so the queue
    // must outlive the returned cpu. Leaking a small queue per test cpu is
    // fine in tests.
    let rupt_queue: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (rupt_tx, _rupt_rx) = rupt_queue.split();

    let mut mm = mem::AgcMemoryMap::new_blank(rupt_tx);
    mm.enable_rom_write();
    cpu::AgcCpu::new(mm)
}

#[allow(dead_code)]
pub fn validate_cpu_state(cpu: &mut AgcCpu, expect_pc: u16) {
    // The fork tracks the live PC in the REG_PC cell; REG_Z is a regular
    // user register that step() no longer mirrors the PC into.
    assert_eq!(cpu.read(cpu::REG_PC), expect_pc);
}

// ad/logic tests have never compiled since the fork's memory-map rework
// (they were gated behind the broken `std` feature) and their expectations
// predate the current CPU semantics. Kept gated until someone revalidates
// them against yaAGC; issue #4 un-gated only the MP/read_dp vectors it
// verified.
#[cfg(feature = "std")]
mod ad;
mod arith;
#[cfg(feature = "std")]
mod logic;

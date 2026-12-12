use crate::mem::AgcMemType;
use heapless::spsc::Producer;
use log::error;

// =============================================================================
// Public Structures
// =============================================================================
// Stock parity (agc_engine.c FindMemoryWord :2444-2447 + Assign :879-883):
// cells 0o32..=0o60 of the unswitched-erasable block (CDU/OPT/PIPA counters,
// RHC, INLINK/OUTLINK, ALTM) are *plain Erasable[0] cells* in the engine.
// The hardware side-effects (CDU burst output, gyro torquing, RHC channel
// input) hang off input/output-channel events in performIoOps/BurstOutput —
// with the co-run channel fixtures quiescent they never fire — and the
// Assign() path applies NO register-specific editing there (only offsets
// 0o20..=0o23 are edited). So program writes to 0o32..=0o60 land in the
// cell and read back verbatim, and cells "read-only" in hardware
// (CDUX..PIPAZ) are writable RAM in the engine. ragc previously dropped
// those writes and returned synthesized zeros, which diverged on
// Luminary099: TS 0052 at retire 585 stored A into the CDUZCMD cell, and
// CA 0052 at retire 1343 read it back (stock A=67344, ragc A=0).
#[derive(Clone)]
pub struct AgcSpecialRegs {
    pub store: [u16; 0o61],
}

// =============================================================================
// Implementations
// =============================================================================
impl AgcSpecialRegs {
    pub fn new(_rupt_tx: Producer<u8, 8>) -> Self {
        Self {
            store: [0; 0o61],
        }
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.store = [0; 0o61];
    }
}

impl AgcMemType for AgcSpecialRegs {
    fn read(&self, bank_idx: usize, bank_offset: usize) -> u16 {
        if bank_idx != 0 || bank_offset >= 0o61 {
            error!(
                "Accessing SpecialRegs out of range bank {:#x} offset 0o{:o}",
                bank_idx, bank_offset
            );
            return 0;
        }
        self.store[bank_offset]
    }

    fn write(&mut self, _bank_idx: usize, bank_offset: usize, value: u16) {
        if bank_offset >= 0o61 {
            error!("Special write out of range: 0o{:o}", bank_offset);
            return;
        }
        // Stock Assign(): offsets >= REG16 store `Value & 077777`
        // (agc_engine.c:879-881) — the 15-bit/+0-truncation arm.
        self.store[bank_offset] = value & 0o77777;
    }
}

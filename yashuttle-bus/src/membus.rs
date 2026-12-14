//! MemoryBus — verbatim port of stock membus.c/membus.h: the AP-101S's
//! single shared main storage behind the get/set/protect API.
//! addrMask = totalHWCount - 1 (membus.c:10) is a size-1 mask, NOT a
//! power-of-2 wrap — for the real 0x40000-word MCM it is all-ones, but a
//! smaller MCM gets a non-contiguous mask (wordCount 3 -> mask 5 -> the
//! edge golden pins addr 2 landing on hw 0).
//!
//! Omitted from stock: the YAGPC_PROTSET stderr debug trace in
//! membus_set_store_protect (pointer-delta print, off by default, no
//! stdout/behaviour effect — same omission policy as run.c's traces).

use crate::mcm::Mcm;

/// PSA locations the POO (AP-101S-instruction-set.txt 2.5.2) says "must
/// not be store protected" — verbatim ranges from membus.c:62-77.
fn psa_must_not_protect(hw: u32) -> bool {
    if hw <= 0x0007 {
        return true;
    } // power off interrupt PSW
    if (0x00a4..=0x00a5).contains(&hw) {
        return true;
    } // BCE 25 storage
    if (0x00b0..=0x00b1).contains(&hw) {
        return true;
    } // counter 1/2 high
    if (0x00c0..=0x0102).contains(&hw) {
        return true;
    } // putaway
    if (0x0104..=0x013f).contains(&hw) {
        return true;
    } // diagnostics
    // Old PSW locations: each interrupt class has an old/new pair four
    // halfwords apart; it is the OLD half the hardware stores into.
    const OLD_PSW: [u32; 11] = [
        0x0040, 0x0048, 0x0058, 0x0060, 0x0068, 0x0070, 0x0078, 0x0080, 0x0088, 0x0090, 0x0098,
    ];
    OLD_PSW.iter().any(|&b| hw >= b && hw < b + 4)
}

pub struct MemoryBus {
    pub mcm: Mcm,
    pub total_hw_count: u32,
    pub addr_mask: u32,
}

impl MemoryBus {
    pub fn new(mcm: Mcm) -> Self {
        let total = (mcm.word_count as u32) * 2;
        MemoryBus {
            mcm,
            total_hw_count: total,
            addr_mask: total.wrapping_sub(1),
        }
    }

    pub fn get16(&self, addr: u32) -> u32 {
        self.mcm.get16(addr & self.addr_mask)
    }
    pub fn get32(&self, addr: u32) -> u32 {
        self.mcm.get32(addr & self.addr_mask)
    }
    pub fn set16(&mut self, addr: u32, v: u32, check_protect: bool) -> bool {
        self.mcm.set16(addr & self.addr_mask, v, check_protect)
    }
    pub fn set32(&mut self, addr: u32, v: u32, check_protect: bool) -> bool {
        self.mcm.set32(addr & self.addr_mask, v, check_protect)
    }
    pub fn load16(&mut self, base: u32, bytes: &[u8]) {
        let hw_count = bytes.len() / 2;
        for i in 0..hw_count {
            let v = ((bytes[i * 2] as u32) << 8) | bytes[i * 2 + 1] as u32;
            self.set16(base + i as u32, v, false);
        }
    }
    /// Protect set goes through the PSA exemption AFTER the bus mask
    /// (membus.c:102: `if (v && psa_must_not_protect(addr & b->addrMask)) v = false`).
    pub fn set_store_protect(&mut self, addr: u32, v: bool) {
        let masked = addr & self.addr_mask;
        let v = if v && psa_must_not_protect(masked) {
            false
        } else {
            v
        };
        self.mcm.set_store_protect(masked, v);
    }
    pub fn get_store_protect(&self, addr: u32) -> bool {
        self.mcm.get_store_protect(addr & self.addr_mask)
    }
}

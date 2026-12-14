//! MCM + MemoryBus — private in-crate port of the subset of stock
//! mcm.c/membus.c this tier touches (cpuea mem.rs precedent; the canonical
//! backbone is yashuttle-bus on sw-150-bus — convergence noted in NOTES.md).
//! Byte-exact big-endian storage, 19-bit mcm mask, bus addrMask, silent
//! drop of out-of-range writes (JS TypedArray quirk), store-protect gating,
//! and membus.c's POO-2.5.2 "PSA must not be store protected" exemption,
//! which matters the moment this tier arms protections in scenarios.

pub const WORD_COUNT: usize = 0x40000; // 0x80000 halfwords

#[derive(Clone)]
pub struct MemBus {
    data: Vec<u8>,
    prot: Vec<bool>,
    addr_mask: u32,
}

impl MemBus {
    pub fn new() -> Self {
        MemBus {
            data: vec![0u8; WORD_COUNT * 4],
            prot: vec![false; WORD_COUNT * 2],
            addr_mask: (WORD_COUNT * 2 - 1) as u32,
        }
    }
    fn total(&self) -> usize {
        WORD_COUNT * 4
    }
    fn mask(&self, addr: u32) -> usize {
        (addr & self.addr_mask) as usize
    }
    /// mcm_get16: masked, bounds-checked big-endian read.
    pub fn get16(&self, addr: u32) -> u32 {
        let addr = (addr & 0x7_ffff) as usize;
        let bi = addr * 2;
        let total = self.total();
        let hi = if bi < total { self.data[bi] as u32 } else { 0 };
        let lo = if bi + 1 < total { self.data[bi + 1] as u32 } else { 0 };
        (hi << 8) | lo
    }
    /// mcm_get32 through the bus mask (membus_get32).
    pub fn get32(&self, addr: u32) -> u32 {
        // membus masks with addrMask, mcm re-masks even: addr &= 0x7fffe.
        let a = self.mask(addr) as u32;
        (self.get16(a) << 16) | self.get16(a.wrapping_add(1))
    }
    /// membus_set16 -> mcm_set16 with the caller's checkProtect.
    pub fn set16(&mut self, addr: u32, v: u32, check_protect: bool) -> bool {
        let addr = self.mask(addr);
        if check_protect && addr < WORD_COUNT * 2 && self.prot[addr] {
            return false;
        }
        let bi = addr * 2;
        let total = self.total();
        if bi < total {
            self.data[bi] = ((v >> 8) & 0xff) as u8;
        }
        if bi + 1 < total {
            self.data[bi + 1] = (v & 0xff) as u8;
        }
        true
    }
    /// membus_set32 -> mcm_set32: both protect bits tested before either
    /// half is written; halves then go one at a time through the halfword
    /// path (main storage is two MCMs; only the halfword path routes).
    pub fn set32(&mut self, addr: u32, v: u32, check_protect: bool) -> bool {
        let addr = self.mask(addr) as u32;
        if check_protect && (self.prot_halfword(addr) || self.prot_halfword(addr + 1)) {
            return false;
        }
        self.set16(addr, (v >> 16) & 0xffff, false);
        self.set16(addr + 1, v & 0xffff, false);
        true
    }
    pub fn get_store_protect(&self, addr: u32) -> bool {
        self.prot_halfword(self.mask(addr) as u32)
    }
    /// membus_set_store_protect incl. the PSA exemption (stock membus.c:
    /// these locations are hardware-written; the machine itself refuses to
    /// protect them).
    pub fn set_store_protect(&mut self, addr: u32, v: bool) {
        let a = self.mask(addr);
        let mut v = v;
        if v && psa_must_not_protect(a as u32) {
            v = false;
        }
        if a < WORD_COUNT * 2 {
            self.prot[a] = v;
        }
    }
    fn prot_halfword(&self, addr: u32) -> bool {
        let a = (addr & self.addr_mask) as usize;
        a < WORD_COUNT * 2 && self.prot[a]
    }
}

impl Default for MemBus {
    fn default() -> Self {
        Self::new()
    }
}

/// stock membus.c psa_must_not_protect(), ranges verbatim.
fn psa_must_not_protect(hw: u32) -> bool {
    if hw <= 0x0007 {
        return true; // power off interrupt PSW
    }
    if (0x00a4..=0x00a5).contains(&hw) {
        return true; // BCE 25 storage
    }
    if (0x00b0..=0x00b1).contains(&hw) {
        return true; // counter 1/2 high halfwords
    }
    if (0x00c0..=0x0102).contains(&hw) {
        return true; // putaway
    }
    if (0x0104..=0x013f).contains(&hw) {
        return true; // diagnostics
    }
    // Old-PSW save locations (the hardware stores into the OLD half of each
    // class's pair — every interrupt swap writes here).
    const OLD_PSW: [u32; 11] = [
        0x0040, 0x0048, 0x0058, 0x0060, 0x0068, 0x0070, 0x0078, 0x0080, 0x0088, 0x0090, 0x0098,
    ];
    OLD_PSW.iter().any(|&o| (o..o + 4).contains(&hw))
}

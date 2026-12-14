//! MCM + MemoryBus — private in-crate port of stock mcm.c/membus.c for the
//! halfword path this tier touches. Byte-exact big-endian storage, 19-bit
//! mcm mask, bus addrMask, out-of-range writes silently dropped (JS
//! TypedArray quirk), and store-protect gating.
//!
//! `touched` records halfwords where a write actually landed, so callers can
//! diff storage against a baseline the same way the oracle's full 0..0x80000
//! scan does; shortcut: it relies on every store routing through these four
//! methods — upgrade if a bulk loader is ever added.

pub const WORD_COUNT: usize = 0x40000; // 0x80000 halfwords

#[derive(Clone)]
pub struct MemBus {
    data: Vec<u8>,
    prot: Vec<bool>,
    pub touched: Vec<u32>,
}

impl MemBus {
    pub fn new() -> Self {
        MemBus {
            data: vec![0u8; WORD_COUNT * 4],
            prot: vec![false; WORD_COUNT * 2],
            touched: Vec::new(),
        }
    }
    pub fn clear_touched(&mut self) {
        self.touched.clear();
    }
    fn total(&self) -> usize {
        WORD_COUNT * 4
    }
    /// mcm_get16: addr &= 0x7ffff, bounds-checked big-endian read.
    pub fn get16(&self, addr: u32) -> u32 {
        let addr = (addr & 0x7_ffff) as usize;
        let bi = addr * 2;
        let total = self.total();
        let hi = if bi < total { self.data[bi] as u32 } else { 0 };
        let lo = if bi + 1 < total { self.data[bi + 1] as u32 } else { 0 };
        (hi << 8) | lo
    }
    /// mcm_get32: addr &= 0x7fffe, two halfwords.
    pub fn get32(&self, addr: u32) -> u32 {
        let addr = (addr & 0x7_fffe) as u32;
        (self.get16(addr) << 16) | self.get16(addr + 1)
    }
    /// mcm_set16 with mcm_set16's protect check (caller passes checkProtect).
    pub fn set16(&mut self, addr: u32, v: u32, check_protect: bool) -> bool {
        // membus masks first: addr &= 0x7ffff (totalHW-1, totalHW = 0x80000).
        let addr = (addr & 0x7_ffff) as usize;
        if check_protect && addr < WORD_COUNT * 2 && self.prot[addr] {
            return false;
        }
        let bi = addr * 2;
        let total = self.total();
        let mut landed = false;
        if bi < total {
            self.data[bi] = ((v >> 8) & 0xff) as u8;
            landed = true;
        }
        if bi + 1 < total {
            self.data[bi + 1] = (v & 0xff) as u8;
            landed = true;
        }
        if landed {
            self.touched.push(addr as u32);
        }
        landed
    }
    /// mcm_set32: both protect bits tested before either half is written;
    /// halves then go one at a time through the halfword path.
    pub fn set32(&mut self, addr: u32, v: u32, check_protect: bool) -> bool {
        let addr = (addr & 0x7_ffff) as u32;
        if check_protect
            && (self.prot_halfword(addr) || self.prot_halfword(addr + 1))
        {
            return false;
        }
        self.set16(addr, (v >> 16) & 0xffff, false);
        self.set16(addr + 1, v & 0xffff, false);
        true
    }
    pub fn get_store_protect(&self, addr: u32) -> bool {
        self.prot_halfword(addr & 0x7_ffff)
    }
    pub fn set_store_protect(&mut self, addr: u32, v: bool) {
        // PSA exemption rules in stock membus.c only matter to the exec/interrupt
        // tier; no fixture here sets protect bits. shortcut: revisit when
        // store-protect goldens are added by the decode tier.
        let a = (addr & 0x7_ffff) as usize;
        if a < WORD_COUNT * 2 {
            self.prot[a] = v;
        }
    }
    fn prot_halfword(&self, addr: u32) -> bool {
        let a = (addr & 0x7_ffff) as usize;
        a < WORD_COUNT * 2 && self.prot[a]
    }
}

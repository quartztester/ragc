//! MCM (EPCM core memory) — verbatim port of stock mcm.c/mcm.h.
//!
//! The get-masks/set-do-not-mask asymmetry is stock behaviour copied
//! 1:1 from the JS TypedArray semantics (mcm.c:20-27 comment):
//!  * get16/get32 mask the address into the 19-bit halfword space;
//!  * set16/set32 do NOT mask — a masked-out address simply fails the
//!    byte-bounds test and the write is silently DROPPED, while the
//!    function still returns true.
//! Out-of-range read bytes yield 0 instead of throwing (JS quirk).

#[derive(Clone)]
pub struct Mcm {
    pub word_count: usize,
    pub data: Vec<u8>,  // word_count*4 bytes, big-endian
    pub prot: Vec<bool>, // word_count*2 entries, one per halfword
}

impl Mcm {
    pub fn new(word_count: u32) -> Self {
        let wc = word_count as usize;
        Mcm {
            word_count: wc,
            data: vec![0u8; wc * 4],
            prot: vec![false; wc * 2],
        }
    }

    fn total_bytes(&self) -> usize {
        self.word_count * 4
    }

    /// mcm_get16: addr &= 0x7ffff, per-byte bounds -> 0 outside.
    pub fn get16(&self, addr: u32) -> u32 {
        let addr = (addr & 0x7_ffff) as usize;
        let bi = addr * 2;
        let total = self.total_bytes();
        let hi = if bi < total { self.data[bi] as u32 } else { 0 };
        let lo = if bi + 1 < total { self.data[bi + 1] as u32 } else { 0 };
        (hi << 8) | lo
    }

    /// mcm_get32: addr &= 0x7fffe (odd addr rounds DOWN), two halfwords.
    pub fn get32(&self, addr: u32) -> u32 {
        let addr = addr & 0x7_fffe;
        (self.get16(addr) << 16) | self.get16(addr + 1)
    }

    /// halfword_protected (mcm.c:43): bounds-guarded, NO address mask.
    fn halfword_protected(&self, addr: u32) -> bool {
        (addr as usize) < self.word_count * 2 && self.prot[addr as usize]
    }

    /// mcm_set16: NO address mask (see module comment). Protect refusal
    /// returns false; a silently dropped out-of-range write still returns
    /// true — exactly stock's boolean contract.
    pub fn set16(&mut self, addr: u32, v: u32, check_protect: bool) -> bool {
        if check_protect && self.halfword_protected(addr) {
            return false;
        }
        let bi = (addr as usize) * 2;
        let total = self.total_bytes();
        if bi < total {
            self.data[bi] = ((v >> 8) & 0xff) as u8;
        }
        if bi + 1 < total {
            self.data[bi + 1] = (v & 0xff) as u8;
        }
        true
    }

    /// mcm_set32: BOTH protect bits tested before either half is written
    /// (all-or-nothing), then halves go through the halfword path with
    /// checkProtect=false. NOTE: no address mask, same as set16.
    pub fn set32(&mut self, addr: u32, v: u32, check_protect: bool) -> bool {
        if check_protect
            && (self.halfword_protected(addr) || self.halfword_protected(addr + 1))
        {
            return false;
        }
        self.set16(addr, (v >> 16) & 0xffff, false);
        self.set16(addr + 1, v & 0xffff, false);
        true
    }

    /// mcm_load16: bulk BE halfwords at `base`, bypassing protect;
    /// odd byteLen floors to byteLen/2 halfwords.
    pub fn load16(&mut self, base: u32, bytes: &[u8]) {
        let hw_count = bytes.len() / 2;
        for i in 0..hw_count {
            let v = ((bytes[i * 2] as u32) << 8) | bytes[i * 2 + 1] as u32;
            self.set16(base + i as u32, v, false);
        }
    }

    /// mcm_set_store_protect: bounds-guarded no-op outside the array.
    pub fn set_store_protect(&mut self, addr: u32, v: bool) {
        if (addr as usize) < self.word_count * 2 {
            self.prot[addr as usize] = v;
        }
    }

    pub fn get_store_protect(&self, addr: u32) -> bool {
        self.halfword_protected(addr)
    }
}

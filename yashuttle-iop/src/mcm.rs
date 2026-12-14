//! Main Core Memory — port of mcm.c (big-endian halfword storage with
//! out-of-range reads yielding 0, and store-protect per halfword).

#[derive(Clone)]
pub struct MCM {
    word_count: usize,
    data: Vec<u8>,
    prot: Vec<bool>,
}

impl MCM {
    pub fn new(word_count: usize) -> Self {
        MCM {
            word_count,
            data: vec![0u8; word_count * 4],
            prot: vec![false; word_count * 2],
        }
    }

    pub fn get16(&self, addr: u32) -> u32 {
        let addr = addr & 0x7_ffff;
        let byte = addr as usize * 2;
        let total = self.word_count * 4;
        let hi = if byte < total { self.data[byte] as u32 } else { 0 };
        let lo = if byte + 1 < total { self.data[byte + 1] as u32 } else { 0 };
        (hi << 8) | lo
    }

    pub fn get32(&self, addr: u32) -> u32 {
        let addr = addr & 0x7_fffe;
        (self.get16(addr) << 16) | self.get16(addr + 1)
    }

    fn halfword_protected(&self, addr: u32) -> bool {
        (addr as usize) < self.word_count * 2 && self.prot[addr as usize]
    }

    pub fn set16(&mut self, addr: u32, v: u32, check_protect: bool) -> bool {
        if check_protect && self.halfword_protected(addr) {
            return false;
        }
        let byte = addr as usize * 2;
        let total = self.word_count * 4;
        if byte < total {
            self.data[byte] = ((v >> 8) & 0xff) as u8;
        }
        if byte + 1 < total {
            self.data[byte + 1] = (v & 0xff) as u8;
        }
        true
    }

    pub fn set_store_protect(&mut self, addr: u32, v: bool) {
        if (addr as usize) < self.word_count * 2 {
            self.prot[addr as usize] = v;
        }
    }
}

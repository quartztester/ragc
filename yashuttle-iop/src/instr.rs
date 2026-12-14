//! Decoded-instruction record — port of instr.h's sparse DInstr field bag
//! (field[128]/present[128] indexed by field-letter ASCII).

pub struct DInstr {
    f: [u32; 128],
    p: [bool; 128],
    pub nm: &'static str,
}

impl Default for DInstr {
    fn default() -> Self {
        DInstr { f: [0; 128], p: [false; 128], nm: "" }
    }
}

impl DInstr {
    pub fn df_get(&self, c: u8) -> u32 {
        self.f[c as usize]
    }
    pub fn df_set(&mut self, c: u8, v: u32) {
        self.f[c as usize] = v;
        self.p[c as usize] = true;
    }
    #[allow(dead_code)]
    pub fn df_has(&self, c: u8) -> bool {
        self.p[c as usize]
    }
}

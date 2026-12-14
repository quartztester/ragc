//! Register / RegisterFile — port of regmem.c.
//! Quirk pinned: a Register is a 4-byte big-endian cell; get16/set16 touch ONLY
//! the first halfword (b[0..1]) while get32/set32 span both — instruction NIA
//! logic uses the 32-bit accessors, so a 16-bit read of PC sees a different
//! halfword than what an instruction just wrote (the historical gpc/iop.coffee bug).
//! Quirk pinned: registerfile_create(num) allocates num+1 cells (CoffeeScript
//! `[0..@num]` is inclusive), e.g. regInterrupts[5] has 6 slots.

#[derive(Clone, Copy)]
pub struct Register(pub [u8; 4]);

impl Default for Register {
    fn default() -> Self {
        Register([0; 4])
    }
}

impl Register {
    pub fn get16(&self) -> u32 {
        ((self.0[0] as u32) << 8) | self.0[1] as u32
    }
    pub fn set16(&mut self, v: u32) {
        self.0[0] = ((v >> 8) & 0xff) as u8;
        self.0[1] = (v & 0xff) as u8;
    }
    pub fn get32(&self) -> u32 {
        (self.get16() << 16) | (((self.0[2] as u32) << 8) | self.0[3] as u32)
    }
    pub fn set32(&mut self, v: u32) {
        self.set16((v >> 16) & 0xffff);
        self.0[2] = ((v >> 8) & 0xff) as u8;
        self.0[3] = (v & 0xff) as u8;
    }
    pub fn init(&mut self) {
        self.0 = [0; 4];
    }
}

#[derive(Clone)]
pub struct RegisterFile {
    pub regs: Vec<Register>,
    pub dse: [u8; 8],
}

impl RegisterFile {
    pub fn create(num: i32) -> Self {
        RegisterFile { regs: vec![Register::default(); (num + 1) as usize], dse: [0; 8] }
    }
}

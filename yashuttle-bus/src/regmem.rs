//! Register / RegisterFile / ProgramStatusWord — port of stock
//! regmem.c/regmem.h. Stock stores Register as 4 big-endian bytes; every
//! accessor is value-identical on a plain u32 cell, so that is what we keep
//! (cpuea precedent). All PSW field accessors incl. the ones the stock
//! test harness never exercised (get_ic16, get/set_ea_high, getbit16/
//! setbit16) are ported and pinned by tests/golden/edge.golden.

use crate::pb::{pb_get_field, pb_set_fld, PbDesc};

/// Register cell. Quirks kept: set16 leaves the LOW halfword untouched
/// (register_set32(set16(v)) keeps bits 0..15), setbit* ORs v UNMASKED
/// (v=3 sets two bits), getbit16(b) with b>=16 reads 0.
#[derive(Clone, Copy, Default)]
pub struct Register(pub u32);

impl Register {
    pub fn new() -> Self {
        Register(0)
    }
    pub fn get16(&self) -> u32 {
        (self.0 >> 16) & 0xffff
    }
    pub fn set16(&mut self, v: u32) {
        self.0 = ((v & 0xffff) << 16) | (self.0 & 0xffff);
    }
    pub fn get32(&self) -> u32 {
        self.0
    }
    pub fn set32(&mut self, v: u32) {
        self.0 = v;
    }
    pub fn getbit32(&self, b: u32) -> u32 {
        (self.get32() & (1u32 << b)) >> b
    }
    pub fn getbit16(&self, b: u32) -> u32 {
        (self.get16() & (1u32 << b)) >> b
    }
    pub fn setbit32(&mut self, b: u32, v: u32) {
        let v1 = self.get32();
        let mask = 0xffff_ffffu32 ^ (1u32 << b);
        self.set32((v1 & mask) | (v << b));
    }
    pub fn setbit16(&mut self, b: u32, v: u32) {
        let v1 = self.get16();
        let mask = 0xffffu32 ^ (1u32 << b);
        self.set16((v1 & mask) | (v << b));
    }
}

/// RegisterFile. Quirk kept: `[0..num]` inclusive -> num+1 slots (R8 is
/// real); dse indexed `baseReg & 7`, value truncated to 4 bits.
pub struct RegisterFile {
    pub regs: Vec<Register>,
    pub dse: [u8; 8],
}

impl RegisterFile {
    pub fn new(num: usize) -> Self {
        RegisterFile {
            regs: vec![Register::new(); num + 1],
            dse: [0; 8],
        }
    }
    pub fn r(&self, x: usize) -> Register {
        self.regs[x]
    }
    pub fn set_r(&mut self, x: usize, v: u32) {
        self.regs[x].set32(v);
    }
    pub fn get_dse(&self, base_reg: i32) -> u32 {
        self.dse[(base_reg & 7) as usize] as u32
    }
    pub fn set_dse(&mut self, base_reg: i32, value: u32) {
        self.dse[(base_reg & 7) as usize] = (value & 0xf) as u8;
    }
}

// PSW descriptors, verbatim from stock regmem.c:93/109 (DESC2 is the
// CORRECTED 32-char layout, not gpc's historical 34-char defect).
const PSW_DESC1: &str = "ppppppppppppppppccrvf_usbbbbdddd";
const PSW_DESC2: &str = "mmmmmmmmeeeercwpiiiiiiiiiiiiiiii";

pub struct Psw {
    pub psw1: Register,
    pub psw2: Register,
    pack1: PbDesc,
    pack2: PbDesc,
}

impl Psw {
    pub fn new() -> Self {
        Psw {
            psw1: Register::new(),
            psw2: Register::new(),
            pack1: crate::pb::pb_make_desc(PSW_DESC1),
            pack2: crate::pb::pb_make_desc(PSW_DESC2),
        }
    }
    pub fn load(&mut self, p1: u32, p2: u32) {
        self.psw1.set32(p1);
        self.psw2.set32(p2);
    }
    fn g1(&self, c: u8) -> u32 {
        pb_get_field(self.psw1.get32(), &self.pack1.field[c as usize])
    }
    fn s1(&mut self, c: u8, v: u32) {
        let t = pb_set_fld(self.psw1.get32(), 32, &self.pack1.field[c as usize], v);
        self.psw1.set32(t);
    }
    fn g2(&self, c: u8) -> u32 {
        pb_get_field(self.psw2.get32(), &self.pack2.field[c as usize])
    }
    fn s2(&mut self, c: u8, v: u32) {
        let t = pb_set_fld(self.psw2.get32(), 32, &self.pack2.field[c as usize], v);
        self.psw2.set32(t);
    }

    /// RAW 16-bit IC field, before expanded addressing replaces bit 15
    /// (stock regmem.c:144 — IC-relative operands expand the SUM, not this).
    pub fn ic16(&self) -> u32 {
        self.g1(b'p')
    }
    pub fn get_nia(&self) -> u32 {
        let nia16 = self.g1(b'p');
        if nia16 & 0x8000 != 0 {
            return (self.bsr() << 15) | (nia16 & 0x7FFF);
        }
        nia16
    }
    pub fn set_nia(&mut self, v: u32) {
        let nia16;
        if v >= 0x8000 {
            let sector = (v >> 15) & 0xF;
            self.set_bsr(sector);
            nia16 = (v & 0x7FFF) | 0x8000;
        } else {
            nia16 = v & 0x7FFF;
        }
        self.s1(b'p', nia16);
    }
    pub fn cc(&self) -> u32 {
        self.g1(b'c')
    }
    pub fn set_cc(&mut self, v: u32) {
        self.s1(b'c', v);
    }
    pub fn carry(&self) -> u32 {
        self.g1(b'r')
    }
    pub fn set_carry(&mut self, v: u32) {
        self.s1(b'r', v);
    }
    pub fn overflow(&self) -> u32 {
        self.g1(b'v')
    }
    pub fn set_overflow(&mut self, v: u32) {
        self.s1(b'v', v);
    }
    pub fn fixed_pt_overflow(&self) -> u32 {
        self.g1(b'f')
    }
    pub fn set_fixed_pt_overflow(&mut self, v: u32) {
        self.s1(b'f', v);
    }
    pub fn exponent_underflow(&self) -> u32 {
        self.g1(b'u')
    }
    pub fn set_exponent_underflow(&mut self, v: u32) {
        self.s1(b'u', v);
    }
    pub fn significance_mask(&self) -> u32 {
        self.g1(b's')
    }
    pub fn set_significance_mask(&mut self, v: u32) {
        self.s1(b's', v);
    }
    pub fn bsr(&self) -> u32 {
        self.g1(b'b')
    }
    pub fn set_bsr(&mut self, v: u32) {
        self.s1(b'b', v);
    }
    pub fn dsr(&self) -> u32 {
        self.g1(b'd')
    }
    pub fn set_dsr(&mut self, v: u32) {
        self.s1(b'd', v);
    }
    /// EA-High, PSW bits 40-43 (SVC's 4-bit EA extension, PoO 2.5.1.1).
    pub fn ea_high(&self) -> u32 {
        self.g2(b'e')
    }
    pub fn set_ea_high(&mut self, v: u32) {
        self.s2(b'e', v);
    }
    pub fn int_mask(&self) -> u32 {
        self.g2(b'm')
    }
    pub fn set_int_mask(&mut self, v: u32) {
        self.s2(b'm', v);
    }
    pub fn reg_set(&self) -> u32 {
        self.g2(b'r')
    }
    pub fn set_reg_set(&mut self, v: u32) {
        self.s2(b'r', v);
    }
    pub fn mach_check_mask(&self) -> u32 {
        self.g2(b'c')
    }
    pub fn set_mach_check_mask(&mut self, v: u32) {
        self.s2(b'c', v);
    }
    /// NOT inverted: raw bit, per the stock fix vs gpc (regmem.c:209).
    pub fn wait_state(&self) -> i32 {
        self.g2(b'w') as i32
    }
    pub fn set_wait_state(&mut self, v: i32) {
        self.s2(b'w', if v != 0 { 1u32 } else { 0u32 });
    }
    pub fn problem_state(&self) -> i32 {
        self.g2(b'p') as i32
    }
    pub fn set_problem_state(&mut self, v: i32) {
        self.s2(b'p', v as u32);
    }
    pub fn int_code(&self) -> u32 {
        self.g2(b'i')
    }
    pub fn set_int_code(&mut self, v: u32) {
        self.s2(b'i', v);
    }
}

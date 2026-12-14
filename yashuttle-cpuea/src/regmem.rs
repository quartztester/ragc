//! Register file / PSW — private in-crate port of the subset of stock
//! regmem.c this tier needs. Register is a plain u32 cell (stock keeps
//! big-endian bytes; get32/set32 are value-identical).

use crate::pb::{pb_get_field, pb_set_fld, PbDesc};

#[derive(Clone)]
pub struct RegisterFile {
    /// 9 slots: CoffeeScript `[0..num]` inclusive quirk, num=8.
    pub regs: [u32; 9],
    /// 4-bit each, general regs 0-7 (stock dse[baseReg & 7]).
    pub dse: [u8; 8],
}

impl RegisterFile {
    pub fn new() -> Self {
        RegisterFile { regs: [0; 9], dse: [0; 8] }
    }
    pub fn get_dse(&self, base_reg: u32) -> u32 {
        self.dse[(base_reg & 7) as usize] as u32
    }
    pub fn set_dse(&mut self, base_reg: u32, value: u32) {
        self.dse[(base_reg & 7) as usize] = (value & 0xf) as u8;
    }
}

// PSW descriptors, verbatim from stock regmem.c (DESC1 / DESC2).
const PSW_DESC1: &str = "ppppppppppppppppccrvf_usbbbbdddd";
const PSW_DESC2: &str = "mmmmmmmmeeeercwpiiiiiiiiiiiiiiii";

#[derive(Clone)]
pub struct Psw {
    pub psw1: u32,
    pub psw2: u32,
    pack1: PbDesc,
    pack2: PbDesc,
}

impl Psw {
    pub fn new() -> Self {
        Psw {
            psw1: 0,
            psw2: 0,
            pack1: crate::pb::pb_make_desc(PSW_DESC1),
            pack2: crate::pb::pb_make_desc(PSW_DESC2),
        }
    }
    pub fn load(&mut self, p1: u32, p2: u32) {
        self.psw1 = p1;
        self.psw2 = p2;
    }
    fn g1(&self, c: u8) -> u32 {
        pb_get_field(self.psw1, &self.pack1.field[c as usize])
    }
    fn s1(&mut self, c: u8, v: u32) {
        self.psw1 = pb_set_fld(self.psw1, 32, &self.pack1.field[c as usize], v);
    }
    fn g2(&self, c: u8) -> u32 {
        pb_get_field(self.psw2, &self.pack2.field[c as usize])
    }
    fn s2(&mut self, c: u8, v: u32) {
        self.psw2 = pb_set_fld(self.psw2, 32, &self.pack2.field[c as usize], v);
    }

    /// RAW 16-bit IC field before expansion (psw_get_ic16). g_ea_16 reads it
    /// through pb_get_field(register_get32(psw1), &pack1.field['p']) — same.
    pub fn ic16(&self) -> u32 {
        self.g1(b'p')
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
    pub fn reg_set(&self) -> u32 {
        self.g2(b'r')
    }
}

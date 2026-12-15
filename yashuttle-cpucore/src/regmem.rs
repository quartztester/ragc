//! Register file / PSW — private in-crate port of the subset of stock
//! regmem.c this tier needs (cpuea regmem.rs precedent; the canonical
//! backbone is yashuttle-bus on sw-150-bus — convergence noted in NOTES.md).
//! Register is a plain u32 cell (stock keeps big-endian bytes; get32/set32
//! are value-identical). Field set here = what the loop/interrupt tier
//! reads or writes; cpuea's EA-only fields are kept for shape parity.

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

impl Default for RegisterFile {
    fn default() -> Self {
        Self::new()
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
    /// psw_load(): raw both-halfword install (the fixed-overflow re-test
    /// lives in the CALLER, cpu_load_psw — same split as stock).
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

    /// RAW 16-bit IC field before expansion (psw_get_ic16).
    pub fn ic16(&self) -> u32 {
        self.g1(b'p')
    }
    /// psw_get_nia: BSR-expanded instruction address.
    pub fn nia(&self) -> u32 {
        let nia16 = self.ic16();
        if nia16 & 0x8000 != 0 {
            (self.bsr() << 15) | (nia16 & 0x7fff)
        } else {
            nia16
        }
    }
    /// psw_set_nia: re-banks BSR when the address leaves the sector.
    pub fn set_nia(&mut self, v: u32) {
        let nia16 = if v >= 0x8000 {
            self.set_bsr((v >> 15) & 0xf);
            (v & 0x7fff) | 0x8000
        } else {
            v & 0x7fff
        };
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
    pub fn ea_high(&self) -> u32 {
        self.g1(b'e')
    }
    pub fn set_ea_high(&mut self, v: u32) {
        self.s1(b'e', v);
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
    pub fn int_mask(&self) -> u32 {
        self.g2(b'm')
    }
    pub fn set_int_mask(&mut self, v: u32) {
        self.s2(b'm', v);
    }
    /// m field's 8th bit ('c'): machine-check mask, its own PSW field.
    pub fn mach_check_mask(&self) -> u32 {
        self.g2(b'c')
    }
    pub fn set_mach_check_mask(&mut self, v: u32) {
        self.s2(b'c', v);
    }
    pub fn wait_state(&self) -> u32 {
        self.g2(b'w')
    }
    pub fn set_wait_state(&mut self, v: u32) {
        self.s2(b'w', v);
    }
    pub fn problem_state(&self) -> u32 {
        self.g2(b'p')
    }
    pub fn set_problem_state(&mut self, v: u32) {
        self.s2(b'p', v);
    }
    pub fn reg_set(&self) -> u32 {
        self.g2(b'r')
    }
    pub fn set_reg_set(&mut self, v: u32) {
        self.s2(b'r', v);
    }
    pub fn int_code(&self) -> u32 {
        self.g2(b'i')
    }
    pub fn set_int_code(&mut self, v: u32) {
        self.s2(b'i', v);
    }
    /// DESC1 field 'u' (stock get_field1 — NOT a DESC2 field).
    pub fn exponent_underflow(&self) -> u32 {
        self.g1(b'u')
    }
    pub fn set_exponent_underflow(&mut self, v: u32) {
        self.s1(b'u', v);
    }
    /// DESC1 field 's' (stock get_field1 — NOT a DESC2 field).
    pub fn significance_mask(&self) -> u32 {
        self.g1(b's')
    }
    pub fn set_significance_mask(&mut self, v: u32) {
        self.s1(b's', v);
    }
}

impl Default for Psw {
    fn default() -> Self {
        Self::new()
    }
}

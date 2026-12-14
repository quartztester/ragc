//! CPU effective-address + decoded-operand access path — port of stock
//! cpu.c's addressing tier (cpu_g_expand / cpu_g_expand_dse / cpu_g_ea /
//! cpu_g_ea_16 / cpu_g_eaf / cpu_g_eah / cpu_s_eaf / cpu_s_eah /
//! cpu_g_shift_cnt / computeCC* / add/sub fixed). Decode (instr_decode, the
//! 65536-entry table) and the fetch/dispatch loop are the sibling decode
//! tier; here the DInstr operand bag arrives already decoded, exactly as
//! the stock fixture harness builds it.
//!
//! Stock debug hooks not ported (all fprintf-only, env-gated, unobservable
//! in the fixture traces): EATRACE / EAWATCH / INDTRACE / DSETRACE /
//! B3TRACE / ALIGNTRACE / RSALIGNTRACE / WATCHHW / RINGTRIG / NIARING, and
//! the IU store-shadow window (a fetch-path model, not an EA one). Timing
//! side effects on cpu->xtCase are kept as a field but never observed here.

use crate::mem::MemBus;
use crate::regmem::{Psw, RegisterFile};

pub const ADDR_HALFWORD: i32 = 1;
pub const ADDR_FULLWORD: i32 = 2;
pub const ADDR_DBLEWORD: i32 = 3;
pub const OPTYPE_DATA: i32 = 1;
pub const OPTYPE_BRCH: i32 = 2;
pub const OPTYPE_SHFT: i32 = 4;

/// Stock DInstr sparse field bag (instr.h): fields indexed by ASCII letter.
#[derive(Clone)]
pub struct DInstr {
    field: [u32; 128],
    present: [bool; 128],
    pub ia: u32,
    pub ii: u32,
    pub nia_incr: i32,
    pub addr_width: i32,
    pub index_width: i32,
    pub op_type: i32,
}

impl Default for DInstr {
    fn default() -> Self {
        DInstr {
            field: [0; 128],
            present: [false; 128],
            ia: 0,
            ii: 0,
            nia_incr: 0,
            addr_width: 0,
            index_width: 0,
            op_type: 0,
        }
    }
}

impl DInstr {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn df_has(&self, c: u8) -> bool {
        self.present[c as usize]
    }
    pub fn df_get(&self, c: u8) -> u32 {
        self.field[c as usize]
    }
    pub fn df_set(&mut self, c: u8, v: u32) {
        self.field[c as usize] = v;
        self.present[c as usize] = true;
    }
}

#[derive(Clone)]
pub struct Cpu {
    pub reg_files: [RegisterFile; 3],
    pub psw: Psw,
    pub ram: MemBus,
    /// cpu_signal_* tails kept minimal: latch only what the EA tier can
    /// raise (program-check pending + int code); interrupt dispatch is
    /// another tier.
    pub int_pending_program_check: bool,
    pub int_code: u32,
    pub xt_case: i32,
}

impl Cpu {
    pub fn new() -> Self {
        Cpu {
            reg_files: [RegisterFile::new(), RegisterFile::new(), RegisterFile::new()],
            psw: Psw::new(),
            ram: MemBus::new(),
            int_pending_program_check: false,
            int_code: 0,
            xt_case: 0,
        }
    }

    /// cpu_r: the general register file selected by PSW reg-set.
    pub fn r(&self, x: u32) -> u32 {
        self.reg_files[self.psw.reg_set() as usize].regs[x as usize]
    }
    fn r_mut(&mut self, x: u32) -> &mut u32 {
        let bank = self.psw.reg_set() as usize;
        &mut self.reg_files[bank].regs[x as usize]
    }
    fn dse(&self, base: u32) -> u32 {
        let bank = self.psw.reg_set() as usize;
        self.reg_files[bank].get_dse(base)
    }

    /// cpu_compute_cc_arith (signed 32-bit compare).
    pub fn compute_cc_arith(&mut self, v1: u32, v2: u32) {
        let (s1, s2) = (v1 as i32, v2 as i32);
        let cc = if s1 == s2 {
            0
        } else if s1 < s2 {
            3
        } else {
            1
        };
        self.psw.set_cc(cc);
    }

    /// cpu_compute_cc_logical.
    pub fn compute_cc_logical(&mut self, result: u32) {
        self.psw.set_cc(if result == 0 { 0 } else { 3 });
    }

    /// cpu_add_fixed (carry + fixed-overflow signal).
    pub fn add_fixed(&mut self, a: u32, b: u32, carry_in: u32) -> u32 {
        let sum = (a as u64) + (b as u64) + (carry_in as u64);
        self.psw.set_carry(if sum > 0xffff_ffff { 1 } else { 0 });
        let result = sum as u32;
        if ((a ^ result) & (b ^ result) & 0x8000_0000) != 0 {
            self.signal_fixed_overflow();
        }
        result
    }

    pub fn sub_fixed(&mut self, a: u32, b: u32) -> u32 {
        self.add_fixed(a, !b, 1)
    }

    fn signal_fixed_overflow(&mut self) {
        // cpu_signal_fixed_overflow: sticky indicator bit, then test.
        self.psw.set_overflow(1);
        self.test_fixed_overflow();
    }

    fn test_fixed_overflow(&mut self) {
        if self.psw.overflow() != 0 && self.psw.fixed_pt_overflow() != 0 {
            self.int_pending_program_check = true;
            self.int_code = 0x0004;
        }
    }

    /// cpu_g_expand.
    pub fn g_expand(&self, ea: u32, bsrdsr: i32) -> u32 {
        let ea = ea & 0xffff;
        if ea & 0x8000 != 0 {
            if bsrdsr == OPTYPE_DATA || bsrdsr == OPTYPE_SHFT {
                return (self.psw.dsr() << 15) + (ea & 0x7fff);
            } else {
                return (self.psw.bsr() << 15) + (ea & 0x7fff);
            }
        }
        ea
    }

    /// cpu_g_expand_dse.
    pub fn g_expand_dse(&self, ea: u32, bsrdsr: i32, dse_val: u32) -> u32 {
        let ea = ea & 0xffff;
        if bsrdsr == OPTYPE_DATA || bsrdsr == OPTYPE_SHFT {
            if ea & 0x8000 != 0 {
                (self.psw.dsr() << 15) + (ea & 0x7fff)
            } else {
                (dse_val << 15) + ea
            }
        } else if ea & 0x8000 != 0 {
            (self.psw.bsr() << 15) + (ea & 0x7fff)
        } else {
            ea
        }
    }

    /// ea_expand (RS-branch helper).
    fn ea_expand(&self, ea: u32, op_type: i32, has_dse: bool, dse_val: u32) -> u32 {
        if has_dse {
            self.g_expand_dse(ea, op_type, dse_val)
        } else {
            self.g_expand(ea, op_type)
        }
    }

    /// cpu_g_ea — the 19-bit effective address.
    pub fn g_ea(&mut self, v: &DInstr) -> u32 {
        let ea;
        if v.nia_incr == 2 && !v.df_has(b'I') {
            // RS form.
            let disp = v.df_get(b'd');
            let b = v.df_get(b'b');
            let base = if b == 3 { 0 } else { self.r(b) >> 16 };
            let pea = base + disp;
            let has_dse = v.df_has(b'b') && b != 3;
            let dse_val = if has_dse { self.dse(b) } else { 0 };

            if v.df_has(b'i') {
                let idx = v.df_get(b'i');
                if idx == 0 {
                    if v.ii == 0 && v.ia == 0 {
                        ea = self.g_expand(self.psw.ic16() + pea, OPTYPE_BRCH);
                    } else if v.ia == 0 && v.ii == 1 {
                        ea = self.g_expand(self.psw.ic16().wrapping_sub(pea), OPTYPE_BRCH); // C wraps
                    } else if v.ia == 1 && v.ii == 0 {
                        self.xt_case = 3;
                        let indirect_addr = self.ea_expand(pea, OPTYPE_DATA, has_dse, dse_val);
                        let indirect_hw = self.ram.get16(indirect_addr);
                        ea = self.ea_expand(indirect_hw, v.op_type, has_dse, dse_val);
                    } else {
                        self.xt_case = 5; // auto storage modification
                        let indirect_addr = self.ea_expand(pea, OPTYPE_DATA, has_dse, dse_val);
                        let indirect_fw = self.ram.get32(indirect_addr);
                        let addr16 = (indirect_fw >> 16) & 0xffff;
                        let modifier = indirect_fw & 0xffff;
                        ea = self.ea_expand(addr16, v.op_type, has_dse, dse_val);
                        let modified_addr = (addr16 + modifier) & 0xffff;
                        self.ram.set32(indirect_addr, (modified_addr << 16) + modifier, true);
                    }
                } else {
                    if v.ia == 0 && v.ii == 0 {
                        let regx = (self.r(idx) >> 16) << (v.index_width - 1);
                        ea = self.ea_expand(pea + regx, v.op_type, has_dse, dse_val);
                    } else if v.ia == 0 && v.ii == 1 {
                        self.xt_case = 6; // auto indexing
                        let regx = (self.r(idx) >> 16) << (v.index_width - 1);
                        let modifier = self.r(idx) & 0xffff;
                        let ea16 = (pea + regx) & 0xffff;
                        ea = self.ea_expand(ea16, v.op_type, has_dse, dse_val);
                        // Modifier goes onto the index register's OWN address
                        // field (raw MS-16 bits), not onto the EA.
                        let modified_addr = ((self.r(idx) >> 16) + modifier) & 0xffff;
                        *self.r_mut(idx) = (modified_addr << 16) + modifier;
                    } else if v.ia == 1 && v.ii == 0 {
                        self.xt_case = 1;
                        let indirect_addr = self.ea_expand(pea, OPTYPE_DATA, has_dse, dse_val);
                        let indirect_hw = self.ram.get16(indirect_addr);
                        let regx = (self.r(idx) >> 16) << (v.index_width - 1);
                        ea = self.ea_expand(indirect_hw + regx, v.op_type, has_dse, dse_val);
                    } else {
                        let indirect_addr = self.ea_expand(pea, OPTYPE_DATA, has_dse, dse_val);
                        let indirect_fw = self.ram.get32(indirect_addr);
                        let address16 = (indirect_fw >> 16) & 0xffff;
                        let xc = (indirect_fw >> 11) & 1;
                        let c = (indirect_fw >> 10) & 1;
                        self.xt_case = (1 + xc * 2 + c) as i32;
                        let cb = (indirect_fw >> 9) & 1;
                        let cd = (indirect_fw >> 8) & 1;
                        let ptr_bsr = (indirect_fw >> 4) & 0xf;
                        let ptr_dsr = indirect_fw & 0xf;
                        let regx = (self.r(idx) >> 16) << (v.index_width - 1);

                        if c == 1 {
                            if cd == 1 {
                                self.psw.set_dsr(ptr_dsr);
                            }
                            if cb == 1 {
                                self.psw.set_bsr(ptr_bsr);
                            }
                        }
                        let eff_dsr = if c == 0 { ptr_dsr } else { self.psw.dsr() };
                        // The pointer's own high bit decides whether a sector
                        // is applied at all; the addition is 16-bit and
                        // includes bit 15 (Figure 2-15/2-17).
                        let ea16 = if xc == 0 { (address16 + regx) & 0xffff } else { address16 };
                        if ea16 & 0x8000 != 0 {
                            let sector =
                                if v.op_type == OPTYPE_BRCH { self.psw.bsr() } else { eff_dsr };
                            ea = (sector << 15) + (ea16 & 0x7fff);
                        } else {
                            ea = ea16;
                        }
                    }
                }
            } else if b == 3 && v.op_type != OPTYPE_BRCH {
                // B2==11 RS data: displacement is the 16-bit EA, still
                // expanded per Figure 2-18 (superseded rule, cpu.c:982).
                ea = self.g_expand(pea, v.op_type);
            } else {
                ea = self.ea_expand(pea, v.op_type, has_dse, dse_val);
            }
        } else {
            // SRS form. AP-101S: bit 15 of the base is NOT masked for
            // fullwords (the C/M even-boundary rule is superseded).
            let b = v.df_get(b'b');
            let base = self.r(b) >> 16;
            let disp = v.df_get(b'd') << (v.addr_width - 1);
            let e = base + disp;
            ea = if v.df_has(b'b') {
                let dse_val = self.dse(b);
                self.g_expand_dse(e, v.op_type, dse_val)
            } else {
                self.g_expand(e, v.op_type)
            };
        }
        ea
    }

    /// cpu_g_ea_16 — the 16-bit (no-expansion) effective address.
    pub fn g_ea_16(&mut self, v: &DInstr) -> u32 {
        let ic16 = self.psw.ic16();
        let ea;
        if v.nia_incr == 2 && !v.df_has(b'I') {
            let disp = v.df_get(b'd');
            let b = v.df_get(b'b');
            let base = if b == 3 { 0 } else { self.r(b) >> 16 };
            let pea = base + disp;

            if v.df_has(b'i') {
                let idx = v.df_get(b'i');
                if idx == 0 {
                    if v.ii == 0 && v.ia == 0 {
                        ea = (ic16 + pea) & 0xffff;
                    } else if v.ia == 0 && v.ii == 1 {
                        ea = ic16.wrapping_sub(pea) & 0xffff; // C wraps
                    } else if v.ia == 1 && v.ii == 0 {
                        self.xt_case = 3;
                        let indirect_addr = self.g_expand(pea, OPTYPE_DATA);
                        ea = self.ram.get16(indirect_addr) & 0xffff;
                    } else {
                        self.xt_case = 5;
                        let indirect_addr = self.g_expand(pea, OPTYPE_DATA);
                        let indirect_fw = self.ram.get32(indirect_addr);
                        let modifier = indirect_fw & 0xffff;
                        ea = (indirect_fw >> 16) & 0xffff;
                        let modified_addr = (ea + modifier) & 0xffff;
                        self.ram.set32(indirect_addr, (modified_addr << 16) + modifier, true);
                    }
                } else {
                    if v.ia == 0 && v.ii == 0 {
                        let regx = (self.r(idx) >> 16) << (v.index_width - 1);
                        ea = (pea + regx) & 0xffff;
                    } else if v.ia == 0 && v.ii == 1 {
                        self.xt_case = 6;
                        let regx = (self.r(idx) >> 16) << (v.index_width - 1);
                        let modifier = self.r(idx) & 0xffff;
                        ea = (pea + regx) & 0xffff;
                        let modified_addr = ((self.r(idx) >> 16) + modifier) & 0xffff;
                        *self.r_mut(idx) = (modified_addr << 16) + modifier;
                    } else if v.ia == 1 && v.ii == 0 {
                        self.xt_case = 1;
                        let indirect_addr = self.g_expand(pea, OPTYPE_DATA);
                        let indirect_hw = self.ram.get16(indirect_addr);
                        let regx = (self.r(idx) >> 16) << (v.index_width - 1);
                        ea = (indirect_hw + regx) & 0xffff;
                    } else {
                        let indirect_addr = self.g_expand(pea, OPTYPE_DATA);
                        let indirect_fw = self.ram.get32(indirect_addr);
                        let address16 = (indirect_fw >> 16) & 0xffff;
                        let xc = (indirect_fw >> 11) & 1;
                        self.xt_case = (1 + xc * 2 + ((indirect_fw >> 10) & 1)) as i32;
                        let regx = (self.r(idx) >> 16) << (v.index_width - 1);
                        ea = if xc == 0 { (address16 + regx) & 0xffff } else { address16 & 0xffff };
                    }
                }
            } else {
                ea = pea & 0xffff;
            }
        } else {
            let base = self.r(v.df_get(b'b')) >> 16;
            let disp = v.df_get(b'd') << (v.addr_width - 1);
            ea = (base + disp) & 0xffff;
        }
        ea
    }

    /// cpu_g_eaf — fullword read at the EA (+extraOffset).
    pub fn g_eaf(&mut self, v: &DInstr, extra_offset: i32) -> u32 {
        let ea = self.g_ea(v).wrapping_add(extra_offset as u32);
        (self.ram.get16(ea) << 16) + self.ram.get16(ea + 1)
    }

    /// cpu_g_eah — halfword read at the EA.
    pub fn g_eah(&mut self, v: &DInstr) -> u32 {
        let ea = self.g_ea(v);
        self.ram.get16(ea)
    }

    /// cpu_s_eaf — fullword store at the EA (+extraOffset). Stock
    /// cpu_store_fw: both protect bits tested before either half writes;
    /// a refusal latches the program-check (code 0007).
    pub fn s_eaf(&mut self, v: &DInstr, value: u32, extra_offset: i32) -> bool {
        let ea = self.g_ea(v).wrapping_add(extra_offset as u32);
        self.store_fw(ea, value)
    }

    /// cpu_s_eah — halfword store at the EA.
    pub fn s_eah(&mut self, v: &DInstr, value: u32) -> bool {
        let ea = self.g_ea(v);
        self.store_hw(ea, value)
    }

    pub fn store_hw(&mut self, addr: u32, value: u32) -> bool {
        if self.ram.set16(addr, value, true) {
            return true;
        }
        self.signal_protection_violation(addr);
        false
    }

    pub fn store_fw(&mut self, addr: u32, value: u32) -> bool {
        if self.ram.get_store_protect(addr) || self.ram.get_store_protect(addr + 1) {
            let fault = if self.ram.get_store_protect(addr) { addr } else { addr + 1 };
            self.signal_protection_violation(fault);
            return false;
        }
        self.ram.set16(addr, (value >> 16) & 0xffff, false);
        self.ram.set16(addr + 1, value & 0xffff, false);
        true
    }

    fn signal_protection_violation(&mut self, _addr: u32) {
        // cpu_signal_protection_violation: program check, code 0007.
        self.int_pending_program_check = true;
        self.int_code = 0x0007;
    }

    /// cpu_g_shift_cnt.
    pub fn g_shift_cnt(&self, hw1: u32) -> u32 {
        let ins_bits = (hw1 >> 2) & 0x3f;
        if ins_bits > 55 {
            let src_reg = ins_bits - 56;
            (self.r(src_reg) >> 16) & 0x3f
        } else {
            ins_bits
        }
    }
}

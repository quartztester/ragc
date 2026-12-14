//! Stock halmat.h types: the 32-bit HALMAT word format in fixed
//! 7200-byte (1800-word) records.
//! operator word (bit0=0): TAG(8)|NUMOP(8)|CLASS(4)|OPCODE(8)|COPT(3)|0(1)
//! operand  word (bit0=1): DATA(16)|TAG1(8)|QUAL(4)|TAG2(3)|1(1)
//! "opcode" is always the combined 12-bit CLASS:OPCODE field.

pub const HALMAT_RECORD_BYTES: usize = 7200;
pub const HALMAT_RECORD_WORDS: usize = 1800;

/// "opcode" field values (primary-source-confirmed against ##DRIVER.xpl's
/// own XPL/I constants; see reengineered-documentation/HALMAT.md).
pub const QUAL_EMPTY: u8 = 0;
pub const QUAL_SYT: u8 = 1;
pub const QUAL_INL: u8 = 2;
pub const QUAL_VAC: u8 = 3;
pub const QUAL_XPT: u8 = 4;
pub const QUAL_LIT: u8 = 5;
pub const QUAL_IMD: u8 = 6;
pub const QUAL_AST: u8 = 7;
pub const QUAL_CSZ: u8 = 8;
pub const QUAL_ASZ: u8 = 9;
pub const QUAL_OFF: u8 = 10;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct HalmatOperand {
    pub data: u16,
    pub tag1: u8,
    pub qual: u8,
    pub tag2: u8,
}

/// WRIT-style variadic argument lists are separate instructions, not one
/// instruction with many operand words; the loader errors loudly above
/// this cap rather than truncating (stock HALMAT_MAX_OPERANDS).
pub const HALMAT_MAX_OPERANDS: usize = 16;

#[derive(Clone, Debug)]
pub struct HalmatInstr {
    /// word index within the whole loaded stream, 0-based
    pub index: usize,
    pub tag: u8,
    pub numop: u8,
    /// combined 12-bit class:opcode
    pub opcode: u16,
    pub copt: u8,
    pub operand_count: u8,
    pub operands: [HalmatOperand; HALMAT_MAX_OPERANDS],
}

#[derive(Clone, Debug)]
pub struct HalmatProgram {
    pub instrs: Vec<HalmatInstr>,
}

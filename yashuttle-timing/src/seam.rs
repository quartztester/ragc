//! Minimal private seam: the tiny slice of the yaGPC2 CPU/memory tier that
//! timing.c/schedule.c link against. Ported logic (verbatim semantics) from
//! src/mcm.c, src/regmem.c and the three helpers probe.c supplies from
//! src/cpu.c — see NOTES.md "Port map / sibling seam". This crate is
//! self-contained: nothing here is a promise to other tiers' crates.
//!
//! Wall-clock seam: `elapsed_time_us` is the injected virtual-time counter
//! (the emulator's execution-time accumulator). The port never reads any
//! clock of its own, exactly like the stock tier.

/// instr.h OPTYPE_* (cpu_g_expand dispatches on these).
pub const OPTYPE_DATA: i32 = 1;
pub const OPTYPE_BRCH: i32 = 2;
pub const OPTYPE_SHFT: i32 = 4;

const MCM_HALFWORDS: usize = 0x80000; // mcm_create(0x40000) = 19-bit address space

/// mcm.c — big-endian halfword storage. `get16` masks the address to 19
/// bits BEFORE the bounds check while `set16` bounds-checks the RAW
/// address (an out-of-space write is silently dropped, never mirrored into
/// the masked window). Pinned verbatim; store-protect is unreachable from
/// this tier (schedule.c always passes checkProtect=false) and is omitted.
pub struct Mcm {
    data: Vec<u32>,
}

impl Mcm {
    pub fn new() -> Self {
        Mcm { data: vec![0; MCM_HALFWORDS] }
    }
    pub fn get16(&self, addr: u32) -> u32 {
        let a = (addr & 0x7_ffff) as usize;
        self.data[a]
    }
    pub fn set16(&mut self, addr: u32, v: u32) -> bool {
        let a = addr as usize;
        if a < MCM_HALFWORDS {
            self.data[a] = v & 0xffff;
        }
        true
    }
}

impl Default for Mcm {
    fn default() -> Self {
        Self::new()
    }
}

/// regmem.h Register + RegisterFile. C allocates num+1 = 9 slots; we keep
/// 16 so a 4-bit field index is always in bounds (stock C reads UB past 8;
/// fixtures only use 0..8 — see NOTES.md). DSE: one 4-bit value per R0-R7.
#[derive(Clone)]
pub struct RegisterFile {
    pub regs: [u32; 16],
    pub dse: [u8; 8],
}

impl RegisterFile {
    pub fn new() -> Self {
        RegisterFile { regs: [0; 16], dse: [0; 8] }
    }
    pub fn get_dse(&self, base_reg: usize) -> u32 {
        self.dse[base_reg & 7] as u32
    }
    pub fn set_dse(&mut self, base_reg: usize, value: u32) {
        self.dse[base_reg & 7] = (value & 0xf) as u8;
    }
}

impl Default for RegisterFile {
    fn default() -> Self {
        Self::new()
    }
}

/// regmem.c ProgramStatusWord. PSW1 desc "ppppppppppppppppccrvf_usbbbbdddd",
/// PSW2 desc "mmmmmmmmeeeercwpiiiiiiiiiiiiiiii" — fields are contiguous, so
/// PackedBits get/set collapses to these fixed shift/mask pairs
/// (shift = 32 - 1 - lastIndexOfChar, verified against util.c make_field_desc).
#[derive(Clone, Default)]
pub struct Psw {
    pub psw1: u32,
    pub psw2: u32,
}

impl Psw {
    pub fn ic16(&self) -> u32 {
        (self.psw1 >> 16) & 0xffff
    }
    fn set_ic16(&mut self, v: u32) {
        self.psw1 = (self.psw1 & 0x0000_ffff) | ((v & 0xffff) << 16);
    }
    pub fn cc(&self) -> u32 {
        (self.psw1 >> 14) & 3
    }
    pub fn bsr(&self) -> u32 {
        (self.psw1 >> 4) & 0xf
    }
    fn set_bsr(&mut self, v: u32) {
        self.psw1 = (self.psw1 & !0xf0) | ((v & 0xf) << 4);
    }
    pub fn dsr(&self) -> u32 {
        self.psw1 & 0xf
    }
    pub fn reg_set(&self) -> usize {
        ((self.psw2 >> 19) & 1) as usize
    }
    /// psw_get_nia: 16-bit field, BSR-expanded when the high bit is set.
    pub fn nia(&self) -> u32 {
        let n = self.ic16();
        if n & 0x8000 != 0 {
            (self.bsr() << 15) | (n & 0x7fff)
        } else {
            n
        }
    }
    /// psw_set_nia: values >= 0x8000 re-seat BSR and set the X bit;
    /// bits above 15 of the low half are dropped (mask 0x7fff | 0x8000).
    pub fn set_nia(&mut self, v: u32) {
        let n16;
        if v >= 0x8000 {
            self.set_bsr((v >> 15) & 0xf);
            n16 = (v & 0x7fff) | 0x8000;
        } else {
            n16 = v & 0x7fff;
        }
        self.set_ic16(n16);
    }
    /// psw_load: atomic raw reload of both words (re-derives every field).
    pub fn load(&mut self, p1: u32, p2: u32) {
        self.psw1 = p1;
        self.psw2 = p2;
    }
}

/// The CPU context the tier actually touches (cpu.h fields subset).
pub struct Cpu {
    pub storage: Mcm,
    pub reg_files: [RegisterFile; 3], // [grSet0, grSet1, FP bank 2]
    pub psw: Psw,
    /// The injected counter standing in for the emulator's accumulated
    /// execution time — this crate's ENTIRE notion of time.
    pub elapsed_time_us: f64,
    pub xt_case: i32,
    pub time_poo_override_us: f64,
    pub timing_pass2: bool,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    pub fn new() -> Self {
        Cpu {
            storage: Mcm::new(),
            reg_files: Default::default(),
            psw: Psw::default(),
            elapsed_time_us: 0.0,
            xt_case: 0,
            time_poo_override_us: -1.0,
            timing_pass2: false,
        }
    }
    /// cpu_r: current-bank general register.
    pub fn r(&self, x: usize) -> u32 {
        self.reg_files[self.psw.reg_set()].regs[x]
    }
    pub fn set_r(&mut self, bank: usize, x: usize, v: u32) {
        self.reg_files[bank].regs[x] = v;
    }
    /// cpu_g_expand (cpu.c, verbatim): BSR- or DSR-relative far-pointer
    /// expansion of the 16-bit operand address's high bit.
    pub fn g_expand(&self, ea: u32, bsrdsr: i32) -> u32 {
        let mut ea = ea & 0xffff;
        if ea & 0x8000 != 0 {
            ea = if bsrdsr == OPTYPE_DATA || bsrdsr == OPTYPE_SHFT {
                (self.psw.dsr() << 15) + (ea & 0x7fff)
            } else {
                (self.psw.bsr() << 15) + (ea & 0x7fff)
            };
        }
        ea
    }
    /// cpu_g_shift_cnt (cpu.c, verbatim): immediate count or, above 55,
    /// the count held in the high half of general register (insBits-56).
    pub fn g_shift_cnt(&self, hw1: u32) -> u32 {
        let ins_bits = (hw1 >> 2) & 0x3f;
        if ins_bits > 55 {
            let src_reg = (ins_bits - 56) as usize;
            (self.r(src_reg) >> 16) & 0x3f
        } else {
            ins_bits
        }
    }
}

//! The Machine seam + the scripted FakeMachine the goldens drive.
//!
//! `Machine` is exactly the set of cpu_*/iop_*/mcm_*/membus_*/psw_*/
//! register* entry points stock ap101.c calls; oracle/probe.c implements
//! the same seam as C stubs over the VERBATIM stock data layer, so a
//! transcript diff pins ap101.c's own logic and nothing else.

use std::fmt::Write;

pub const WORD_COUNT: u32 = 0x40000; // stock cpu_init: mcm_create(0x40000)

/// PSW descriptors, verbatim from stock regmem.c (PSW_DESC1/PSW_DESC2).
const PSW_DESC1: &str = "ppppppppppppppppccrvf_usbbbbdddd";
const PSW_DESC2: &str = "mmmmmmmmeeeercwpiiiiiiiiiiiiiiii";

/// stock util.c make_field_desc: mask built by shifting over the whole
/// descriptor (34-bit overflow wraps mod 2^32 exactly like the C uint32),
/// shift = len - lastIndexOf - 1.
fn pb_field(desc: &str, c: char) -> (u32, u32) {
    let w: Vec<char> = desc.chars().collect();
    let n = w.len() as i64;
    let mut mask: u32 = 0;
    let mut last: i64 = -1;
    for (i, &ch) in w.iter().enumerate() {
        mask = mask.wrapping_shl(1);
        if ch == c {
            mask |= 1;
            last = i as i64;
        }
    }
    (mask, if last < 0 { n as u32 } else { (n - last - 1) as u32 })
}

/// The cpu/iop/memory surface ap101.c is written against.
pub trait Machine {
    fn elapsed_us(&self) -> f64;
    fn set_elapsed_us(&mut self, t: f64);
    fn nia(&self) -> u32;
    fn bsr(&self) -> u32;
    fn dsr(&self) -> u32;
    fn reg(&self, x: usize) -> u32; // register_get32(cpu_r(cpu, x))
    fn set_reg(&mut self, bank: usize, i: usize, v: u32);
    fn set_dse(&mut self, bank: usize, i: usize, v: u32);
    fn set_psw(&mut self, which: usize, v: u32); // register_set32(&pswN, v)
    fn psw_raw(&self, which: usize) -> u32;
    fn get16(&self, a: u32) -> u32;
    fn get32(&self, a: u32) -> u32;
    fn set16_noprotect(&mut self, a: u32, v: u32); // mcm_set16(.., false)
    fn set_store_protect(&mut self, a: u32, protect: bool);
    fn store_protect(&self, a: u32) -> bool;
    fn halfword_count(&self) -> u32; // mainStorage.wordCount * 2
    fn iop_exec(&mut self);
    fn dump_procs<W: Write>(&mut self, out: &mut W);
    fn cpu_exec1(&mut self);
    fn cpu_tick(&mut self);
    fn cpu_system_reset(&mut self);
    fn iop_system_reset(&mut self);
}

/// Full-size mirror of the stubbed machine: 0x40000-word big-endian MCM,
/// per-halfword store-protect, 3 register banks of 9 (+1 quirk slot), 4-bit
/// DSEs per general register, raw PSW1/PSW2 with stock pb field decode.
pub struct FakeMachine {
    pub mem: Vec<u8>,
    pub prot: Vec<bool>,
    pub regs: [[u32; 9]; 3],
    pub dse: [[u8; 8]; 2],
    pub psw1: u32,
    pub psw2: u32,
    pub elapsed: f64,
    /// scripted elapsed-time advance applied by the next cpu_exec1/cpu_tick
    pub step: f64,
    // stub call counters, printed in the transcript state line
    pub ce: i64,
    pub ie: i64,
    pub ct: i64,
    pub src: i64,
    pub sri: i64,
    pub dp: i64,
}

impl Default for FakeMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeMachine {
    pub fn new() -> Self {
        FakeMachine {
            mem: vec![0u8; WORD_COUNT as usize * 4],
            prot: vec![false; WORD_COUNT as usize * 2],
            regs: [[0u32; 9]; 3],
            dse: [[0u8; 8]; 2],
            psw1: 0,
            psw2: 0,
            elapsed: 0.0,
            step: 0.0,
            ce: 0,
            ie: 0,
            ct: 0,
            src: 0,
            sri: 0,
            dp: 0,
        }
    }

    fn field1(&self, c: char) -> u32 {
        let (mask, shift) = pb_field(PSW_DESC1, c);
        (self.psw1 & mask) >> shift
    }

    fn set_field1(&mut self, c: char, v: u32) {
        let (mask, shift) = pb_field(PSW_DESC1, c);
        self.psw1 = (self.psw1 & (0xffff_ffffu32 ^ mask)) | (v.wrapping_shl(shift) & mask);
    }

    fn regset(&self) -> usize {
        let (mask, shift) = pb_field(PSW_DESC2, 'r');
        ((self.psw2 & mask) >> shift) as usize
    }
}

impl Machine for FakeMachine {
    fn elapsed_us(&self) -> f64 {
        self.elapsed
    }
    fn set_elapsed_us(&mut self, t: f64) {
        self.elapsed = t;
    }
    /// stock psw_get_nia: raw 16-bit 'p' field, expanded through bsr when
    /// its bit 15 is set (the AP-101S fullword bit-15 rule, cpuea NOTES).
    fn nia(&self) -> u32 {
        let nia16 = self.field1('p');
        if nia16 & 0x8000 != 0 {
            (self.bsr() << 15) | (nia16 & 0x7fff)
        } else {
            nia16
        }
    }
    fn bsr(&self) -> u32 {
        self.field1('b')
    }
    fn dsr(&self) -> u32 {
        self.field1('d')
    }
    fn reg(&self, x: usize) -> u32 {
        self.regs[self.regset()][x]
    }
    fn set_reg(&mut self, bank: usize, i: usize, v: u32) {
        self.regs[bank][i] = v;
    }
    fn set_dse(&mut self, bank: usize, i: usize, v: u32) {
        if bank < 2 {
            self.dse[bank][i & 7] = (v & 0xf) as u8;
        }
    }
    fn set_psw(&mut self, which: usize, v: u32) {
        if which == 1 {
            self.psw1 = v;
        } else {
            self.psw2 = v;
        }
    }
    fn psw_raw(&self, which: usize) -> u32 {
        if which == 1 {
            self.psw1
        } else {
            self.psw2
        }
    }
    /// mcm_get16: mask into 19-bit space, silent 0 beyond allocation
    /// (full-size here, so masking is all that's observable).
    fn get16(&self, a: u32) -> u32 {
        let idx = (a & 0x7_ffff) as usize;
        let total = self.mem.len();
        let hi = if idx * 2 < total { self.mem[idx * 2] as u32 } else { 0 };
        let lo = if idx * 2 + 1 < total { self.mem[idx * 2 + 1] as u32 } else { 0 };
        (hi << 8) | lo
    }
    fn get32(&self, a: u32) -> u32 {
        let a = a & 0x7_fffe;
        (self.get16(a) << 16) | self.get16(a + 1)
    }
    /// mcm_set16(..., false): NO address mask in stock; out-of-range writes
    /// are silently dropped, which is why the scenario poison counts differ
    /// from what lands in memory.
    fn set16_noprotect(&mut self, a: u32, v: u32) {
        let idx = a as usize;
        if idx * 2 < self.mem.len() {
            self.mem[idx * 2] = (v >> 8) as u8;
        }
        if idx * 2 + 1 < self.mem.len() {
            self.mem[idx * 2 + 1] = (v & 0xff) as u8;
        }
    }
    fn set_store_protect(&mut self, a: u32, protect: bool) {
        // membus_set_store_protect: addr masked into bus space, and the
        // POO 2.5.2 "must not be store protected" PSA ranges can never be
        // protected by anyone, ever (stock membus.c psa_must_not_protect).
        let a = a & (self.prot.len() as u32 - 1);
        let v = protect && !psa_must_not_protect(a);
        self.prot[a as usize] = v;
    }
    fn store_protect(&self, a: u32) -> bool {
        (a as usize) < self.prot.len() && self.prot[a as usize]
    }
    fn halfword_count(&self) -> u32 {
        WORD_COUNT * 2
    }
    fn iop_exec(&mut self) {
        self.ie += 1;
    }
    fn dump_procs<W: Write>(&mut self, out: &mut W) {
        self.dp += 1;
        let _ = writeln!(out, "stub dump_procs");
    }
    fn cpu_exec1(&mut self) {
        self.ce += 1;
        self.elapsed += self.step;
    }
    fn cpu_tick(&mut self) {
        self.ct += 1;
        self.elapsed += self.step;
    }
    fn cpu_system_reset(&mut self) {
        self.src += 1;
    }
    fn iop_system_reset(&mut self) {
        self.sri += 1;
    }
}

/// stock membus.c psa_must_not_protect — hardware-level store-protect
/// exemptions (POO AP-101S-instruction-set.txt 2.5.2).
fn psa_must_not_protect(hw: u32) -> bool {
    if hw <= 0x0007 {
        return true; // power off interrupt PSW
    }
    if (0x00a4..=0x00a5).contains(&hw) {
        return true; // BCE 25 storage
    }
    if (0x00b0..=0x00b1).contains(&hw) {
        return true; // counter 1/2 high halfwords
    }
    if (0x00c0..=0x0102).contains(&hw) {
        return true; // putaway
    }
    if (0x0104..=0x013f).contains(&hw) {
        return true; // diagnostics
    }
    // old-PSW halves of each interrupt class's old/new pairs
    const OLD_PSW: [u32; 11] =
        [0x0040, 0x0048, 0x0058, 0x0060, 0x0068, 0x0070, 0x0078, 0x0080, 0x0088, 0x0090, 0x0098];
    OLD_PSW.iter().any(|&p| hw >= p && hw < p + 4)
}

/// psw_set_nia port (scenario `setnia` op): sector goes INTO bsr, bit 15
/// marks the expanded form.
pub fn psw_set_nia(m: &mut FakeMachine, v: u32) {
    let nia16 = if v >= 0x8000 {
        let sector = (v >> 15) & 0xf;
        m.set_field1_pub('b', sector);
        (v & 0x7fff) | 0x8000
    } else {
        v & 0x7fff
    };
    m.set_field1_pub('p', nia16);
}

impl FakeMachine {
    pub fn set_field1_pub(&mut self, c: char, v: u32) {
        self.set_field1(c, v);
    }
    pub fn set_bsr(&mut self, v: u32) {
        self.set_field1('b', v);
    }
    pub fn set_dsr(&mut self, v: u32) {
        self.set_field1('d', v);
    }
}

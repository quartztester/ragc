//! Minimal CPU surface the IOP tier actually touches (mainStorage, elapsed
//! time, gpcId, intPending, PSW, storeProtectOverride). Sibling-module logic
//! ported privately in-crate: the PSW packed-field accessors from regmem.c,
//! and cpu.c's cpu_signal_dma_protect_violation (verbatim semantics).
//! discretes/vehicle peers are NOT ported (out of tier); the stock code paths
//! through them are inert when the peer is absent, which is what the oracle
//! shim models and these goldens run.

use crate::pb::{self, PBDesc};
use crate::mcm::MCM;
use crate::regmem::Register;

const PSW_DESC1: &str = "ppppppppppppppppccrvf_usbbbbdddd";
const PSW_DESC2: &str = "mmmmmmmmeeeercwpiiiiiiiiiiiiiiii";
const INT_CODE_PROG_CHECK: u32 = 0x4;
const INT_CODE_PROG_TRANS: u32 = 0x9;
const INT_CODE_TRANS_SEGMENT: u32 = 0xB;

pub struct Psw {
    psw1: Register,
    psw2: Register,
    pack1: PBDesc,
    pack2: PBDesc,
}

impl Psw {
    pub fn new() -> Self {
        let mut p = Psw {
            psw1: Register::default(),
            psw2: Register::default(),
            pack1: pb::make_desc(PSW_DESC1),
            pack2: pb::make_desc(PSW_DESC2),
        };
        p.psw1.init();
        p.psw2.init();
        p
    }
    fn g1(&self, c: char) -> u32 {
        pb::get_field(self.psw1.get32(), &self.pack1.field[c as usize])
    }
    fn s1(&mut self, c: char, v: u32) {
        let n = pb::set_fld(self.psw1.get32(), 32, &self.pack1.field[c as usize], v);
        self.psw1.set32(n);
    }
    fn g2(&self, c: char) -> u32 {
        pb::get_field(self.psw2.get32(), &self.pack2.field[c as usize])
    }
    fn s2(&mut self, c: char, v: u32) {
        let n = pb::set_fld(self.psw2.get32(), 32, &self.pack2.field[c as usize], v);
        self.psw2.set32(n);
    }
    pub fn raw1(&self) -> u32 { self.psw1.get32() }
    pub fn raw2(&self) -> u32 { self.psw2.get32() }
    pub fn get_int_mask(&self) -> u32 { self.g2('m') }
    pub fn set_cc(&mut self, c: u32) { self.s1('c', c & 3); }
    pub fn set_carry(&mut self, v: u32) { self.s1('r', v); }
    pub fn set_overflow(&mut self, v: u32) { self.s1('v', v); }
    pub fn set_int_code(&mut self, code: u32) { self.s2('i', code); }
}

#[derive(Default)]
pub struct IntPending {
    pub iop_grp1: bool,
    pub iop_grp2: bool,
    pub iop_prog: bool,
    pub ext3: bool,
    pub ext4: bool,
    pub program_check: bool,
}

pub struct Cpu {
    pub main_storage: MCM,
    pub elapsed: f64,
    pub gpc_id: i32,
    pub int_pending: IntPending,
    pub int_code: u32,
    pub ext1_code: u32,
    pub psw: Psw,
    pub store_protect_override: bool,
}

impl Cpu {
    pub fn new(word_count: usize) -> Self {
        Cpu {
            main_storage: MCM::new(word_count),
            elapsed: 0.0,
            gpc_id: 0,
            int_pending: IntPending::default(),
            int_code: 0,
            ext1_code: 0,
            psw: Psw::new(),
            store_protect_override: false,
        }
    }
}

/// cpu.c:cpu_signal_dma_protect_violation, verbatim semantics.
pub fn signal_dma_protect_violation(cpu: &mut Cpu) {
    cpu.ext1_code = 4;
    cpu.int_pending.iop_grp2 = true;
    if (cpu.psw.get_int_mask() & 0x8) == 0 {
        cpu.psw.set_cc(2);
        cpu.psw.set_carry(0);
        cpu.psw.set_overflow(0);
        if cpu.int_pending.program_check
            && (cpu.int_code == INT_CODE_PROG_CHECK
                || cpu.int_code == INT_CODE_PROG_TRANS
                || cpu.int_code == INT_CODE_TRANS_SEGMENT)
        {
            cpu.int_pending.program_check = false;
        }
    }
}

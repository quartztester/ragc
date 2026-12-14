//! Minimal private model of the CPU-tier state halucp.c touches:
//! main storage (mcm.c), general/FP registers (regmem.c), PSW fields
//! (regmem.c's PackedBits layout for DESC1/DESC2). Stock behavior is
//! replicated exactly for every accessor halucp.c actually calls;
//! nothing else from the CPU tier is modeled (no fetch/decode/exec —
//! that is the cpu tier's crate, not this one).

/// mcm.c's MCM: big-endian byte array, 19-bit-masked reads, silent
/// out-of-bounds reads as 0 / silent out-of-bounds write drop.
/// shortcut: fixed-size storage like the probe's 4096-word MCM; upgrade
/// to a configurable size only if a fixture ever needs a bigger span.
#[derive(Debug, Default, Clone)]
pub struct Mem {
    data: Vec<u8>,
}

impl Mem {
    pub fn new(word_count: usize) -> Self {
        Mem { data: vec![0u8; word_count * 4] }
    }

    pub fn get16(&self, addr: u32) -> u32 {
        let addr = addr & 0x7_ffff;
        let bi = (addr as usize) * 2;
        let total = self.data.len();
        let hi = if bi < total { self.data[bi] as u32 } else { 0 };
        let lo = if bi + 1 < total { self.data[bi + 1] as u32 } else { 0 };
        (hi << 8) | lo
    }

    /// Stock mcm_set16 does NOT mask the address (only bounds-checks).
    pub fn set16(&mut self, addr: u32, v: u32) {
        let bi = (addr as usize) * 2;
        let total = self.data.len();
        if bi < total {
            self.data[bi] = ((v >> 8) & 0xff) as u8;
        }
        if bi + 1 < total {
            self.data[bi + 1] = (v & 0xff) as u8;
        }
    }

    pub fn get32(&self, addr: u32) -> u32 {
        (self.get16(addr) << 16) | self.get16(addr + 1)
    }

    pub fn set32(&mut self, addr: u32, v: u32) {
        self.set16(addr, (v >> 16) & 0xffff);
        self.set16(addr + 1, v & 0xffff);
    }
}

/// regmem.c PSW1 layout "ppppppppppppppppccrvf_usbbbbdddd" (mask/shift
/// per make_field_desc): NIA16 = psw1>>16; BSR = (psw1>>4)&0xF.
/// PSW2 layout "mmmmmmmmeeeercwpiiiiiiiiiiiiiiii": regSet bit19,
/// waitState bit17.
#[derive(Debug, Default, Clone)]
pub struct Psw {
    pub psw1: u32,
    pub psw2: u32,
}

impl Psw {
    pub fn ic16(&self) -> u32 {
        self.psw1 >> 16
    }
    pub fn bsr(&self) -> u32 {
        (self.psw1 >> 4) & 0xF
    }
    fn set_bsr(&mut self, v: u32) {
        self.psw1 = (self.psw1 & !0xF0) | ((v & 0xF) << 4);
    }
    pub fn get_nia(&self) -> u32 {
        let nia16 = self.ic16();
        if nia16 & 0x8000 != 0 {
            (self.bsr() << 15) | (nia16 & 0x7FFF)
        } else {
            nia16
        }
    }
    pub fn set_nia(&mut self, v: u32) {
        let nia16 = if v >= 0x8000 {
            self.set_bsr((v >> 15) & 0xF);
            (v & 0x7FFF) | 0x8000
        } else {
            v & 0x7FFF
        };
        self.psw1 = (self.psw1 & 0x0000_ffff) | (nia16 << 16);
    }
    pub fn wait_state(&self) -> bool {
        (self.psw2 >> 17) & 1 == 1
    }
    pub fn set_wait_state(&mut self, v: bool) {
        self.psw2 = (self.psw2 & !(1 << 17)) | ((v as u32) << 17);
    }
}

/// halucp.c touches R0-R7 (ON ERROR frame slots), FP0-FP5 (SCHEDULE/
/// RUNTIME results) and psw.psw1 raw (SCAL unwind). One banked model is
/// enough for this tier: reg_set switching is a CPU-tier concern and
/// the oracle probe leaves it at bank 0.
#[derive(Debug, Default, Clone)]
pub struct MiniCpu {
    pub mem: Mem,
    pub psw: Psw,
    pub r: [u32; 8],
    pub f: [u32; 16],
    /// cpu.c's elapsedTimeUs / dateTimeAnchorEpochSec (RUNTIME SVC).
    pub elapsed_time_us: f64,
}

impl MiniCpu {
    pub fn new(word_count: usize) -> Self {
        MiniCpu {
            mem: Mem::new(word_count),
            psw: Psw::default(),
            r: [0; 8],
            f: [0; 16],
            elapsed_time_us: 0.0,
        }
    }
}

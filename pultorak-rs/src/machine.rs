//! Machine state: flattened port of the stock static-class layout.
//! Every stock `X::register_Y` becomes `m.regs[R_*]`; every static bus /
//! flag becomes a field. Register slot order matches stock
//! `CLK::registerList[]` exactly (CLK.cpp lines 29-41).
use crate::regs::{Conv, Reg};

pub const MAXPULSES: usize = 15;
pub const MAX_IPULSES: usize = 5;
pub const NUMFBANK: usize = 12;

// CLK::registerList[] slots
pub const R_IN0: usize = 0;
pub const R_IN1: usize = 1;
pub const R_IN2: usize = 2;
pub const R_IN3: usize = 3;
pub const R_OUT1: usize = 4;
pub const R_OUT2: usize = 5;
pub const R_OUT3: usize = 6;
pub const R_OUT4: usize = 7;
pub const R_G: usize = 8;
pub const R_G15: usize = 9;
pub const R_S: usize = 10;
pub const R_BNK: usize = 11;
pub const R_SQ: usize = 12;
pub const R_B: usize = 13;
pub const R_Q: usize = 14;
pub const R_Z: usize = 15;
pub const R_LP: usize = 16;
pub const R_A: usize = 17;
pub const R_X: usize = 18;
pub const R_Y: usize = 19;
pub const R_U: usize = 20;
pub const R_STA: usize = 21;
pub const R_STB: usize = 22;
pub const R_SNI: usize = 23;
pub const R_LOOPCTR: usize = 24;
pub const R_CI: usize = 25;
pub const R_BR1: usize = 26;
pub const R_BR2: usize = 27;
pub const R_UPCELL: usize = 28;
pub const R_DNCELL: usize = 29;
pub const R_RPCELL: usize = 30;
pub const R_INHINT1: usize = 31;
pub const R_INHINT: usize = 32;
pub const R_P: usize = 33;
pub const R_P2: usize = 34;
pub const R_PALM: usize = 35;
pub const R_SG: usize = 36;
pub const R_SCL: usize = 37;
pub const R_F17: usize = 38;
pub const R_F13: usize = 39;
pub const R_F10: usize = 40;
pub const NREGS: usize = 41;

pub const REG_NAMES: [&str; NREGS] = [
    "IN0", "IN1", "IN2", "IN3", "OUT1", "OUT2", "OUT3", "OUT4", "G", "G15", "S", "BNK", "SQ",
    "B", "Q", "Z", "LP", "A", "X", "Y", "U", "STA", "STB", "SNI", "LOOPCTR", "CI", "BR1", "BR2",
    "UpCELL", "DnCELL", "RPCELL", "INHINT1", "INH", "P", "P2", "PALM", "SG", "SCL", "F17", "F13",
    "F10",
];

// cpType enum (SEQ.h). Value == index.
pub mod cp {
    pub const NO_PULSE: u16 = 0;
    pub const CI: u16 = 1;
    pub const CLG: u16 = 2;
    pub const CLCTR: u16 = 3;
    pub const CTR: u16 = 4;
    pub const GP: u16 = 5;
    pub const KRPT: u16 = 6;
    pub const NISQ: u16 = 7;
    pub const RA: u16 = 8;
    pub const RB: u16 = 9;
    pub const RB14: u16 = 10;
    pub const RC: u16 = 11;
    pub const RG: u16 = 12;
    pub const RLP: u16 = 13;
    pub const RP2: u16 = 14;
    pub const RQ: u16 = 15;
    pub const RRPA: u16 = 16;
    pub const RSB: u16 = 17;
    pub const RSCT: u16 = 18;
    pub const RU: u16 = 19;
    pub const RZ: u16 = 20;
    pub const R1: u16 = 21;
    pub const R1C: u16 = 22;
    pub const R2: u16 = 23;
    pub const R22: u16 = 24;
    pub const R24: u16 = 25;
    pub const ST1: u16 = 26;
    pub const ST2: u16 = 27;
    pub const TMZ: u16 = 28;
    pub const TOV: u16 = 29;
    pub const TP: u16 = 30;
    pub const TRSM: u16 = 31;
    pub const TSGN: u16 = 32;
    pub const TSGN2: u16 = 33;
    pub const WA: u16 = 34;
    pub const WALP: u16 = 35;
    pub const WB: u16 = 36;
    pub const WGX: u16 = 37;
    pub const WLP: u16 = 38;
    pub const WOVC: u16 = 39;
    pub const WOVI: u16 = 40;
    pub const WOVR: u16 = 41;
    pub const WP: u16 = 42;
    pub const WPX: u16 = 43;
    pub const WP2: u16 = 44;
    pub const WQ: u16 = 45;
    pub const WS: u16 = 46;
    pub const WX: u16 = 47;
    pub const WY: u16 = 48;
    pub const WYX: u16 = 49;
    pub const WZ: u16 = 50;
    pub const RSC: u16 = 51;
    pub const WSC: u16 = 52;
    pub const WG: u16 = 53;
    pub const SDV1: u16 = 54;
    pub const SMP1: u16 = 55;
    pub const SRSM3: u16 = 56;
    pub const RA0: u16 = 57;
    pub const RA1: u16 = 58;
    pub const RA2: u16 = 59;
    pub const RA3: u16 = 60;
    pub const RA4: u16 = 61;
    pub const RA5: u16 = 62;
    pub const RA6: u16 = 63;
    pub const RA7: u16 = 64;
    pub const RA10: u16 = 65;
    pub const RA11: u16 = 66;
    pub const RA12: u16 = 67;
    pub const RA13: u16 = 68;
    pub const RA14: u16 = 69;
    pub const RBK: u16 = 70;
    pub const WA0: u16 = 71;
    pub const WA1: u16 = 72;
    pub const WA2: u16 = 73;
    pub const WA3: u16 = 74;
    pub const WA10: u16 = 75;
    pub const WA11: u16 = 76;
    pub const WA12: u16 = 77;
    pub const WA13: u16 = 78;
    pub const WA14: u16 = 79;
    pub const WBK: u16 = 80;
    pub const WGN: u16 = 81;
    pub const W20: u16 = 82;
    pub const W21: u16 = 83;
    pub const W22: u16 = 84;
    pub const W23: u16 = 85;
    pub const GENRST: u16 = 86;
    pub const CLINH: u16 = 87;
    pub const CLINH1: u16 = 88;
    pub const CLSTA: u16 = 89;
    pub const CLSTB: u16 = 90;
    pub const CLISQ: u16 = 91;
    pub const CLRP: u16 = 92;
    pub const INH: u16 = 93;
    pub const RPT: u16 = 94;
    pub const SBWG: u16 = 95;
    pub const SETSTB: u16 = 96;
    pub const WE: u16 = 97;
    pub const WPCTR: u16 = 98;
    pub const WSQ: u16 = 99;
    pub const WSTB: u16 = 100;
    pub const R2000: u16 = 101;
}

// TPG tpType
pub mod tp {
    pub const STBY: u32 = 0;
    pub const PWRON: u32 = 1;
    pub const TP1: u32 = 2;
    pub const TP2: u32 = 3;
    pub const TP3: u32 = 4;
    pub const TP4: u32 = 5;
    pub const TP5: u32 = 6;
    pub const TP6: u32 = 7;
    pub const TP7: u32 = 8;
    pub const TP8: u32 = 9;
    pub const TP9: u32 = 10;
    pub const TP10: u32 = 11;
    pub const TP11: u32 = 12;
    pub const TP12: u32 = 13;
    pub const SRLSE: u32 = 14;
    pub const WAIT: u32 = 15;
}

// CTR pCntrType
pub const NOPSEL: u32 = 0;
pub const PINCSEL: u32 = 1;
pub const MINCSEL: u32 = 2;

// CTR ctrNumber (priority cell indexes)
pub const PC_OVCTR: usize = 0;
pub const PC_TIME2: usize = 1;
pub const PC_TIME1: usize = 2;
pub const PC_TIME3: usize = 3;
pub const PC_TIME4: usize = 4;

// INT ruptNumber
pub const T3RUPT: usize = 0;
pub const ERRUPT: usize = 1;
pub const DSRUPT: usize = 2;
pub const KEYRUPT: usize = 3;

// Bus line maps (conv_*) — stock values verbatim.
use crate::regs::line::{B1, B10, B11, B12, B13, B14, B2, B3, B4, B5, B6, B7, B8, B9, BX, D0, SG, SGM, US};

pub const CONV_WALP_LP: Conv =
    [BX, BX, B1, BX, BX, BX, BX, BX, BX, BX, BX, BX, BX, BX, BX, BX];
pub const CONV_WALP_A: Conv =
    [SG, SG, US, B14, B13, B12, B11, B10, B9, B8, B7, B6, B5, B4, B3, B2];
pub const CONV_WLP: Conv = [B1, B1, D0, B14, B13, B12, B11, B10, B9, B8, B7, B6, B5, B4, B3, B2];
pub const CONV_WBK: Conv =
    [BX, BX, BX, BX, BX, BX, BX, BX, BX, BX, BX, BX, B14, B13, B12, B11];
pub const CONV_WP: Conv = [BX, SG, B14, B13, B12, B11, B10, B9, B8, B7, B6, B5, B4, B3, B2, B1];
pub const CONV_RG: Conv = [SG, SG, B14, B13, B12, B11, B10, B9, B8, B7, B6, B5, B4, B3, B2, B1];
pub const CONV_SBWG: Conv =
    [SGM, BX, B14, B13, B12, B11, B10, B9, B8, B7, B6, B5, B4, B3, B2, B1];
pub const CONV_WE: Conv = [BX, SG, B14, B13, B12, B11, B10, B9, B8, B7, B6, B5, B4, B3, B2, B1];
pub const CONV_W20: Conv = [B1, BX, SG, B14, B13, B12, B11, B10, B9, B8, B7, B6, B5, B4, B3, B2];
pub const CONV_W21: Conv = [SG, BX, SG, B14, B13, B12, B11, B10, B9, B8, B7, B6, B5, B4, B3, B2];
pub const CONV_W22: Conv = [B14, BX, B13, B12, B11, B10, B9, B8, B7, B6, B5, B4, B3, B2, B1, SG];
pub const CONV_W23: Conv = [SG, BX, B13, B12, B11, B10, B9, B8, B7, B6, B5, B4, B3, B2, B1, SG];

/// MON front-panel switches (stock MON.cpp defaults).
#[derive(Clone, Copy, Debug)]
pub struct Mon {
    pub purst: u32,
    pub run: u32,
    pub step: u32,
    pub inst: u32,
    pub fclk: u32,
    pub sa: u32,
    pub scl_enab: u32,
}

impl Default for Mon {
    fn default() -> Self {
        Mon { purst: 1, run: 0, step: 0, inst: 1, fclk: 0, sa: 0, scl_enab: 1 }
    }
}

/// DSP display registers (DSP.h): chars stored as u8 ASCII.
#[derive(Clone, Copy, Debug)]
pub struct Dsp {
    pub md1: u8,
    pub md2: u8,
    pub vd1: u8,
    pub vd2: u8,
    pub nd1: u8,
    pub nd2: u8,
    pub r1s: u8,
    pub r1d1: u8,
    pub r1d2: u8,
    pub r1d3: u8,
    pub r1d4: u8,
    pub r1d5: u8,
    pub r2s: u8,
    pub r2d1: u8,
    pub r2d2: u8,
    pub r2d3: u8,
    pub r2d4: u8,
    pub r2d5: u8,
    pub r3s: u8,
    pub r3d1: u8,
    pub r3d2: u8,
    pub r3d3: u8,
    pub r3d4: u8,
    pub r3d5: u8,
    pub r1sp: u32,
    pub r1sm: u32,
    pub r2sp: u32,
    pub r2sm: u32,
    pub r3sp: u32,
    pub r3sm: u32,
    pub flash: u32,
}

impl Default for Dsp {
    fn default() -> Self {
        Dsp {
            md1: 0, md2: 0, vd1: 0, vd2: 0, nd1: 0, nd2: 0,
            r1s: 0, r1d1: 0, r1d2: 0, r1d3: 0, r1d4: 0, r1d5: 0,
            r2s: 0, r2d1: 0, r2d2: 0, r2d3: 0, r2d4: 0, r2d5: 0,
            r3s: 0, r3d1: 0, r3d2: 0, r3d3: 0, r3d4: 0, r3d5: 0,
            r1sp: 0, r1sm: 0, r2sp: 0, r2sm: 0, r3sp: 0, r3sm: 0, flash: 0,
        }
    }
}

pub struct Machine {
    pub regs: [Reg; NREGS],
    pub emem: Vec<Reg>,          // MEM::register_EMEM[1024]
    pub fmem: Vec<Reg>,          // MEM::register_FMEM[1024*(NUMFBANK+1)]
    pub read_bus: u32,           // BUS::glbl_READ_BUS
    pub write_bus: u32,          // BUS::glbl_WRITE_BUS
    pub alu_bus: u32,            // ALU::glbl_BUS
    pub mem_data_bus: u32,       // MEM::MEM_DATA_BUS
    pub mem_parity_bus: u32,     // MEM::MEM_PARITY_BUS
    pub cp: [u16; MAXPULSES],    // SEQ::glbl_cp
    pub glbl_subseq: u32,        // SEQ::glbl_subseq (decoded, display-only)
    pub mon: Mon,
    pub pc_up: [u32; 8],         // CTR::pcUp
    pub pc_dn: [u32; 8],         // CTR::pcDn
    pub rupt: [u32; 5],          // INT::rupt
    pub kbd: u32,                // KBD::kbd
    pub new_priority: bool,      // CTR.cpp file-scope newPriority (init true)
    pub priority_cache: u32,     // getPriority() static local `priority` (init 7)
    pub dsp: Dsp,
    pub eprom: Vec<Vec<i32>>, // CPM::EPROM1_8..EPROM49_56 (7 chips)
}

impl Default for Machine {
    fn default() -> Self {
        let sz = |i: usize| -> u32 {
            match i {
                0..=8 => 16,          // IN0..IN3, OUT1..OUT4, G
                9 => 1,               // G15
                10 => 12,             // S
                11 => 4,              // BNK
                12 => 4,              // SQ
                13..=20 => 16,        // B Q Z LP A X Y U
                21 | 22 => 2,         // STA STB
                23 => 1,              // SNI
                24 => 3,              // LOOPCTR
                25 => 1,              // CI
                26 | 27 => 1,         // BR1 BR2
                28 | 29 => 8,         // UpCELL DnCELL
                30 => 5,              // RPCELL
                31 | 32 => 1,         // INHINT1 INH
                33 => 16,             // P
                34 | 35 => 1,         // P2 PALM
                36 => 4,              // SG
                37 => 17,             // SCL
                38 | 39 | 40 => 2,    // F17 F13 F10
                _ => unreachable!(),
            }
        };
        Machine {
            regs: std::array::from_fn(|i| Reg::new(sz(i))),
            emem: (0..1024).map(|_| Reg::new(16)).collect(),
            fmem: (0..1024 * (NUMFBANK + 1)).map(|_| Reg::new(16)).collect(),
            read_bus: 0,
            write_bus: 0,
            alu_bus: 0,
            mem_data_bus: 0,
            mem_parity_bus: 0,
            cp: [0; MAXPULSES],
            glbl_subseq: 0,
            mon: Mon::default(),
            pc_up: [0; 8],
            pc_dn: [0; 8],
            rupt: [0; 5],
            kbd: 0,
            new_priority: true,
            priority_cache: 7,
            dsp: Dsp::default(),
            eprom: (0..7).map(|_| vec![0; 0x3fff + 1]).collect(),
        }
    }
}

impl Machine {
    pub fn new() -> Machine {
        Machine::default()
    }

    /// CLK::clkAGC() — clock all registers in registerList order.
    pub fn clk_agc(&mut self) {
        for r in self.regs.iter_mut() {
            r.clk();
        }
    }

    /// regU::read() override (ALU.cpp): the U register output is the live
    /// X+Y+end-around-carry+CI sum, never the slave value.
    pub fn read_u(&self) -> u32 {
        let outmask = self.regs[R_U].outmask();
        let mut carry = (outmask + 1) & (self.regs[R_X].read() + self.regs[R_Y].read());
        carry = if carry != 0 || self.regs[R_CI].read() != 0 { 1 } else { 0 };
        outmask & (self.regs[R_X].read() + self.regs[R_Y].read() + carry)
    }

    /// Dump value for register slot (U is the virtual-read special case).
    pub fn reg_dump_value(&self, i: usize) -> u32 {
        if i == R_U {
            self.read_u()
        } else {
            self.regs[i].read()
        }
    }

    /// MEM::readMemory(address) (simulator-side 14-bit accessor).
    pub fn read_memory(&self, address: u32) -> u32 {
        let low = address & 0o1777;
        let bank = (address & 0o36000) >> 10;
        if bank == 0 {
            self.emem[low as usize].read()
        } else {
            self.fmem[((bank << 10) | low) as usize].read()
        }
    }

    /// MEM::writeMemory(address, data) (simulator-side, executes immediately).
    pub fn write_memory(&mut self, address: u32, data: u32) {
        let low = address & 0o1777;
        let bank = (address & 0o36000) >> 10;
        if bank == 0 {
            self.emem[low as usize].write(data);
            self.emem[low as usize].clk();
        } else {
            let idx = ((bank << 10) | low) as usize;
            self.fmem[idx].write(data);
            self.fmem[idx].clk();
        }
    }

    /// ADR::bankDecoder()
    pub fn bank_decoder(&self) -> u32 {
        let bank = self.regs[R_S].read_field(12, 11);
        if bank == 3 {
            if self.regs[R_BNK].read() <= 0o3 {
                3
            } else {
                self.regs[R_BNK].read()
            }
        } else {
            bank
        }
    }

    /// ADR::getEffectiveAddress()
    pub fn get_effective_address(&self) -> u32 {
        let low = self.regs[R_S].read_field(10, 1);
        let bank = self.bank_decoder();
        if bank == 0 {
            low
        } else {
            (bank << 10) | low
        }
    }
}

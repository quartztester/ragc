use super::AgcInst;
use crate::cpu::AgcCpu;
use crate::consts::cpu::*;
use crate::utils;

use log::debug;

pub trait AgcLoadStore {
    fn cs(&mut self, inst: &AgcInst) -> u16;
    fn ca(&mut self, inst: &AgcInst) -> u16;
    fn dcs(&mut self, inst: &AgcInst) -> u16;
    fn dca(&mut self, inst: &AgcInst) -> u16;
    fn xch(&mut self, inst: &AgcInst) -> u16;
    fn dxch(&mut self, inst: &AgcInst) -> u16;
    fn lxch(&mut self, inst: &AgcInst) -> u16;
    fn qxch(&mut self, inst: &AgcInst) -> u16;
    fn ts(&mut self, inst: &AgcInst) -> u16;
}

impl <'a>AgcLoadStore for AgcCpu<'a> {
    fn cs(&mut self, inst: &AgcInst) -> u16 {
        let addr: usize = inst.get_data_bits() as usize;
        let mut val = self.read_s16(addr);
        //debug!("Addr/Val: {:x?}/{:x?}", addr, val);

        val = !val;
        val = val & 0xFFFF;
        self.write_s16(REG_A, val);
        self.check_editing(inst.get_kaddr());
        2
    }

    fn dcs(&mut self, inst: &AgcInst) -> u16 {
        let base = inst.get_kaddr() as usize;
        let k = base.saturating_sub(1);

        // k=0: low operand is the Erasable[0][-1] counter pseudo-cell
        // (see AgcCpu::neg1_read).
        let val_l = if base == 0 {
            (!self.read_s16(0)) & 0xFFFF
        } else {
            (!self.read_s16(k + 1)) & 0xFFFF
        };
        self.write(REG_L, val_l);

        let val_a = if base == 0 {
            (!self.neg1_read()) & 0xFFFF
        } else {
            (!self.read_s16(k)) & 0xFFFF
        };
        self.write(REG_A, val_a);

        if base != 0 {
            self.check_editing(k + 1);
            self.check_editing(k);
        }

        3
    }

    fn dca(&mut self, inst: &AgcInst) -> u16 {
        // To handle the odd case of "DCA L" instruction, we wil break this
        // up into multiple load and stores just like the hardware handles it.
        // In essence, this loads Q into A and L
        let base = inst.get_kaddr() as usize;
        let k = base.saturating_sub(1);

        let val_l = if base == 0 {
            self.read_s16(0)
        } else {
            self.read_s16(k + 1)
        };
        self.write_s16(REG_L, val_l);

        let val_a = if base == 0 {
            self.neg1_read()
        } else {
            self.read_s16(k)
        };
        self.write_s16(REG_A, val_a);

        self.check_editing(k + 1);
        self.check_editing(k);

        3
    }

    fn dxch(&mut self, inst: &AgcInst) -> u16 {
        // Stock pair operands (k-1, k); at k=0 the low side is the
        // Erasable[0][-1] counter pseudo-cell (see AgcCpu::neg1_read).
        let base = inst.get_kaddr_ram();
        let kaddr = base.saturating_sub(1);

        let l = self.read_s16(REG_L);
        let k2 = if base == 0 {
            self.read_s16(0)
        } else {
            self.read_s16(kaddr + 1)
        };
        self.write_s16(REG_L, k2);
        if base != 0 {
            self.write_s16(kaddr + 1, l);
        }

        let a = self.read_s16(REG_A);
        let k1 = if base == 0 {
            self.neg1_read()
        } else {
            self.read_s16(kaddr)
        };
        self.write_s16(REG_A, k1);
        if base == 0 {
            self.neg1_write(a);
        } else {
            self.write_s16(kaddr, a);
        }

        match inst.get_kaddr_ram() {
            5 | 6 => {
                let idx = self.read(REG_Z) as usize;
                self.ir = self.read(idx);
            }
            _ => {}
        }

        3
    }

    fn lxch(&mut self, inst: &AgcInst) -> u16 {
        let k = inst.get_kaddr_ram();

        let lval = self.read_s16(REG_L);
        let kval = self.read_s16(k);

        self.write_s16(REG_L, kval);
        self.write_s16(k, lval);

        2
    }

    fn ca(&mut self, inst: &AgcInst) -> u16 {
        let addr: usize = inst.get_data_bits() as usize;
        let val = self.read_s16(addr);
        self.write_s16(REG_A, val);
        self.check_editing(addr);
        2
    }

    fn ts(&mut self, inst: &AgcInst) -> u16 {
        // Stock parity: agc_engine.c case 054/055 (TS), lines 2939-2967.
        // `Overflow` is latched at instruction start from the *pre-op* A
        // (agc_engine.c:2452). Plain arm (2953-2966): store A first
        // (`c (Address10) = Accumulator` / `AssignFromPointer(...,
        // OverflowCorrected(Accumulator))`), then on overflow clamp
        // `c (RegA) = SignExtend(ValueOverflowed(Accumulator))` — ValueOverflowed
        // (agc_engine.c:1026-1036) returns AGC_P1 for +OF (bits 15..14==01)
        // and AGC_M1 (== ones-complement 0177776) for -OF (mask 0x8000);
        // ragc's 0xFFFE masks through wr15 to the same 0177776. AND skip
        // the next instruction via
        // `State->NextZ += AGC_P1` (agc_engine.c:2964). The skip is real
        // stock behavior — the "TS does not skip" folklore is false; see
        // docs/sw-112-engine-audit.md for the co-run proof (V1/V5 vectors,
        // 0-diff vs stock, incl. Z-jump 03610->03612 on overflow).
        // NOTE: stock also has OVSK (IsA, skip-only, A untouched) and
        // TCAA (IsZ, Z := A) arms (agc_engine.c:2942-2951). ragc has no
        // arm dispatch: a TS-to-register word instead clamps and stores
        // through the kaddr<16 register write, which happens to reproduce
        // the V2 `TS A` dump (sw112_engine_audit.rs) but is NOT the arm
        // semantics for other register kaddrs. Unmodeled — no
        // rope-reachable TS-to-register word exists; do not add one
        // without implementing the arms first.
        let addr = inst.get_kaddr_ram();
        let a = self.read_s16(REG_A);

        match a & 0xC000 {
            // Negative Overflow Scenario
            0x8000 => {
                self.write_s16(REG_A, 0xFFFE);
                let val = self.read(REG_PC) + 1;
                self.update_pc(val);
            }
            // Positive Overflow Scenario
            0x4000 => {
                self.write_s16(REG_A, 0x0001);
                let val = self.read(REG_PC) + 1;
                self.update_pc(val);
            }
            _ => {}
        };

        self.write_s16(addr, a);
        self.read(addr);
        2
    }

    fn qxch(&mut self, inst: &AgcInst) -> u16 {
        let k = inst.get_kaddr_ram();
        let v = self.read_s16(k as usize);
        let v_q = self.read_s16(REG_LR);

        self.write_s16(k as usize, v_q);
        self.write_s16(REG_LR, v);
        2
    }

    fn xch(&mut self, inst: &AgcInst) -> u16 {
        let k = inst.get_kaddr_ram();
        let v = self.read_s16(k);
        let a = self.read_s16(REG_A);
        // Stock agc_engine.h REG16=3: A(0), L(1), Q(2) swap raw 16-bit
        // values (case 056 `c(k) = Accumulator`, int16 truncation keeps
        // overflowed bit15). rag's cell/register consumers decode via
        // sign_extend, so only Q may be stored raw here: an
        // overflow_correction on the Q store corrupts an overflowed
        // accumulator (c055 retire 481872, `XCH 2` stored 177565 where
        // stock keeps 137565).
        if k == REG_Q {
            self.write(k, a);
        } else {
            self.write_s16(k, a);
        }
        self.write(REG_A, v);
        2
    }
}

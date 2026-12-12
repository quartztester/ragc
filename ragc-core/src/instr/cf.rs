use super::AgcInst;
use crate::cpu::AgcCpu;
use crate::consts::cpu::*;

use log::{error, warn};

pub trait AgcControlFlow {
    fn tcf(&mut self, inst: &AgcInst) -> u16;
    fn bzf(&mut self, inst: &AgcInst) -> u16;
    fn bzmf(&mut self, inst: &AgcInst) -> u16;
    fn ccs(&mut self, inst: &AgcInst) -> u16;
    fn tc(&mut self, inst: &AgcInst) -> u16;
}

impl <'a>AgcControlFlow for AgcCpu<'a> {
    fn bzf(&mut self, inst: &AgcInst) -> u16 {
        self.ec_flag = false;

        let a = self.read(REG_A);
        match a {
            0 | 0xFFFF => {
                let next_addr = inst.get_data_bits() & 0xFFF;
                if (next_addr & 0xC00) == 0x0 {
                    warn!("BZF jumping to non-fixed memory!");
                }

                self.write(REG_PC, next_addr);
                self.ir = self.read(next_addr as usize);
                // stock JustTookBZF = 1 on the taken path only (:3218);
                // feeds the TCTransient latch (issue #45).
                self.just_took_bzf = true;
            }
            _ => {}
        }
        // Stock yaAGC charges BZF exactly 1 MCT whether taken or not:
        // the timing key is QuarterCode>>10 (agc_engine.c:2554); for the
        // extended BZF family (013157-style words) that index is 5 and
        // ExtracodeTiming[5] == 0 (line "Opcode = 011.", agc_engine.c:511),
        // so PendFlag is never set (:2557-2564). The branch itself
        // (agc_engine.c:3206-3220)
        // only sets NextZ. ragc used to charge 2 MCT on the not-taken
        // path, first exposed by the Luminary131 co-run at 0o3147
        // (issue #44 cross-rope co-run).
        1
    }

    fn tcf(&mut self, inst: &AgcInst) -> u16 {
        let next_addr = inst.get_data_bits();
        self.update_pc(next_addr);
        self.ec_flag = false;
        1
    }

    fn bzmf(&mut self, inst: &AgcInst) -> u16 {
        let k = inst.get_data_bits();
        match k & 0xC00 {
            0x000 => {
                error!("Invalid encoding for BZMF");
                return 0
            }
            _ => {}
        }

        let a = self.read_s16(REG_A);
        match a {
            _ if a > 0x0000 && a < 0x8000 => {}
            _ => {
                self.write(REG_PC, k);
                self.ir = self.read(k as usize);
                self.ec_flag = false;
                // stock JustTookBZMF = 1 on the taken path only (:3417);
                // feeds the TCTransient latch (issue #45).
                self.just_took_bzmf = true;
            }
        }
        // Stock yaAGC charges BZMF exactly 1 MCT taken or not: the
        // extended BZMF family (case 0165-0167, agc_engine.c:3408-3419)
        // has timing key QuarterCode>>10 == 27 and ExtracodeTiming[27] == 0
        // (line "Opcode = 016.", agc_engine.c:516), so PendFlag is never
        // set (:2557-2564). ragc used to charge 2 MCT on the not-taken
        // path (issue #44 cross-rope co-run).
        1
    }

    fn ccs(&mut self, inst: &AgcInst) -> u16 {
        let pc = self.read(REG_PC);
        let k = inst.get_kaddr_ram();
        let mut a = self.read_s16(k);

        // Check the Value to see if we need to error out do to
        // addressing. If we do, then we got a problem
        match a {
            0o000000 => {
                self.write(REG_PC, pc + 1);
                self.ir = self.read((pc + 1) as usize);
                self.write(REG_A, 0);
            }
            0o177777 => {
                self.write(REG_PC, pc + 3);
                self.ir = self.read((pc + 3) as usize);
                self.write(REG_A, 0);
            }
            0o000001..=0o077777 => {
                //_ if a > 0x0000 && a < 0x4000 => {
                self.write(REG_PC, pc);
                self.ir = self.read(pc as usize);
                self.write(REG_A, a - 1);
            }
            0o100000..=0o177776 => {
                //_ if a >= 0xC000 && a < 0xFFFF => {
                self.write(REG_PC, pc + 2);
                self.ir = self.read((pc + 2) as usize);
                a = a ^ 0xFFFF;
                self.write(REG_A, a - 1);
            }
        };

        // This instruction handles editing of the K value if they are the
        // edit registers.
        self.check_editing(k);

        2
    }

    fn tc(&mut self, inst: &AgcInst) -> u16 {
        let k = inst.get_data_bits();
        let pc = self.read(REG_PC);

        //self.ir = self.read(k as usize);
        //debug!("TCF: pc: {:x} | k: {:x} | ir: {:x}", pc, k, self.ir);
        //self.write(REG_PC, k);
        self.update_pc(k);

        // stock yaAGC: TC stores the return address in Q except when its
        // destination cell is 0o2 — the Q register's own erasable cell,
        // the hardware RETURN pattern. The guard compares the 12-bit
        // TARGET with the register NUMBER: agc_engine.c:2628
        // `if (ValueK != RegQ) c(RegQ) = 0177777 & State->NextZ;` where
        // RegQ is `#define RegQ 02` (agc_engine.h:218), not the Q value.
        // ragc used to write Q unconditionally, corrupting Q on `TC 2`
        // RETURNs; first exposed by the Luminary131 co-run at bank-5
        // `TC 2` with Q=0o2702 (issue #44 cross-rope co-run).
        if k != 2 {
            self.write(REG_LR, pc);
        }
        self.ec_flag = false;

        1
    }
}

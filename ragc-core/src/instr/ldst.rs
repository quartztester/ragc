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
        let k = inst.get_kaddr() - 1;

        let val_l = (!self.read_s16(k + 1)) & 0xFFFF;
        self.write(REG_L, val_l);

        let val_a = (!self.read_s16(k)) & 0xFFFF;
        self.write(REG_A, val_a);

        self.check_editing(k + 1);
        self.check_editing(k);

        3
    }

    fn dca(&mut self, inst: &AgcInst) -> u16 {
        // To handle the odd case of "DCA L" instruction, we wil break this
        // up into multiple load and stores just like the hardware handles it.
        // In essence, this loads Q into A and L
        let k = inst.get_kaddr() - 1;

        let val_l = self.read_s16(k + 1);
        self.write_s16(REG_L, val_l);

        let val_a = self.read_s16(k);
        self.write_s16(REG_A, val_a);

        self.check_editing(k + 1);
        self.check_editing(k);

        3
    }

    fn dxch(&mut self, inst: &AgcInst) -> u16 {
        let kaddr = inst.get_kaddr_ram() - 1;

        let l = self.read_s16(REG_L);
        let k2 = self.read_s16(kaddr + 1);
        self.write_s16(REG_L, k2);
        self.write_s16(kaddr + 1, l);

        let a = self.read_s16(REG_A);
        let k1 = self.read_s16(kaddr);
        self.write_s16(REG_A, k1);
        self.write_s16(kaddr, a);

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
        let v_q = self.read_s16(REG_A);

        debug!(
            "XCH: {:x} {:x} {:x}",
            k,
            utils::sign_extend(v),
            utils::overflow_correction(v_q)
        );
        self.write_s16(k, utils::overflow_correction(v_q));
        self.write_s16(REG_A, v);
        2
    }
}

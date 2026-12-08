use super::AgcInst;
use crate::cpu::AgcCpu;
use crate::utils::{overflow_correction, sign_extend};
use crate::consts::cpu::*;

use log::debug;

pub trait AgcIo {
    fn ror(&mut self, inst: &AgcInst) -> u16 ;
    fn rand(&mut self, inst: &AgcInst) -> u16 ;
    fn wor(&mut self, inst: &AgcInst) -> u16 ;
    fn wand(&mut self, inst: &AgcInst) -> u16 ;
    fn read_instr(&mut self, inst: &AgcInst) -> u16 ;
    fn write_instr(&mut self, inst: &AgcInst) -> u16 ;
    fn rxor(&mut self, inst: &AgcInst) -> u16 ;
}

impl <'a>AgcIo for AgcCpu<'a> {
    ///
    /// ## ROR instruction
    ///
    ///  The ROR instruction performs a logical OR between register A and
    ///  I/O address at K. The value is stored in A.
    ///
    /// ### Parameters
    ///
    ///   - inst - `AgcInst` structure that contains the current
    ///     PC data to be used to find the K value for the instruction
    ///
    /// ### Notes
    ///
    /// If the source is the 16-bit Q register, then the full 16-bit value is
    /// logically ORed with A.  Otherwise, the 15-bit source is logically ORed
    /// with the overflow-corrected accumulator, and the result is sign-extended
    /// to 16 bits before storage in A.
    ///
    fn ror(&mut self, inst: &AgcInst) -> u16  {
        let k = inst.get_data_bits() & 0x1FF;
        let io_val = self.read_io(k as usize);

        match k {
            2 => {
                let val = self.read_s16(REG_A) | io_val;
                self.write_s16(REG_A, val);
            }
            _ => {
                let n = self.read_s15(REG_A) | (io_val & 0x7FFF);
                self.write_s15(REG_A, n & 0x7FFF);
            }
        };
        2
    }

    ///
    /// ## RAND instruction
    ///
    ///  The RAND instruction performs a logical AND between register A and
    ///  I/O address at K. The value is stored in A.
    ///
    /// ### Parameters
    ///
    ///   - inst - `AgcInst` structure that contains the current
    ///     PC data to be used to find the K value for the instruction
    ///
    /// ### Notes
    ///
    /// If the source is the 16-bit Q register, then the full 16-bit value is
    /// logically ANDed with A.  Otherwise, the 15-bit source is logically ANDed
    /// with the overflow-corrected accumulator, and the result is sign-extended
    /// to 16 bits before storage in A.
    ///
    fn rand(&mut self, inst: &AgcInst) -> u16  {
        let k = inst.get_data_bits() & 0x1FF;
        let io_val = self.read_io(k as usize);

        match k {
            2 => {
                let val = self.read_s16(REG_A) & io_val;
                self.write_s16(REG_A, val);
            }
            _ => {
                let n = self.read_s15(REG_A) & (io_val & 0x7FFF);
                self.write_s15(REG_A, n & 0x7FFF);
            }
        };
        2
    }

    ///
    /// ## RXOR instruction
    ///
    ///  The RXOR instruction performs a logical XOR between register A and
    ///  I/O address at K. The value is stored in A.
    ///
    /// ### Parameters
    ///
    ///   - inst - `AgcInst` structure that contains the current
    ///     PC data to be used to find the K value for the instruction
    ///
    /// ### Notes
    ///
    /// If the source is the 16-bit Q register, then the full 16-bit value is
    /// logically XORed with A.  Otherwise, the 15-bit source is logically XORed
    /// with the overflow-corrected accumulator, and the result is sign-extended
    /// to 16 bits before storage in A.
    ///
    fn rxor(&mut self, inst: &AgcInst) -> u16  {
        let k = inst.get_data_bits() & 0x1FF;
        let io_val = self.read_io(k as usize);

        match k {
            2 => {
                let val = self.read_s16(REG_A) ^ io_val;
                self.write_s16(REG_A, val);
            }
            _ => {
                let n = self.read_s15(REG_A) ^ (io_val & 0x7FFF);
                self.write_s15(REG_A, n & 0x7FFF);
            }
        };
        2
    }

    ///
    /// ## WOR instruction
    ///
    ///  The WOR instruction performs a logical OR between register A and
    ///  I/O address at K. The value is stored in both A and in I/O address K.
    ///
    /// ### Parameters
    ///
    ///   - inst - `AgcInst` structure that contains the current
    ///     PC data to be used to find the K value for the instruction
    ///
    /// ### Notes
    ///
    /// If the destination is the 16-bit Q register, then the full 16-bit value is
    /// logically ORed with A and stored at both A and K.  Otherwise, the 15-bit
    /// destination is logically ORed with the overflow-corrected accumulator and
    /// stored to K, and the result is sign-extended to 16 bits before storage in A.
    ///
    fn wor(&mut self, inst: &AgcInst) -> u16  {
        let k: usize = (inst.get_data_bits() & 0x1FF) as usize;
        let io_val = self.read_io(k);

        match k {
            2 => {
                let n = self.read_s16(REG_A) | io_val;
                debug!("WOR: {:06o} | {:06o} => {:06o}", k, io_val, n);
                self.write_s16(REG_A, n);
                self.write_io(k, n);
            }
            _ => {
                let n = self.read_s15(REG_A) | (io_val & 0x7FFF);
                debug!("WOR: {:06o} | {:06o} => {:06o}", k, io_val, n);
                self.write_s15(REG_A, n);
                self.write_io(k, n & 0x7FFF);
            }
        };
        2
    }

    ///
    /// ## WAND instruction
    ///
    ///  The WAND instruction performs a logical AND between register A and
    ///  I/O address at K. The value is stored in both A and in I/O address K.
    ///
    /// ### Parameters
    ///
    ///   - inst - `AgcInst` structure that contains the current
    ///     PC data to be used to find the K value for the instruction
    ///
    /// ### Notes
    ///
    /// If the destination is the 16-bit Q register, then the full 16-bit value is
    /// logically ANDed with A and stored at both A and K.  Otherwise, the 15-bit
    /// destination is logically ANDed with the overflow-corrected accumulator and
    /// stored to K, and the result is sign-extended to 16 bits before storage in A.
    ///
    fn wand(&mut self, inst: &AgcInst) -> u16  {
        let k: usize = (inst.get_data_bits() & 0x1FF) as usize;
        let io_val = self.read_io(k);

        match k {
            2 => {
                let n = self.read_s16(REG_A) & io_val;
                self.write_s16(REG_A, n);
                self.write_io(k, n);
            }
            _ => {
                let n = self.read_s15(REG_A) & (io_val & 0x7FFF);
                self.write_s15(REG_A, n);
                self.write_io(k, n & 0x7FFF);
            }
        };
        2
    }

    ///
    /// ## READ instruction
    ///
    /// ### Parameters
    ///   - inst - `AgcInst` structure that contains the current
    ///     PC data to be used to find the K value for the instruction
    ///
    /// ### Notes
    ///   - If Reading from Q register (IO space mapped to Q register (2)), then
    ///     the 16-bit value is read. Otherwise, value to sign extended and stored
    ///     into A register
    ///
    fn read_instr(&mut self, inst: &AgcInst) -> u16  {
        let k = inst.get_data_bits() & 0x1FF;
        let io_val = match k {
            2 => self.read_io(k as usize),
            _ => sign_extend(self.read_io(k as usize)),
        };
        self.write_s16(REG_A, io_val);
        2
    }

    ///
    /// ## Write instruction
    ///
    /// ### Parameters
    ///   - inst - `AgcInst` structure that contains the current
    ///     PC data to be used to find the K value for the instruction
    ///
    /// ### Notes
    ///   - If the destination is the 16-bit Q register, then the full
    ///     16-bit value of A is stored into K.  Otherwise, the value is
    ///     overflow-corrected before storage.
    ///
    fn write_instr(&mut self, inst: &AgcInst) -> u16  {


        let k = inst.get_data_bits() & 0x1FF;
        let val = self.read_s16(REG_A);
        match k {
            2 => {
                self.write_io(k as usize, val);
            }
            _ => {
                self.write_io(k as usize, overflow_correction(val) & 0x7FFF);
            }
        }
        2
    }
}

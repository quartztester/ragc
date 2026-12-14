//! Register model: verbatim port of stock `reg.h`/`reg.cpp`
//! (Pultorak-Simulator-1.16). master/slave + load latch, bit-field and
//! bus-line transpose helpers.

/// Bus-line designation constants from stock `BUS.h`.
pub mod line {
    pub const D0: u32 = 17; // force bit to zero
    pub const SGM: u32 = 15; // sign bit in memory
    pub const SG: u32 = 16; // sign (S2; one's complement)
    pub const US: u32 = 15; // uncorrected sign (S1; overflow)
    pub const B14: u32 = 14;
    pub const B13: u32 = 13;
    pub const B12: u32 = 12;
    pub const B11: u32 = 11;
    pub const B10: u32 = 10;
    pub const B9: u32 = 9;
    pub const B8: u32 = 8;
    pub const B7: u32 = 7;
    pub const B6: u32 = 6;
    pub const B5: u32 = 5;
    pub const B4: u32 = 4;
    pub const B3: u32 = 3;
    pub const B2: u32 = 2;
    pub const B1: u32 = 1;
    pub const BX: u32 = 0; // ignore / don't care
}

/// Bus-line map: index 0 = register bit 16 (msb) .. index 15 = bit 1 (lsb).
pub type Conv = [u32; 16];

#[derive(Clone, Copy, Debug)]
pub struct Reg {
    size: u32,
    mask: u32,
    master: u32,
    slave: u32,
    load: bool,
}

pub fn build_mask(s: u32) -> u32 {
    let mut msk = 0u32;
    for _ in 0..s {
        msk = (msk << 1) | 1;
    }
    msk
}

impl Reg {
    pub fn new(size: u32) -> Reg {
        Reg { size, mask: build_mask(size), master: 0, slave: 0, load: false }
    }
    pub fn read(&self) -> u32 {
        self.mask & self.slave
    }
    pub fn write(&mut self, v: u32) {
        self.load = true;
        self.master = self.mask & v;
    }
    /// asynchronous clear
    pub fn clear(&mut self) {
        self.slave = 0;
    }
    pub fn clk(&mut self) {
        if self.load {
            self.slave = self.master;
        }
        self.load = false;
    }
    pub fn read_field(&self, msb: u32, lsb: u32) -> u32 {
        (self.slave >> (lsb - 1)) & build_mask((msb - lsb) + 1)
    }
    pub fn write_field(&mut self, msb: u32, lsb: u32, v: u32) {
        self.load = true;
        let fmask = build_mask((msb - lsb) + 1) << (lsb - 1);
        let v = (v << (lsb - 1)) & fmask;
        self.master = (self.master & (!fmask)) | v;
    }
    pub fn outmask(&self) -> u32 {
        self.mask
    }
    /// Port of `reg::writeShift`: write `in` into master, transposing bits
    /// per `ib`; BX bits keep the current master bit, D0 forces zero.
    pub fn write_shift(&mut self, inp: u32, ib: &Conv) {
        self.load = true;
        let mut out = self.master;
        for i in 0..16usize {
            if ib[i] == line::BX {
                continue;
            }
            let ob = 16 - i as u32;
            let obmask = 1u32 << (ob - 1);
            out &= !obmask;
            if ib[i] == line::D0 {
                continue;
            }
            let ibmask = 1u32 << (ib[i] - 1);
            let mut inbit = inp & ibmask;
            let shift = ib[i] as i32 - ob as i32;
            if shift < 0 {
                inbit <<= shift.abs();
            } else if shift > 0 {
                inbit >>= shift;
            }
            out |= inbit;
        }
        self.master = out;
    }
    /// Port of `reg::shiftData`.
    pub fn shift_data(&self, mut out: u32, inp: u32, ib: &Conv) -> u32 {
        for i in 0..16usize {
            if ib[i] == line::BX {
                continue;
            }
            let ob = 16 - i as u32;
            let obmask = 1u32 << (ob - 1);
            out &= !obmask;
            if ib[i] == line::D0 {
                continue;
            }
            let ibmask = 1u32 << (ib[i] - 1);
            let mut inbit = inp & ibmask;
            let shift = ib[i] as i32 - ob as i32;
            if shift < 0 {
                inbit <<= shift.abs();
            } else if shift > 0 {
                inbit >>= shift;
            }
            out |= inbit;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mask_field_and_transpose() {
        let mut r = Reg::new(12);
        r.write(0o7777); // masks to 12 bits
        r.clk();
        assert_eq!(r.read(), 0o7777);
        assert_eq!(r.read_field(12, 11), 0o3); // 2-bit field, bits numbered 16..1
        let mut s = Reg::new(4);
        // transpose bus bits 14..11 into register bits 4..1 (ADR conv_WBK)
        let conv: Conv = [
            line::BX, line::BX, line::BX, line::BX, line::BX, line::BX, line::BX, line::BX,
            line::BX, line::BX, line::BX, line::BX, line::B14, line::B13, line::B12, line::B11,
        ];
        s.write_shift(0o30000, &conv); // bus bits 14,13 set -> BNK = 0o14
        s.clk();
        assert_eq!(s.read(), 0o14);
    }
}

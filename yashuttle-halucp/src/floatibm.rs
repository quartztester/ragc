//! Minimal private port of floatIBM.c's storage accessors +
//! double<->IBM-HFP conversion — only the functions halucp.c calls
//! (EOUT/DOUT formatting, EIN/DIN decode, RUNTIME SVC). The rest of
//! floatIBM.c (add/sub/mul/div/cvtfx...) belongs to the cpu tier and is
//! deliberately not ported here. Byte-exact vs the stock C for every
//! fixture; ported line-by-line from stock.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FloatIbm {
    pub data8: [u8; 8],
}

const FRAC56_MASK: u64 = (1u64 << 56) - 1;
const FRAC56_TOP_HEX_MASK: u64 = 0xFu64 << 52;

impl FloatIbm {
    pub fn zero() -> Self {
        FloatIbm::default()
    }

    pub fn from32(x: u32) -> Self {
        let mut f = FloatIbm::zero();
        f.data8[0] = ((x >> 24) & 0xff) as u8;
        f.data8[1] = ((x >> 16) & 0xff) as u8;
        f.data8[2] = ((x >> 8) & 0xff) as u8;
        f.data8[3] = (x & 0xff) as u8;
        f
    }

    pub fn from64(x1: u32, x2: u32) -> Self {
        let mut f = FloatIbm { data8: [0; 8] };
        f.data8[0] = ((x1 >> 24) & 0xff) as u8;
        f.data8[1] = ((x1 >> 16) & 0xff) as u8;
        f.data8[2] = ((x1 >> 8) & 0xff) as u8;
        f.data8[3] = (x1 & 0xff) as u8;
        f.data8[4] = ((x2 >> 24) & 0xff) as u8;
        f.data8[5] = ((x2 >> 16) & 0xff) as u8;
        f.data8[6] = ((x2 >> 8) & 0xff) as u8;
        f.data8[7] = (x2 & 0xff) as u8;
        f
    }

    pub fn to32(&self) -> u32 {
        ((self.data8[0] as u32) << 24)
            | ((self.data8[1] as u32) << 16)
            | ((self.data8[2] as u32) << 8)
            | self.data8[3] as u32
    }

    pub fn to64x(&self) -> u32 {
        self.to32()
    }

    pub fn to64y(&self) -> u32 {
        ((self.data8[4] as u32) << 24)
            | ((self.data8[5] as u32) << 16)
            | ((self.data8[6] as u32) << 8)
            | self.data8[7] as u32
    }

    fn gsign(&self) -> i32 {
        if self.data8[0] & 0x80 != 0 {
            -1
        } else {
            1
        }
    }

    fn ssign(&mut self, x: i32) {
        if x <= 0 {
            self.data8[0] = (self.data8[0] & 0x7f) | 0x80;
        } else {
            self.data8[0] &= 0x7f;
        }
    }

    fn gexp(&self) -> i32 {
        (self.data8[0] & 0x7f) as i32 - 64
    }

    fn sexp(&mut self, x: i32) {
        self.data8[0] = (self.data8[0] & 0x80) | ((x + 64) as u8);
    }

    fn gfracbits(&self) -> u64 {
        ((self.data8[1] as u64) << 48)
            | ((self.data8[2] as u64) << 40)
            | ((self.data8[3] as u64) << 32)
            | ((self.data8[4] as u64) << 24)
            | ((self.data8[5] as u64) << 16)
            | ((self.data8[6] as u64) << 8)
            | self.data8[7] as u64
    }

    fn sfrac(&mut self, v: u64) {
        let v = v & FRAC56_MASK;
        self.data8[1] = ((v >> 48) & 0xff) as u8;
        self.data8[2] = ((v >> 40) & 0xff) as u8;
        self.data8[3] = ((v >> 32) & 0xff) as u8;
        self.data8[4] = ((v >> 24) & 0xff) as u8;
        self.data8[5] = ((v >> 16) & 0xff) as u8;
        self.data8[6] = ((v >> 8) & 0xff) as u8;
        self.data8[7] = (v & 0xff) as u8;
    }

    fn normalize(&mut self) {
        let mut frac = self.gfracbits();
        if frac == 0 {
            return;
        }
        while frac & FRAC56_TOP_HEX_MASK == 0 {
            frac <<= 4;
            let e = self.gexp();
            self.sexp(e - 1);
        }
        self.sfrac(frac);
    }

    /// floatIBM.c's fibm_from_float (bit-for-bit, C-integer-division
    /// semantics preserved: Rust's `/` and `%` truncate toward zero,
    /// same as C99).
    pub fn from_float(x: f64) -> Self {
        if x == 0.0 {
            return FloatIbm::zero();
        }
        let bits = x.to_bits();
        let sign = if (bits >> 63) & 1 == 1 { -1 } else { 1 };
        let exponent = ((bits >> 52) & 0x7FF) as i32 - 0x3FF;
        let mantissa_bits = (bits & 0x000F_FFFF_FFFF_FFFF) | (1u64 << 52);

        let exp2 = exponent;
        let mut frac_bits = mantissa_bits;
        let mut exp = exp2 + 4;

        let addl_bits = if exp % 4 != 0 {
            if exp < 0 {
                -(exp % 4)
            } else {
                4 - (exp % 4)
            }
        } else {
            0
        };
        exp += addl_bits;
        frac_bits >>= addl_bits;

        let mut f = FloatIbm::zero();
        f.ssign(sign);
        f.sexp(exp / 4);
        f.sfrac(frac_bits);
        f.normalize();
        f
    }

    fn gfrac(&self) -> f64 {
        let frac = self.gfracbits();
        let high = ((frac >> 32) as f64) * 16f64.powi(-6);
        let low = ((frac & 0xFFFF_FFFF) as f64) * 16f64.powi(-14);
        high + low
    }

    pub fn to_float(&self) -> f64 {
        (self.gsign() as f64) * self.gfrac() * 16f64.powi(self.gexp())
    }
}

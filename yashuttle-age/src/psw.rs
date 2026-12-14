//! The PSW field ops the codec needs, ported from `regmem.c`'s
//! descriptor-packed fields.
//! PSW1 = "ppppppppppppppppccrvf_usbbbbdddd",
//! PSW2 = "mmmmmmmmeeeercwpiiiiiiiiiiiiiiii"
//! (`regmem.c:93,109`), leftmost char = MSB, so field char index i at word
//! width 32 reads `32 - lastpos - len` — halucp-notes quirk 1, verified here
//! against regmem.c's getters.

/// `psw_get_reg_set` = PSW2 'r' = bit 19 (32 - 12 - 1).
pub fn reg_set(psw2: u32) -> usize {
    ((psw2 >> 19) & 1) as usize
}

/// `psw_get_cc` = PSW1 'c' at bit 14, 2 bits.
pub fn cc(psw1: u32) -> u32 {
    (psw1 >> 14) & 3
}

/// `psw_get_nia`: raw 16-bit IC field (PSW1 bits 0-15), expanded with BSR
/// (PSW1 'b', bits 24-27) when the high bit is set (regmem.c:148-154).
pub fn nia(psw1: u32) -> u32 {
    let nia16 = psw1 >> 16;
    if nia16 & 0x8000 != 0 {
        let bsr = (psw1 >> 4) & 0xF;
        (bsr << 15) | (nia16 & 0x7FFF)
    } else {
        nia16
    }
}

/// `psw_set_nia` (regmem.c:156-166): writes 'p' and, for v >= 0x8000, the
/// BSR sector as well.
pub fn set_nia(psw1: &mut u32, v: u32) {
    let nia16: u32;
    if v >= 0x8000 {
        let sector = (v >> 15) & 0xF;
        *psw1 = (*psw1 & !0xF0) | (sector << 4); // set_field1 'b'
        nia16 = (v & 0x7FFF) | 0x8000;
    } else {
        nia16 = v & 0x7FFF;
    }
    *psw1 = (*psw1 & 0x0000_FFFF) | (nia16 << 16); // set_field1 'p'
}

/// `psw_set_wait_state` (regmem.c:223): PSW2 'w' = bit 17. Stock clears the
/// raw bit for "not waiting".
pub fn set_wait_state(psw2: &mut u32, v: bool) {
    if v {
        *psw2 |= 1 << 17;
    } else {
        *psw2 &= !(1 << 17);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_positions_match_regmem_desc() {
        // 'r' is char 12 of the 32-char PSW2 desc -> bit 19.
        assert_eq!(reg_set(1 << 19), 1);
        assert_eq!(reg_set(1 << 18), 0);
        // 'w' is char 14 -> bit 17 (halucp NOTES quirk 1).
        let mut p2 = 0u32;
        set_wait_state(&mut p2, true);
        assert_eq!(p2, 1 << 17);
        set_wait_state(&mut p2, false);
        assert_eq!(p2, 0);
    }

    #[test]
    fn nia_expand_contract() {
        let mut p1 = 0u32;
        set_nia(&mut p1, 0x12345);
        // sector 2 -> bsr, 'p' = 0xA345
        assert_eq!(p1 >> 16, 0xA345);
        assert_eq!((p1 >> 4) & 0xF, 2);
        assert_eq!(nia(p1), 0x12345);
        set_nia(&mut p1, 0x30);
        assert_eq!(nia(p1 | 0), 0x30); // p=0x0030, no expansion
    }
}

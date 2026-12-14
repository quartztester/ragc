//! `ageharness_snapshot_regs` / `ageharness_diff_regs` /
//! `ageharness_set_entry_point` (ageharness.c:1224-1286, 1224-1227).
//! Field order matches gpc/ageharness.coffee's snapshotRegs insertion order
//! (R00..R07, FP0..FP7, NIA, CC, PSW1, PSW2) — diffRegs iterates in order.

use crate::machine::Machine;
use crate::psw;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegSnapshot {
    /// R0-R7 (or R8-R15, per the PSW reg-set bit)
    pub r: [u32; 8],
    pub fp: [u32; 8],
    pub nia: u32,
    pub cc: u32,
    pub psw1: u32,
    pub psw2: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegChange {
    /// "R00".."R07", "FP0".."FP7", "NIA", "CC", "PSW1", "PSW2"
    pub name: String,
    pub old_val: u32,
    pub new_val: u32,
}

pub const REG_SNAPSHOT_MAX_CHANGES: usize = 20;

pub fn snapshot_regs(m: &Machine) -> RegSnapshot {
    let gr = psw::reg_set(m.psw2);
    RegSnapshot {
        r: m.reg_files[gr],
        fp: m.reg_files[2],
        nia: psw::nia(m.psw1),
        cc: psw::cc(m.psw1),
        psw1: m.psw1,
        psw2: m.psw2,
    }
}

/// stock returns the count written into a `RegChange[20]`; all 20 fields
/// can change, so 20 is the exact upper bound.
pub fn diff_regs(before: &RegSnapshot, after: &RegSnapshot) -> Vec<RegChange> {
    let mut out = Vec::new();
    for i in 0..8 {
        if before.r[i] != after.r[i] {
            out.push(RegChange {
                name: format!("R0{i}"),
                old_val: before.r[i],
                new_val: after.r[i],
            });
        }
    }
    for i in 0..8 {
        if before.fp[i] != after.fp[i] {
            out.push(RegChange {
                name: format!("FP{i}"),
                old_val: before.fp[i],
                new_val: after.fp[i],
            });
        }
    }
    for (name, o, n) in [
        ("NIA", before.nia, after.nia),
        ("CC", before.cc, after.cc),
        ("PSW1", before.psw1, after.psw1),
        ("PSW2", before.psw2, after.psw2),
    ] {
        if o != n {
            out.push(RegChange {
                name: name.to_string(),
                old_val: o,
                new_val: n,
            });
        }
    }
    out
}

/// `ageharness_set_entry_point`: NIA to addr, wait state cleared.
pub fn set_entry_point(m: &mut Machine, addr: u32) {
    psw::set_nia(&mut m.psw1, addr);
    psw::set_wait_state(&mut m.psw2, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_order_is_insertion_order() {
        let a = RegSnapshot {
            r: [0; 8],
            fp: [0; 8],
            nia: 0,
            cc: 0,
            psw1: 0,
            psw2: 0,
        };
        let mut b = a;
        b.r[3] = 1;
        b.fp[0] = 2;
        b.psw1 = 3;
        let d = diff_regs(&a, &b);
        let names: Vec<&str> = d.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["R03", "FP0", "PSW1"]);
        assert_eq!(d.len(), 3);
    }

    #[test]
    fn snapshot_follows_regset() {
        let mut m = Machine::default();
        m.reg_files[0] = [1; 8];
        m.reg_files[1] = [2; 8];
        m.psw2 = 1 << 19; // reg set 1
        assert_eq!(snapshot_regs(&m).r, [2; 8]);
        m.psw2 = 0;
        assert_eq!(snapshot_regs(&m).r, [1; 8]);
    }

    #[test]
    fn entry_point_sets_nia_and_clears_wait() {
        let mut m = Machine::default();
        m.psw2 = 1 << 17; // waiting
        set_entry_point(&mut m, 0x12345);
        assert_eq!(psw::nia(m.psw1), 0x12345);
        assert_eq!(m.psw2, 0);
    }
}

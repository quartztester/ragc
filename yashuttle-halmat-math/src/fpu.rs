//! Persistent AP-101S floating-register-file state (port of hal_fpu.h/.c):
//! the "odd companion" halfwords of the F0:F1/F2:F3/F4:F5/F6:F7 extended
//! register pairs that the RUNASM routines share out of one physical CPU
//! register file. Odd registers leak across RTL calls unless a routine
//! explicitly resets them — see the stock hal_fpu.h header comment.
#![allow(dead_code)]

/// hal_fpu_state_t
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FpuState {
    pub f1: u32,
    pub f3: u32,
    pub f5: u32,
    pub f7: u32,
}

impl FpuState {
    /// hal_fpu_init: zero = a fresh process's register reset (every odd
    /// register's first appearance in a program is 0 until an extended
    /// instruction first writes it — confirmed via a real yaGPC2 trace).
    pub fn init() -> FpuState {
        FpuState { f1: 0, f3: 0, f5: 0, f7: 0 }
    }
}

//! OBC CPU emulator core — port of stock `yaOBC/yaOBC.c` (VirtualAGC,
//! pinned tree).  Deterministic tier: memory image, HOP register,
//! ACC/PQ, `RunOneMachineCycle` (all 16 opcodes incl. breakpoint /
//! watchpoint machinery), PRO/CLD channel tables + MEM/SOCK HAL
//! drivers, binary-snapshot and `.io` file formats.
//!
//! Stock-line references cite `yaOBC.c` at the pinned HEAD.
//! Document-skipped tiers (see NOTES.md): debugger REPL thread,
//! symbol/listing loader, timing loop (wall clock), enetHostTest.

use crate::halsock::{self, HalSockEvent, MAX_HALSOCK_EVENTS};

pub const BITS13: u32 = 0o17777;
pub const BITS26: u32 = 0o377_777_777;
pub const BIT13: u32 = 0o10000;
pub const BIT26: u32 = 0o2000_0000;
pub const BREAK13: u32 = 0x8000;
pub const BREAK26: u32 = 0x8000_0000;

pub const MAX_MODULES: usize = 8;
pub const MAX_SECTORS: usize = 16;
pub const MAX_SYLLABLES: usize = 3;
pub const MAX_WORDS: usize = 256;
pub const RESIDUAL_SECTOR: usize = 0o17;
pub const ILLEGAL_VALUE: u16 = 0xFFFF;
pub const MAX_YX: usize = 0o100;
pub const SECONDS_PER_CYCLE: f64 = 0.000140;

pub type BinaryImage = [[[[u16; MAX_WORDS]; MAX_SYLLABLES]; MAX_SECTORS]; MAX_MODULES];

/// C `Address_t` (yaASM.h).  Fields are int16_t there; i32 here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Address {
    pub module: i32,
    pub page: i32,
    pub syllable: i32,
    pub word: i32,
    pub half_word_mode: i32,
}

impl Address {
    pub fn zero() -> Self {
        Address { module: 0, page: 0, syllable: 0, word: 0, half_word_mode: 0 }
    }
}

/// yaOBC.c:1231 BuildAddressFromObcHopRegister
pub fn build_address_from_obc_hop_register(raw: u32) -> Address {
    Address {
        module: 0,
        word: (raw & 0o777) as i32,
        page: ((raw >> 9) & 0o17) as i32,
        syllable: ((raw >> 14) & 0o3) as i32,
        half_word_mode: ((raw >> 17) & 0o1) as i32,
    }
}

/// yaOBC.c:1242 BuildObcHopRegisterFromAddress
pub fn build_obc_hop_register_from_address(a: &Address) -> u32 {
    let mut raw: u32 = 0;
    raw |= (a.word as u32) & 0o777;
    raw |= ((a.page as u32) & 0o17) << 9;
    raw |= ((a.syllable as u32) & 0o3) << 14;
    raw |= ((a.half_word_mode as u32) & 0o1) << 17;
    raw
}

/// yaOBC.c:1093 PrintAddress
pub fn print_address(a: &Address) -> String {
    format!("{:o}-{:02o}-{:o}-{:03o}", a.module as u32, a.page as u32, a.syllable as u32, a.word as u32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ProDirection {
    Illegal = 0,
    Tbd = 1,
    Output = 2,
    Input = 3,
    TrsPulses = 4,
    ReentAtm = 5,
}

#[derive(Debug, Clone, Copy)]
pub struct ProCategory {
    pub direction: ProDirection,
    pub peripheral: i32,
    pub value: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct CldCategory {
    pub peripheral: i32,
    pub value: i32,
}

macro_rules! pro {
    ($d:expr, $p:expr) => {
        ProCategory { direction: $d, peripheral: $p, value: 0 }
    };
}

/// yaOBC.c:291 ProCategories[64] — verbatim.
pub const PRO_CATEGORIES: [ProCategory; 64] = [
    pro!(ProDirection::Input, 4),   // 00 DCS_RR
    pro!(ProDirection::Output, 4),  // 01 DCS_RR
    pro!(ProDirection::Output, 5),  // 02 FDI
    pro!(ProDirection::Output, 5),  // 03 FDI
    pro!(ProDirection::Output, 5),  // 04 FDI
    pro!(ProDirection::Output, 10), // 05 PCDP
    pro!(ProDirection::Illegal, 0), // 06
    pro!(ProDirection::Output, 5),  // 07 FDI
    pro!(ProDirection::Output, 8),  // 10 IS
    pro!(ProDirection::Output, 9),  // 11 IVI
    pro!(ProDirection::Output, 9),  // 12 IVI
    pro!(ProDirection::Output, 9),  // 13 IVI
    pro!(ProDirection::Output, 15), // 14 TRS_ATM
    pro!(ProDirection::ReentAtm, 1),// 15 TBD
    pro!(ProDirection::Illegal, 0), // 16
    pro!(ProDirection::Output, 5),  // 17 FDI
    pro!(ProDirection::TrsPulses, 11), // 20 TRS
    pro!(ProDirection::Output, 11), // 21 TRS
    pro!(ProDirection::Output, 3),  // 22 AGE
    pro!(ProDirection::Output, 3),  // 23 AGE
    pro!(ProDirection::Illegal, 0), // 24
    pro!(ProDirection::Output, 15), // 25 TRS_ATM
    pro!(ProDirection::Illegal, 0), // 26
    pro!(ProDirection::Output, 5),  // 27 FDI
    pro!(ProDirection::Output, 9),  // 30 MDIU
    pro!(ProDirection::Output, 9),  // 31 MDIU
    pro!(ProDirection::Output, 9),  // 32 MDIU
    pro!(ProDirection::Output, 9),  // 33 MDIU
    pro!(ProDirection::Output, 10), // 34 PCDP
    pro!(ProDirection::Output, 9),  // 35 IVI
    pro!(ProDirection::Input, 7),   // 36 IMU
    pro!(ProDirection::Illegal, 0), // 37
    pro!(ProDirection::Output, 9),  // 40 MDIU
    pro!(ProDirection::Output, 9),  // 41 MDIU
    pro!(ProDirection::Illegal, 0), // 42
    pro!(ProDirection::Input, 9),   // 43 MDIU
    pro!(ProDirection::Output, 4),  // 44 ATM
    pro!(ProDirection::Input, 7),   // 45 IMU
    pro!(ProDirection::Input, 7),   // 46 IMU
    pro!(ProDirection::Illegal, 0), // 47
    pro!(ProDirection::Output, 9),  // 50 MDIU
    pro!(ProDirection::Output, 9),  // 51 MDIU
    pro!(ProDirection::Output, 9),  // 52 MDIU
    pro!(ProDirection::Illegal, 0), // 53
    pro!(ProDirection::Illegal, 0), // 54
    pro!(ProDirection::Tbd, 1),     // 55 TBD
    pro!(ProDirection::Input, 7),   // 56 IMU
    pro!(ProDirection::Illegal, 0), // 57
    pro!(ProDirection::Output, 9),  // 60 MDIU
    pro!(ProDirection::Tbd, 1),     // 61 TBD
    pro!(ProDirection::Input, 10),  // 62 PCDP
    pro!(ProDirection::Output, 12), // 63 RR
    pro!(ProDirection::Tbd, 1),     // 64 TBD
    pro!(ProDirection::Output, 11), // 65 TRS
    pro!(ProDirection::Illegal, 0), // 66
    pro!(ProDirection::Illegal, 0), // 67
    pro!(ProDirection::Illegal, 0), // 70
    pro!(ProDirection::Illegal, 0), // 71
    pro!(ProDirection::Illegal, 0), // 72
    pro!(ProDirection::Illegal, 0), // 73
    pro!(ProDirection::Illegal, 0), // 74
    pro!(ProDirection::Illegal, 0), // 75
    pro!(ProDirection::Illegal, 0), // 76
    pro!(ProDirection::Illegal, 0), // 77
];

macro_rules! cld {
    ($p:expr) => {
        CldCategory { peripheral: $p, value: 0 }
    };
}

/// yaOBC.c:365 CldCategories[64] — verbatim.
pub const CLD_CATEGORIES: [CldCategory; 64] = [
    cld!(12), // 00 RR
    cld!(9),  // 01 MDIU
    cld!(9),  // 02 MDIU
    cld!(9),  // 03 MDIU
    cld!(9),  // 04 MDIU
    cld!(11), // 05 TRS
    cld!(0),  // 06 ILLEGAL
    cld!(0),  // 07 ILLEGAL
    cld!(10), // 10 PCDP
    cld!(10), // 11 PCDP
    cld!(8),  // 12 IS
    cld!(10), // 13 PCDP
    cld!(4),  // 14 ATM
    cld!(4),  // 15 ATM
    cld!(10), // 16 PCDP
    cld!(10), // 17 PCDP
    cld!(0),  // 20 ILLEGAL
    cld!(10), // 21 PCDP
    cld!(9),  // 22 IVI
    cld!(0),  // 23 ILLEGAL
    cld!(1),  // 24 TBD
    cld!(9),  // 25 IVI
    cld!(9),  // 26 IVI
    cld!(3),  // 27 AGE
    cld!(1),  // 30 TBD
    cld!(9),  // 31 IVI
    cld!(3),  // 32 AGE
    cld!(4),  // 33 ATM
    cld!(4),  // 34 ATM
    cld!(4),  // 35 ATM
    cld!(1),  // 36 TBD
    cld!(0),  // 37 ILLEGAL
    cld!(0),  // 40 ILLEGAL
    cld!(4),  // 41 ATM
    cld!(1),  // 42 TBD
    cld!(4),  // 43 ATM
    cld!(4),  // 44 ATM
    cld!(0),  // 45 ILLEGAL
    cld!(0),  // 46 ILLEGAL
    cld!(0),  // 47 ILLEGAL
    cld!(0),  // 50 ILLEGAL
    cld!(0),  // 51 ILLEGAL
    cld!(0),  // 52 ILLEGAL
    cld!(0),  // 53 ILLEGAL
    cld!(0),  // 54 ILLEGAL
    cld!(0),  // 55 ILLEGAL
    cld!(0),  // 56 ILLEGAL
    cld!(0),  // 57 ILLEGAL
    cld!(0),  // 60 ILLEGAL
    cld!(0),  // 61 ILLEGAL
    cld!(0),  // 62 ILLEGAL
    cld!(0),  // 63 ILLEGAL
    cld!(0),  // 64 ILLEGAL
    cld!(0),  // 65 ILLEGAL
    cld!(0),  // 66 ILLEGAL
    cld!(0),  // 67 ILLEGAL
    cld!(0),  // 70 ILLEGAL
    cld!(0),  // 71 ILLEGAL
    cld!(0),  // 72 ILLEGAL
    cld!(0),  // 73 ILLEGAL
    cld!(0),  // 74 ILLEGAL
    cld!(0),  // 75 ILLEGAL
    cld!(0),  // 76 ILLEGAL
    cld!(0),  // 77 ILLEGAL
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watchmode {
    Any = 0,
    Write = 1,
    Change = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoDriver {
    Mem,
    Sock,
}

/// yaOBC.c:1426 RunOneMachineCycle — full translation.
pub struct Obc {
    pub binary: Box<BinaryImage>,
    pub hop: Address,
    pub accumulator: u32,
    pub pq_register: u32,
    pub run: i32,
    pub verbosity: i32,
    pub ignore_breakpoint: bool,
    pub watchmode: Watchmode,
    pub emulator_end_of_sector: bool,
    pub emulator_pause: bool,
    pub emulator_timeout: bool,
    pub emulator_unimplemented_yx: bool,
    pub emulator_breakpoint: bool,
    pub emulator_watchpoint: bool,
    pub total_cycles: u64,
    pub current_cycles: i64,
    pub speedup: f64,
    pub cycles_per_tick: f64,
    /// sysconf(_SC_CLK_TCK) on the reference box (100).  Wall-clock
    /// bookkeeping (CurrentStartTicks etc.) lives in the skipped timing
    /// tier; only the pure arithmetic of SetCyclesPerTick is ported.
    pub clk_tck: f64,
    pub pro: [ProCategory; MAX_YX],
    pub cld: [CldCategory; MAX_YX],
    pub io_driver: IoDriver,
    /// Captured HalSockBroadcastString payloads (no NUL) plus core
    /// printf lines, in order.
    pub log: Vec<String>,
    pub events: Vec<HalSockEvent>,
    pub event_order: u64,
}

impl Default for Obc {
    fn default() -> Self {
        Self::new()
    }
}

impl Obc {
    pub fn new() -> Self {
        Obc {
            binary: Box::new([[[[ILLEGAL_VALUE; MAX_WORDS]; MAX_SYLLABLES]; MAX_SECTORS]; MAX_MODULES]),
            hop: Address::zero(),
            accumulator: 0,
            pq_register: 0,
            run: 0,
            verbosity: 0,
            ignore_breakpoint: false,
            watchmode: Watchmode::Change,
            emulator_end_of_sector: false,
            emulator_pause: false,
            emulator_timeout: false,
            emulator_unimplemented_yx: false,
            emulator_breakpoint: false,
            emulator_watchpoint: false,
            total_cycles: 0,
            current_cycles: 0,
            speedup: 0.0,
            cycles_per_tick: 0.0,
            clk_tck: 100.0,
            pro: PRO_CATEGORIES,
            cld: CLD_CATEGORIES,
            io_driver: IoDriver::Sock, // yaOBC.c:449-455 main() default
            log: Vec::new(),
            events: Vec::new(),
            event_order: 0,
        }
    }

    /// HalSockBroadcastString: the probe captures it as `B <string>`
    /// (obc_probe.c), so the wire string lands in the log with its
    /// display tag.
    fn broadcast(&mut self, s: &str) {
        self.log.push(format!("B {}", s));
    }

    // ---- MEM HAL drivers (yaOBC.c:1313-1346) ----

    pub fn pro_output_mem(&mut self, yx: usize, value: i32) -> bool {
        if yx >= MAX_YX {
            return true;
        }
        self.pro[yx].value = (value as u32 & BITS26) as i32;
        false
    }

    pub fn pro_input_mem(&self, yx: usize) -> Option<i32> {
        if yx >= MAX_YX {
            return None;
        }
        Some((self.pro[yx].value as u32 & BITS26) as i32)
    }

    pub fn cld_output_mem(&mut self, yx: usize, value: i32) -> bool {
        if yx >= MAX_YX {
            return true;
        }
        self.cld[yx].value = (value != 0) as i32;
        false
    }

    pub fn cld_input_mem(&self, yx: usize) -> Option<i32> {
        if yx >= MAX_YX {
            return None;
        }
        Some((self.cld[yx].value != 0) as i32)
    }

    // ---- SOCK HAL drivers (yaOBC.c:2558-2595) ----

    pub fn pro_output_sock(&mut self, yx: usize, value: i32) -> bool {
        if self.pro_output_mem(yx, value) {
            return true;
        }
        // Stock sprintf passes the raw Value (callers pre-mask to BITS26).
        let s = format!("P{:02o} {:09o} {}", yx as u32, value as u32, self.total_cycles);
        self.broadcast(&s);
        false
    }

    pub fn cld_output_sock(&mut self, yx: usize, value: i32) -> bool {
        if self.cld_output_mem(yx, value) {
            return true;
        }
        let bit = if value != 0 { '1' } else { '0' };
        let s = format!("D{:02o}{} {}", yx as u32, bit, self.total_cycles);
        self.broadcast(&s);
        false
    }

    fn pro_output(&mut self, yx: usize, value: i32) -> bool {
        match self.io_driver {
            IoDriver::Mem => self.pro_output_mem(yx, value),
            IoDriver::Sock => self.pro_output_sock(yx, value),
        }
    }

    fn pro_input(&self, yx: usize) -> (Option<i32>, bool) {
        // SOCK PRO input is the MEM input verbatim (yaOBC.c:2572).
        match self.pro_input_mem(yx) {
            Some(v) => (Some(v), false),
            None => (None, true),
        }
    }

    fn cld_output(&mut self, yx: usize, value: i32) -> bool {
        match self.io_driver {
            IoDriver::Mem => self.cld_output_mem(yx, value),
            IoDriver::Sock => self.cld_output_sock(yx, value),
        }
    }

    fn cld_input(&self, yx: usize) -> (Option<i32>, bool) {
        match self.cld_input_mem(yx) {
            Some(v) => (Some(v), false),
            None => (None, true),
        }
    }

    // ---- SetCyclesPerTick (yaOBC.c:1106; wall-clock stamps skipped) ----

    pub fn set_cycles_per_tick(&mut self, new_speedup: f64) {
        if new_speedup != self.speedup {
            self.speedup = new_speedup;
            self.cycles_per_tick = new_speedup / self.clk_tck / SECONDS_PER_CYCLE;
        }
    }

    // ---- snapshot file format (yaOBC.c:771/817) ----

    pub fn read_binary_file(&mut self, bytes: &[u8]) -> bool {
        // 0 on success, true (1) on failure — C return inverted to bool.
        const IMGSZ: usize = MAX_MODULES * MAX_SECTORS * MAX_SYLLABLES * MAX_WORDS * 2;
        if bytes.len() < IMGSZ + 12 {
            return true;
        }
        for m in 0..MAX_MODULES {
            for p in 0..MAX_SECTORS {
                for s in 0..MAX_SYLLABLES {
                    for w in 0..MAX_WORDS {
                        let o = ((m * MAX_SECTORS + p) * MAX_SYLLABLES + s) * MAX_WORDS + w;
                        self.binary[m][p][s][w] =
                            u16::from_le_bytes([bytes[o * 2], bytes[o * 2 + 1]]);
                    }
                }
            }
        }
        let o = IMGSZ;
        let raw_hop = u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        self.accumulator = u32::from_le_bytes(bytes[o + 4..o + 8].try_into().unwrap());
        self.pq_register = u32::from_le_bytes(bytes[o + 8..o + 12].try_into().unwrap());
        self.hop = build_address_from_obc_hop_register(raw_hop);
        false
    }

    pub fn write_binary_file(&self) -> Vec<u8> {
        const IMGSZ: usize = MAX_MODULES * MAX_SECTORS * MAX_SYLLABLES * MAX_WORDS * 2;
        let mut out = Vec::with_capacity(IMGSZ + 12);
        for m in 0..MAX_MODULES {
            for p in 0..MAX_SECTORS {
                for s in 0..MAX_SYLLABLES {
                    for w in 0..MAX_WORDS {
                        out.extend_from_slice(&self.binary[m][p][s][w].to_le_bytes());
                    }
                }
            }
        }
        out.extend_from_slice(&build_obc_hop_register_from_address(&self.hop).to_le_bytes());
        out.extend_from_slice(&self.accumulator.to_le_bytes());
        out.extend_from_slice(&self.pq_register.to_le_bytes());
        out
    }

    // ---- .io file format (yaOBC.c:1355/1393) ----

    /// Returns 0 on success, 2 on format error (caller handles 1 = missing).
    pub fn read_io_file(&mut self, text: &[u8]) -> i32 {
        let mut fscanf = halsock::CScanf::new(text);
        for i in 0..MAX_YX {
            match fscanf.pro_io_line() {
                Some((k, j)) if k as usize == i => self.pro[i].value = (j as u32 & BITS26) as i32,
                _ => return 2,
            }
        }
        for i in 0..MAX_YX {
            match fscanf.cld_io_line() {
                Some((k, j)) if k as usize == i => self.cld[i].value = (j as u32 & BITS26) as i32,
                _ => return 2,
            }
        }
        0
    }

    pub fn write_io_file(&self) -> String {
        let mut s = String::new();
        for i in 0..MAX_YX {
            s += &format!("PRO {:02o} {:09o}\n", i as u32, (self.pro[i].value as u32) & BITS26);
        }
        for i in 0..MAX_YX {
            s += &format!("CLD {:02o} {}\n", i as u32, (self.cld[i].value != 0) as u32);
        }
        s
    }

    // ---- enet-host protocol state (yaOBC.c:2436-2472 inbound,
    //      518-536 drain; transport rides enet-rs, see NOTES) ----

    /// Feed one received packet string.  Returns true if an event was
    /// queued.  Mirrors the HalSockThreadFunction RECEIVE branch.
    pub fn handle_inbound(&mut self, data: &str) -> bool {
        if let Some(f) = halsock::parse_r_speedup(data) {
            self.set_cycles_per_tick(f);
            return false;
        }
        let ev = if let Some((yx, b, c)) = halsock::parse_inbound_d(data) {
            HalSockEvent { kind: 1, yx, data: b, count: c, order: 0 }
        } else if let Some((yx, d, c)) = halsock::parse_inbound_p(data) {
            HalSockEvent { kind: 0, yx, data: d, count: c, order: 0 }
        } else {
            return false;
        };
        // yaOBC.c:2454-2471 (Order++ / qsort by stock HalSockEventCmp)
        let mut ev = ev;
        ev.order = self.event_order;
        self.event_order += 1;
        if self.events.len() < MAX_HALSOCK_EVENTS {
            self.events.push(ev);
            self.events.sort_by(|a, b| {
                // Stock HalSockEventCmp (yaOBC.c:210-221): int-truncated
                // subtraction of (Count, then Order).
                let i = (a.count.wrapping_sub(b.count)) as u32 as i32;
                let v = if i == 0 {
                    (a.order.wrapping_sub(b.order)) as u32 as i32
                } else {
                    i
                };
                v.cmp(&0)
            });
        } else if self.verbosity > 0 {
            self.log.push(format!("Event queue full, dropping \"{}\".", data));
        }
        true
    }

    /// Fire every queued event whose cycle-count has arrived
    /// (yaOBC.c:518-536 main-loop drain).
    pub fn drain_events(&mut self) {
        let mut i = 0;
        while i < self.events.len() && self.events[i].count <= self.total_cycles {
            if self.events[i].kind == 0 {
                self.pro[self.events[i].yx].value = self.events[i].data as i32;
            } else {
                self.cld[self.events[i].yx].value =
                    if self.events[i].data != 0 { BITS26 as i32 } else { 0 };
            }
            i += 1;
        }
        if i < self.events.len() {
            self.events.drain(0..i);
        } else {
            self.events.clear();
        }
    }

    // ---- the emulator ----

    fn word_at(&self, sector: usize, syll: usize, idx: usize) -> u16 {
        self.binary[0][sector][syll][idx]
    }

    /// DATA_ANY_BREAK / PQ / ACC / CLD / PRO watch checks (macros at
    /// yaOBC.c:1428-1471).  d0/d1 are the pre-execution data words.
    fn data_any_break(&self, d0: u16, d1: Option<u16>) -> bool {
        if self.ignore_breakpoint || self.watchmode != Watchmode::Any {
            return false;
        }
        if (d0 != ILLEGAL_VALUE && (d0 as u32 & BREAK13) != 0)
            || (d1.is_some()
                && d1.unwrap() != ILLEGAL_VALUE
                && (d1.unwrap() as u32 & BREAK13) != 0)
        {
            return true;
        }
        false
    }

    fn pq_any_break(&self) -> bool {
        !self.ignore_breakpoint && self.watchmode == Watchmode::Any && (self.pq_register & BREAK26) != 0
    }
    fn pq_write_break(&self) -> bool {
        !self.ignore_breakpoint && (self.pq_register & BREAK26) != 0
    }
    fn acc_write_break(&self) -> bool {
        !self.ignore_breakpoint && (self.accumulator & BREAK26) != 0
    }
    fn acc_any_break(&self) -> bool {
        !self.ignore_breakpoint && self.watchmode == Watchmode::Any && (self.accumulator & BREAK26) != 0
    }

    /// yaOBC.c:1426 RunOneMachineCycle.
    pub fn run_one_machine_cycle(&mut self) {
        let hwm = self.hop.half_word_mode;
        let value = self.word_at(
            if (self.hop.word & 0o400) != 0 { RESIDUAL_SECTOR } else { self.hop.page as usize },
            self.hop.syllable as usize,
            (self.hop.word & 0o377) as usize,
        );

        // Fetch
        if value == ILLEGAL_VALUE {
            self.log.push(format!(
                "Trying to execute from ininitialized memory at {}\n",
                print_address(&self.hop)
            ));
            self.emulator_pause = true;
            return;
        }
        let instruction = ((value >> 9) & 0o17) as usize;
        if !self.ignore_breakpoint && (value as u32 & BREAK13) != 0 {
            self.emulator_breakpoint = true;
            return;
        }
        let value = (value & 0o777) as i32;

        // Operand data words (dMem0/dMem1)
        let (d0_sector, d0_syll, d1_syll, idx) = if hwm != 0 {
            (
                if (value & 0o400) != 0 { RESIDUAL_SECTOR } else { self.hop.page as usize },
                2usize,
                None,
                (value & 0o377) as usize,
            )
        } else {
            (
                if (value & 0o400) != 0 { RESIDUAL_SECTOR } else { self.hop.page as usize },
                0usize,
                Some(1usize),
                (value & 0o377) as usize,
            )
        };
        let d0 = self.word_at(d0_sector, d0_syll, idx);
        let d1 = d1_syll.map(|s| self.word_at(d0_sector, s, idx));
        let data: i32 = if hwm != 0 {
            let mut d = (d0 as u32 & BITS13) as i32;
            if d0 as u32 & BIT13 != 0 {
                d |= !(BITS13 as i32); // sign extend
            }
            d
        } else {
            let d1v = d1.unwrap();
            let mut d = ((d0 as u32 & BITS13) | ((d1v as u32 & BITS13) << 13)) as i32;
            if d as u32 & BIT26 != 0 {
                d |= !(BITS26 as i32);
            }
            d
        };

        let mut was_jump = false;
        let mut jump_hop = self.hop;

        match instruction {
            0o00 => {
                // HOP
                if self.data_any_break(d0, d1) {
                    self.emulator_watchpoint = true;
                    return;
                }
                was_jump = true;
                jump_hop = build_address_from_obc_hop_register(data as u32);
            }
            0o01 => {
                // DIV
                if self.data_any_break(d0, d1) || self.acc_any_break() || self.pq_write_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                let dividend = (self.accumulator & BITS26) as i32;
                let divisor = data;
                let quotient = if divisor == 0 { 0 } else { dividend.wrapping_div(divisor) };
                self.pq_register = (self.pq_register & !BITS26) | (quotient as u32 & BITS26);
                self.pq_register |= 0x5000_0000;
            }
            0o02 => {
                // PRO
                let clear_acc = (value & 0o400) != 0;
                let yx = (value & 0o77) as usize;
                match self.pro[yx].direction {
                    ProDirection::Illegal | ProDirection::Tbd => {
                        self.emulator_unimplemented_yx = true;
                    }
                    ProDirection::Output => {
                        if self.acc_any_break()
                            || (!self.ignore_breakpoint
                                && ((self.pro[yx].value as u32) & BREAK26) != 0)
                        // PRO_WRITE_BREAK uses ProCategories[yx].Value
                        {
                            self.emulator_watchpoint = true;
                            return;
                        }
                        if self.pro_output(yx, (self.accumulator & BITS26) as i32) {
                            self.emulator_timeout = true;
                        }
                        if clear_acc {
                            self.accumulator &= !BITS26;
                        }
                    }
                    ProDirection::Input => {
                        if self.acc_write_break()
                            || (!self.ignore_breakpoint
                                && self.watchmode == Watchmode::Any
                                && ((self.pro[yx].value as u32) & BREAK26) != 0)
                        // PRO_ANY_BREAK
                        {
                            self.emulator_watchpoint = true;
                            return;
                        }
                        if clear_acc {
                            self.accumulator &= !BITS26;
                        }
                        let (input_value, timeout) = self.pro_input(yx);
                        if timeout {
                            self.emulator_timeout = true;
                        }
                        if let Some(v) = input_value {
                            self.accumulator |= v as u32;
                        }
                    }
                    ProDirection::TrsPulses | ProDirection::ReentAtm => {
                        self.emulator_unimplemented_yx = true;
                    }
                }
            }
            0o03 => {
                // RSU
                if self.data_any_break(d0, d1) || self.acc_write_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                let mut subtrahend = (self.accumulator & BITS26) as i32;
                if self.accumulator & BIT26 != 0 {
                    subtrahend |= !(BITS26 as i32);
                }
                let difference = data.wrapping_sub(subtrahend);
                self.accumulator = (self.accumulator & !BITS26) | (difference as u32 & BITS26);
            }
            0o04 => {
                // ADD
                if self.data_any_break(d0, d1) || self.acc_write_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                let mut addend1 = (self.accumulator & BITS26) as i32;
                if self.accumulator & BIT26 != 0 {
                    addend1 |= !(BITS26 as i32);
                }
                let sum = addend1.wrapping_add(data);
                self.accumulator = (self.accumulator & !BITS26) | (sum as u32 & BITS26);
            }
            0o05 => {
                // SUB
                if self.data_any_break(d0, d1) || self.acc_write_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                let mut minuend = (self.accumulator & BITS26) as i32;
                if self.accumulator & BIT26 != 0 {
                    minuend |= !(BITS26 as i32);
                }
                let difference = minuend.wrapping_sub(data);
                self.accumulator = (self.accumulator & !BITS26) | (difference as u32 & BITS26);
            }
            0o06 => {
                // CLA
                if self.data_any_break(d0, d1) || self.acc_write_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                self.accumulator = (self.accumulator & !BITS26) | (data as u32 & BITS26);
            }
            0o07 => {
                // AND
                if self.data_any_break(d0, d1) || self.acc_write_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                let sum = (self.accumulator & BITS26) as i32 & data;
                self.accumulator = (self.accumulator & !BITS26) | (sum as u32 & BITS26);
            }
            0o10 => {
                // MPY
                if self.data_any_break(d0, d1) || self.acc_any_break() || self.pq_write_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                let factor1 = (self.accumulator & BITS26) as i32;
                let product = factor1.wrapping_mul(data);
                self.pq_register = (self.pq_register & !BITS26) | (product as u32 & BITS26);
                self.pq_register |= 0x3000_0000;
            }
            0o11 => {
                // TRA
                was_jump = true;
                jump_hop = self.hop;
                if (value & 0o400) != 0 {
                    jump_hop.page = RESIDUAL_SECTOR as i32;
                }
                jump_hop.word = value & 0o377;
            }
            0o12 => {
                // SHF
                if self.acc_write_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                let mut value_to_store = self.accumulator & BITS26;
                if self.accumulator & BIT26 != 0 {
                    value_to_store |= !BITS26;
                }
                value_to_store = match value {
                    0o21 => ((value_to_store as i32) >> 1) as u32,
                    0o20 => ((value_to_store as i32) >> 2) as u32,
                    0o30..=0o37 => value_to_store.wrapping_shl(1),
                    0o40..=0o47 => value_to_store.wrapping_shl(2),
                    _ => 0,
                };
                self.accumulator = (self.accumulator & !BITS26) | (value_to_store & BITS26);
            }
            0o13 => {
                // TMI
                if self.acc_any_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                if self.accumulator & BIT26 != 0 {
                    was_jump = true;
                    jump_hop = self.hop;
                    if (value & 0o400) != 0 {
                        jump_hop.page = RESIDUAL_SECTOR as i32;
                    }
                    jump_hop.word = value & 0o377;
                }
            }
            0o14 => {
                // STO
                if self.acc_any_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                let value_to_store = self.accumulator;
                if hwm == 0 {
                    self.store(value_to_store, d0_sector, d0_syll, d1_syll.unwrap(), idx);
                    if self.emulator_watchpoint {
                        return;
                    }
                }
            }
            0o15 => {
                // SPQ
                if self.pq_any_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                let value_to_store = self.pq_register;
                if hwm == 0 {
                    self.store(value_to_store, d0_sector, d0_syll, d1_syll.unwrap(), idx);
                    if self.emulator_watchpoint {
                        return;
                    }
                }
            }
            0o16 => {
                // CLD
                let yx = (value & 0o77) as usize;
                if self.acc_write_break()
                    || (!self.ignore_breakpoint
                        && self.watchmode == Watchmode::Any
                        && ((self.cld[yx].value as u32) & BREAK26) != 0)
                // CLD_ANY_BREAK
                {
                    self.emulator_watchpoint = true;
                    return;
                }
                let (input_value, timeout) = self.cld_input(yx);
                if timeout {
                    self.emulator_timeout = true;
                }
                let iv = input_value.unwrap_or(0);
                self.accumulator = (self.accumulator & !BITS26) | if iv != 0 { BITS26 } else { 0 };
            }
            0o17 => {
                // TNZ
                if self.acc_any_break() {
                    self.emulator_watchpoint = true;
                    return;
                }
                if self.accumulator & BITS26 != 0 {
                    was_jump = true;
                    jump_hop = self.hop;
                    if (value & 0o400) != 0 {
                        jump_hop.page = RESIDUAL_SECTOR as i32;
                    }
                    jump_hop.word = value & 0o377;
                }
            }
            _ => {}
        }

        // Cleanup (yaOBC.c:1788-1809)
        self.ignore_breakpoint = false;
        self.current_cycles += 1;
        self.total_cycles += 1;
        if self.run == 0 {
            self.broadcast("R 0.0");
            let s = format!("S {}", self.total_cycles);
            self.broadcast(&s);
        }
        if was_jump {
            self.hop = jump_hop;
        } else {
            if (self.hop.word & 0o377) < 0o377 {
                self.hop.word += 1;
            } else {
                self.emulator_end_of_sector = true;
            }
        }
        if (self.pq_register & 0x7000_0000) != 0 {
            self.pq_register = self.pq_register.wrapping_sub(0x1000_0000);
        }
    }

    /// The `Store:` label body (yaOBC.c:1733-1760).  Sets
    /// emulator_watchpoint when a watchpoint fires (caller must return).
    fn store(&mut self, value_to_store: u32, sector: usize, s0: usize, s1: usize, idx: usize) {
        let mut mem0 = self.binary[0][sector][s0][idx];
        let mut mem1 = self.binary[0][sector][s1][idx];
        if mem0 == ILLEGAL_VALUE {
            mem0 = 0;
        }
        if mem1 == ILLEGAL_VALUE {
            mem1 = 0;
        }
        let val0 = (mem0 as u32 & !BITS13) | (value_to_store & BITS13);
        let val1 = (mem1 as u32 & !BITS13) | ((value_to_store >> 13) & BITS13);
        if !self.ignore_breakpoint {
            if (mem0 != ILLEGAL_VALUE && (mem0 as u32 & BREAK13) != 0)
                || (mem1 != ILLEGAL_VALUE && (mem1 as u32 & BREAK13) != 0)
            {
                // After the ILLEGAL-zeroing above, mem0/mem1 are never
                // ILLEGAL, matching stock evaluation order.
                if self.watchmode != Watchmode::Change || mem0 as u32 != val0 || mem1 as u32 != val1
                {
                    self.emulator_watchpoint = true;
                    return;
                }
            }
        }
        self.binary[0][sector][s0][idx] = val0 as u16;
        self.binary[0][sector][s1][idx] = val1 as u16;
    }
}

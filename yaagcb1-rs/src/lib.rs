//! `yaagcb1-rs` — Rust port of the yaAGCb1 Block 1 AGC engine
//! (VirtualAGC `yaAGCb1/`), tracker #48 row 3, batch sw-142.
//!
//! Module map (stock C -> Rust) is in `NOTES.md`.  Every arithmetic
//! expression mirrors the stock C types: `uint16_t` storage, `int`
//! promotion via `i32`, `int16_t` arguments via `sx()` (u16 -> i16 ->
//! i32), exactly like gcc on the pinned tree.  Skipped tiers are named
//! in NOTES.md (breakpoint console, logAGC listing, sockets, pacing).

use std::fmt::Write;

/// Stock `sizeof(agc.memory)/2` allocation: 0o41 banks * 0o2000.
pub const ALLOC_WORDS: usize = 0o41 * 0o2000;
/// Stock `MEMORY_SIZE` = (MAX_BANK+1)*BANK_SIZE = 0o35*0o2000 = 0o72000.
pub const MEMORY_SIZE: usize = 0o35 * 0o2000;

// Erasable "special register" cells (stock yaAGCb1.h macros).
pub const REG_A: usize = 0o0;
pub const REG_Q: usize = 0o1;
pub const REG_Z: usize = 0o2;
pub const REG_LP: usize = 0o3;
pub const REG_IN0: usize = 0o4;
pub const REG_IN1: usize = 0o5;
pub const REG_IN2: usize = 0o6;
pub const REG_IN3: usize = 0o7;
pub const REG_OUT0: usize = 0o10;
pub const REG_OUT1: usize = 0o11;
pub const REG_BANK: usize = 0o15;
pub const REG_INHINT: usize = 0o17;
pub const REG_CYR: usize = 0o20;
pub const REG_SR: usize = 0o21;
pub const REG_CYL: usize = 0o22;
pub const REG_SL: usize = 0o23;
pub const REG_ZRUPT: usize = 0o24;
pub const REG_BRUPT: usize = 0o25;
pub const REG_OVCTR: usize = 0o34;
pub const REG_TIME2: usize = 0o35;
pub const REG_TIME1: usize = 0o36;
pub const REG_TIME3: usize = 0o37;
pub const REG_TIME4: usize = 0o40;

/// C `(int16_t)w` value of a raw word (sign via bit 15).
#[inline]
fn sx(w: u16) -> i32 {
    w as i16 as i32
}

/// Stock `SignExtend`: `(Word & 077777) | ((Word << 1) & 0100000)` with
/// the int16_t argument promoted to int exactly as gcc does.
#[inline]
fn sign_extend(w: u16) -> u16 {
    let v = sx(w);
    ((v & 0o77777) | ((v << 1) & 0o100000)) as u16
}

/// Stock `AddSP16` (one's-complement add on raw 16-bit views).
#[inline]
fn add_sp16(a: u16, b: u16) -> u16 {
    let mut sum = a as i32 + b as i32;
    if sum & 0o200000 != 0 {
        sum += 1;
        sum &= 0o177777;
    }
    sum as u16
}

/// Stock `fixUcForWriting`.
#[inline]
fn fix_uc(v: u16) -> u16 {
    (v & 0o37777) | ((v & 0o100000) >> 1)
}

/// Stock `agc2cpu` (15-bit ones-complement word view -> signed int).
#[inline]
fn agc2cpu(input: i32) -> i32 {
    if input & 0o40000 != 0 {
        -(0o37777 & !input)
    } else {
        0o37777 & input
    }
}

/// Stock `cpu2agc2` (product -> 30-bit ones-complement DP view).
#[inline]
fn cpu2agc2(input: i32) -> i32 {
    if input < 0 {
        0o3777777777i32 & !(0o1777777777i32 & (-input))
    } else {
        0o1777777777 & input
    }
}

/// Stock `OverflowCorrected`.
#[inline]
fn overflow_corrected(value: i32) -> u16 {
    ((value & 0o37777) | ((value >> 1) & 0o40000)) as u16
}

/// Stock `DecentToSp(Decent, &WordPair[1])` -> (MsWord, LsWord) raw bits.
fn decent_to_sp(decent: i32) -> (u16, u16) {
    let sign = decent & 0o4000000000;
    let mut ls = (0o37777 & decent) as u16;
    if sign != 0 {
        ls |= 0o40000;
    }
    let ms = overflow_corrected(0o177777 & (decent >> 14));
    (ms, ls)
}

/// `flatten(bank,offset)` macro, stock definition verbatim
/// (note the bank==0 case returns the raw offset).
#[inline]
fn flatten(bank: u16, offset: u16) -> usize {
    if bank == 0 {
        offset as usize
    } else {
        (bank + (offset & 0o1777)) as usize
    }
}

/// One virtual Block 1 AGC.  Field-for-field the stock `agcBlock1_t`
/// minus the realtime-pacing fields (startTimeNanoseconds & friends,
/// document-skipped: the oracle never paces), plus the file-static
/// engine state C keeps in `executeOneInstruction.c`
/// (nextTimerIncrement, lastINDEX, lastZ).
pub struct Block1 {
    pub memory: Box<[u16; ALLOC_WORDS]>,
    pub index: u16,
    pub interrupted: u16,
    pub b: u16,
    pub rupt_flat_address: u16,
    pub rupt_last_index: u16,
    pub rupt_last_z: u16,
    pub overflowed_time3: u16,
    pub overflowed_time4: u16,
    pub uplink_ready: u16,
    pub downlink_ready: u16,
    pub count_mct: u64,
    pub instruction_count_down: i32,
    // executeOneInstruction.c file-statics (persist across load_yul in
    // stock; a fresh Block1 models a fresh probe process).
    pub next_timer_increment: u64,
    pub last_index: u16,
    pub last_z: u16,
    /// stock global `defaultErasable` (defined in main.c); load_yul
    /// initializes erasable 0o60-0o1777 from it.
    pub default_erasable: u16,
}

impl Default for Block1 {
    fn default() -> Self {
        Self::new()
    }
}

impl Block1 {
    pub fn new() -> Self {
        Block1 {
            memory: vec![0u16; ALLOC_WORDS]
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            index: 0,
            interrupted: 0,
            b: 0,
            rupt_flat_address: 0,
            rupt_last_index: 0,
            rupt_last_z: 0,
            overflowed_time3: 0,
            overflowed_time4: 0,
            uplink_ready: 0,
            downlink_ready: 0,
            count_mct: 0,
            instruction_count_down: 0,
            next_timer_increment: 1280,
            last_index: 0,
            last_z: 0,
            default_erasable: 0,
        }
    }

    #[inline]
    pub fn mem(&self, a: usize) -> u16 {
        self.memory[a]
    }

    // ------------------------------------------------------------------
    // loadYul.c — rope loader (.bin from yaYUL --block1 / oct2bin).
    // Resets only the stock `agcBlock1_t` fields (C memsets the struct;
    // C file-statics survive a reload — mirrored).
    // ------------------------------------------------------------------
    pub fn load_yul(&mut self, bytes: &[u8]) {
        for w in self.memory.iter_mut() {
            *w = 0;
        }
        self.index = 0;
        self.interrupted = 0;
        self.b = 0;
        self.rupt_flat_address = 0;
        self.rupt_last_index = 0;
        self.rupt_last_z = 0;
        self.overflowed_time3 = 0;
        self.overflowed_time4 = 0;
        self.uplink_ready = 0;
        self.downlink_ready = 0;
        self.count_mct = 0;
        self.instruction_count_down = 0;
        for i in 0o60..0o2000 {
            self.memory[i] = self.default_erasable;
        }
        for i in 0o2000..ALLOC_WORDS {
            self.memory[i] = 0o100000;
        }
        let mut addr = 0o2000usize;
        let mut pairs = bytes.chunks_exact(2);
        while addr <= MEMORY_SIZE {
            match pairs.next() {
                Some(w) => {
                    // big-endian, MSB-aligned, trailing unused bit:
                    self.memory[addr] = ((w[0] as u16) << 7) | ((w[1] as u16) >> 1);
                    addr += 1;
                }
                None => break,
            }
        }
    }

    // ------------------------------------------------------------------
    // loadPads.c — ASCII "addr value" octal pad-load / fixed patch.
    // Prints the stock printf lines into `out` (part of the golden).
    // ------------------------------------------------------------------
    pub fn load_pads<W: Write>(&mut self, text: &str, out: &mut W) {
        for line in text.lines() {
            let (addr, data) = match sscanf_two_octal(line) {
                Some(v) => v,
                None => continue,
            };
            if addr < 0o2000 && data < 0x10000 {
                let _ = write!(out, "Pad load erasable[{addr:04o}] = {data:06o}\n");
                self.memory[addr] = data as u16;
            } else if addr >= 0o2000 && addr < MEMORY_SIZE && data < 0x10000 {
                if addr < 0o6000 {
                    let _ = write!(out, "Patch fixed[{addr:04o}] = {data:06o}\n");
                } else {
                    let _ = write!(
                        out,
                        "Patch fixed[{:02o},{:04o}] = {:06o}\n",
                        addr / 0o2000,
                        0o6000 + addr % 0o2000,
                        data
                    );
                }
                self.memory[addr] = data as u16;
            }
        }
    }

    // ------------------------------------------------------------------
    // executeOneInstruction.c support routines
    // ------------------------------------------------------------------
    fn write_to_erasable_or_register<W: Write>(&mut self, fa: usize, mut value: u16, out: &mut W) {
        if fa >= 0o4 {
            value &= 0o77777;
        }
        if fa == REG_BANK {
            self.memory[fa] = value & 0o76000;
        } else if fa < 0o2000 {
            self.memory[fa] = value;
        }
        if (0o10..=0o14).contains(&fa) {
            // stock ChannelOutput; oracle prints (SocketAPI tier skipped)
            let _ = write!(out, "CH{fa:02o}={value:06o}\n");
        }
    }

    /// Stock `implementationError`: pause request, banner (stdout in
    /// stock, `out` here), roll back Z and INDEX, force numMCT=0.
    /// The caller sets its local `num_mct = 0` as the C static would.
    fn implementation_error<W: Write>(&mut self, message: &str, out: &mut W) {
        self.instruction_count_down = 1;
        let _ = write!(out, "*** Implementation error: {message} ***\n");
        self.memory[REG_Z] = self.last_z;
        self.index = self.last_index;
    }

    fn increment_z(&mut self, increment: u16) {
        let z = self.memory[REG_Z];
        self.memory[REG_Z] = (z & 0o6000) + (z.wrapping_add(increment) & 0o1777);
    }

    fn edit(&mut self, a: usize) {
        match a {
            0o3 => {
                let lp = self.memory[REG_LP];
                let b1 = lp & 1;
                self.memory[REG_LP] = ((lp >> 1) & 0o17777) | (b1 << 15) | (b1 << 14);
            }
            0o20 => {
                let c = self.memory[REG_CYR];
                self.memory[REG_CYR] = ((c & 1) << 14) | ((c & 0o77777) >> 1);
            }
            0o21 => {
                let s = self.memory[REG_SR];
                self.memory[REG_SR] = (s & 0o40000) | (s >> 1);
            }
            0o22 => {
                let c = self.memory[REG_CYL];
                self.memory[REG_CYL] = ((c & 0o40000) >> 14) | ((c << 1) & 0o77777);
            }
            0o23 => {
                let s = self.memory[REG_SL];
                self.memory[REG_SL] = ((s << 1) & 0o037776) | ((s & 0o100000) >> 15);
            }
            _ => {}
        }
    }

    fn inc_timer_check_overflow(&mut self, timer: usize) -> u16 {
        self.count_mct += 1;
        self.memory[timer] = self.memory[timer].wrapping_add(1);
        if self.memory[timer] == 0o40000 {
            self.memory[timer] = 0;
            return 1;
        }
        0
    }

    #[inline]
    fn fetch(&self) -> (usize, u16) {
        let z = self.memory[REG_Z];
        let flat = if z < 0o6000 {
            z as usize
        } else {
            flatten(self.memory[REG_BANK], z)
        };
        let word = self.memory[flat];
        let ins = add_sp16(
            sign_extend(self.index),
            if flat < 4 { word } else { sign_extend(word) },
        ) & 0o177777;
        (flat, ins)
    }

    // ------------------------------------------------------------------
    // executeOneInstruction.c — the engine core.
    // Always returns 0; the stock return-1 breakpoint tier is unported
    // (numBreaksOrWatches == 0 in the oracle).  Engine printfs
    // (implementation errors, KEYRUPT/UPRUPT, channel output) go to
    // `out` in stream order.
    // ------------------------------------------------------------------
    pub fn execute_one_instruction<W: Write>(&mut self, out: &mut W) -> i32 {
        let mut num_mct: u32 = 2;
        let mut flat_address: usize;
        let mut instruction: u16;

        'retry: loop {
            // ----- fetch (INDEX is added to the word, one's-complement) -----
            (flat_address, instruction) = self.fetch();
            // (stock breakpoint/watch scan skipped: numBreaksOrWatches == 0)
            self.last_z = self.memory[REG_Z];
            self.increment_z(1);
            self.last_index = self.index;

            // 'resumeFromInterrupt' — INDEX 25 (RESUME) re-enters the
            // dispatch here with the interrupted instruction.
            loop {
                let mut b = instruction;
                if b & 0o100000 == 0 {
                    b |= (b & 0o40000) << 1;
                }
                self.b = b;
                self.index = 0;
                let extracode = instruction & 0o100000;
                let opcode = instruction & 0o70000;
                let operand = instruction & 0o7777;
                let op = operand as usize;

                // ----- prioritized interrupt vectors -----
                let reg_a = self.memory[REG_A];
                if self.memory[REG_INHINT] == 0
                    && self.interrupted == 0
                    && 0o100000 != (0o140000 & reg_a)
                    && 0o40000 != (0o140000 & reg_a)
                    && extracode == 0
                {
                    let mut vector: u16 = 0;
                    if self.overflowed_time3 != 0 {
                        // T3RUPT
                        vector = 0o2000;
                        self.overflowed_time3 = 0;
                    }
                    if vector == 0 && self.memory[REG_IN2] & 0o77600 != 0 {
                        // ERRUPT — 8 fail bits in IN2
                        vector = 0o2004;
                    }
                    if vector == 0 && self.overflowed_time4 != 0 {
                        // DSRUPT
                        vector = 0o2010;
                        self.overflowed_time4 = 0;
                    }
                    if vector == 0 && self.memory[REG_IN0] & 0o40 != 0 {
                        // KEYRUPT
                        vector = 0o2014;
                        self.memory[REG_IN0] &= !0o40;
                        let _ = write!(out, "KEYRUPT\n");
                    }
                    if vector == 0 && self.uplink_ready != 0 {
                        // UPRUPT
                        self.uplink_ready = 0;
                        vector = 0o2020;
                        let _ = write!(out, "UPRUPT\n");
                    }
                    if vector == 0 && self.downlink_ready != 0 {
                        // DOWNRUPT
                        self.downlink_ready = 0;
                        vector = 0o2024;
                    }
                    if vector != 0 {
                        self.rupt_flat_address = flat_address as u16;
                        self.rupt_last_index = self.last_index;
                        self.rupt_last_z = self.last_z;
                        self.count_mct += 3;
                        self.interrupted = 1;
                        self.memory[REG_ZRUPT] = self.memory[REG_Z];
                        self.memory[REG_BRUPT] = instruction;
                        self.memory[REG_Z] = vector;
                        continue 'retry; // goto retry
                    }
                }

                // ----- operand fetch -----
                let fetched0 = if op < 0o6000 {
                    self.memory[op]
                } else {
                    self.memory[flatten(self.memory[REG_BANK], operand)]
                };
                let mut f_os = if op < 4 {
                    fetched0
                } else {
                    ((fetched0 & 0o40000) << 1) | (fetched0 & 0o77777)
                };
                let mut fetched = fetched0;
                // stock also computes fetchedOperandOverflow — unused dead.

                // ----- opcode dispatch (stock if-chain order) -----
                if opcode == 0o000000 {
                    // TC (any extracode; "TC Q" = word 1 keeps Q)
                    num_mct = 1;
                    if instruction != 1 {
                        self.memory[REG_Q] = self.memory[REG_Z];
                    }
                    self.memory[REG_Z] = operand;
                } else if opcode == 0o10000 && extracode == 0 {
                    // CCS
                    if op >= 0o2000 {
                        self.implementation_error("CCS accessing fixed memory.", out);
                        num_mct = 0;
                    } else {
                        let mut k = f_os;
                        if k == 0 {
                            self.increment_z(1); // +0
                        } else if k & 0o100000 == 0 {
                            self.increment_z(0); // >0
                        } else if k == 0o177777 {
                            self.increment_z(3); // -0
                        } else {
                            self.increment_z(2); // <0
                        }
                        if k & 0o100000 != 0 {
                            k = (!k) & 0o177777; // absolute value
                        }
                        if k >= 1 {
                            k -= 1; // diminished absolute value
                        }
                        self.memory[REG_A] = k;
                        self.edit(op);
                    }
                } else if opcode == 0o20000 && extracode == 0 {
                    // INDEX / RELINT / INHINT / RESUME
                    if op == 0o16 {
                        self.memory[REG_INHINT] = 0;
                    } else if op == 0o17 {
                        self.memory[REG_INHINT] = 1;
                    } else if op == 0o25 {
                        if self.interrupted == 0 {
                            self.implementation_error("RESUME without RUPT.\n", out);
                            num_mct = 0;
                        }
                        flat_address = self.rupt_flat_address as usize;
                        self.last_index = self.rupt_last_index;
                        self.last_z = self.rupt_last_z;
                        self.interrupted = 0;
                        self.memory[REG_Z] = self.memory[REG_ZRUPT];
                        instruction = self.memory[REG_BRUPT];
                        self.count_mct += 2;
                        continue; // goto resumeFromInterrupt
                    } else {
                        self.index = fetched;
                    }
                    self.edit(op);
                } else if opcode == 0o30000 && extracode == 0 {
                    // XCH (erasable) / CAF (fixed)
                    if (0o20..=0o23).contains(&op) {
                        self.memory[op] = fix_uc(self.memory[REG_A]);
                        self.memory[REG_A] = f_os;
                        self.edit(op);
                    } else if op < 4 {
                        // full 16-bit
                        self.memory[op] = self.memory[REG_A];
                        self.edit(op);
                        self.memory[REG_A] = fetched;
                    } else {
                        // IN0-IN3 (0o4-0o7) cannot actually be written
                        if op < 0o4 || op > 0o7 {
                            let v = fix_uc(self.memory[REG_A]);
                            self.write_to_erasable_or_register(op, v, out);
                        }
                        self.memory[REG_A] = f_os;
                    }
                } else if opcode == 0o40000 {
                    // CS
                    self.memory[REG_A] = (!f_os) & 0o177777;
                    self.edit(op);
                } else if opcode == 0o50000 {
                    // TS
                    if op >= 0o2000 {
                        self.implementation_error("TS accessing fixed memory.", out);
                        num_mct = 0;
                    } else {
                        let a_overflow = self.memory[REG_A] & 0o140000;
                        if op < 0o4 || (0o20..=0o23).contains(&op) {
                            self.memory[op] = self.memory[REG_A];
                            self.edit(op);
                        } else {
                            let v = fix_uc(self.memory[REG_A]);
                            self.write_to_erasable_or_register(op, v, out);
                        }
                        if a_overflow == 0o100000 || a_overflow == 0o40000 {
                            self.increment_z(1);
                            if op != 0 {
                                if a_overflow == 0o40000 {
                                    self.memory[REG_A] = 1; // positive overflow
                                } else {
                                    self.memory[REG_A] = 0o177776; // negative overflow
                                }
                            }
                        }
                    }
                } else if opcode == 0o60000 || (opcode == 0o30000 && extracode != 0) {
                    // AD; SU arrives through stock's entrySubtraction goto
                    if opcode == 0o30000 {
                        f_os = !f_os;
                        fetched = f_os & 0o177777;
                    }
                    let sum = add_sp16(
                        self.memory[REG_A],
                        if flat_address < 4 { fetched } else { f_os },
                    );
                    self.memory[REG_A] = sum;
                    if sum & 0o140000 == 0o40000 {
                        // positive overflow
                        num_mct += 1;
                        let mut ov = (self.memory[REG_OVCTR] + 1) & 0o77777;
                        if ov == 0o77777 {
                            ov = 0; // convert -0 to +0
                        }
                        self.memory[REG_OVCTR] = ov;
                    } else if sum & 0o140000 == 0o100000 {
                        // negative overflow
                        num_mct += 1;
                        let mut ov = self.memory[REG_OVCTR];
                        if ov == 0 {
                            ov = 0o77777; // convert +0 to -0
                        }
                        ov = (ov - 1) & 0o77777;
                        self.memory[REG_OVCTR] = ov;
                    }
                    self.edit(op);
                } else if opcode == 0o70000 {
                    // MASK
                    let a = self.memory[REG_A];
                    self.memory[REG_A] = a & f_os;
                } else if opcode == 0o10000 {
                    // MP (extracode; adapted from Block 2 yaAGC by stock)
                    num_mct = 8;
                    let operand16 = fix_uc(self.memory[REG_A]);
                    let other = f_os;
                    let (ms_word, ls_word): (u16, u16);
                    if other == 0 || other == 0o77777 {
                        ms_word = 0;
                        ls_word = 0;
                    } else if operand16 == 0 || operand16 == 0o77777 {
                        if (operand16 == 0 && 0o40000 & other != 0)
                            || (operand16 == 0o77777 && 0o40000 & other == 0)
                        {
                            ms_word = 0o77777;
                            ls_word = 0o77777;
                        } else {
                            ms_word = 0;
                            ls_word = 0;
                        }
                    } else {
                        let mut product = agc2cpu(sx(sign_extend(operand16)))
                            * agc2cpu(sx(sign_extend(other)));
                        product = cpu2agc2(product);
                        if 0o2000000000 & product != 0 {
                            product |= 0o4000000000; // sign-extend for DecentToSp
                        }
                        let (mw, lw) = decent_to_sp(product);
                        ms_word = mw;
                        ls_word = lw;
                    }
                    self.memory[REG_A] = sign_extend(ms_word);
                    self.memory[REG_LP] = sign_extend(ls_word);
                } else if opcode == 0o20000 {
                    // DV (extracode)
                    num_mct = 18;
                    let mut numerator: i32 = (fix_uc(self.memory[REG_A]) as i32) << 14;
                    if self.memory[REG_A] & 0o100000 != 0 {
                        // stock `034000037777` is a long literal; assigned
                        // to int32 numerator it truncates to its low 32 bits
                        numerator |= (0o34000037777u64 & 0xFFFF_FFFF) as u32 as i32;
                    }
                    let mut denominator = sx(if op < 4 { fetched } else { f_os });
                    let mut sign = 1i32;
                    let mut numerator_sign = 1i32;
                    if numerator < 0 {
                        numerator_sign = -1;
                        sign = -sign;
                        numerator = !numerator;
                    }
                    if denominator < 0 {
                        sign = -sign;
                        denominator = !denominator;
                    }
                    if (numerator >> 14) == denominator {
                        self.memory[REG_Q] = !(denominator as u16);
                        self.memory[REG_A] = if sign > 0 { 0o37777 } else { 0o140000 };
                    } else {
                        let mut quotient = numerator / denominator;
                        let remainder = numerator % denominator;
                        if quotient > 0o37777 {
                            quotient = 0o37777;
                        }
                        if sign < 0 {
                            quotient = !quotient;
                        }
                        self.memory[REG_A] = quotient as u16;
                        self.memory[REG_Q] = !(remainder as u16);
                    }
                    self.memory[REG_LP] = if sign > 0 {
                        1
                    } else if numerator_sign > 0 {
                        0o140000
                    } else {
                        0o140001
                    };
                } else {
                    // Unreachable: every 3-bit opcode x extracode arm is
                    // covered above; kept for the stock implementationError
                    // shape and poison-targeting completeness.
                    let message = format!("Unimplemented opcode {opcode:05o} ({extracode:06o})");
                    self.implementation_error(&message, out);
                    num_mct = 0;
                }
                break 'retry;
            }
        }

        self.count_mct += num_mct as u64;

        // ----- TIME1-4 update (stock block; nextTimerIncrement static) -----
        if self.count_mct.wrapping_mul(3) > self.next_timer_increment {
            self.next_timer_increment += 2560;
            if self.inc_timer_check_overflow(REG_TIME1) != 0 {
                self.inc_timer_check_overflow(REG_TIME2);
            }
            let o3 = self.inc_timer_check_overflow(REG_TIME3);
            self.overflowed_time3 |= o3;
            let o4 = self.inc_timer_check_overflow(REG_TIME4);
            self.overflowed_time4 |= o4;
            if (self.memory[REG_TIME1] % 4) == 0 && (self.memory[REG_OUT1] & 0o1000) == 0 {
                self.downlink_ready = 1;
            }
        }
        0
    }
}

/// Minimal `sscanf(s, "%o %o")` replica: each %o skips leading
/// whitespace, then consumes leading octal digits; failure to start a
/// digit run means fewer than 2 matches and the line is ignored.
fn sscanf_two_octal(s: &str) -> Option<(usize, u32)> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut nums = [0u32; 2];
    for slot in nums.iter_mut() {
        while i < b.len() && (b[i] as char).is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while i < b.len() && b[i] >= b'0' && b[i] <= b'7' {
            i += 1;
        }
        if i == start {
            return None;
        }
        *slot = u32::from_str_radix(&s[start..i], 8).ok()?;
    }
    Some((nums[0] as usize, nums[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_extend_matches_c_promotion() {
        // SignExtend(0140000) -> 0140000 (bit14 -> bit15)
        assert_eq!(sign_extend(0o140000), 0o140000);
        // w with only bit15 set: C sx = -32768 -> both terms 0
        assert_eq!(sign_extend(0o100000), 0);
        // SignExtend(077777) -> 0177777 (stock MP/DV zero arms)
        assert_eq!(sign_extend(0o77777), 0o177777);
        assert_eq!(sign_extend(0), 0);
    }

    #[test]
    fn add_sp16_ones_complement() {
        assert_eq!(add_sp16(0o1, 0o1), 0o2);
        // raw 077777 + 1: bit16 clear -> no end-around, yields 0100000
        assert_eq!(add_sp16(0o77777, 0o1), 0o100000);
        // bit16 = 0o200000: 0177777 + 3 = 0x10002 -> +1 -> 3 (end-around)
        assert_eq!(add_sp16(0o177777, 3), 0o3);
        // -0 + -0 -> -0
        assert_eq!(add_sp16(0o177777, 0o177777), 0o177777);
    }

    #[test]
    fn flatten_bank0_passthrough() {
        assert_eq!(flatten(0, 0o7005), 0o7005);
        assert_eq!(flatten(0o2127, 0o7005), 0o2127 + 0o1005);
    }

    #[test]
    fn dv_long_literal_truncation() {
        // 034000037777 is an unsigned-int C literal; OR'd into int32
        // numerator it keeps its 32-bit pattern (negative).
        let v: i32 = (0o34000037777u64 & 0xFFFF_FFFF) as u32 as i32;
        assert_eq!(v, -536854529); // 0xE0003FFF
        assert_eq!(v | (1 << 20), 0xE0103FFFu32 as i32);
    }
}

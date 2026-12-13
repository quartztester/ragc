//! yaags-rs — Rust port of the yaAGS AEA CPU engine (tracker #47).
//!
//! Increment 1: faithful port of the pinned stock C engine
//! `yaAGS/aea_engine.c` (instruction interpreter + I/O + timing chain)
//! and the `aea_engine_init.c` loader, verified 0-diff against the stock
//! C engine's stdout stream over a bounded 205-step window of
//! SampleCodeAGS.bin — see tests/golden_sample.rs and NOTES.md for the
//! oracle recipe and the exercised/dormant opcode census.
//!
//! Debug-mode-only paths (backtrace ring, "overwrite permanent address"
//! message, DebuggerHookAGS) are NOT ported: the golden probe runs with
//! DebugModeAGS = 0 and stubbed debugger/socket hooks, so these paths
//! produce no bytes in the differential stream. Socket tier
//! (ChannelInputAGS/OutputAGS) is stubbed to no-ops in the oracle; the
//! port keeps their effects local (OutputPorts/InputPorts) so the
//! socket-tier increment (N+1) can add real transport without touching
//! the interpreter.

/// `MEM_SIZE` in aea_engine.h: 8K 18-bit words.
pub const MEM_SIZE: usize = 0o10000;
/// `AEA_PER_SECOND / 50`: period of the 20 ms timing signal, in
/// 1/1.024-microsecond quanta.
pub const AEA_PER_SECOND_50: u64 = 1_024_000 / 50;

/// Offsets into the 17-entry input/output port arrays (`RegOffset_t`).
pub const IO_2001: usize = 0;
pub const IO_2020: usize = 4;
pub const IO_2040: usize = 5;
pub const IO_2200: usize = 7;
pub const IO_6001: usize = 8;
pub const IO_6100: usize = 14;
pub const IO_6002: usize = 9;
pub const IO_6020: usize = 12;
pub const IO_6200: usize = 15;
pub const IO_ODISCRETES: usize = 16;
pub const NUM_IO: usize = 17;

/// Instruction timings, µs-quantum index [OpCode >> 1]
/// (`InstructionTiming` in aea_engine.c).
const INSTRUCTION_TIMING: [i32; 32] = [
    0, 0, 73, 70, 13, 13, 13, 0, // 00, 02, ..., 16
    10, 10, 10, 70, 10, 10, 10, 70, // 20, 22, ..., 36
    10, 10, 10, 10, 13, 13, 13, 13, // 40, 42, ..., 56
    16, 16, 16, 13, 0, 16, 0, 0,
];

/// State of one AGS/AEA CPU simulation (`ags_t`).
#[derive(Clone)]
pub struct Aea {
    pub program_counter: i32,
    pub accumulator: i32,
    pub quotient: i32,
    pub index: i32,
    pub overflow: i32,
    pub halt: i32,
    pub cycle_counter: u64,
    pub next_20ms_signal: u64,
    pub memory: [i32; MEM_SIZE],
    pub output_ports: [i32; NUM_IO],
    pub input_ports: [i32; NUM_IO],
    // DEDA shift-register buffer (`DedaBuffer*` in SocketAPI_AGS.c).
    // With the socket/DEDA tier stubbed these stay zero except
    // deda_buffer_readout, which OUT 02500 bumps.
    pub deda_buffer: [i32; 9],
    pub deda_buffer_count: i32,
    pub deda_buffer_wanted: i32,
    pub deda_buffer_readout: i32,
    pub deda_buffer_default: i32,
}

/// `SignExtendAGS`: 18-bit sign extension into the host int.
#[inline]
pub fn sign_extend_ags(i: i32) -> i32 {
    let mut i = i;
    if i & 0o400_000 != 0 {
        i |= !0o777_777;
    }
    i
}

impl Aea {
    pub fn new() -> Self {
        Aea {
            program_counter: 0,
            accumulator: 0,
            quotient: 0,
            index: 0,
            overflow: 0,
            halt: 0,
            cycle_counter: 0,
            next_20ms_signal: AEA_PER_SECOND_50,
            memory: [0; MEM_SIZE],
            output_ports: [0; NUM_IO],
            input_ports: [0; NUM_IO],
            deda_buffer: [0; 9],
            deda_buffer_count: 0,
            deda_buffer_wanted: 0,
            deda_buffer_readout: 0,
            deda_buffer_default: 0,
        }
    }

    /// `aea_engine_init` loader half: 4-byte little-endian records
    /// (`State->Memory[i] = In[0] + In[1]<<8 + In[2]<<16; &= 0777777`).
    /// Returns Err if the image is not a multiple of 4 bytes or larger
    /// than core memory. The reset-value / PC-rule half is `reset`.
    ///
    /// NOTE: the binLEMAP.bin file ships 16384 bytes; the stock loader
    /// reads 4-byte records, so it fills 010000 words and leaves the
    /// rest of the 8K core zero. We replicate the stock loop exactly;
    /// no fixup (the probe golden pins this behavior).
    pub fn load_rom_image(&mut self, image: &[u8]) -> Result<usize, i32> {
        if image.len() % 4 != 0 {
            return Err(3);
        }
        let n = image.len() / 4;
        if n > MEM_SIZE {
            return Err(2);
        }
        for (i, w) in image.chunks_exact(4).enumerate() {
            self.memory[i] =
                (w[0] as i32 + ((w[1] as i32) << 8) + ((w[2] as i32) << 16)) & 0o777_777;
        }
        Ok(n)
    }

    /// `aea_engine_init` reset half (after a successful ROM load):
    /// clears I/O, applies the reset values and the 06000 PC rule.
    /// Emits the two stock printf lines into `out` (step-1: the
    /// "Loaded..." line is printed only after a successful load; this
    /// mirrors stock call order).
    pub fn reset_from_rom(&mut self, loaded_words: usize, out: &mut String) {
        use std::fmt::Write;
        // Stock aea_engine_init prints this right after the read loop,
        // before the port clears.
        let _ = writeln!(out, "Loaded 0{loaded_words:o} (octal) 18-bit values.");
        for p in 0..NUM_IO {
            self.input_ports[p] = 0;
            self.output_ports[p] = 0;
        }
        self.cycle_counter = 0;
        self.next_20ms_signal = AEA_PER_SECOND_50;
        let mut i = self.memory[0o6000];
        // Stock prints the two halves with separate printf calls:
        // "Address 06000 contains the value %06o, opcode " then "%02o\n".
        let _ = write!(out, "Address 06000 contains the value {i:06o}, opcode ");
        i = (i >> 12) & 0o76;
        let _ = writeln!(out, "{i:02o}");
        if i == 0o40 || i == 0o72 || i == 0o70 {
            self.program_counter = 0o6000;
        } else {
            self.program_counter = 0o0001;
        }
        self.accumulator = 0;
        self.quotient = 0;
        self.index = 0;
        self.overflow = 0;
        self.output_ports[IO_ODISCRETES] = 0o777_777;
        self.input_ports[IO_2020] = 0o777_777;
        self.input_ports[IO_2040] = 0o777_777;
    }

    /// `IndexMemory`.
    #[inline]
    fn index_memory(&self, index_bit: bool, address_field: i32) -> i32 {
        let mut a = address_field;
        if index_bit {
            a |= self.index;
        }
        a & 0o7777
    }

    /// `GetLongAccumulator`: A and Q combined into a signed 35-bit value.
    #[inline]
    fn get_long_accumulator(&self) -> i64 {
        let mut lli = (self.accumulator as i64) << 17;
        lli |= (self.quotient as i64) & 0o377_777;
        if self.accumulator & 0o400_000 != 0 {
            lli |= !0o37_7777_7777_77i64; // sign-extend ~0377777777777LL (2^35-1)
        }
        lli
    }

    /// `PutLongAccumulator`.
    #[inline]
    fn put_long_accumulator(&mut self, lli: i64) {
        self.accumulator = ((lli >> 17) as i32) & 0o777_777;
        self.quotient = (lli as i32) & 0o377_777;
        if self.accumulator & 0o400_000 != 0 {
            self.quotient |= 0o400_000;
        }
    }

    /// `FetchDedaShift`.
    fn fetch_deda_shift(&mut self) -> i32 {
        if self.deda_buffer_wanted == 0
            || self.deda_buffer_count < self.deda_buffer_wanted
            || self.deda_buffer_readout >= self.deda_buffer_wanted
            || self.deda_buffer_readout < 0
        {
            self.deda_buffer_wanted = 0;
            self.deda_buffer_count = 0;
            self.deda_buffer_readout = 0;
        } else {
            self.deda_buffer_default = self.deda_buffer[self.deda_buffer_readout as usize];
            if self.deda_buffer_readout + 1 == self.deda_buffer_wanted {
                self.deda_buffer_wanted = 0;
                self.deda_buffer_count = 0;
                self.deda_buffer_readout = 0;
            }
            if self.deda_buffer_wanted == 3 {
                self.input_ports[IO_2040] |= 0o2000;
            } else if self.deda_buffer_wanted == 9 {
                self.input_ports[IO_2040] |= 0o4000;
            }
        }
        self.deda_buffer_default
    }

    /// `Output`: everything about the OUT instruction. `ChannelOutputAGS`
    /// is a no-op in the golden oracle; port keeps the port-array effects.
    pub fn output(&mut self, address_field: i32, value: i32, out: &mut String) {
        let mut new_discrete_outputs = self.output_ports[IO_ODISCRETES];
        let mut mask = 1;
        while mask <= 0o200 {
            if mask & address_field != 0 {
                let address = address_field & (0o7400 | mask);
                match address {
                    0o2001 => self.output_ports[IO_2001] = value & 0o777_400, // sin theta
                    0o2002 => self.output_ports[1] = value & 0o777_400,       // cos theta
                    0o2004 => self.output_ports[2] = value & 0o777_400,       // sin phi
                    0o2010 => self.output_ports[3] = value & 0o777_400,       // cos phi
                    0o2020 => self.output_ports[IO_2020] = value & 0o777_400, // sin psi
                    0o2040 => self.output_ports[IO_2040] = value & 0o777_400, // cos psi
                    0o2200 => {
                        // DEDA: completed only when shift-out discrete set.
                        self.output_ports[IO_2200] = (value & 0o17) << 13;
                    }
                    0o2410 => new_discrete_outputs &= !0o1,  // ripple carry inhibit set
                    0o2420 => new_discrete_outputs &= !0o2,  // altitude set
                    0o2440 => new_discrete_outputs &= !0o4,  // altitude rate set
                    0o2500 => self.deda_buffer_readout += 1, // DEDA shift in
                    0o2600 => {}                             // DEDA shift out (transmit only)
                    0o3010 => new_discrete_outputs |= 0o1,   // ripple carry inhibit reset
                    0o3040 => new_discrete_outputs |= 0o6,   // altitude resets
                    0o6001 => self.output_ports[IO_6001] = value & 0o777_400, // Ex
                    0o6002 => self.output_ports[9] = value & 0o777_400,  // Ey
                    0o6004 => self.output_ports[10] = value & 0o777_400, // Ez
                    0o6010 => self.output_ports[11] = value & 0o777_770, // alt / alt-rate
                    0o6020 => self.output_ports[12] = value & 0o777_000, // lateral velocity
                    0o6100 => {
                        // output telemetry word 2
                        self.output_ports[IO_6100] = value;
                        self.input_ports[IO_2020] &= !0o200_000; // output telemetry stop
                    }
                    0o6200 => {
                        // output telemetry word 1
                        self.output_ports[IO_6200] = value;
                        self.input_ports[IO_2020] |= 0o200_000; // reset telemetry stop
                    }
                    0o6401 => new_discrete_outputs &= !0o40, // GSE discrete 4 set
                    0o6402 => new_discrete_outputs &= !0o100, // GSE discrete 5 set
                    0o6404 => new_discrete_outputs &= !0o200, // GSE discrete 6 set
                    0o6410 => new_discrete_outputs &= !0o400, // test mode failure set
                    0o6420 => new_discrete_outputs &= !0o1000, // engine off set
                    0o6440 => new_discrete_outputs &= !0o2000, // engine on set
                    0o7001 => new_discrete_outputs |= 0o40,  // GSE discrete 4 reset
                    0o7002 => new_discrete_outputs |= 0o100, // GSE discrete 5 reset
                    0o7004 => new_discrete_outputs |= 0o200,
                    0o7010 => new_discrete_outputs |= 0o400,
                    0o7020 => new_discrete_outputs |= 0o1000,
                    0o7040 => new_discrete_outputs |= 0o2000,
                    _ => {
                        let _ = std::fmt::Write::write_fmt(
                            out,
                            format_args!("yaAGS accessed unknown output register 0{address:o}.\n"),
                        );
                    }
                }
            }
            mask <<= 1;
        }
        if new_discrete_outputs != self.output_ports[IO_ODISCRETES] {
            self.output_ports[IO_ODISCRETES] = new_discrete_outputs;
        }
    }

    /// `Input`: everything about the INP instruction; returns the µs
    /// the instruction takes.
    /// Returns (µs taken, Some(read value) to store into A) — `None` on
    /// unknown register, where stock leaves A untouched (`*Value` is
    /// only zeroed after the base-address switch).
    fn input(&mut self, address_field: i32, out: &mut String) -> (i32, Option<i32>) {
        let mut microseconds_needed = 16;
        let base_address0 = address_field & 0o7000;
        if base_address0 == 0o2000 && address_field & 0o7 != 0 {
            microseconds_needed = 67; // PGNS angle register
        }
        let base_address = if base_address0 == 0o2000 {
            IO_2001
        } else if base_address0 == 0o6000 {
            IO_6001
        } else {
            let _ = std::fmt::Write::write_fmt(
                out,
                format_args!("yaAGS accessed unknown input register 0{address_field:o}.\n"),
            );
            return (0, None);
        };
        let mut value = 0i32;
        let mut i = 0;
        while (1 << i) != 0o400 {
            let mask = 1 << i;
            if address_field & mask != 0 {
                if IO_2200 as i32 == (base_address + i) as i32 {
                    value |= self.fetch_deda_shift();
                } else {
                    value |= self.input_ports[base_address + i as usize];
                }
                // Certain input registers reset when read.
                if base_address == IO_6001 {
                    if mask == 0o200 {
                        self.input_ports[IO_2020] |= 0o200_000; // downlink stop discrete
                    } else {
                        self.input_ports[IO_6001 + i as usize] = 0;
                    }
                }
            }
            i += 1;
        }
        (microseconds_needed, Some(value))
    }

    /// `aea_engine`: execute one instruction. Returns µs used.
    /// (Socket-server housekeeping (`ChannelRoutineGeneric`) and the
    /// debugger hook are stubbed no-ops in the oracle and omitted.)
    pub fn step(&mut self, out: &mut String) -> i32 {
        self.step_ex(out, None)
    }

    /// `step` plus the debugger hook (`DebuggerHookAGS` +
    /// `AddBacktraceAGS` call sites), active only when `ctx` is `Some`.
    pub fn step_ex(
        &mut self,
        out: &mut String,
        mut ctx: Option<&mut crate::debugger::DebugCtx>,
    ) -> i32 {
        use std::fmt::Write;
        #[inline(always)]
        fn bt(aea: &Aea, ctx: &mut Option<&mut crate::debugger::DebugCtx>) {
            if let Some(c) = ctx.as_mut() {
                c.dbg.add_backtrace(aea);
            }
        }

        // 20 ms timing signal.
        if self.cycle_counter >= self.next_20ms_signal {
            self.next_20ms_signal += AEA_PER_SECOND_50;
            if self.halt != 0 {
                self.halt = 0;
            } else {
                self.output(0o6410, 0, out); // TEST MODE FAILURE discrete
            }
        } else if self.halt != 0 {
            self.cycle_counter += 10;
            return 10;
        }

        // Debugger needs to do stuff? (stock calls DebuggerHookAGS here.)
        if let Some(c) = ctx.as_deref_mut() {
            let mut buf: Vec<u8> = Vec::new();
            c.dbg.hook(self, &mut c.st, &mut buf);
            out.push_str(&String::from_utf8_lossy(&buf));
            if c.dbg.exited {
                return 0;
            }
        }

        // Instruction fetch + decode.
        let word = self.memory[self.program_counter as usize];
        let address_field = word & 0o7777;
        let index_bit = word & 0o10000 != 0;
        let original_address = self.index_memory(index_bit, address_field);
        let value_from_y = self.memory[original_address as usize];
        let mut new_value_for_y = value_from_y;
        // The docs refer to opcodes as even values, so we do as well.
        let op_code = (word >> 12) & 0o76;
        let mut microseconds_this_instruction = INSTRUCTION_TIMING[(op_code >> 1) as usize];
        let mut new_program_counter = (self.program_counter + 1) & 0o7777;

        match op_code {
            0o00 | 0o02 | 0o16 | 0o74 | 0o76 => {
                let _ = write!(
                    out,
                    "Unassigned opcode 0{op_code:o} encountered at address 0{pc:o}.\n",
                    pc = self.program_counter
                );
            }
            0o04 => {
                // DVP
                let i; let j; let lli;
                lli = self.get_long_accumulator();
                i = sign_extend_ags(value_from_y);
                j = sign_extend_ags(self.accumulator);
                if i == 0 {
                    // Divisor zero: overflow, saturate.
                    self.overflow = 1;
                    if lli >= 0 {
                        self.accumulator = 0o377_777;
                        self.quotient = 0o377_777;
                    } else {
                        self.accumulator = 0o400_000;
                        self.quotient = 0o400_000;
                    }
                } else if i == -j {
                    // A and Y equal-and-opposite, non-zero: wacky output.
                    if i < 0 {
                        self.overflow = 1;
                    }
                    self.accumulator = 0o400_000;
                    self.quotient = 0o400_000;
                } else {
                    // Stock's surviving branch (aea_engine.c:858-880).
                    if j.abs() >= i.abs() {
                        self.overflow = 1; // note (a): lazy overflow
                    }
                    if i == -1 && lli == -0o200_000 {
                        // note (b): the ad-hoc 7701 special case
                        self.quotient = 0o177_777;
                        self.accumulator = 0o200_000;
                    } else {
                        let f = lli as f64;
                        self.quotient = (f / i as f64).floor() as i32 & 0o777_777;
                        if self.quotient == 0o377_777 {
                            self.accumulator = 0o377_777;
                        } else {
                            self.accumulator =
                                ((f + (i / 2) as f64) / i as f64).floor() as i32 & 0o777_777;
                        }
                    }
                }
            }
            0o10 => new_value_for_y = self.accumulator, // STO
            0o12 => new_value_for_y = self.quotient,    // STQ
            0o14 => self.quotient = value_from_y,       // LDQ
            0o20 | 0o30 => {
                // CLA / CLZ
                self.accumulator = value_from_y;
                if op_code == 0o30 {
                    new_value_for_y = 0;
                }
            }
            0o22 | 0o32 => {
                // ADD / ADZ
                let mut i = sign_extend_ags(self.accumulator);
                i += sign_extend_ags(value_from_y);
                if i > 0o377_777 || i < -0o400_000 {
                    self.overflow = 1;
                }
                self.accumulator = i & 0o777_777;
                if op_code == 0o32 {
                    new_value_for_y = 0;
                }
            }
            0o24 | 0o34 => {
                // SUB / SUZ
                let mut i = sign_extend_ags(self.accumulator);
                i -= sign_extend_ags(value_from_y);
                if i > 0o377_777 || i < -0o400_000 {
                    self.overflow = 1;
                }
                self.accumulator = i & 0o777_777;
                if op_code == 0o34 {
                    new_value_for_y = 0;
                }
            }
            0o06 | 0o26 | 0o36 => {
                // MPY / MPR / MPZ
                let i = value_from_y;
                if i == 0o400_000 {
                    // Special case: quotient zero, accumulator unchanged.
                    self.quotient = 0;
                } else {
                    let lli = sign_extend_ags(self.accumulator) as i64
                        * sign_extend_ags(i) as i64;
                    self.put_long_accumulator(lli);
                    if op_code != 0o06 {
                        // Round unless MPY. 2022-01-15 RSB accumulator guard.
                        if self.quotient & 0o200_000 != 0 {
                            if self.accumulator != 0o777_777 {
                                self.accumulator += 1;
                            } else {
                                self.accumulator = 0;
                            }
                        }
                    }
                }
                if op_code == 0o36 {
                    new_value_for_y = 0;
                }
            }
            0o40 => {
                bt(self, &mut ctx); // AddBacktraceAGS
                new_program_counter = address_field; // TRA
            }
            0o42 => {
                // TIX
                if self.index != 0 {
                    bt(self, &mut ctx); // AddBacktraceAGS
                    self.index -= 1;
                    new_program_counter = address_field;
                }
            }
            0o44 => {
                // TOV
                if self.overflow != 0 {
                    bt(self, &mut ctx); // AddBacktraceAGS
                    self.overflow = 0;
                    new_program_counter = address_field;
                }
            }
            0o46 => {
                // TMI
                if self.accumulator & 0o400_000 != 0 {
                    bt(self, &mut ctx); // AddBacktraceAGS
                    new_program_counter = address_field;
                }
            }
            0o50 => self.index = address_field & 0o7, // AXT (3-bit field)
            0o52 => {
                // LLS
                let i = 0o37 & address_field;
                let (lli, llj, llk);
                microseconds_this_instruction += 3 * i;
                lli = self.get_long_accumulator();
                if i != 0 {
                    llk = 0o177_7777_7777_77i64 & !(((1i64 << (34 - i)) - 1));
                    llj = lli & llk;
                    if (self.accumulator & 0o400_000 == 0 && llj != 0)
                        || (self.accumulator & 0o400_000 != 0 && llj != llk)
                    {
                        self.overflow = 1;
                    }
                }
                self.put_long_accumulator(lli << i);
            }
            0o54 => {
                // LRS
                let i = 0o37 & address_field;
                microseconds_this_instruction += 3 * i;
                let lli = self.get_long_accumulator();
                let llk;
                if self.accumulator & 0o400_000 != 0 {
                    llk = 0o177_7777_7777_77i64 & !(((1i64 << (34 - i)) - 1));
                } else {
                    llk = 0;
                }
                self.put_long_accumulator((lli >> i) | llk);
            }
            0o56 => {
                // ALS
                let i = 0o37 & address_field;
                microseconds_this_instruction += 3 * i;
                if i != 0 {
                    let k;
                    if i >= 17 {
                        k = 0o377_777;
                    } else {
                        k = 0o377_777 & !((0o400_000 >> i) - 1);
                    }
                    let j = self.accumulator & k;
                    if (self.accumulator & 0o400_000 == 0 && j != 0)
                        || (self.accumulator & 0o400_000 != 0 && j != k)
                    {
                        self.overflow = 1;
                    }
                }
                self.accumulator = (self.accumulator << i) & 0o777_777;
            }
            0o60 => self.accumulator = 0o777_777 & -self.accumulator, // COM
            0o62 => {
                // ABS
                let i = sign_extend_ags(self.accumulator);
                if i < 0 && i > -0o400_000 {
                    self.accumulator = -i;
                }
            }
            0o64 => {
                // INP
                let (us, read) = self.input(address_field, out);
                if let Some(v) = read {
                    self.accumulator = v;
                }
                microseconds_this_instruction = us;
            }
            0o66 => self.output(address_field, self.accumulator, out), // OUT
            0o70 => {
                // DLY
                bt(self, &mut ctx); // AddBacktraceAGS
                new_program_counter = address_field;
                self.halt = 1;
            }
            0o72 => {
                // TSQ
                bt(self, &mut ctx); // AddBacktraceAGS
                self.quotient = 0o410_000 | new_program_counter; // make a TRA instruction
                new_program_counter = address_field;
            }
            _ => {
                let _ = write!(
                    out,
                    "Implementation error:  Opcode 0{op_code:o} encountered at address 0{pc:o}.\n",
                    pc = self.program_counter
                );
            }
        }

        // Writeback. Only erasable memory (< 04000) is writable; the
        // debug-mode "overwrite permanent address" message is omitted
        // (DebugModeAGS = 0 in the oracle, see module docs).
        new_value_for_y &= 0o777_777;
        if original_address < 0o4000 {
            self.memory[original_address as usize] = new_value_for_y;
        } else if let Some(c) = ctx.as_mut() {
            // stock: `else if (DebugModeAGS && Memory[..] != New)` printf
            if c.dbg.debug_mode != 0
                && self.memory[original_address as usize] != new_value_for_y
            {
                let _ = write!(
                    out,
                    "Attempt to overwrite permanent address 0{:04o} at PC={:04o}.\n",
                    original_address, self.program_counter
                );
            }
        }
        self.program_counter = new_program_counter & 0o7777;
        self.cycle_counter += microseconds_this_instruction as u64;
        microseconds_this_instruction
    }
    /// `MakeCoreDumpAGS`: the stock core-dump writer, verbatim semantics.
    /// Returns the exact bytes the stock C writes to the dump file
    /// (`fprintf(cd, "%06o\n", ...)` per field; caller writes them, the
    /// "Core-dump file ... created." printf goes to `out`).
    ///
    /// STOCK QUIRK, replicated: the "erasable memory" loop writes
    /// `Memory[i]` for `i < NUM_IO` (17 words), NOT the 04000 words the
    /// loader (`aea_engine_init`'s CoreDump branch) expects. A dump is
    /// therefore NOT loadable by stock aea_engine_init: the reload read
    /// of the erasable section hits EOF and returns RetVal 5. Faithful
    /// port, no fixup (the round-trip parity test pins the shared
    /// failure); stock yaAGS itself never calls this function.
    pub fn make_core_dump(&self) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        // i/o channels
        for i in 0..NUM_IO {
            let _ = writeln!(s, "{:06o}", self.input_ports[i]);
        }
        for i in 0..NUM_IO {
            let _ = writeln!(s, "{:06o}", self.output_ports[i]);
        }
        // "erasable memory" — stock loop bound is NUM_IO, see quirk note.
        for i in 0..NUM_IO {
            let _ = writeln!(s, "{:06o}", self.memory[i]);
        }
        // CPU state variables that aren't part of normal memory.
        // FORMAT_64O = "%llo" (yaAEA.h): octal, no padding.
        let _ = writeln!(s, "{:o}", self.cycle_counter);
        let _ = writeln!(s, "{:o}", self.program_counter);
        let _ = writeln!(s, "{:o}", self.accumulator);
        let _ = writeln!(s, "{:o}", self.quotient);
        let _ = writeln!(s, "{:o}", self.index);
        let _ = writeln!(s, "{:o}", self.overflow);
        s
    }

    /// `aea_engine_init`'s CoreDump branch: apply a core-dump file over
    /// the reset state. Mirrors the fscanf("%o") read sequence exactly,
    /// including partial application on a truncated file (cells read
    /// before EOF stay overwritten, then `Err(5)`). Stock maps an
    /// unreadable file to `Err(6)` — that check belongs to the caller
    /// that opened the file.
    pub fn apply_core_dump(&mut self, text: &str) -> Result<(), i32> {
        let toks: Vec<&str> = text.split_whitespace().collect();
        // fscanf %o skips leading zeros, parses base 8; an all-zeros
        // token ("000000") yields value 0.
        let oct32 = |i: usize| -> Option<i32> {
            toks.get(i).and_then(|t| {
                let t = t.trim_start_matches('0');
                Some(if t.is_empty() { 0 } else { i32::from_str_radix(t, 8).ok()? })
            })
        };
        let oct64 = |i: usize| -> Option<u64> {
            toks.get(i).and_then(|t| {
                let t = t.trim_start_matches('0');
                Some(if t.is_empty() { 0 } else { u64::from_str_radix(t, 8).ok()? })
            })
        };
        let mut p = 0usize;
        for i in 0..NUM_IO {
            self.input_ports[i] = oct32(p).ok_or(5)? & 0o777_777;
            p += 1;
        }
        for i in 0..NUM_IO {
            self.output_ports[i] = oct32(p).ok_or(5)? & 0o777_777;
            p += 1;
        }
        for i in 0..0o4000 {
            self.memory[i] = oct32(p).ok_or(5)? & 0o777_777;
            p += 1;
        }
        self.cycle_counter = oct64(p).ok_or(5)?; // %llo
        p += 1;
        self.program_counter = oct32(p).ok_or(5)?;
        p += 1;
        self.accumulator = oct32(p).ok_or(5)?;
        p += 1;
        self.quotient = oct32(p).ok_or(5)?;
        p += 1;
        self.index = oct32(p).ok_or(5)?;
        p += 1;
        self.overflow = oct32(p).ok_or(5)?;
        Ok(())
    }
}

impl Default for Aea {
    fn default() -> Self {
        Self::new()
    }
}

pub mod debugger;
pub mod symtab;
pub mod socket;


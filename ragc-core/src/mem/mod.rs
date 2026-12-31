mod edit;
pub mod io;
pub mod periph;
mod ram;
mod regs;
mod rom;
pub mod timer;


pub use io::AgcIoSpace;

use heapless::spsc::Producer;

use log::{error, trace};

use self::periph::AgcIoPeriph;

use alloc::vec::Vec;
use crate::consts;
use crate::consts::memmap;

// ============================================================================
// Trait Declarations
// ============================================================================
trait AgcMemType {
    fn read(&self, bank_idx: usize, bank_offset: usize) -> u16;
    fn write(&mut self, bank_idx: usize, bank_offset: usize, value: u16);
}

pub struct AgcMemoryMap<'a> {
    ram: ram::AgcRam,
    rom: rom::AgcRom<'a>,
    io: io::AgcIoSpace<'a>,
    edit: edit::AgcEditRegs,
    timers: timer::AgcTimers,
    regs: regs::AgcRegs,
    rom_debug: bool,
    superbank: bool,
    // yaAGC engine-interface tier for ch7: the stock default binary runs
    // the SocketAPI, whose ChannelOutput latches the superbank from every
    // program write (SocketAPI.c:114-118); libyaAGC embedders link the
    // NullAPI, whose ChannelOutput is a no-op and whose writes are then
    // clobbered by the per-instruction mirror (agc_engine.c:3482).
    // ragc defaults to NullAPI so scripted goldens stay stock; live CLI
    // sessions are socket-coupled and switch to the SocketAPI tier.
    socket_channel_output: bool,
}

impl<'a> AgcMemoryMap<'a> {
    pub fn new_blank(rupt_tx: Producer<u8, 8>) -> AgcMemoryMap {
        let _ = rupt_tx;
        AgcMemoryMap {
            ram: ram::AgcRam::new(),
            rom: rom::AgcRom::blank(),
            io: io::AgcIoSpace::blank(),
            edit: edit::AgcEditRegs::new(),
            timers: timer::AgcTimers::new(),
            regs: regs::AgcRegs::new(),
            superbank: false,
            socket_channel_output: false,
            rom_debug: false,
        }
    }

    pub fn new(program: &'a [[u16; consts::ROM_BANK_NUM_WORDS]; consts::ROM_NUM_BANKS],
               downrupt: &'a mut dyn AgcIoPeriph,
               dsky: &'a mut dyn AgcIoPeriph,
               rupt_tx: Producer<u8, 8>) -> AgcMemoryMap<'a> {
        let _ = rupt_tx;
        AgcMemoryMap {
            ram: ram::AgcRam::new(),
            rom: rom::AgcRom::new(program),
            edit: edit::AgcEditRegs::new(),
            io: io::AgcIoSpace::new(downrupt, dsky),
            timers: timer::AgcTimers::new(),
            regs: regs::AgcRegs::new(),
            superbank: false,
            socket_channel_output: false,
            rom_debug: false,
        }
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.ram.reset();
        self.timers.reset();
        //self.io.reset();     // TODO: Implement a reset for IO Space
    }

    pub fn enable_rom_write(&mut self) {
        self.rom_debug = true;
    }

    /// One scaler-tick window of the stock AGC-warning filter state
    /// machine (agc_engine.c:2084-2103 charge/decay + :1718-1724 effect).
    pub fn warning_tick(&mut self, charge: bool, decay: bool) {
        if charge {
            if self.timers.generated_warning
                || (self.io.io_mem[0o13] & 0o1000) != 0
            {
                self.timers.generated_warning = false;
                self.timers.warning_filter =
                    (self.timers.warning_filter + 15000).min(140000);
            } else if self.timers.warning_filter >= 15 {
                self.timers.warning_filter -= 15;
            } else {
                self.timers.warning_filter = 0;
            }
        } else if decay {
            if self.timers.warning_filter >= 15 {
                self.timers.warning_filter -= 15;
            } else {
                self.timers.warning_filter = 0;
            }
        }
        // UpdateDSKY warning effect (:1717-1724): lit light pins ch33
        // bits 13/11 low permanently (flip-flop bits, only a channel-33
        // write or GOJAM can restore them).
        if self.timers.warning_filter > 20000 {
            self.io.io_mem[0o33] &= 0o57777;
        }
    }

    pub fn fetch_timers(&mut self) -> &mut timer::AgcTimers {
        &mut self.timers
    }

    pub fn write_io(&mut self, idx: usize, value: u16) {
        // CPU write to ch33: hardware ignores the data and resets the
        // flip-flop bits 15-11 to 1 (CpuWriteIO, agc_engine.c:621-637);
        // the AGC-warning rule re-clears bits 13/11 immediately if the
        // light is still lit (:630-632).
        // Restart Monitor Alarm Box write: value ignored, every latch
        // clears, EXCEPT the NIGHT WATCHMAN bit is forced back on while
        // NightWatchmanTripped (1.28 s after an NW trip, agc_engine.c:
        // 641-648). Intercepted here (not in io.rs) for timer access.
        if idx == consts::io::CHANNEL_CH77 {
            self.io.io_mem[consts::io::CHANNEL_CH77] = if self.timers.get_nw_tripped() {
                consts::io::CH77_NIGHT_WATCHMAN
            } else {
                0
            };
            // CpuWriteIO emits the post-adjustment Value (:641-648, :678).
            let ev = self.io.io_mem[consts::io::CHANNEL_CH77];
            self.timers.out_ev.push((0o77, ev));
            return;
        }
        if idx == consts::io::CHANNEL_CHAN33 {
            self.io.io_mem[consts::io::CHANNEL_CHAN33] |= 0o76000;
            if self.timers.warning_filter > 20000 {
                self.io.io_mem[consts::io::CHANNEL_CHAN33] &= 0o57777;
            }
            // CpuWriteIO overwrites Value with the re-read register
            // before WriteIO/ChannelOutput (:621-637, :678).
            let ev = self.io.io_mem[consts::io::CHANNEL_CHAN33];
            self.timers.out_ev.push((0o33, ev));
            return;
        }
        // WriteIO's RESTART-light hard line: RSET (022) on ch15/16
        // clears the flip-flop without software (agc_engine.c:587-591).
        if (idx == consts::io::CHANNEL_MNKEYIN || idx == consts::io::CHANNEL_NAVKEYIN)
            && value == 0o22
        {
            self.timers.set_restart_light(false);
        }
        // CpuWriteIO's RESTART-light soft line: ch11 write bit 01000
        // (:651-656).
        if idx == consts::io::CHANNEL_DSALMOUT && (value & 0o1000) != 0 {
            self.timers.set_restart_light(false);
        }
        match idx {
            consts::io::CHANNEL_L => {
                self.regs.write(0, consts::cpu::REG_L, value);
            }
            consts::io::CHANNEL_Q => {
                self.regs.write(0, consts::cpu::REG_Q, value);
            }
            consts::io::CHANNEL_SUPERBNK => {
                if self.socket_channel_output {
                    // SocketAPI tier (SocketAPI.c:114-118): the stock
                    // default binary's ChannelOutput latches
                    // `InputChannel[7] = OutputChannel7 = Value & 0160`,
                    // so a program write DOES steer the bank-030..037
                    // +010 superbank adjustment (:723, :803) in every
                    // real socket session.
                    self.superbank = (value & 0o100) != 0;
                    self.io.write(idx, value & 0o160);
                } else {
                    // NullAPI tier (default): stock yaAGC never lets a
                    // program-set value reach the superbank bit —
                    // OutputChannel7 is only assigned in
                    // agc_engine_init.c (:277 reset-to-0, :393 state-file
                    // load) and every retired instruction re-applies
                    // `InputChannel[7] = OutputChannel7 &= 0160` at
                    // agc_engine.c:3482. Writes land in InputChannel[7]
                    // via WriteIO but are clobbered by the mirror at the
                    // end of the same call, so the bank-030..037 +010
                    // superbank adjustment (:723, :803) can never fire
                    // from software. The ragc field is therefore left
                    // false; the read-side branches above model the
                    // state-file path only.
                    self.io.write(idx, value);
                }
            }
            consts::io::CHANNEL_CHAN13 => {
                // HANDRUPT trap arming from the RAW written value before
                // any masking (CpuWriteIO, agc_engine.c:603-613).
                self.timers.arm_traps(value);
                // Stock masks to &043777: the TIME6 enable is the STORED
                // ch13 bit 040000 itself, read live at increment time
                // (:2188), NOT a separate flag. ragc keeps the mirrored
                // flag in lockstep with that bit.
                self.timers.set_time6_enable((value & 0o40000) != 0);
                self.io.write(idx, value & 0o43777);
            }
            consts::io::CHANNEL_CHAN34 => {
                self.timers.set_downrupt_flags(1);
                self.io.write(idx, value);
            }
            consts::io::CHANNEL_CHAN35 => {
                self.timers.set_downrupt_flags(2);
                self.io.write(idx, value);
            }
            _ => {
                self.io.write(idx, value);
            }
        };
        if idx & 0o377 == consts::io::CHANNEL_CHAN13 {
            self.timers
                .set_ch13_mirror(self.io.io_mem[consts::io::CHANNEL_CHAN13]);
        }
        // sw-120 output-event contract: CpuWriteIO's
        // `ChannelOutput (State, Address, Value & 077777)` (:678),
        // emitted with the POST-adjustment Value for every channel not
        // intercepted above (those emitted at their return). ch13's
        // Value was masked to &043777 at :613.
        let ev = if idx & 0o377 == consts::io::CHANNEL_CHAN13 {
            value & 0o43777
        } else {
            value & 0o77777
        };
        self.timers.out_ev.push(((idx & 0o377) as u16, ev));
    }

    /// Drain the ordered ChannelOutput digest ((channel, value) pairs)
    /// accumulated since the last call (sw-120 output-event contract).
    /// Test harnesses flush it after each retired instruction and
    /// compare against the stock dump's `O` lines 1:1.
    pub fn take_output_events(&mut self) -> Vec<(u16, u16)> {
        core::mem::take(&mut self.timers.out_ev)
    }

    /// Hardware alarm monitors latch bits into input channels (CH77)
    /// bypassing write-clear semantics. See AgcIoSpace::latch_bits.
    pub fn latch_io_bits(&mut self, idx: usize, mask: u16) {
        self.io.latch_bits(idx, mask);
    }

    /// Load the superbank strap bit (OutputChannel7 bit 6, agc_engine.h).
    /// This models the ONLY two stock-yaAGC assignments of
    /// `State->OutputChannel7`: reset-to-0 (`agc_engine_init.c:277`) and the
    /// state-file load (`agc_engine_init.c:393`). Program writes to channel 7
    /// can never reach it (masked mirror at `agc_engine.c:3482`), so test
    /// harnesses that need the bank-0o30..0o37 +010 view shift
    /// (`agc_engine.c:723`/:803`) must go through this strap, exactly like
    /// yaAGC's state-file / SocketAPI external-hardware path
    /// (`SocketAPI.c:116`).
    pub fn set_superbank_strap(&mut self, on: bool) {
        self.superbank = on;
    }

    /// Select the yaAGC engine-interface tier for ch7 (see the field
    /// doc): `true` = SocketAPI (stock default binary, SocketAPI.c:116
    /// latches `OutputChannel7 = Value & 0160` on every program write),
    /// `false` = NullAPI no-op default (scripted goldens stay stock).
    pub fn set_socket_channel_output(&mut self, on: bool) {
        self.socket_channel_output = on;
    }

    /// External-hardware input injection: the raw `InputChannel` store that
    /// stock `WriteIO` performs (agc_engine.c:570-599, `State->
    /// InputChannel[Address] = Value` after the 15-bit mask) with NONE of
    /// the CPU-side `CpuWriteIO` rules (:603-676) — the exact effect of a
    /// peripheral driving an input bus, as yaAGC's SocketAPI ChannelInput
    /// does for non-keystroke data (SocketAPI.c:236 `WriteIO`). Harness /
    /// scripted-input entry point only; software writes go through
    /// `write_io`.
    pub fn inject_input_channel(&mut self, idx: usize, value: u16) {
        self.io.io_mem[idx & 0o377] = value & 0o77777;
        // A peripheral driving ch30 replaces the LM engine-discrete
        // synthetic (which is the un-driven fallback, LM-consistent):
        // stock ReadIO would return the injected InputChannel word, so
        // route 0o30 injections into the override (see io.rs).
        if idx & 0o377 == consts::io::CHANNEL_CHAN30 {
            self.io.set_ch30_override(crate::utils::Option::Some(value & 0o77777));
        }
        // WriteIO's RESTART-light hard line runs for EVERY WriteIO,
        // including bus-side injection (agc_engine.c:587-591): an RSET
        // (022) word on ch15/16 clears the flip-flop.
        if (idx & 0o377 == consts::io::CHANNEL_MNKEYIN
            || idx & 0o377 == consts::io::CHANNEL_NAVKEYIN)
            && (value & 0o77777) == 0o22
        {
            self.timers.set_restart_light(false);
        }
        if idx & 0o377 == consts::io::CHANNEL_CHAN13 {
            let v = self.io.io_mem[consts::io::CHANNEL_CHAN13];
            self.timers.set_ch13_mirror(v);
            self.timers.set_ch32_mirror(self.io.io_mem[consts::io::CHANNEL_CHAN32]);
        } else if idx & 0o377 == consts::io::CHANNEL_CHAN32 {
            self.timers
                .set_ch32_mirror(self.io.io_mem[consts::io::CHANNEL_CHAN32]);
        }
    }

    /// Harness-only: write a word at a flat erasable address (0..0o3777),
    /// bypassing the EBANK window, using the same bank/index translation
    /// as `write`. Preload for the CM's ground era-load (launch-sim); the
    /// LM path never calls it, so goldens are untouched.
    pub fn write_erasable_flat(&mut self, idx: usize, val: u16) {
        self.ram.write(idx >> 8, (idx & 0xff) as usize, val);
    }

    /// Harness/diagnostic-only: read a word at a flat erasable address
    /// (mirror of `write_erasable_flat`).
    pub fn read_erasable_flat(&mut self, idx: usize) -> u16 {
        self.ram.read(idx >> 8, (idx & 0xff) as usize)
    }

    pub fn read_io(&mut self, idx: usize) -> u16 {
        match idx {
            consts::io::CHANNEL_L => self.regs.read(0, consts::cpu::REG_L),
            consts::io::CHANNEL_Q => self.regs.read(0, consts::cpu::REG_Q),
            consts::io::CHANNEL_SUPERBNK => {
                // Stock `InputChannel[7] = OutputChannel7 &= 0160`
                // (agc_engine.c:3482) re-asserts every retired instruction:
                // the read always sees the OutputChannel7 latch (strap),
                // never a program write. Latch bit 6 is the only bit any
                // state file in this repo carries.
                if self.superbank {
                    0o100
                } else {
                    0
                }
            }
            consts::io::CHANNEL_HISCALAR => {
                let result = self.timers.read_scalar();
                ((result >> 14) & 0o37777) as u16
            }
            consts::io::CHANNEL_LOSCALAR => {
                let result = self.timers.read_scalar();
                (result & 0o37777) as u16
            }
            consts::io::CHANNEL_CHAN13 => {
                let mut res = self.io.read(idx);
                if self.timers.get_time6_enable() {
                    res |= 0o40000;
                }
                res
            }
            _ => self.io.read(idx),
        }
    }

    pub fn write(&mut self, idx: usize, val: u16) {
        trace!("Write: 0x{:x}: 0o{:o}", idx, val);
        match idx {
            0o00..=0o17 => {
                self.regs.write(0, idx, val);
            }
            0o20..=0o23 => {
                self.edit.write(0, idx, val);
            }
            0o24..=0o31 => {
                self.timers.write(0, idx, val);
            }
            0o32..=0o60 => {
                // Stock FindMemoryWord (:2444-2447): addresses <0o400 are
                // plain Erasable[0] cells — the same physical cells the
                // EB-banked view exposes at 0o1400-0o1777 when EB=0.
                // ragc keeps counters/registers for <0o32 in side planes,
                // but 0o32..=0o60 (CDU/OPT/PIPA/RHC/INLINK/OUTLINK/ALTM)
                // must alias bank 0 or an EB=0 read of 0o1400+off sees a
                // different cell than a direct 0o032+off access (c055
                // retire-918240 first-diff: AD 00057 wrote Erasable[0][057]
                // at 455335, CS 01457 @EB=0 read it at 918240).
                self.ram.write(0, idx, val);
            }
            memmap::AGC_MM_ERASABLE_START..=memmap::AGC_MM_ERASABLE_END => {
                if (idx >> 8) == 3 {
                    if self.regs.ebank == 0 {
                        // Stock Erasable[0] alias — see `read`.
                        self.write_bank0(idx & 0o377, val)
                    } else {
                        self.ram.write(self.regs.ebank, (idx & 0xff) as usize, val)
                    }
                } else {
                    self.ram.write(idx >> 8, (idx & 0xff) as usize, val)
                }
            }
            memmap::AGC_MM_FIXED_START..=memmap::AGC_MM_FIXED_END => {
                if self.rom_debug == false {
                    error!("Writing to ROM location: {:x}", idx);
                    return;
                }

                let bank_idx = idx >> 10;
                if bank_idx == 1 {
                    self.rom.write(self.regs.fbank, (idx & 0x3ff) as usize, val)
                } else {
                    self.rom.write(bank_idx, (idx & 0x3ff) as usize, val)
                }
            }
            _ => {
                error!("Unimplemented Memory Map Write (Addr: 0x{:x}", idx);
            }
        }
    }

    /// Environment feed of unprogrammed counter increments — faithful
    /// port of stock `UnprogrammedIncrement` (agc_engine.c:1572-1625),
    /// restricted to the pulse types the CM IMU environment produces:
    /// PINC/MINC (PIPA ΔV cells 037/040/041 and any other counter),
    /// PCDU/MCDU slow/fast (CDU axis cells 032-034 enter the mechanical
    /// FIFO; any other cell edits immediately, stock :1591-1592/1603-1604).
    /// shortcut: unprogrammed DINC/SHINC/SHANC (types 4-6) are not
    /// ported — no environment feed in CM or LM uses them, and stock's
    /// overflow-interrupt arm (:1618-1623) is an empty stub.
    pub fn unprogrammed_increment(&mut self, counter: usize, inc_type: u8) {
        let counter = counter & 0x7f;
        if matches!(inc_type, 1 | 3 | 0o21 | 0o23)
            && (timer::CDU_FIRST_CELL..timer::CDU_FIRST_CELL + timer::CDU_FIFOS)
                .contains(&counter)
        {
            self.timers.cdu_push(counter - timer::CDU_FIRST_CELL, inc_type);
            return;
        }
        let cur = self.ram.read(0, counter);
        let next = match inc_type {
            0 => timer::AgcTimers::counter_pinc(cur).0,
            2 => timer::AgcTimers::counter_minc(cur).0,
            1 | 0o21 => cur.wrapping_add(1) & 0o77777,
            3 | 0o23 => cur.wrapping_sub(1) & 0o77777,
            _ => return,
        };
        self.ram.write(0, counter, next);
    }

    /// Signed pulses still queued in the CDU FIFOs for cells
    /// 0o32-0o34 (see `AgcTimers::cdu_inflight`). Peripheral-side
    /// ledger for pulse-granular CDU drive.
    pub fn cdu_inflight(&self) -> [i16; 3] {
        self.timers.cdu_inflight()
    }

    /// Stock alias: the EB=0 switched view (0o1400-0o1777) and the
    /// unswitched view (0o000-0o377) address the one Erasable[0] array
    /// (agc_engine.c FindMemoryWord :2444-2461), including the cells that
    /// ragc keeps in side planes (registers, edit, timers, CDU counters).
    fn read_bank0(&self, off: usize) -> u16 {
        match off {
            0o00..=0o17 => self.regs.read(0, off),
            0o20..=0o23 => self.edit.read(0, off),
            0o24..=0o31 => self.timers.read(0, off),
            _ => self.ram.read(0, off),
        }
    }

    fn write_bank0(&mut self, off: usize, val: u16) {
        match off {
            0o00..=0o17 => self.regs.write(0, off, val),
            0o20..=0o23 => self.edit.write(0, off, val),
            0o24..=0o31 => self.timers.write(0, off, val),
            _ => self.ram.write(0, off, val),
        }
    }

    pub fn read(&self, idx: usize) -> u16 {
        let val = match idx {
            0o00..=0o17 => self.regs.read(0, (idx & 0xff) as usize),
            0o20..=0o23 => self.edit.read(0, idx),
            0o24..=0o31 => self.timers.read(0, idx),
            0o32..=0o60 => self.ram.read(0, idx),
            memmap::AGC_MM_ERASABLE_START..=memmap::AGC_MM_ERASABLE_END => {
                if (idx >> 8) == 3 {
                    if self.regs.ebank == 0 {
                        // Stock FindMemoryWord (:2456-2461): the switched
                        // view at 0o1400-0o1777 with EB=0 addresses the
                        // SAME Erasable[0] array as 0o000-0o377 — every
                        // bank-0 cell, registers/edit/timers/CDU
                        // counters included (c055 retire-967406 first-diff:
                        // DCA 01425 @EB=0 loaded L from the Erasable[0][025]
                        // TIME cell).
                        self.read_bank0(idx & 0o377)
                    } else {
                        self.ram.read(self.regs.ebank, (idx & 0xff) as usize)
                    }
                } else {
                    self.ram.read(idx >> 8, (idx & 0xff) as usize)
                }
            }
            memmap::AGC_MM_FIXED_START..=memmap::AGC_MM_FIXED_END => {
                if (idx >> 10) == 1 {
                    trace!("Reading from Windowed ROM: {:x} {:x}", self.regs.fbank, idx);
                    match self.regs.fbank {
                        0o30..=0o33 => {
                            if self.superbank == true {
                                self.rom
                                    .read(self.regs.fbank + 0o10, (idx & 0x3ff) as usize)
                            } else {
                                self.rom.read(self.regs.fbank, (idx & 0x3ff) as usize)
                            }
                        }
                        0o34..=0o37 => {
                            if self.superbank == true {
                                error!("Inaccesible Bank with Superbank: {:x}", self.regs.fbank);
                                0
                            } else {
                                self.rom.read(self.regs.fbank, (idx & 0x3ff) as usize)
                            }
                        }
                        _ => self.rom.read(self.regs.fbank, (idx & 0x3ff) as usize),
                    }
                //self.rom.read(self.regs.fbank, (idx & 0x3ff) as usize)
                } else {
                    trace!("Reading from Fixed ROM: {:x}", idx);
                    self.rom.read(idx >> 10, (idx & 0x3ff) as usize)
                }
            }
            _ => {
                error!("Unimplemented Memory Map Read (Addr: 0x{:x}", idx);
                0
            }
        };

        trace!("Read: 0x{:x}: 0o{:o}", idx, val);
        val
    }

    pub fn check_interrupts(&mut self) -> u16 {
        self.io.check_interrupt()
    }
}

/*
#[cfg(test)]
mod agc_memory_map_tests {
    use super::*;
    use crate::cpu;
    use heapless::Deque;

    ///
    /// Support function to initialize the ROM section of the AGU to a static
    /// value array. This is used to do initial testing with the ROM and RAM
    /// accessors
    ///
    fn init_static_rom() -> rom::AgcRom {
        let mut rom = rom::AgcRom::new();
        for bank_idx in 0..rom::ROM_BANKS_NUM {
            for bank_offset in 0..rom::ROM_BANK_NUM_WORDS {
                rom.write(bank_idx, bank_offset, (bank_idx + 1) as u16);
            }
        }
        rom
    }

    ///
    /// Support function to initialize the RAM section of the AGU to a static
    /// value array. This is used to do initial testing with the ROM and RAM
    /// accessors
    ///
    fn init_static_mem() -> AgcMemoryMap {
        let mut q1: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
        let (tx1, _rx1) = q1.split();

        let rom = init_static_rom();
        let mut mem = AgcMemoryMap::new_blank(tx1);
        mem.rom = rom;
        mem
    }

    #[test]
    ///
    /// This test is to perform a read test across the ROM section of the
    /// AGC memory map module. This test checks the specific two banks that are
    /// static within the AGC memory map layout. (0x800 through 0x1000). This is
    /// to ensure that those banks are bank 2 and bank 3 (starting at index 0)
    ///
    fn static_rom_read_test() {
        let mem = init_static_mem();
        for idx in 0x800..0x1000 {
            let bank_idx = (idx >> 10) as u16;
            assert_eq!(bank_idx + 1, mem.read(idx));
        }
    }

    #[test]
    ///
    /// This test is to perform a read test across the ROM section of the
    /// AGC memory map module. This test checks the window bank to ensure we can
    /// properly switch banks with the FB register. This test will only check
    /// the initial 32 banks available to ensure we can select to any of the ROM
    /// banks within the first 32 banks.
    ///
    fn windowed_rom_read_test() {
        let mut mem = init_static_mem();

        mem.write_io(7, 0);
        for bank_idx in 0..32 {
            for idx in 0x000..0x400 {
                let fb_val: u16 = bank_idx << 10;
                mem.write(cpu::REG_FB, 0);
                mem.write(cpu::REG_FB, fb_val);
                assert_eq!(
                    mem.read(0x400 + idx),
                    bank_idx + 1,
                    "Failed checking bank {:?}",
                    bank_idx
                );
            }
        }
    }

    #[test]
    ///
    /// Superbank pin (stock-yaAGC parity): a program write of the
    /// superbank bit (ch7 bit 6, 0o100) must NOT steer windowed ROM
    /// reads into the +010 banks. Stock yaAGC never lets a software
    /// write reach OutputChannel7 (assigned only in
    /// agc_engine_init.c:277/:393; agc_engine.c:3482 re-applies
    /// `InputChannel[7] = OutputChannel7 &= 0160` after every retired
    /// instruction), so the +010 adjustment at agc_engine.c:723/:803
    /// can never fire from software. The windowed read must stay on
    /// the FB-selected bank, and the ch7 read-back keeps only the
    /// 0o160 latch.
    ///
    fn windowed_rom_superbank_read_test() {
        let mut mem = init_static_mem();

        mem.write_io(7, 1 << 6);
        assert_eq!(mem.read_io(7) & 0o77777, 0, "ch7 read-back must mask to 0o160 latch");
        for bank_idx in 32..rom::ROM_BANKS_NUM {
            for idx in 0x000..0x400 {
                let fb_val: u16 = ((bank_idx - 8) << 10) as u16;
                mem.write(cpu::REG_FB, 0);
                mem.write(cpu::REG_FB, fb_val);

                let res = mem.read(0x400 + idx);
                let expect = (bank_idx - 8 + 1) as u16;
                assert_eq!(
                    res, expect,
                    "ROM Superbank-inert Read: {:?} - {:?} vs {:?}",
                    bank_idx, res, expect
                );
            }
        }
    }

    #[test]
    ///
    /// # Description
    ///
    /// Testing BIT15 on Channel 0o13 which controls TIME6. The test demonstrates
    ///  - Starts with TIME6 disabled
    ///  - TIME6 is not decrementing during this time
    ///  - Write to TIME6 sets the bit and enables TIME6
    ///  - TIME6 decrements
    ///
    fn test_time6_enable_disable() {
        let mut q1: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
        let (tx, _rx) = q1.split();

        let mut mm = AgcMemoryMap::new_blank(tx);

        // Test to ensure the TIME6 is disabled via the IO Bit 15
        // By default, this should be disabled when first booted.
        assert_eq!(
            0o00000,
            mm.read_io(super::io::CHANNEL_CHAN13) & 0o40000,
            "TIME6 is enabled when it should be disabled by default"
        );

        // Put a default value into the timer to set a baseline to see if
        // TIME6 is truely disabled to start.
        mm.write(super::timer::MM_TIME6, 0o00007);
        assert_eq!(
            0o00007,
            mm.read(super::timer::MM_TIME6),
            "TIME6 is enabled when it should be disabled by default"
        );

        // Move enought MCTs to trigger a TIME6 DINC to occur. In this case,
        // there should not be movement in TIME6 or any DINCs
        let mut unprog = Deque::new();
        for _i in 0..55 {
            mm.timers.pump_mcts(1, &mut unprog, (true, true));
        }
        assert_eq!(
            0o00000,
            mm.read_io(super::io::CHANNEL_CHAN13) & 0o40000,
            "TIME6 is enabled when it should be disabled by default"
        );
        assert_eq!(
            0o00007,
            mm.read(super::timer::MM_TIME6),
            "TIME6 value should not have changed"
        );
        assert_eq!(
            0,
            unprog.len(),
            "No unprog instructions should have appeared"
        );

        // Enable TIME6, validate the write worked, and timer works
        let val = mm.read_io(super::io::CHANNEL_CHAN13);
        mm.write_io(super::io::CHANNEL_CHAN13, 0o40000 | val);
        assert_eq!(
            0o40000,
            mm.read_io(super::io::CHANNEL_CHAN13) & 0o40000,
            "TIME6 is disabled when it should be enabled"
        );

        // Trigger a DINC and see the results
        for _i in 0..55 {
            mm.timers.pump_mcts(1, &mut unprog, (true, true));
        }
        assert_eq!(
            0o00006,
            mm.read(super::timer::MM_TIME6),
            "TIME6 value should have decremented"
        );
        assert_eq!(1, unprog.len(), "Missing unprog seq");
    }

    #[test]
    ///
    /// # Description
    ///
    /// Testing BIT15 on Channel 0o13 which controls TIME6. The test demonstrates
    ///  - Bit is cleared when T6RUPT occurs
    ///
    fn test_time6_trupt_disable() {
        let mut q1: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
        let (tx, _rx) = q1.split();

        let mut mm = AgcMemoryMap::new_blank(tx);

        // Put a default value into the timer to set a baseline to see if
        // TIME6 is truely disabled to start.
        mm.write(super::timer::MM_TIME6, 0o00001);

        // Enable TIME6, validate the write worked, and timer works
        let val = mm.read_io(super::io::CHANNEL_CHAN13);
        mm.write_io(super::io::CHANNEL_CHAN13, 0o40000 | val);

        // Move enought MCTs to trigger a TIME6 DINC to occur. In this case,
        // there should not be movement in TIME6 or any DINCs
        let mut unprog = Deque::new();
        let mut interrupt_flags = 0;
        for _i in 0..200 {
            interrupt_flags |= mm.timers.pump_mcts(1, &mut unprog, (true, true));
        }

        assert_eq!(1, unprog.len(), "Missing unprog seq");
        assert_eq!(
            0o0,
            mm.read(super::timer::MM_TIME6),
            "TIME6 value should be set to 0"
        );
        assert_eq!(
            1 << crate::cpu::RUPT_TIME6,
            interrupt_flags & (1 << crate::cpu::RUPT_TIME6),
            "Expecting TIME6 interrupt. Did not receive it"
        );
        assert_eq!(
            mm.read_io(super::io::CHANNEL_CHAN13 & 0o40000),
            0o0,
            "TIME6 should be disabled after a TRUPT"
        );
    }

    #[test]
    ///
    /// # Description
    ///
    fn test_io_reg_l_and_q() {
        let mut q1: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
        let (tx, _rx) = q1.split();

        let mut mm = AgcMemoryMap::new_blank(tx);
        for i in 0o000000..=0o177777 {
            mm.write(crate::cpu::REG_Q, i);
            mm.write(crate::cpu::REG_L, i);
            assert_eq!(i, mm.read_io(crate::mem::io::CHANNEL_Q), "Mismatch");
            assert_eq!(
                i & 0o77777,
                mm.read_io(crate::mem::io::CHANNEL_L),
                "Mismatch"
            );
        }
    }

    #[test]
    ///
    /// # Description
    ///
    /// Testing the HISCALAR and LOSCALAR work as intended
    ///
    fn test_scalar_registers() {
        let mut q1: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
        let (tx, _rx) = q1.split();

        let mut mm = AgcMemoryMap::new_blank(tx);
        let mut unprog = Deque::new();

        assert_eq!(0, mm.read_io(super::io::CHANNEL_HISCALAR), "Mismatch");
        assert_eq!(0, mm.read_io(super::io::CHANNEL_LOSCALAR), "Mismatch");

        // TOOD: Find out the right math on how this value makes it overflow the
        // way it does. It is "almost" there. It has something to do with the
        // `scalar_mct`s calculated.
        for _i in 0..27 {
            mm.timers.pump_mcts(1, &mut unprog, (true, true));
        }

        assert_eq!(0, mm.read_io(super::io::CHANNEL_HISCALAR), "Mismatch");
        assert_eq!(1, mm.read_io(super::io::CHANNEL_LOSCALAR), "Mismatch");

        // TOOD: Find out the right math on how this value makes it overflow the
        // way it does. It is "almost" there. It has something to do with the
        // `scalar_mct`s calculated.
        for _i in 0..436883 {
            //436910
            mm.timers.pump_mcts(1, &mut unprog, (true, true));
        }

        assert_eq!(1, mm.read_io(super::io::CHANNEL_HISCALAR), "Mismatch");
        assert_eq!(0, mm.read_io(super::io::CHANNEL_LOSCALAR), "Mismatch");
    }
}
*/

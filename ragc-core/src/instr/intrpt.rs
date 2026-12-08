use super::AgcInst;
use crate::cpu::AgcCpu;
use crate::consts::cpu::*;

pub trait AgcInterrupt {
    fn inhint(&mut self, inst: &AgcInst) -> u16;
    fn relint(&mut self, inst: &AgcInst) -> u16;
    fn edrupt(&mut self, inst: &AgcInst) -> u16;
    fn resume(&mut self, inst: &AgcInst) -> u16;
}

impl <'a>AgcInterrupt for AgcCpu<'a> {
    fn inhint(&mut self, _inst: &AgcInst) -> u16 {
        self.gint = false;
        1
    }

    fn relint(&mut self, _inst: &AgcInst) -> u16 {
        self.gint = true;
        1
    }

    fn edrupt(&mut self, inst: &AgcInst) -> u16 {
        // Enter the interrupt/restart sequence: inhibit interrupts and
        // block nested servicing until RESUME (yaAGC sets InIsr = 1).
        self.gint = false;

        // ZRUPT (location 0o15) := Z. By the time execute() runs, the PC
        // has already advanced past EDRUPT, so read(REG_PC) is exactly
        // yaAGC's `ProgramCounter + 1` stored at agc_engine.c:2529.
        let z_val = self.read(REG_PC);
        self.write(REG_PC_SHADOW, z_val);

        // BRUPT := the EDRUPT instruction word (agc_engine.c:2530). ragc
        // keeps the interrupted instruction in the IR register. Use the
        // decoded inst word: by now REG_PC (and thus IR) already advanced.
        self.write(REG_IR, inst.inst_data & 0o77777);
        self.idx_val = 0;

        // Vector selection (agc_engine.c:2496-2523): a pending, unmasked
        // RUPT wins at its priority vector; otherwise EDRUPT falls back to
        // taking the next instruction from address 0.
        let mut target: u16 = 0;
        for i in 0..10 {
            let mask = 1u16 << i;
            if self.rupt & mask != 0 {
                self.rupt ^= mask;
                target = (0x800 + (i * 4)) as u16;
                break;
            }
        }
        self.update_pc(target);
        self.is_irupt = true;

        // ~2 cycles, matching the RUPT sequence cost ragc uses elsewhere.
        2
    }

    fn resume(&mut self, _inst: &AgcInst) -> u16 {
        let val = self.read(REG_PC_SHADOW) - 1;
        self.write(REG_PC, val);
        self.ir = self.read(REG_IR);
        self.idx_val = 0;

        // Re-enable interrupts
        self.gint = true;
        self.is_irupt = false;

        2
    }
}

#[cfg(test)]
mod interrupt_instr_unittests {
    use crate::consts::cpu::*;
    use crate::cpu::AgcCpu;
    use crate::mem::AgcMemoryMap;
    use heapless::spsc::Queue;

    #[test]
    fn test_hello() {}

    ///
    /// EDRUPT semantics (yaAGC agc_engine.c:2492-2542): the instruction
    /// enters the interrupt sequence unconditionally - Z is saved into
    /// ZRUPT (location 0o15) and the next instruction is fetched from
    /// address 0 when no RUPT is pending. Verified against yaAGC with the
    /// edprobe.agc ROM: both engines end with ZRUPT=0o4110 for EDRUPT at
    /// 0o4107. The old stub only cleared gint and did nothing else.
    ///
    /// The EDRUPT word is injected via the IR register with ec_flag set,
    /// exactly the CPU state an EXTEND-prefixed instruction has when
    /// execute() runs. Z starts at 0o02 so the instruction after EDRUPT
    /// sits at the recognizable location 0o03.
    ///
    #[test]
    fn edrupt_saves_z_and_vectors_to_zero() {
        let mut rupt_queue: Queue<u8, 8> = Queue::new();
        let (rupt_tx, _rupt_rx) = rupt_queue.split();
        let mm = AgcMemoryMap::new_blank(rupt_tx);
        let mut cpu = AgcCpu::new(mm);
        cpu.update_pc(0o02);
        cpu.ir = 0o07000; // EDRUPT word standing in for the EXTEND-prefixed instruction
        cpu.ec_flag = true;
        cpu.gint = false;
        cpu.rupt = 0;
        cpu.step(); // EDRUPT

        // ZRUPT (0o15) holds the address of the instruction after EDRUPT
        assert_eq!(cpu.read(REG_PC_SHADOW), 0o03);
        // Next instruction is fetched from address 0
        assert_eq!(cpu.read(REG_PC), 0o0000);
        // The EDRUPT instruction word is preserved like BRUPT/IR
        assert_eq!(cpu.read(REG_IR) & 0o77777, 0o07000);
        // Inside the interrupt sequence, interrupts inhibited, EXTEND consumed
        assert_eq!(cpu.is_irupt, true);
        assert_eq!(cpu.gint, false);
        assert_eq!(cpu.ec_flag, false);
    }

    #[test]
    fn edrupt_prefers_pending_rupt_over_zero() {
        let mut rupt_queue: Queue<u8, 8> = Queue::new();
        let (rupt_tx, _rupt_rx) = rupt_queue.split();
        let mm = AgcMemoryMap::new_blank(rupt_tx);
        let mut cpu = AgcCpu::new(mm);
        cpu.update_pc(0o02);
        cpu.ir = 0o07000; // EDRUPT word standing in for the EXTEND-prefixed instruction
        cpu.ec_flag = true;
        cpu.gint = false;
        cpu.rupt = 0;
        cpu.rupt |= 1 << 1; // a RUPT request becomes pending
        cpu.step(); // EDRUPT

        assert_eq!(cpu.read(REG_PC), 0x804); // priority-1 vector, not 0
        assert_eq!(cpu.rupt & (1 << 1), 0); // request consumed
        assert_eq!(cpu.read(REG_PC_SHADOW), 0o03); // ZRUPT save unchanged
        assert_eq!(cpu.is_irupt, true);
    }
}

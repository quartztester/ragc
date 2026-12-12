// sw-108 (issue #42): the >= 0o6000 fixed-view read path is CORRECT.
//
// Adjudication vs the stock yaAGC oracle:
//   * Hardware fixed map (yaAGC GetPointer, agc_engine.c:726-731):
//     octal 0o4000-0o5777 -> Fixed bank 2 [addr & 0o1777],
//     octal 0o6000-0o7777 -> Fixed bank 3 [addr & 0o1777]  (one 2K view,
//     bank 3, NOT two 1K halves of banks 2/3).
//   * ragc linear map (ragc-core/src/consts.rs memmap): the fixed match
//     arm spans decimal 0x400..=0xBFF+0x400 = octal 0o2000..0o7777; the
//     `idx >> 10 == 1` arm is the FB window (octal 0o2000-0o3777) and the
//     else arm reads rom bank 2 for octal 0o4000-0o5777 and bank 3 for
//     octal 0o6000-0o7777, offset = addr - bank_base — identical to the
//     yaAGC offsets because octal 0o6000 == decimal 0x800 is exactly
//     bank 3's decimal base.
//   * rom.rs BANK_IDX_REF ([2,3,0,1,...]) maps logical bank 0->file row 2,
//     1->row 3, 2->row 0, 3->row 1 — the same permutation the yaAGC
//     EmbeddedDemo loader applies to *_vb.bin rope images, so banks 2/3
//     are file rows 0/1 in both engines.
// The issue's "ragc reads 0 at 0o7645" symptom was NOT a read-path bug:
// AgcCpu::new seeded `rupt: 1 << RUPT_DOWNRUPT` (phantom boot-pending
// RUPT8, absent in yaAGC where InterruptRequests[] boots zero and
// DOWNRUPT is event-driven only, agc_engine.c:665-676, :1894-1898). The
// phantom request replaced the `CS 0o7645` fetch with an extra RUPT8
// delivery, so the CS never ran and batch-76's trace comparison read the
// stale A. Fixed in sw-108; the tests below pin both halves.
//
// External oracle cross-check (kept out of CI, needs a C toolchain):
//   ~/.hermes/cache/scratch/sw107_oracle/ — stock agc_engine.c + NullAPI,
//   channels zeroed; cmp.py first_diff moved 179 -> 238 with the fix
//   (first new divergence: RUPT3/T3 delivery one instruction late, a
//   separate timer-phasing gap, tracked for the next batch).
use ragc_core::consts::cpu::REG_PC;
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 { 0 }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 { 0 }
}

// Returns the cpu and its (kept-alive) downlink consumer half.
fn retread_cpu<'a>(
    downrupt: &'a mut NoPeriph,
    dsky: &'a mut NoPeriph,
) -> (AgcCpu<'a>, heapless::spsc::Consumer<'a, u8, 8>) {
    let q: &'a mut heapless::spsc::Queue<u8, 8> = Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::RETREAD50_ROPE, downrupt, dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    (cpu, rx)
}

/// rope word helper: RETREAD50.ROM rows hold raw big-endian 16-bit words,
/// value = (BE >> 1) & 0o77777 (bit 0 = parity).
fn rope_val(row: usize, off: usize) -> u16 {
    (u16::from_be(ragc_ropes::RETREAD50_ROPE[row][off]) >> 1) & 0o77777
}

/// The proven issue-#42 vector plus a sweep across both hardware fixed
/// banks and the FB window: every read must land on the yaAGC/hardware
/// row+offset, not on zeros or the other half of the pair.
#[test]
fn fixed_view_reads_match_hardware_map() {
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::RETREAD50_ROPE, &mut downrupt, &mut dsky, tx);

    // The failing vector: octal 0o7645 -> Fixed bank 3 = file row 1,
    // offset 0o7645 & 0o1777 = 0o1645 (= decimal 933). BIT13 constant = 0o2.
    assert_eq!(mm.read(0o7645), 0o2, "CS 0o7645 vector word (issue #42)");
    assert_eq!(mm.read(0o7645), rope_val(1, 0o1645));

    // Fixed bank 2 (file row 0) across the whole 0o4000-0o5777 view.
    for (addr, off) in [(0o4000usize, 0usize), (0o4220, 0o220), (0o5000, 0o1000), (0o5777, 0o1777)] {
        assert_eq!(mm.read(addr), rope_val(0, off), "fixed-view 0o{:04o} -> bank 2 row 0 + 0o{:04o}", addr, off);
    }
    // Fixed bank 3 (file row 1) across the whole 0o6000-0o7777 view.
    for (addr, off) in [(0o6000usize, 0usize), (0o6777, 0o777), (0o7000, 0o1000), (0o7645, 0o1645), (0o7777, 0o1777)] {
        assert_eq!(mm.read(addr), rope_val(1, off), "fixed-view 0o{:04o} -> bank 3 row 1 + 0o{:04o}", addr, off);
    }
    // Concrete spot values (independent of the row permutation logic):
    assert_eq!(mm.read(0o4000), 0o00004, "row 0 word 0 = INTHOLD, FRESH entry");
    assert_eq!(mm.read(0o6000), 0o00006);
    assert_eq!(mm.read(0o6777), 0o50102);
    assert_eq!(mm.read(0o7000), 0o40001);
    // FB window at fbank 0 selects logical bank 0 = file row 2.
    assert_eq!(mm.read(0o2000), rope_val(2, 0), "window fb=0 -> bank 0 = row 2");
}

/// The fix: the request register boots EMPTY (yaAGC InterruptRequests[]
/// is zero at bootstrap; there is no boot-pending DOWNRUPT).
#[test]
fn request_register_boots_empty() {
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let (cpu, _rx) = retread_cpu(&mut downrupt, &mut dsky);
    assert_eq!(cpu.rupt, 0, "no phantom RUPT requests at boot (issue #42)");
}

/// End-to-end boot vector: stepping Retread50 through RELINT, the FRESH
/// `CS 0o7645` at 0o4220 must execute (last visit to that pc leaves
/// A = ~0o2 = 0o177775) and the phantom RUPT8 vector 0o4040 must never
/// be entered. yaAGC oracle: same (yaagc.txt line "04220 77775").
#[test]
fn retread50_cs_07645_executes_without_phantom_rupt8() {
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let (mut cpu, _rx) = retread_cpu(&mut downrupt, &mut dsky);

    let phantom_vector: u16 = 0x800 + 8 * 4; // octal 0o4040
    let cs_pc: u16 = 0o4220 - 0o4000 + 0x800; // octal 0o4220 linear
    let mut cs_visits: Vec<u16> = Vec::new();
    for _ in 0..230usize {
        let pc = cpu.read(REG_PC);
        assert_ne!(pc, phantom_vector, "phantom RUPT8 vector 0o4040 entered (issue #42 seed regression)");
        assert_eq!(cpu.rupt & (1 << 8), 0, "DOWNRUPT request raised without any CH34/35 downlink write");
        cpu.step();
        if pc == cs_pc {
            cs_visits.push(cpu.read(ragc_core::consts::cpu::REG_A) & 0o77777);
        }
    }
    assert!(!cs_visits.is_empty(), "never visited CS 0o4220 in 230 steps");
    let last = *cs_visits.last().unwrap();
    // ~0o2 in ragc's s16 A cell = 0o177775 (masked here to s15 domain,
    // same domain the oracle prints: yaAGC shows 77775).
    assert_eq!(last, 0o77775, "CS 0o7645 result after final fetch (oracle: A=0o77775)");
}

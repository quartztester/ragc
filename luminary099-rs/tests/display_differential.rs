//! Differential harness, DISPLAY_INTERFACE_ROUTINES.agc second wave (branch
//! sw-5-display): 22 more labels ported to `agc-sw-support`, each run against
//! the real LUMINARY131 rope on ragc through the FBANK window (bank 0o10,
//! entry 0o2000+off — the 0o6000+ BANK_IDX_REF path is never entered).
//!
//! Convention (same as keyrupt_differential.rs): seed era state through the
//! machine, feed the port the *exact live words* the ROM consumed, run
//! exactly the port-predicted number of steps, then compare landing PC, A,
//! and every touched cell. Ragc quirks mirrored, never patched:
//! * `TC` writes executing PC+1 into Q (`linuschr` legs assert it).
//! * `TCF Q+1` in the source decodes as `TCF 0o6742`; ragc sets PC from the
//!   12-bit data verbatim — asserted as landing PC, never stepped through.
//! * `CCS` lands the *next* instruction (or the one after it) via PC skip;
//!   several arms land adjacent-label entries (PERFCHEK+0→GOANIDLE,
//!   GOANIDLE TS-clamp→ISITN00, REST -0→RESTSLEP, LINUSCHR DSPLOCK
//!   -0→PROCEED). Step counts distinguish entry-vs-jump landings.
//! * Indexed `CA/CS/AD/ADS` cells are `(word + COPINDEX)` re-decoded by
//!   ragc; vectors stay in the band where the op nibble survives (same
//!   ceiling as the witchone/copypacs ports).
//! * Legs whose MASK cells are positive patterns have structurally
//!   unreachable CCS neg/-0 arms; ports model them with sentinel pc, no
//!   vector can reach them (documented per routine).

use agc_sw_support::*;
use luminary099_rs::addr::*;
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

fn build_cpu() -> AgcCpu<'static> {
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let downrupt = Box::leak(Box::new(NoPeriph));
    let dsky = Box::leak(Box::new(NoPeriph));
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, downrupt, dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.rupt = 0;
    cpu
}

fn oct(v: usize) -> String {
    if v == 0 {
        return "0o00000".into();
    }
    let mut d = Vec::new();
    let mut x = v;
    while x != 0 {
        d.push((b'0' + (x & 7) as u8) as char);
        x >>= 3;
    }
    let mut s = String::from("0o");
    for c in d.iter().rev() {
        s.push(*c);
    }
    s
}

fn window(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.write(0o4, bank << 10);
}

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {}:{}",
            oct(entry as usize + j),
            oct(*w as usize)
        );
    }
}

fn run_n(mut cpu: AgcCpu<'static>, entry: u16, n: u8) -> AgcCpu<'static> {
    cpu.update_pc(entry);
    for _ in 0..n {
        cpu.step();
    }
    cpu
}

/// Fresh windowed CPU with the label's rope pinned and RAM cells seeded.
fn setup(entry: u16, rom: &[u16], seeds: &[(usize, u16)]) -> AgcCpu<'static> {
    let mut cpu = build_cpu();
    window(&mut cpu, DISPLAY_BANK);
    pin_rom(&mut cpu, entry, rom);
    for (c, v) in seeds {
        cpu.write(*c, *v);
    }
    cpu
}

/// Live read of fixed-visible pool/data cells under the window (values the
/// ROM itself would consume).
fn pool(cells: &[usize]) -> Vec<u16> {
    let mut cpu = build_cpu();
    window(&mut cpu, DISPLAY_BANK);
    cells.iter().map(|c| cpu.read(*c)).collect()
}

// ---------------------------------------------------------------------------

const ENDOUT_ROPE: [u16; 7] = [0o54161, 0o30100, 0o74101, 0o10000, 0o13322, 0o13430, 0o13414];

#[test]
fn endout_port_matches_rom() {
    let oct60000 = pool(&[OCT60000_CELL])[0];
    // (a_in, FLAGWRD4 word): +0/neg CCS arms (pos/-0 unreachable — the
    // OCT 60000 cell caps the AND result at 0 or a bit14-inverted negative)
    // and both TS clamp arms driven straight from A.
    for (a_in, flagwrd4) in [
        (0o000001u16, 0o00000u16),
        (0o12345, 0o00000),
        (0o00001, 0o20000), // pos mask arm -> TCF TIMECHEK (OCT60000 keeps bit13)
        (0o177777, 0o40000), // neg mask arm
        (0o00000, 0o77777),
        (0o40000, 0o00000),  // TS +1 clamp (skips CA FLAGWRD4)
        (0o100000, 0o40000), // TS -2 clamp
    ] {
        let mut cpu = setup(ENDOUT, &ENDOUT_ROPE, &[(FLAGWRD4, flagwrd4)]);
        cpu.write(REG_A, a_in);
        let p = endout(a_in, flagwrd4, oct60000);
        let mut cpu = run_n(cpu, ENDOUT, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "a_in={} flagwrd4={}",
            oct(a_in as usize),
            oct(flagwrd4 as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a, "A a_in={}", oct(a_in as usize));
        assert_eq!(cpu.read(OUTHERE), p.outhere);
    }
}

#[test]
fn oktoent_termate_proceed_ports_match_rom() {
    let [two, zero, one, oct60000] = pool(&[TWO_CELL, ZERO_CELL, ONE_CELL, OCT60000_CELL])[..]
        .try_into()
        .unwrap();
    // CAF pool constants then the full ENDOUT chain (both FLAGWRD4 arms).
    for flagwrd4 in [0o00000u16, 0o40000u16] {
        let oktoent_rope = [0o34752u16]
            .into_iter()
            .chain(ENDOUT_ROPE)
            .collect::<Vec<_>>();
        let cases: [(u16, &[u16], EndoutOut); 3] = [
            (OKTOENT, &oktoent_rope, oktoent(two, flagwrd4, oct60000)),
            (TERMATE, &[0o34755, 0o13313], termate(zero, flagwrd4, oct60000)),
            (PROCEED, &[0o34753, 0o13313], proceed(one, flagwrd4, oct60000)),
        ];
        for (entry, rope, p) in cases {
            let mut cpu = setup(entry, rope, &[(FLAGWRD4, flagwrd4)]);
            let mut cpu = run_n(cpu, entry, p.steps);
            assert_eq!(
                cpu.read(REG_Z),
                p.pc,
                "entry={} flagwrd4={}",
                oct(entry as usize),
                oct(flagwrd4 as usize)
            );
            assert_eq!(cpu.read(REG_A), p.a);
            assert_eq!(cpu.read(OUTHERE), p.outhere);
        }
    }
}

#[test]
fn timechek_port_matches_rom() {
    let [oct37776, one, m2sec] = pool(&[OCT37776_CELL, ONE_CELL, M2SEC_CELL])[..]
        .try_into()
        .unwrap();
    // (packed timer seed, PRIOTIME word): TIME1 = 0 -> CS = -0.
    // (0,1) -> pos arm; (2,0)/(2,1)/(0,77777) -> neg arm; (0,0) -> -0 arm.
    // +0 arm unreachable: s16a with ragc's end-around carry can never
    // produce +0 from (complement-of-TIME1, cell) pairs (documented).
    let mut legs = vec![];
    for (packed, priotime) in [
        (0u32, 0o00000u16),
        (0, 0o00001),
        (2, 0o00000),
        (2, 0o00001),
        (0, 0o77777),
        (0x1000, 0o40000),
    ] {
        let mut cpu = setup(
            TIMECHEK,
            &[
                0o40025, 0o61164, 0o10000, 0o40000, 0o67734, 0o64753, 0o63571, 0o00006, 0o62545,
                0o13430,
            ],
            &[(PRIOTIME, priotime)],
        );
        cpu.fetch_timers().set_timer1_packed(packed);
        let time1 = cpu.read(TIME1);
        let priotime_word = cpu.read(PRIOTIME);
        let p = timechek(time1, priotime_word, oct37776, one, m2sec);
        legs.push(p.pc);
        let mut cpu = run_n(cpu, TIMECHEK, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "packed={packed} priotime={}",
            oct(priotime as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
    }
    // both BZMF legs must appear across the matrix
    assert!(legs.contains(&0o2545) && legs.contains(&0o3430), "{legs:?}");
}

#[test]
fn markret_port_matches_rom() {
    let six = pool(&[SIX_CELL])[0];
    for flagwrd4 in [0o00000u16, 0o77777, 0o40111, 0o177777, 0o40000] {
        let mut cpu = setup(
            MARKRET,
            &[0o46245, 0o70100, 0o00004, 0o54100, 0o00003, 0o13336],
            &[(FLAGWRD4, flagwrd4)],
        );
        let p = markret(six, flagwrd4);
        let mut cpu = run_n(cpu, MARKRET, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "flagwrd4={}",
            oct(flagwrd4 as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
        assert_eq!(cpu.read(FLAGWRD4), p.flagwrd4);
    }
}

#[test]
fn markover_port_matches_rom() {
    let [minus1, prio30] = pool(&[MINUS1_CELL, PRIO30_CELL])[..]
        .try_into()
        .unwrap();
    // +0 (-> NORMRET entry) and pos (-> TCF NORMBNCH) arms; PRIO30 is a
    // positive pattern so the mid-NORMRET adjacency arms stay unreachable.
    for flagwrd4 in [0o00000u16, 0o77777, 0o00040] {
        let mut cpu = setup(
            MARKOVER,
            &[0o37752, 0o54161, 0o30100, 0o74355, 0o10000, 0o13062],
            &[(FLAGWRD4, flagwrd4)],
        );
        let p = markover(minus1, flagwrd4, prio30);
        assert_ne!(
            p.pc,
            0xFFFF,
            "PRIO30 cell went negative: {}",
            oct(prio30 as usize)
        );
        let mut cpu = run_n(cpu, MARKOVER, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "flagwrd4={}",
            oct(flagwrd4 as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
        assert_eq!(cpu.read(OUTHERE), p.outhere);
    }
}

#[test]
fn normret_port_matches_rom() {
    let [bits511, bits410, oct50, prio15] =
        pool(&[BITS5_11_CELL, BITS4_10_CELL, OCT50_CELL, PRIO15_CELL])[..]
            .try_into()
            .unwrap();
    // (flagwrd4, ebanktem, nvsave): all three TCF legs, the BZF ENDRET leg
    // (+0 and -0 edges of NVSAVE) and the NOVAC leg.
    let mut legs = vec![];
    for (flagwrd4, ebanktem, nvsave) in [
        (0o2020u16, 0o0000u16, 0o0000u16), // pos mask1 -> MARKWAKE
        (0o1010, 0o0000, 0o0000),          // mask1 +0, mask2 pos -> NORMWAKE
        (0o0000, 0o0050, 0o0000),          // mask3 pos -> TCF ENDRET
        (0o0000, 0o0000, 0o0000),          // NVSAVE +0 -> BZF ENDRET
        (0o0000, 0o0000, 0o77777),         // NVSAVE -0 -> BZF ENDRET
        (0o0000, 0o0000, 0o00001),         // -> CAF PRIO15/INHINT/TC NOVAC
    ] {
        let mut cpu = setup(
            NORMRET,
            &[
                0o30100, 0o73525, 0o10000, 0o13024, 0o30100, 0o73526, 0o10000, 0o13334, 0o31071,
                0o74771, 0o10000, 0o13336, 0o30371, 0o00006, 0o13336, 0o35025, 0o00004, 0o05072,
            ],
            &[
                (FLAGWRD4, flagwrd4),
                (EBANKTEM, ebanktem),
                (NVSAVE, nvsave),
            ],
        );
        let p = normret(flagwrd4, bits511, bits410, ebanktem, oct50, nvsave, prio15);
        legs.push(p.pc);
        let mut cpu = run_n(cpu, NORMRET, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "fw={} eb={} nv={}",
            oct(flagwrd4 as usize),
            oct(ebanktem as usize),
            oct(nvsave as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
    }
    assert_eq!(legs, vec![0o3024, 0o3334, 0o3336, 0o3336, 0o3336, 0o5072]);
}

#[test]
fn marsleep_isitprio_rest_ports_match_rom() {
    let [bits511, itismask] = pool(&[BITS5_11_CELL, ITISMASK_CELL])[..]
        .try_into()
        .unwrap();
    // MARSLEEP: both reachable arms (+0 -> GOSLEEPS, pos -> ENDOFJOB).
    for flagwrd4 in [0o00000u16, 0o00020u16] {
        let mut cpu = setup(
            MARSLEEP,
            &[0o30100, 0o73525, 0o10000, 0o15155, 0o12755],
            &[(FLAGWRD4, flagwrd4)],
        );
        let p = marsleep(flagwrd4, bits511);
        let mut cpu = run_n(cpu, MARSLEEP, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "fw={}",
            oct(flagwrd4 as usize)
        );
    }
    // ISITPRIO: mask=0 -> BZF PRIOBORT; negative FLAGWRD4 keeps bit14
    // through mask_mem -> negative (non-zero) mask result -> BZF *not*
    // taken (ragc bzf arms only on +0/-0, mirrored).
    for flagwrd4 in [0o00000u16, 0o40040u16, 0o177777u16, 0o00040u16] {
        let cpu = setup(
            ISITPRIO,
            &[0o30100, 0o73267, 0o00006, 0o12576, 0o15155],
            &[(FLAGWRD4, flagwrd4)],
        );
        let p = isitprio(flagwrd4, itismask);
        let mut cpu = run_n(cpu, ISITPRIO, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "fw={}",
            oct(flagwrd4 as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
    }
    // REST: all four CCS arms of the raw CADRSTOR cell; the -0 arm lands on
    // RESTSLEP one step earlier than the +0 arm's TCF landing.
    let mut arms = vec![];
    for cadrstor in [0o00000u16, 0o00001, 0o40000, 0o77777] {
        let cpu = setup(
            REST_ENTRY,
            &[0o11041, 0o15155, 0o13252, 0o15155],
            &[(CADRSTOR, cadrstor)],
        );
        let p = rest(cadrstor);
        arms.push((p.pc, p.steps));
        let mut cpu = run_n(cpu, REST_ENTRY, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "cadrstor={}",
            oct(cadrstor as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
    }
    assert_eq!(
        arms,
        vec![(0o3252, 2), (0o5155, 2), (0o5155, 2), (0o3252, 1)]
    );
}

#[test]
fn isitn00_port_matches_rom() {
    let low7 = pool(&[LOW7_CELL])[0];
    // copindex shifts the NVWORD cell: 0o367 -> 0o370 (seed both).
    let mut legs = vec![];
    for (idx, base, w) in [
        (0o0000u16, NVWORD_BASE, 0o00000u16), // mask 0 -> FLASHSUB
        (0o0000, NVWORD_BASE, 0o177777),      // -> ENDOFJOB
        (0o0001, NVWORD_BASE + 1, 0o00001),   // shifted cell, -> ENDOFJOB
        (0o0001, NVWORD_BASE + 1, 0o00000),   // shifted cell, -> FLASHSUB
        (0o0000, NVWORD_BASE, 0o77777),       // -0 cell edge, mask != 0
    ] {
        let mut cpu = setup(
            ISITN00,
            &[0o50164, 0o30367, 0o76077, 0o00006, 0o13261, 0o15155],
            &[(COPINDEX, idx), (base, w)],
        );
        let at = cpu.read((s15_idx(0o30367, idx) & 0o7777) as usize);
        let p = isitn00(idx, at, low7);
        assert_eq!(p.cell, base);
        legs.push(p.pc);
        let mut cpu = run_n(cpu, ISITN00, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "idx={} w={}",
            oct(idx as usize),
            oct(w as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
    }
    assert!(legs.contains(&0o3261) && legs.contains(&0o5155));
}

#[test]
fn perfchek_goanidle_ports_match_rom() {
    let [bit5, bit4, bit6] = pool(&[BIT5_CELL, UPLOCBIT_CELL, BIT6_CELL])[..]
        .try_into()
        .unwrap();
    // PERFCHEK: pos -> 1STOR2ND (TCF runs, 4 steps); +0 -> GOANIDLE entry
    // (3 steps, nothing runs on the leg).
    let mut legs = vec![];
    for tempor2 in [0o177757u16, 0o177777u16] {
        let cpu = setup(
            PERFCHEK,
            &[0o34747, 0o70160, 0o10000, 0o13164],
            &[(TEMPOR2, tempor2)],
        );
        let p = perfchek(tempor2, bit5);
        legs.push(p.pc);
        let mut cpu = run_n(cpu, PERFCHEK, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "t2={}",
            oct(tempor2 as usize)
        );
    }
    assert!(legs.contains(&0o3142) && legs.contains(&0o3164));
    // GOANIDLE: L1 pos, L2 pos, L3 TS-clean, L3 TS-clamp (lands the
    // adjacent ISITN00 entry one step early).
    for (tempor2, idx, flsh) in [
        (0o177777u16, 0o0000u16, 0o00000u16), // TEMPOR2 has BIT4 -> FLASHSUB
        (0o00000, 0, 0),                      // ~T2 & BIT6 pos -> TCF ISITN00
        (0o00040, 0, 0o00001),                // L3 clean -> TS + TCF ENDIT
        (0o00040, 0o0001, 0o40000),           // L3 TS +1 clamp -> ISITN00 @9
        (0o00040, 0, 0o100000),               // L3 TS -2 clamp -> ISITN00 @9
    ] {
        let mut cpu = setup(
            GOANIDLE,
            &[
                0o34750, 0o70160, 0o10000, 0o13261, 0o40160, 0o74746, 0o10000, 0o13156, 0o50164,
                0o30372, 0o54157, 0o13354,
            ],
            &[(TEMPOR2, tempor2), (COPINDEX, idx)],
        );
        let cell = (s15_idx(0o30372, idx) & 0o7777) as usize;
        cpu.write(cell, flsh);
        let flsh_at = cpu.read(cell);
        let p = goanidle(tempor2, bit4, bit6, idx, flsh_at);
        let mut cpu = run_n(cpu, GOANIDLE, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "t2={} idx={} flsh={}",
            oct(tempor2 as usize),
            oct(idx as usize),
            oct(flsh as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
        if p.steps >= 10 {
            assert_eq!(cpu.read(COPMPAC), p.copmpac, "COPMPAC t2={}", oct(tempor2 as usize));
        }
    }
}

#[test]
fn stor2nd_port_matches_rom() {
    let [bit13, bit12, v97n00, v50n00] =
        pool(&[BIT13_CELL, BIT12_CELL, V97N00_CELL, V50N00_CELL])[..]
            .try_into()
            .unwrap();
    // (tempor2, copindex, dspflg word), legs pinned by an 18-step trace of
    // the real ROM. Ragc quirks mirrored by the port: CCS pos arm lands on
    // GOANIDLE with the a-1 A quirk; ADS is a 11-bit-k read-then-write RAM
    // op; ragc bzmf tests the raw A so BIT13-overflowed sums and -0 jump to
    // MARKPERF; the BZF-taken leg runs the V50PASTE chain (`CA V50N00 /
    // TCF NV50DSP`), hence 14 steps.
    let mut legs = vec![];
    let mut mutation_differs = false;
    for (tempor2, idx, dspflg) in [
        (0o177777u16, 0o0000u16, 0o00000u16), // BIT13 set -> GOANIDLE @4
        (0o00000u16, 0o0000, 0o00000),        // +/-0 edge: a2 = 10000 -> @14
        (0o00000, 0o0001, 0o07774),           // shifted cell, mask set -> @15
        (0o00000, 0o0000, 0o00777),           // edge: BIT12 bit clear -> @14
        (0o00000, 0o0000, 0o04000),           // edge: BIT12 bit set -> full @15
        (0o00000, 0o0000, 0o40003),           // negative sum -> BZMF @9
        (0o00000, 0o0000, 0o77777),           // -0 + 10000 = 10000 -> @14
        (0o00000, 0o0000, 0o37777),           // max positive sum -> full @15
    ] {
        let mut cpu = setup(
            STOR2ND,
            &[
                0o30160, 0o74737, 0o10000, 0o13142, 0o34737, 0o50164, 0o27067, 0o22007, 0o00006,
                0o62441, 0o74740, 0o00006, 0o13204, 0o41066, 0o63542, 0o13121,
            ],
            &[
                (TEMPOR2, tempor2),
                (COPINDEX, idx),
                (NVWORD1, 0o00000),
                (REG_L, 0o12345),
            ],
        );
        // ADS is a RAM op: ragc masks its k with DATA_MASK_RAM = 0o1777.
        let cell = (s15_idx(0o27067, idx) & 0o1777) as usize;
        cpu.write(cell, dspflg);
        let at = cpu.read(cell);
        let p = stor2nd(tempor2, bit13, idx, at, bit12, cpu.read(NVWORD1), v97n00, v50n00);
        if dspflg == 0o07774 {
            // Mutation check (SOFTWARE_REWRITE SAMPTIME idiom): feeding the
            // port a DSPFLG word off by one must change the prediction —
            // a port ignoring ADS's operand would silently "pass".
            let m = stor2nd(
                tempor2, bit13, idx, at + 1, bit12, cpu.read(NVWORD1), v97n00, v50n00,
            );
            mutation_differs = m.dspflg != p.dspflg;
        }
        if tempor2 == 0o177777 {
            // Zeroing TEMPOR2 must flip the leg (GOANIDLE -> continue): a
            // port that dropped CA TEMPOR2 would predict the same for both.
            let m = stor2nd(0, bit13, idx, at, bit12, cpu.read(NVWORD1), v97n00, v50n00);
            assert!(
                (m.pc, m.steps) != (p.pc, p.steps) && (p.pc, p.steps) == (0o3142, 4),
                "BIT13 leg must depend on TEMPOR2"
            );
        }
        legs.push((p.pc, p.steps));
        let mut cpu = run_n(cpu, STOR2ND, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "t2={} idx={} dsp={}",
            oct(tempor2 as usize),
            oct(idx as usize),
            oct(dspflg as usize)
        );
        assert_eq!(
            cpu.read(REG_A),
            p.a,
            "A t2={} dsp={}",
            oct(tempor2 as usize),
            oct(dspflg as usize)
        );
        if p.steps > 4 {
            assert_eq!(cpu.read(cell), p.dspflg, "ADS read-then-write");
            assert_eq!(cpu.read(REG_L), p.l, "ZL zeroes L (LXCH -> REG_ZERO)");
        } else {
            assert_eq!(cpu.read(REG_L), 0o12345, "L untouched before ZL");
        }
    }
    assert_eq!(
        legs,
        vec![
            (0o3142, 4),
            (0o3121, 14),
            (0o3121, 15),
            (0o3121, 14),
            (0o3121, 15),
            (0o2441, 9),
            (0o3121, 14),
            (0o3121, 15),
        ]
    );
    assert!(mutation_differs, "mutated DSPFLG input must change the prediction");
}

#[test]
fn linuschr_port_matches_rom() {
    let bit14 = pool(&[BIT14_CELL])[0];
    // (PLAYTEM4, PLAYTEM3, cadrflsh word, DSPLOCK word): pos CCS arm ->
    // TCF 0o6742 (ragc decodes the Q+1 word verbatim, never stepped);
    // +0 -> BZF not taken -> TC Q (Q := 0o3407 ragc quirk); BZF taken ->
    // CCS DSPLOCK arms: pos -> TC ENDOFJOB, +0/neg -> TC Q (Q := 0o3412),
    // -0 -> PROCEED entry adjacency (no TC runs).
    let mut legs = vec![];
    for (p4, p3, flsh, dsplock) in [
        (0o00000u16, 0o0000u16, 0o00000u16, 0o00000u16), // ~P4 keeps BIT14 -> 0o6742
        (0o20000, 0o00000, 0o00002, 0o00000),            // a2 != 0 -> TC Q @3407
        (0o20000, 0o77777, 0o00000, 0o00001),            // a2=0, dsplock pos -> 5155
        (0o20000, 0o77777, 0o00000, 0o00000),            // +0 -> TC Q @3412
        (0o20000, 0o77777, 0o00000, 0o40000),            // neg -> PROCEED head @3412
        (0o20000, 0o77777, 0o00000, 0o77777),            // -0 -> mid-PROCEED @3413
    ] {
        let mut cpu = setup(
            LINUSCHR,
            &[
                0o40160, 0o74736, 0o10000, 0o16742, 0o40157, 0o50164, 0o60372, 0o00006, 0o13407,
                0o00002, 0o11011, 0o05155, 0o00002,
            ],
            &[
                (TEMPOR2, p4),
                (COPMPAC, p3),
                (COPINDEX, 0o0000),
                (CADRFLSH, flsh),
                (DSPLOCK, dsplock),
                (REG_Q, 0o00777),
            ],
        );
        let at = cpu.read((s15_idx(0o60372, 0) & 0o7777) as usize);
        let p = linuschr(p4, bit14, p3, 0, at, dsplock);
        legs.push((p.pc, p.q));
        let mut cpu = run_n(cpu, LINUSCHR, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "p4={} p3={} flsh={} dsp={}",
            oct(p4 as usize),
            oct(p3 as usize),
            oct(flsh as usize),
            oct(dsplock as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
        let q = cpu.read(REG_Q) as i32;
        // sw-111: legs whose tail is `TC Q` leave Q inert (stock guard,
        // agc_engine.c:2628); legs ending in TC <non-2> still park pc+1.
        // The port encodes which is which (q == -1 => never written).
        if p.q >= 0 {
            assert_eq!(q, p.q, "park-or-inert per port leg");
        } else {
            assert_eq!(q, 0o00777, "Q must be untouched on this leg");
        }
    }
    assert_eq!(legs[0], (0o6742, -1));
    // sw-111: `TC Q` @0o3406 targets cell 2 == RegQ -> stock parks
    // nothing (agc_engine.c:2628); the 0o777 seed survives.
    assert_eq!(legs[1], (0o0002, 0o777));
    assert_eq!(legs[5], (0o3413, -1));
}

#[test]
fn loaditis_port_matches_rom() {
    let low7 = pool(&[LOW7_CELL])[0];
    // INDEX COPMPAC / CA NVWORD / MASK LOW7 / COM / AD NOUNREG:
    // nounreg = 1 with mask -0 gives ones-complement zero -> BZF OKTOENT;
    // nounreg = 0 leaves A negative -> TCF PINBRNCH.
    let mut legs = vec![];
    for (idx, nv, nounreg) in [
        (0o0000u16, 0o77777u16, 0o00001u16), // -> OKTOENT @7
        (0o0000, 0o77777, 0o00000),          // -> PINBRNCH @8
        (0o0001, 0o00000, 0o00000),          // shifted cell, mask 0 -> COM -0
        (0o0001, 0o00001, 0o00001),          // mask 1 -> COM -> ... -> PINBRNCH
    ] {
        let cell = (s15_idx(0o30367, idx) & 0o7777) as usize;
        let mut cpu = setup(
            LOADITIS,
            &[0o50157, 0o30367, 0o76077, 0o40000, 0o60155, 0o00006, 0o13312, 0o13051],
            &[(COPMPAC, idx), (cell, nv), (NOUNREG, nounreg)],
        );
        let p = loaditis(idx, cpu.read(cell), low7, cpu.read(NOUNREG));
        assert_eq!(p.cell, cell);
        legs.push(p.pc);
        let mut cpu = run_n(cpu, LOADITIS, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "idx={} nv={} nu={}",
            oct(idx as usize),
            oct(nv as usize),
            oct(nounreg as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
    }
    assert!(legs.contains(&0o3312) && legs.contains(&0o3051));
}

#[test]
fn nvdsp_family_ports_match_rom() {
    let [one, v50n00] = pool(&[ONE_CELL, V50N00_CELL])[..].try_into().unwrap();
    // NVDSP1: AD ONE / TC NVMONOPT (zero edge of AD on -1).
    for a_in in [0o177777u16, 0o00005u16] {
        let mut cpu = setup(NVDSP1, &[0o64753, 0o04155], &[]);
        cpu.write(REG_A, a_in);
        let p = nvdsp1(a_in, one);
        let mut cpu = run_n(cpu, NVDSP1, p.steps);
        assert_eq!(cpu.read(REG_Z), p.pc, "a={}", oct(a_in as usize));
        assert_eq!(cpu.read(REG_A), p.a);
    }
    // NV50DSP: TC NVMONOPT (A passthrough).
    let mut cpu = setup(NV50DSP, &[0o04155], &[]);
    cpu.write(REG_A, 0o12345);
    let p = nv50dsp(0o12345);
    let mut cpu = run_n(cpu, NV50DSP, p.steps);
    assert_eq!(cpu.read(REG_Z), p.pc);
    assert_eq!(cpu.read(REG_A), p.a);
    // V50PASTE: CAF V50N00 / TCF NV50DSP / TC NVMONOPT (full chain).
    let mut cpu = setup(V50PASTE, &[0o33501, 0o13121], &[]);
    pin_rom(&mut cpu, NV50DSP, &[0o04155]);
    let p = v50paste(v50n00);
    let mut cpu = run_n(cpu, V50PASTE, p.steps);
    assert_eq!(cpu.read(REG_Z), p.pc);
    assert_eq!(cpu.read(REG_A), p.a);
}

#[test]
fn unsetr1_immedret_ports_match_rom() {
    // UNSETR1: the INDEX applies to CS BIT3 (pool cell 0o4751 + idx); the
    // MASK/TS hit R1SAVE @0o1073 plain. TS clamp bands unreachable.
    let zero_cell = pool(&[ZERO_CELL])[0];
    for idx in [0o0000u16, 0o0001] {
        for r1save in [0o00000u16, 0o77777, 0o40777] {
            let cell = (s15_idx(0o44751, idx) & 0o7777) as usize;
            let mut cpu = setup(
                UNSETR1,
                &[0o50164, 0o44751, 0o71073, 0o55073, 0o34755, 0o04727],
                &[(COPINDEX, idx), (R1SAVE, r1save)],
            );
            let bit3_at = cpu.read(cell);
            let p = unsetr1(bit3_at, r1save, idx, zero_cell);
            let mut cpu = run_n(cpu, UNSETR1, p.steps);
            assert_eq!(
                cpu.read(REG_Z),
                p.pc,
                "idx={} r1={}",
                oct(idx as usize),
                oct(r1save as usize)
            );
            assert_eq!(cpu.read(REG_A), p.a);
            assert_eq!(cpu.read(R1SAVE), p.r1save);
        }
    }
    // IMMEDRET: INDEX COPINDEX / AD CADRFLSH / TCF BANKJUMP.
    for (idx, a_in) in [(0o0000u16, 0o00000u16), (0o0001, 0o12345), (0o0000, 0o177777)] {
        let cell = (s15_idx(0o60372, idx) & 0o7777) as usize;
        let mut cpu = setup(
            IMMEDRET,
            &[0o50164, 0o60372, 0o14640],
            &[(COPINDEX, idx), (CADRFLSH + idx as usize, 0o00002)],
        );
        cpu.write(REG_A, a_in);
        let p = immedret(a_in, idx, cpu.read(cell));
        assert_eq!(p.cell, cell);
        let mut cpu = run_n(cpu, IMMEDRET, p.steps);
        assert_eq!(
            cpu.read(REG_Z),
            p.pc,
            "idx={} a={}",
            oct(idx as usize),
            oct(a_in as usize)
        );
        assert_eq!(cpu.read(REG_A), p.a);
    }
}

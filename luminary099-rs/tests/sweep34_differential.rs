//! sw-32 REAL-LOGIC batch-3 differential tests: eight self-contained
//! roots (picker size tier 4..8), widened BEYOND bank 0o21 (`scripts/rom_locate.py
//! --symtab`, all SELFCHECK-OK against the .agc opcode classes):
//! * `CHKMINTJ`  @b17:0o3656 TJET_LAW: AD -TJMIN (in-window ROM 0o3775) /
//!   EXT BZMF COASTTJ (0o3455, raw A, no park) / AD TJMIN / TCF RETURNTJ
//! * `MAXJETS`   @b17:0o3373 TJET_LAW: CAF TWO / ADS ADRSDIF2 / CAF FOUR /
//!   TCF TJCALC (0o3402)
//! * `RADLITES`  @b25:0o3612 P20-P25: CS BIT5 / AD ITEMP1 / CCS A four
//!   bands (pos/zero/neg/-0), -0 lands raw PC 0o3620, never executed
//! * `VLIGHT`    @b25:0o3646 P20-P25: RAW-A TS-first root with BOTH clamp
//!   arms live (skip skips only CA VLITE; TS L then scans the clamped A)
//! * `ENDSUMS`   @b43:0o3152 EXTENDED_VERBS (Comanche055 SHARED-VERBATIM):
//!   EXT BZF (disasm extb path: cls1 with ec = BZF, not TCF!) + TC park
//! * `VERIFYMK`  @b7:0o2443 AOTMARK: ragc `mask` s15-port caps A at
//!   0o37777 (CCS neg/-0 bands DEAD, no vectors); pos lands raw TCF
//!   0o2450, zero the executed `TCF VACSTOR` 0o2525.
//! * `USEVF`     @b33:0o3426 SERVICER: ONE-SHOT INDEX fold, CA k-mask 12
//!   bits, loads LRWVFZ + VSELECT*, TCF lands WSTOR 0o3432
//! * `TJZERO`    @b21:0o3775 SPS_BACK-UP: pool CA ZERO + raw TCF operand
//!   0o3657 (POSTHRST+1 NDX word, NEVER executed), 2 steps
//! * `NEGTHRST`  @b21:0o3767 SPS_BACK-UP: pool CS HALF + same raw landing
//! ragc quirks mirrored, never patched: ccs bands per instr/cf.rs; EXT
//! BZF/BZMF raw-A tests, no park; `tc` parks own+1; pool/ROM operands read
//! LIVE; ONE-SHOT INDEX fold (idx_val clears at the next fetch); TS stores
//! pre-clamp wr15(A); get_kaddr_ram 11-bit cell mask; hex printed next to
//! octal throughout.

use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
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

fn o(v: usize) -> String {
    format!("0o{:06o}/0x{:04X}", v & 0o177777, (v & 0xFFFF) as u16)
}

fn cpu() -> AgcCpu<'static> {
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(
        ragc_ropes::LUMINARY131_ROPE,
        Box::leak(Box::new(NoPeriph)),
        Box::leak(Box::new(NoPeriph)),
        tx,
    );
    let mut c = AgcCpu::new(mm);
    c.rupt = 0;
    c
}

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {}: want {}",
            o(entry as usize + j),
            o(*w as usize)
        );
    }
}

/// FBANK window for a binsource bank, entry pinned, Q/A seeded, PC set.
fn win(bank: u16, entry: u16, words: &[u16], a0: u16) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, bank << 10);
    pin_rom(&mut c, entry, words);
    c.write(REG_A, a0);
    c.write(REG_Q, 0o05671);
    c.update_pc(entry);
    c
}

/// Superbank bank 0o43 (binsource row 35): I/O 0o07 with the UNSHIFTED
/// 0o100 bit, then FBANK cell 0o4 = (bank - 0o10) << 10.
fn win43(entry: u16, words: &[u16], a0: u16) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write_io(0o7, 0o000100);
    c.write(0o4, (0o43 - 0o10) << 10);
    pin_rom(&mut c, entry, words);
    c.write(REG_A, a0);
    c.write(REG_Q, 0o05671);
    c.update_pc(entry);
    c
}

// ---------------------------------------------------------------- CHKMINTJ

/// `CHKMINTJ` @b17:0o3656. EXT BZMF tests the RAW A (`0 < a < 0x8000`
/// falls through), lands 0o3455 (COASTTJ) with no park; fall-through
/// lands the RETURNTJ cell 0o3521. AD operands are IN-WINDOW ROM cells
/// 0o3775/0o3774 read LIVE. Both legs must be exercised (asserted).
#[test]
fn chkmintj_diff() {
    let mut taken = 0;
    let mut fall = 0;
    for a0 in [0u16, 0o37777, 0o40000, 0o12345, 0o100000, 0o177777, 0o1, 0o77777] {
        let mut c = win(
            0o17,
            0o3656,
            &[0o63775, 0o6, 0o63455, 0o63774, 0o13521],
            a0,
        );
        let negtjmin = c.read(0o3775); // live windowed ROM
        let tjmin = c.read(0o3774); // live windowed ROM
        let (a, z, steps) = chkmintj(a0, negtjmin, tjmin);
        if z == 0o03455 {
            taken += 1;
        } else {
            fall += 1;
        }
        for _ in 0..steps {
            c.step();
        }
        assert_eq!(c.read(REG_A), a, "A (a0 {})", o(a0 as usize));
        assert_eq!(c.read(REG_Z), z, "Z leg (a0 {})", o(a0 as usize));
        assert_eq!(c.read(REG_Q), 0o05671, "BZMF must not park (a0 {})", o(a0 as usize));
    }
    assert!(taken >= 1 && fall >= 1, "legs: taken {taken} fall {fall}");
}

// ----------------------------------------------------------------- MAXJETS

/// `MAXJETS` @b17:0o3373. CAF TWO/FOUR read pool 0o4752/0o4751 LIVE; ADS
/// through the 11-bit port (cell 0o1743 = ADRSDIF2) stores the ones-
/// complement SUM; the CAF FOUR then overwrites A. TCF lands 0o3402.
#[test]
fn maxjets_diff() {
    for seed in [0u16, 0o12345, 0o77777, 0o10000] {
        let mut c = win(0o17, 0o3373, &[0o34752, 0o27743, 0o34751, 0o13402], 0o40000);
        let two = c.read(0o4752); // live pool TWO
        let four = c.read(0o4751); // live pool FOUR
        c.write(0o1743, seed); // ADRSDIF2
        let (stored, a, z) = maxjets(two, four, seed);
        for _ in 0..4 {
            c.step();
        }
        assert_eq!(c.read(0o1743), stored, "ADRSDIF2 after ADS (seed {})", o(seed as usize));
        assert_eq!(c.read(REG_A), a, "A final = CAF FOUR (seed {})", o(seed as usize));
        assert_eq!(c.read(REG_Z), z, "Z (TCF TJCALC) (seed {})", o(seed as usize));
        assert_eq!(z, 0o03402, "TJCALC cell");
    }
}

// ---------------------------------------------------------------- RADLITES

/// `RADLITES` @b25:0o3612. CCS A on `a2 = ~se(BIT5) + C(ITEMP1)`:
/// -0 seeds (`itemp1 = 0xFFFF - a1`) land raw PC 0o3620 (NEVER executed,
/// 3 steps); negative (junk ITEMP1 0) runs `TCF RRTRKF` -> Z := 0o4570;
/// positive (itemp1 one past -0) runs CS ONE + TCF VLIGHT -> Z := 0o3646.
/// The zero band is vector-unreachable (ragc `ad` wraps 0x10000 to 1).
#[test]
fn radlites_diff() {
    let mut probe = cpu();
    let a1 = !rd15(probe.read(0o4747)); // ~se(BIT5 pool word)
    for (tag, itemp1) in [
        ("neg", 0u16),
        ("-0", !a1),
        ("pos", (!a1).wrapping_add(1)),
    ] {
        let mut c = win(
            0o25,
            0o3612,
            &[0o44747, 0o60061, 0o10000, 0o44753, 0o13646, 0o14570],
            0o40000,
        );
        let bit5 = c.read(0o4747);
        let one = c.read(0o4753);
        c.write(0o61, itemp1); // ITEMP1
        let out = radlites(0o40000, bit5, one, itemp1);
        for _ in 0..out.steps {
            c.step();
        }
        assert_eq!(c.read(REG_A), out.a, "A leg {tag} (itemp1 {})", o(itemp1 as usize));
        assert_eq!(c.read(REG_Z), out.z, "Z leg {tag} (itemp1 {})", o(itemp1 as usize));
        assert_eq!(c.read(REG_Q), 0o05671, "no park leg {tag}");
    }
    // Sanity on the band targets themselves (literal, mutation-visible):
    let mut p = cpu();
    let (bit5, one) = (p.read(0o4747), p.read(0o4753));
    assert_eq!(radlites(0, bit5, one, !(!rd15(bit5))).z, 0o03620, "-0 raw PC landing");
    assert_eq!(radlites(0, bit5, one, 0).z, 0o04570, "negative lands TCF RRTRKF");
    assert_eq!(radlites(0, bit5, one, (!(!rd15(bit5))).wrapping_add(1)).z, 0o03646, "pos -> VLIGHT");
}

// ------------------------------------------------------------------ VLIGHT

/// `VLIGHT` @b25:0o3646. RAW-A TS-first: seeds with `a & 0xC000` in
/// {0x4000, 0x8000} clamp A to +1/-2, store the PRE-CLAMP word to ITEMP5,
/// skip ONLY `CA VLITE`; the `TS L` then scans the clamped value (never
/// re-arms) and CA BIT8 + TCF BOTHLITS (0o3624) run, 4 steps total.
/// Straight seeds run 5 steps with A ending at C(BIT8 pool).
#[test]
fn vlight_diff() {
    for a0 in [0o1234u16, 0o40000, 0o100000, 0o37777, 0o77777, 0o177777] {
        let mut c = win(
            0o25,
            0o3646,
            &[0o54065, 0o34751, 0o54001, 0o34744, 0o13624],
            a0,
        );
        let vlite = c.read(0o4751); // live fixed VLITE word
        let bit8 = c.read(0o4744); // live pool BIT8
        c.write(0o65, 0o31313); // ITEMP5 junk
        c.write(REG_L, 0o32323); // L junk
        let out = vlight(a0, vlite, bit8);
        for _ in 0..out.steps {
            c.step();
        }
        assert_eq!(c.read(0o65), out.itemp5, "ITEMP5 (a0 {})", o(a0 as usize));
        assert_eq!(c.read(REG_L), out.l, "L after TS L (a0 {})", o(a0 as usize));
        assert_eq!(c.read(REG_A), out.a, "A final (a0 {})", o(a0 as usize));
        assert_eq!(c.read(REG_Z), out.z, "Z (TCF BOTHLITS) (a0 {})", o(a0 as usize));
        assert_eq!(out.z, 0o03624, "BOTHLITS cell");
        // Clamp arms must actually arm for the two overflow seeds:
        if a0 == 0o40000 || a0 == 0o100000 {
            assert_eq!(out.steps, 4, "armed TS skips CA VLITE (a0 {})", o(a0 as usize));
        }
    }
}

// ----------------------------------------------------------------- ENDSUMS

/// `ENDSUMS` @b43:0o3152 (superbank row 35, Comanche055 SHARED-VERBATIM).
/// ragc disassembles the EXTEND-prefixed cls-1 word as BZF (raw A == 0 or
/// 0xFFFF takes), NOT as the TCF the bare word would decode to. Taken:
/// Z := 0o3363 (SELFCHK), 3 steps, no park. Fall: `TC STSHOSUM` parks Q
/// := own+1 = 0o3156 and lands 0o3547, 4 steps.
#[test]
fn endsums_diff() {
    let mut taken = 0;
    let mut fall = 0;
    for seed in [0u16, 0o77777, 0o1234, 0o40000] {
        let mut c = win43(0o3152, &[0o31376, 0o6, 0o13363, 0o3547], 0o40000);
        c.write(0o1376, seed); // SKEEP6
        let (a, z, park, steps) = endsums(seed);
        if park.is_none() {
            taken += 1;
        } else {
            fall += 1;
        }
        for _ in 0..steps {
            c.step();
        }
        assert_eq!(c.read(REG_A), a, "A (skeep6 {})", o(seed as usize));
        assert_eq!(c.read(REG_Z), z, "Z (skeep6 {})", o(seed as usize));
        match park {
            Some(p) => assert_eq!(
                c.read(REG_Q),
                p,
                "TC park Q (skeep6 {})",
                o(seed as usize)
            ),
            None => assert_eq!(c.read(REG_Q), 0o05671, "BZF must not park (skeep6 {})", o(seed as usize)),
        }
    }
    assert_eq!(taken, 2, "A raw 0 and 0xFFFF both take BZF");
    assert_eq!(fall, 2, "other seeds fall through to the TC");
}

// ---------------------------------------------------------------- VERIFYMK

/// `VERIFYMK` @b7:0o2443. ragc `mask` memory path ANDs through the s15
/// port (oc(A) & 0x7FFF & C(MARKSTAT)), so A lands in 0..=0o37777 and the
/// CCS negative/-0 bands are structurally DEAD (no vectors). Positive:
/// A := a-1, executed `TCF +2` -> Z := 0o2450, 4 steps. Zero: skip TCF +2,
/// `TCF VACSTOR` runs -> Z := 0o2525, 4 steps.
#[test]
fn verifymk_diff() {
    for (tag, xymark, markstat) in [
        ("pos", 0o1234u16, 0o77777u16),
        ("zero", 0o1234u16, 0u16),
        ("mask-strip", 0o77777u16, 0o37777u16),
        ("bit13", 0o10000u16, 0o17777u16),
    ] {
        let mut c = win(
            0o7,
            0o2443,
            &[0o31551, 0o71307, 0o10000, 0o12450, 0o12525],
            0o40000,
        );
        c.write(0o1551, xymark); // XYMARK
        c.write(0o1307, markstat); // MARKSTAT
        let out = verifymk(xymark, markstat);
        for _ in 0..out.steps {
            c.step();
        }
        assert_eq!(c.read(REG_A), out.a, "A leg {tag}");
        assert_eq!(c.read(REG_Z), out.z, "Z leg {tag} (xymark {} markstat {})", o(xymark as usize), o(markstat as usize));
        assert_eq!(c.read(REG_Q), 0o05671, "no park leg {tag}");
    }
    // Literal band targets (mutation-visible). Negative/-0 CCS bands are
    // structurally dead after ragc `mask` (s15 port keeps A <= 0o37777).
    assert_eq!(verifymk(0o1234, 0o77777).z, 0o02450, "pos -> TCF +2");
    assert_eq!(verifymk(0o1234, 0).z, 0o02525, "zero -> VACSTOR");
}

// ------------------------------------------------------------------- USEVF

/// `USEVF` @b33:0o3426. ONE-SHOT INDEX: only the CA word folds; the CA
/// k-field mask is 12 bits -> load cell `(0o31533 + C(0o131)) & 0o7777`.
/// TCF lands WSTOR 0o3432 (raw operand, NEVER executed), 3 steps.
#[test]
fn usevf_diff() {
    for idx in [0u16, 1, 2, 0o3] {
        let mut c = win(0o33, 0o3426, &[0o50131, 0o31533, 0o13432], 0o40000);
        c.write(0o131, idx); // VSELECT*
        let cell = s15_idx(0o31533, idx) & 0o7777;
        c.write(cell as usize, 0o12345 + idx); // LRWVFZ + i
        let seed = c.read(cell as usize); // read-back (alias-safe)
        let (a, z, steps) = usevf(idx, seed);
        for _ in 0..steps {
            c.step();
        }
        assert_eq!(c.read(REG_A), a, "A folded cell {} (idx {idx})", o(cell as usize));
        assert_eq!(c.read(REG_Z), z, "Z (TCF WSTOR) (idx {idx})");
        assert_eq!(z, 0o03432, "WSTOR label cell");
    }
}

// ------------------------------------------------------- TJZERO / NEGTHRST

/// `TJZERO` @b21:0o3775 + `NEGTHRST` @b21:0o3767: pool CA ZERO / CS HALF
/// (0o4755 / 0o4736 LIVE) then the raw `TCF POSTHRST+1` operand Z :=
/// 0o3657 (the unported POSTHRST NDX word — landed, NEVER executed). The
/// `+7` pseudo-label words at 0o3771 are the next section, not this root:
/// pinning two words and stopping at 2 steps proves the boundary.
#[test]
fn tjzero_diff() {
    let mut c = win(0o21, 0o3775, &[0o34755, 0o13657], 0o40000);
    let zero = c.read(0o4755); // live pool ZERO
    let (a, z) = tjzero(zero);
    for _ in 0..2 {
        c.step();
    }
    assert_eq!(c.read(REG_A), a, "A = CA ZERO pool");
    assert_eq!(c.read(REG_Z), z, "Z raw operand");
    assert_eq!(z, 0o03657, "POSTHRST+1 cell");
    assert_eq!(c.read(REG_Q), 0o05671, "TCF never parks");
}

#[test]
fn negthrst_diff() {
    let mut c = win(0o21, 0o3767, &[0o44736, 0o13657], 0o40000);
    let half = c.read(0o4736); // live pool HALF/BIT14
    let (a, z) = negthrst(half);
    for _ in 0..2 {
        c.step();
    }
    assert_eq!(c.read(REG_A), a, "A = ~se(HALF pool)");
    assert_eq!(c.read(REG_Z), z, "Z raw operand");
    assert_eq!(z, 0o03657, "POSTHRST+1 cell");
    assert_eq!(c.read(REG_Q), 0o05671, "TCF never parks");
}

//! sw-31 REAL-LOGIC batch-2 differential tests: seven self-contained
//! size-4..8 bank-0o21 roots resolved by SYMTAB anchoring
//! (`scripts/rom_locate.py --symtab`, SELFCHECK-OK against the .agc opcode
//! classes), extending the sw-30 tier:
//! * `POSVMAXY` @b21:0o2702 NEGVMAXY's positive twin (CS/AD/XCH/CAF-ONE
//!   straight-line, landing ZEROLSTY+3 cell)
//! * `LASTNEGY` @b21:0o2711 EXT BZMF arm lands on the ported NEGVMAXY
//! * `LASTPOSY` @b21:0o2673 EXT BZMF `+2` lands on the root's OWN
//!   `CS MAXVBITS` word @0o2700 — the in-root tail then runs to ZEROLSTY
//! * `TGOFFNOW` @b21:0o3412 pool CAF ZERO + INDEX-folded TS NEGUQ, lands
//!   DONEYET cell
//! * `NEGFIRE`  @b21:0o3716 CS ONE pool / TS DAPTREG1 / CA EDOT / TCF raw
//!   `+4` operand (0o3725, mid-PLUSFIRE, never executed)
//! * `CTRCHECK` @b21:0o3705 ragc `ccs` cell scanner, all FOUR bands live:
//!   positive chain-lands via `TCF +2` == the `TCF ZAPTJ` word, zero arm
//!   lands the first `TC Q`, negative the `TCF ZAPTJ`, -0 the SECOND `TC Q`
//! * `NEGCHECK` @b21:0o3664 the ONE-SHOT INDEX fold (idx_val clears at the
//!   next fetch, probe-proven — only the CS word folds, `CCS A` scans raw
//!   A) + the -0 arm falls through the straight-line `SETCTR` + ported
//!   `ZAPTJ` tail to `TC Q`.
//! ragc quirks mirrored, never patched: ccs bands per instr/cf.rs
//! (A := a-1 / 0 / (^a)-1 / 0, PC lands own+1/+2/+3/+4, pc cell reads
//! own+1 mid-step); EXT BZMF/TCF never park, `tc` parks own+1; pool cells
//! 0o4753/0o4755 read LIVE; windowed-ROM constants (0o2005, 0o3714+i)
//! feed the ports verbatim; TS stores pre-clamp wr15(A).

use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_Q, REG_Z};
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
            "ROM word mismatch at {:06o}/0x{:04X}: want {:06o}/0x{:04X} got {:06o}/0x{:04X}",
            entry as usize + j,
            (entry as usize + j) as u16,
            *w,
            *w,
            cpu.read(entry as usize + j),
            cpu.read(entry as usize + j)
        );
    }
}

/// ragc 15-bit ones-complement add (INDEX fold target computation).
fn s15_idx(word: u16, idx: u16) -> u16 {
    let mut r = word as u32 + idx as u32;
    if r & 0o100000 != 0 {
        r += 1;
    }
    (r & 0o77777) as u16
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

// --------------------------------------------------------------- POSVMAXY

/// `POSVMAXY` @b21:0o2702. CA/CS/XCH fold `C(0o065)`; AD MAXVBITS reads the
/// FIXED windowed-ROM cell 0o2005 (no preceding INDEX); XCH lands on
/// (0o72+i)&0o1777; CAF ONE reads pool 0o4753 LIVE.
#[test]
fn posvmaxy_diff() {
    for idx in 0..=2u16 {
        for lm in [0u16, 0o77777, 0o1234, 0o4000] {
            let mut c = win(0o21, 0o2702, &[0o050065, 0o041676, 0o062005, 0o050065, 0o056072, 0o034753, 0o013026], 0o74747);
            let one_pool = c.read(0o4753); // live
            let maxvbits = c.read(0o2005); // live windowed ROM
            c.write(0o65, idx); // ITEMP5
            let cs_k = s15_idx(0o041676, idx) & 0o7777;
            let xch_k = s15_idx(0o056072, idx) & 0o1777;
            let rupt = 0o23456u16 ^ (idx * 3);
            c.write(cs_k as usize, lm);
            c.write(xch_k as usize, rupt);
            let (a, stored, z) = posvmaxy(lm, maxvbits, rupt, one_pool);
            for _ in 0..7 {
                c.step();
            }
            assert_eq!(
                c.read(xch_k as usize),
                stored,
                "RUPTREG3 {:06o}/0x{:04X} (idx {} LATVMETR {:06o}/0x{:04X})",
                xch_k,
                xch_k,
                idx,
                lm,
                lm
            );
            assert_eq!(c.read(REG_A), a, "A after CAF ONE {:06o} (idx {})", one_pool, idx);
            assert_eq!(c.read(REG_Z), z, "Z after TCF ZEROLSTY+3");
            assert_eq!(c.read(REG_Q), 0o05671, "TCF never parks");
        }
    }
}

// ---------------------------------------------------------------- LASTNEGY

/// `LASTNEGY` @b21:0o2711. BZMF arms: LATVEL seeds 0 and 0o77777 (se ->
/// 0xFFFF) land the raw operand 0o2717 (NEGVMAXY, ported sw-30) with no
/// park; 0o1234 / 0o4000 fall through to the live MAXVBITS CA, Z := 0o3023.
#[test]
fn lastnegy_diff() {
    for idx in 0..=2u16 {
        for lv in [0u16, 0o77777, 0o1234, 0o4000] {
            let mut c = win(0o21, 0o2711, &[0o050065, 0o031700, 0o000006, 0o062717, 0o032005, 0o013023], 0o74747);
            let maxvbits = c.read(0o2005); // live windowed ROM
            c.write(0o65, idx); // ITEMP5
            let ca_k = s15_idx(0o031700, idx) & 0o7777;
            c.write(ca_k as usize, lv);
            let (a, z, steps) = lastnegy(lv, maxvbits);
            for _ in 0..steps {
                c.step();
            }
            assert_eq!(
                c.read(REG_A),
                a,
                "A (idx {} LATVEL {:06o}/0x{:04X})",
                idx,
                lv,
                lv
            );
            assert_eq!(c.read(REG_Z), z, "Z landing (LATVEL {:06o})", lv);
            assert_eq!(c.read(REG_Q), 0o05671, "TCF/BZMF never park");
        }
    }
}

// ---------------------------------------------------------------- LASTPOSY

/// `LASTPOSY` @b21:0o2673. The BZMF `+2` operand is the root's own
/// `CS MAXVBITS` word at 0o2700: after 4 steps Z sits on 0o2700 (asserted),
/// the CS word then runs IN-ROOT and the TCF lands 0o3023. Fall-through
/// seeds land Z := 0o2702 (POSVMAXY, ported this batch).
#[test]
fn lastposy_diff() {
    for idx in 0..=2u16 {
        for lv in [0u16, 0o77777, 0o1234, 0o4000] {
            let mut c = win(0o21, 0o2673, &[0o050065, 0o031700, 0o000006, 0o062700, 0o012702, 0o042005, 0o013023], 0o74747);
            let maxvbits = c.read(0o2005); // live windowed ROM
            c.write(0o65, idx); // ITEMP5
            let ca_k = s15_idx(0o031700, idx) & 0o7777;
            c.write(ca_k as usize, lv);
            let (a, z, steps) = lastposy(lv, maxvbits);
            let taken = !(rd15(lv) > 0 && rd15(lv) < 0o100000);
            for i in 0..steps {
                c.step();
                if taken && i == 3 {
                    assert_eq!(c.read(REG_Z), 0o02700, "BZMF lands own CS word (idx {})", idx);
                }
            }
            assert_eq!(
                c.read(REG_A),
                a,
                "A (idx {} LATVEL {:06o}/0x{:04X} taken {})",
                idx,
                lv,
                lv,
                taken
            );
            assert_eq!(c.read(REG_Z), z, "Z landing (LATVEL {:06o})", lv);
            assert_eq!(c.read(REG_Q), 0o05671, "no park");
        }
    }
}

// ---------------------------------------------------------------- TGOFFNOW

/// `TGOFFNOW` @b21:0o3412. Pool CAF ZERO reads 0o4755 LIVE (word 0), the
/// folded TS cell is (0o1501+i)&0o1777; neighbour cells prove the fold.
#[test]
fn tgoffnow_diff() {
    for idx in 0..=2u16 {
        let mut c = win(0o21, 0o3412, &[0o034755, 0o050066, 0o055501, 0o013426], 0o52525);
        let zero_pool = c.read(0o4755); // live
        c.write(0o66, idx); // QRNDXER
        let cell = (0o1501 + idx) & 0o1777;
        c.write(cell as usize, 0o44444);
        c.write(cell as usize + 1, 0o11); // neighbour (fold < 2 away)
        let (a, stored, z) = tgoffnow(zero_pool);
        for _ in 0..4 {
            c.step();
        }
        assert_eq!(
            c.read(cell as usize),
            stored,
            "NEGUQ {:06o}/0x{:04X} (idx {})",
            cell,
            cell,
            idx
        );
        assert_eq!(c.read(REG_A), a, "A (pool ZERO {:06o})", zero_pool);
        assert_eq!(c.read(REG_Z), z, "Z after TCF DONEYET");
        assert_eq!(c.read(REG_Q), 0o05671, "no park");
    }
}

// ----------------------------------------------------------------- NEGFIRE

/// `NEGFIRE` @b21:0o3716. TS OLDSENSE = DAPTREG1 @0o1744 stores ~se(pool
/// ONE), CA EDOT @0o1427 loads live, Z := the raw 0o3725 operand.
#[test]
fn negfire_diff() {
    for edot in [0u16, 0o77777, 0o12345] {
        let mut c = win(0o21, 0o3716, &[0o044753, 0o055744, 0o031427, 0o013725], 0o31313);
        let one_pool = c.read(0o4753); // live
        c.write(0o1744, 0o62626); // OLDSENSE seed (overwritten by TS)
        c.write(0o1427, edot); // EDOT
        let (stored, a, z) = negfire(one_pool, edot);
        for _ in 0..4 {
            c.step();
        }
        assert_eq!(c.read(0o1744), stored, "OLDSENSE store {:06o}/0x{:04X}", 0o1744, 0o1744);
        assert_eq!(c.read(REG_A), a, "A after CA EDOT {:06o}/0x{:04X}", edot, edot);
        assert_eq!(c.read(REG_Z), z, "Z after TCF +4");
        assert_eq!(c.read(REG_Q), 0o05671, "no park");
    }
}

// ---------------------------------------------------------------- CTRCHECK

/// `CTRCHECK` @b21:0o3705. All four ragc ccs bands fire on cell
/// (0o1767+i)&0o1777: seeds 0x0001/0o1234 (pos, chain to 0o3676 in 4
/// steps), 0 (TC Q@0o3710 park 0o3711), 0o41234 (se 0xC123, neg arm TCF
/// ZAPTJ), 0o77777 (se 0xFFFF -0 arm, SECOND TC Q@0o3712 park 0o3713).
#[test]
fn ctrcheck_diff() {
    for idx in 0..=1u16 {
        for seed in [0x0001u16, 0, 0o1234, 0o41234, 0o77777] {
            let mut c = win(0o21, 0o3705, &[0o051505, 0o011767, 0o013711, 0o000002, 0o013676, 0o000002, 0o000004], 0o52525);
            c.write(0o1505, idx); // AXISCTR
            let cell = s15_idx(0o011767, idx) & 0o1777;
            c.write(cell as usize, seed);
            let out = ctrcheck(seed);
            for _ in 0..out.steps {
                c.step();
            }
            assert_eq!(
                c.read(REG_A),
                out.a,
                "A after CCS band (cell seed {:06o}/0x{:04X} idx {})",
                seed,
                seed,
                idx
            );
            assert_eq!(c.read(REG_Z), out.z, "Z landing (seed {:06o} idx {})", seed, idx);
            // sw-111: every leg ends in `TC Q` (target == RegQ): stock's
            // guard (agc_engine.c:2628) parks nothing -> seed survives.
            let _ = out.park;
            assert_eq!(c.read(REG_Q), 0o05671, "q inert (seed {:06o})", seed)
        }
    }
}

// ---------------------------------------------------------------- NEGCHECK

/// `NEGCHECK` @b21:0o3664. The INDEX fold is ONE-SHOT (probe-proven:
/// idx_val clears at the next fetch), so only the CS word folds (cell
/// 0o1525+i) and `CCS A` scans the RAW A = ~se(TJU). Vectors: tju
/// 0o1234/0o66666/0o44444/0o24000 land the neg/pos bands, 0o77777 the
/// zero arm, 0 the -0 arm running the full SETCTR+ZAPTJ tail (11 steps):
/// UJETCTR (0o1767+i) := wr15(se(UTIME word @0o3714+i live)), TJU
/// (0o1525+i) := 0, Z := 2, park 0o3702. idx folds every cell address.
#[test]
fn negcheck_diff() {
    // (idx, tju seed at the folded cell)
    let vectors: [(u16, u16); 7] = [
        (0, 0o1234),  // A = ~se = 0xFD63: negative arm
        (0, 0),       // A = ~0 = 0xFFFF: -0 arm, full tail
        (0, 0o40000), // A = ~0xC000 = 0x3FFF: positive arm
        (0, 0o44444), // A = 0x375B: positive arm
        (1, 0o66666), // idx-folded cell, A = 0x1249: positive arm
        (1, 0),       // -0 arm with idx=1 folds on ALL tail cells
        (1, 0o77777), // A = ~0xFFFF = 0: zero arm
    ];
    for (idx, tju_seed) in vectors {
        let mut c = win(
            0o21,
            0o3664,
            &[0o051505, 0o041525, 0o010000, 0o000002, 0o013672, 0o013672],
            0o31313,
        );
        let zero_pool = c.read(0o4755); // live
        c.write(0o1505, idx); // AXISCTR
        let cs_k = s15_idx(0o041525, idx) & 0o7777; // folded TJU cell (12-bit)
        c.write(cs_k as usize, tju_seed);
        let utime_k = (0o3714 + idx) & 0o7777;
        let utime = c.read(utime_k as usize); // live windowed ROM
        let uj_k = (0o1767 + idx) & 0o1777;
        c.write(uj_k as usize, 0o60606); // UJETCTR seed (tail overwrites on -0)
        let out = negcheck(tju_seed, utime, zero_pool);
        for _ in 0..out.leg.steps {
            c.step();
        }
        assert_eq!(
            c.read(REG_A),
            out.leg.a,
            "A after CCS A leg (idx {} tju {:06o}/0x{:04X})",
            idx,
            tju_seed,
            tju_seed
        );
        assert_eq!(
            c.read(REG_Z),
            out.leg.z,
            "Z landing (idx {} tju {:06o})",
            idx,
            tju_seed
        );
        // sw-111: `TC Q` target == RegQ -> Q inert (agc_engine.c:2628).
        let _ = out.leg.park;
        assert_eq!(c.read(REG_Q), 0o05671, "q inert (idx {} tju {:06o})", idx, tju_seed);
        match out.ujetctr {
            Some(v) => {
                assert_eq!(c.read(uj_k as usize), v, "UJETCTR store {:06o} (idx {})", uj_k, idx);
                assert_eq!(
                    c.read(cs_k as usize),
                    out.tju.expect("tail tju"),
                    "TJU store {:06o} (idx {})",
                    cs_k,
                    idx
                );
            }
            None => {
                assert_eq!(c.read(uj_k as usize), 0o60606, "non -0 arm leaves UJETCTR");
                assert_eq!(c.read(cs_k as usize), tju_seed, "non -0 arm leaves TJU");
            }
        }
    }
}

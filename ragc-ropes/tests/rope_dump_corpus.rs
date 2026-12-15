//! Pinned validation of the vendored stock "Rope-Module Dump Library" corpus
//! (ragc-ropes/testdata/ropedump/, 57 dumps, provenance.tsv).  Data-only:
//! ragc-ropes product code is untouched; this pins what the stock README.md
//! claims about the "hardware with parity" dump format, verified empirically.
//!
//! Word format (measured, matches every file claim):
//!   * dumps are 16-bit big-endian words, whole banks of 1024 words (2048 B);
//!     BlockI modules = 4 banks (8192 B), BLK2/AGC modules = 6 banks (12288 B).
//!   * every nonzero word has ODD popcount over all 16 bits (15 data bits +
//!     odd parity); all-zero words are "unused locations" and are exempt
//!     (README: they carry even parity by design).
//!   * stock README bit numbers are 1-based, bit n == mask 1<<(n-1) of the
//!     BE word; bit 15 (mask 0x4000) is the parity bit — BadStrand6Parity
//!     differs from its repaired twin ONLY at that mask.
//!
//! The 13 raw dumps whose stock filenames name a hardware defect FAIL the
//! parity check (asserted, with per-defect mismatch kinds pinned against
//! their repaired twins); the other 44 (clean or repaired) PASS it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/ropedump")
}

// dependency-free sha256 (same impl as the retired pinned_corpus.rs and
// ragc-tools/tests/sha256_inc.rs); edition 2018 keeps TryInto out of prelude.
use std::convert::TryInto;
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bitlen = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ ((!v[4]) & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{:08x}", x)).collect()
}

/// provenance.tsv rows keyed by filename: (bytes, sha256, upstream, parity).
fn provenance() -> BTreeMap<String, (usize, String, String, String)> {
    let text = fs::read_to_string(corpus_dir().join("provenance.tsv")).expect("provenance.tsv");
    let mut rows = BTreeMap::new();
    for line in text.lines().skip(1) {
        let c: Vec<&str> = line.split('\t').collect();
        assert_eq!(c.len(), 6, "bad row: {}", line);
        assert!(rows.insert(
            c[0].to_string(),
            (c[1].parse().unwrap(), c[2].to_string(), c[3].to_string(), c[4].to_string()),
        ).is_none(), "duplicate row {}", c[0]);
    }
    rows
}

fn read_words(name: &str) -> Vec<u16> {
    let b = fs::read(corpus_dir().join(name)).unwrap();
    b.chunks(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect()
}

/// words whose 16-bit popcount is even despite being nonzero (stock README
/// "hardware with parity": odd parity required; all-zero unused slots exempt).
fn parity_violations(words: &[u16]) -> Vec<usize> {
    words
        .iter()
        .enumerate()
        .filter(|(_, w)| **w != 0 && u32::from(**w).count_ones() % 2 == 0)
        .map(|(i, _)| i)
        .collect()
}

/// defect is named in the stock filename (NOTES field of the naming
/// convention: Bad*/SomeDefects/*BadDiodes = hardware faults at dump time).
fn is_named_defect(name: &str) -> bool {
    ["Bad", "Defect", "Diode"].iter().any(|k| name.contains(k))
}

/// Hash-pin for the vendored stock `LM131R1/` PAL listing drop
/// (testdata/lm131r1/, 95 files: 88 `.agc` PAL listings totalling 63,871 LoC
/// + Makefile/annotations/logo/module-dump; RAGC #48 DATA, sw-153).  Same
/// provenance.tsv + recompute pattern as the ropedump corpus above; columns
/// here are path/bytes/sha256/upstream/loc/what_it_is.
#[test]
fn lm131r1_dump_matches_provenance() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/lm131r1");
    let text = fs::read_to_string(dir.join("provenance.tsv")).expect("lm131r1 provenance.tsv");
    let mut rows = BTreeMap::new();
    for line in text.lines().skip(1) {
        let c: Vec<&str> = line.split('\t').collect();
        assert_eq!(c.len(), 6, "bad row: {}", line);
        assert!(
            rows.insert(c[0].to_string(), (c[1].parse::<usize>().unwrap(), c[2].to_string(), c[3].to_string(), c[4].parse::<usize>().unwrap())).is_none(),
            "duplicate row {}", c[0]
        );
    }
    assert_eq!(rows.len(), 95, "provenance row count");
    let on_disk: BTreeSet<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| f != "provenance.tsv")
        .collect();
    assert_eq!(on_disk, rows.keys().cloned().collect::<BTreeSet<String>>(), "directory vs provenance.tsv");
    let mut agc_lines = 0usize;
    let mut agc_files = 0usize;
    for (name, (bytes, sha, upstream, loc)) in &rows {
        assert_eq!(upstream, &format!("LM131R1/{}", name), "{}", name);
        let data = fs::read(dir.join(name)).unwrap();
        assert_eq!(data.len(), *bytes, "{}: size", name);
        assert_eq!(&sha256_hex(&data), sha, "{}: sha256", name);
        assert_eq!(data.iter().filter(|b| **b == b'\n').count(), *loc, "{}: line count", name);
        if name.ends_with(".agc") {
            agc_files += 1;
            agc_lines += loc;
        }
    }
    // recon53 L1 receipt: 88 .agc listings, 63,871 LoC
    assert_eq!(agc_files, 88, "agc listing count");
    assert_eq!(agc_lines, 63871, "agc LoC");
}

#[test]
fn dumps_match_provenance() {
    let rows = provenance();
    assert_eq!(rows.len(), 57, "provenance row count");
    let on_disk: BTreeSet<String> = fs::read_dir(corpus_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with(".bin"))
        .collect();
    assert_eq!(on_disk.len(), 57, "bin count on disk");
    let listed: BTreeSet<String> = rows.keys().cloned().collect();
    assert_eq!(on_disk, listed, "directory vs provenance.tsv");
    for (name, (bytes, sha, upstream, _parity)) in &rows {
        assert_eq!(upstream, &format!("Rope-Module Dump Library/{}", name), "{}", name);
        let data = fs::read(corpus_dir().join(name)).unwrap();
        assert_eq!(data.len(), *bytes, "{}: size", name);
        assert_eq!(&sha256_hex(&data), sha, "{}: sha256", name);
    }
}

#[test]
fn dumps_are_whole_banks() {
    for name in provenance().keys() {
        let w = read_words(name);
        // ragc-ropes bank = 1024 words; BlockI modules dump 4 banks, BLK2/AGC 6.
        assert_eq!(w.len() % 1024, 0, "{}: partial bank", name);
        let banks = w.len() / 1024;
        if name.contains("BlockI") {
            assert_eq!(banks, 4, "{}: BlockI banks", name);
        } else {
            assert!(name.contains("BLK2") || name.contains("-AGC-"), "{}: target", name);
            assert_eq!(banks, 6, "{}: BLK2/AGC banks", name);
        }
    }
}

/// The corpus is the poison-golden set: every named-defect raw dump FAILS the
/// odd-parity self-check, every clean/repaired dump PASSES it.  Verdict is
/// derived two independent ways and both are asserted: the provenance.tsv
/// `parity` column AND the stock filename convention.
#[test]
fn named_bad_cores_fail_parity_clean_and_repaired_pass() {
    for (name, (_b, _s, _u, parity)) in provenance() {
        let bad = parity_violations(&read_words(&name));
        assert_eq!(
            (parity.as_str() == "fail"),
            !bad.is_empty(),
            "{}: provenance parity={} but {} violations",
            name,
            parity,
            bad.len()
        );
        assert_eq!(
            is_named_defect(&name),
            !bad.is_empty(),
            "{}: filename defect flag disagrees with parity verdict ({} violations)",
            name,
            bad.len()
        );
    }
    // The three cores the recon names explicitly are present and failing.
    for named in [
        "1003133-20-BlockI-Sunrise45+-B28-BadStrand7_BrokenCore167.bin",
        "1003733-021-BlockI-Sunrise45+-B28-BadStrand6Parity.bin",
        "1003733-071-BlockI-Sunrise69-B22-BadBit2.bin",
    ] {
        assert!(is_named_defect(named));
        assert!(!parity_violations(&read_words(named)).is_empty(), "{} must fail", named);
    }
}

/// Mismatch KIND per named defect, pinned against the repaired twin the stock
/// README pairs each raw defect dump with: the raw dump differs from its
/// twin only in the bits the README names (1-based, mask 1<<(n-1); bit 15 =
/// parity).  Counts are the exact word counts of the affected strands.
#[test]
fn named_defect_mismatch_kind_vs_repaired_twin() {
    // (raw, twin, allowed diff masks, exact diff-word count)
    const CASES: [(&str, &str, &[u16], usize); 5] = [
        // "Strand 6 has bad parity" -> data identical, parity bit (15) only.
        ("1003733-021-BlockI-Sunrise45+-B28-BadStrand6Parity.bin",
         "1003133-20-BlockI-Sunrise45+-B28-Repaired.bin", &[0x4000], 273),
        // "Stuck Bit 2" -> bit 2 only (repaired twin re-derived parity too).
        ("1003733-071-BlockI-Sunrise69-B22-BadBit2.bin",
         "1003733-071-BlockI-Sunrise69-B22-Repaired.bin", &[0x0002], 2238),
        // "bad diode on bit 4" (strand 04) -> bit 4 only.
        ("1003733-231-BlockI-Corona261-B29-SomeDefects.bin",
         "1003733-231-BlockI-Corona261-B29-Repaired.bin", &[0x0008], 338),
        // "strand 37 has a bad bit 3" -> bit 3 only.
        ("1003733-261-BlockI-SunspotX-B22-1BadDiode.bin",
         "1003733-261-BlockI-SunspotX-B22-Repaired.bin", &[0x0004], 367),
        // bits 14 and 3 stuck (README "Bad Bit 14"/"Bad Bit 3").
        ("2003053-031-BLK2-Retread50-B1-BadBits.bin",
         "2003053-031-BLK2-Retread50-B1-Repaired.bin", &[0x2000, 0x0004], 711),
    ];
    for (raw, twin, masks, count) in CASES.iter() {
        let a = read_words(raw);
        let b = read_words(twin);
        assert_eq!(a.len(), b.len(), "{}: twin size", raw);
        let diffs: Vec<usize> = (0..a.len()).filter(|i| a[*i] != b[*i]).collect();
        assert_eq!(diffs.len(), *count, "{}: diff-word count vs {}", raw, twin);
        for i in &diffs {
            let x = a[*i] ^ b[*i];
            assert!(masks.contains(&x), "{}: word {} differs by {:#06x}, allowed {:?}", raw, i, x, masks);
        }
    }
}

//! Hash-pin of the vendored stock `GeminiCatchUpandRendezvousProgram/` corpus
//! (yaobc-rs/testdata/geminicatchup/, 35 files: 20 `.f` FORTRAN IV + 10 `.s`
//! IBM 7090/7094 BAL + 4 `.c` + Makefile, 134,923 B, 3,868 code LoC; RAGC #48
//! DATA row, sw-176).  Data-only pin — provenance.tsv + recompute pattern as
//! ragc-ropes/tests/rope_dump_corpus.rs.  These are 1965 Gemini 7/6 catch-up/
//! rendezvous GROUND-simulation sources (IBM 7090/7094); per gemini-audit/
//! NOTES.md the yaobc-rs CPU runtime consumes none of them (the `.s` files are
//! IBM BAL, not OBC asm), so this tier is provenance-only, no behavior tests.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

// dependency-free sha256 (same impl as ragc-ropes/tests/rope_dump_corpus.rs)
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

#[test]
fn gemini_catchup_corpus_matches_provenance() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/geminicatchup");
    let text = fs::read_to_string(dir.join("provenance.tsv")).expect("provenance.tsv");
    let mut rows = BTreeMap::new();
    for line in text.lines().skip(1) {
        let c: Vec<&str> = line.split('\t').collect();
        assert_eq!(c.len(), 6, "bad row: {}", line);
        assert!(
            rows.insert(c[0].to_string(), (c[1].parse::<usize>().unwrap(), c[2].to_string(), c[3].to_string(), c[4].parse::<usize>().unwrap())).is_none(),
            "duplicate row {}", c[0]
        );
    }
    assert_eq!(rows.len(), 35, "provenance row count");
    let on_disk: BTreeSet<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| f != "provenance.tsv")
        .collect();
    assert_eq!(on_disk, rows.keys().cloned().collect::<BTreeSet<String>>(), "directory vs provenance.tsv");
    let mut total_bytes = 0usize;
    let mut code_loc = 0usize;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (name, (bytes, sha, upstream, loc)) in &rows {
        assert_eq!(upstream, &format!("GeminiCatchUpandRendezvousProgram/{}", name), "{}", name);
        let data = fs::read(dir.join(name)).unwrap();
        assert_eq!(data.len(), *bytes, "{}: size", name);
        assert_eq!(&sha256_hex(&data), sha, "{}: sha256", name);
        assert_eq!(data.iter().filter(|b| **b == b'\n').count(), *loc, "{}: line count", name);
        total_bytes += bytes;
        let ext = name.rsplit('.').next().unwrap_or("").to_string();
        *counts.entry(if name == "Makefile" { "Makefile".into() } else { ext }).or_default() += 1;
        if name != "Makefile" {
            code_loc += loc;
        }
    }
    // gemini-audit/NOTES.md receipt (stock @ f5e749fa9e5b) + #48 row:
    // 134,923 B total; 3,868 code LoC = 20 .f + 10 .s + 4 .c.
    assert_eq!(total_bytes, 134923, "total bytes");
    assert_eq!(code_loc, 3868, "code LoC (.f+.s+.c)");
    assert_eq!(counts.get("f"), Some(&20), ".f count");
    assert_eq!(counts.get("s"), Some(&10), ".s count");
    assert_eq!(counts.get("c"), Some(&4), ".c count");
    assert_eq!(counts.get("Makefile"), Some(&1), "Makefile count");
}

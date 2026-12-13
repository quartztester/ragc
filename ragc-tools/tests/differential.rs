//! ragc-tools oct2bin differential gate.
//!
//! Gate A (always in CI): run the Rust binary on fixture inputs captured
//! from the stock `Tools/oct2bin` (pinned virtualagc tree) and require
//! byte-identical stdout/stderr/exit-code plus sha256-identical
//! `oct2bin.bin`/`oct2bin.proof`/`oct2bin.binsource` outputs.
//!
//! Gate B (local only; skipped when the stock oracle build or the pinned
//! tree is absent): full real ropes + the whole synthetic edge corpus,
//! byte-exact on every stream. Set `STOCK_TOOLS_BIN` to point at a build
//! of the stock Tools directory (see NOTES.md for the exact make line).
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_oct2bin");

fn run(bin: &str, cwd: &Path, input: &[u8], args: &[&str]) -> (Vec<u8>, Vec<u8>, i32) {
    let mut child = Command::new(bin)
        .current_dir(cwd)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.as_mut().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.stdout, out.stderr, out.status.code().unwrap_or(-1))
}

fn sha256_file(p: &Path) -> String {
    let bytes = fs::read(p).unwrap();
    // minimal, dependency-free sha256
    sha256_hex(&bytes)
}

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
    h.iter().map(|x| format!("{x:08x}")).collect()
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn run_fixture(name: &str, args: &[&str]) {
    let fx = fixtures_dir();
    let input = fs::read(fx.join(format!("{name}.in"))).unwrap_or_default();
    let want_out = fs::read(fx.join(format!("{name}.stdout"))).unwrap();
    let want_err = fs::read(fx.join(format!("{name}.stderr"))).unwrap();
    let want_ec: i32 = String::from_utf8(fs::read(fx.join(format!("{name}.ec"))).unwrap())
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    let dir = tempfile(name);
    if let Ok(seed) = fs::read(fx.join("invert.bin.seed")) {
        if name.starts_with("invert") {
            fs::write(dir.join("oct2bin.bin"), seed).unwrap();
        }
    }
    let (so, se, ec) = run(BIN, &dir, &input, args);
    assert_eq!(so, want_out, "{name}: stdout differs");
    assert_eq!(se, want_err, "{name}: stderr differs");
    assert_eq!(ec, want_ec, "{name}: exit code differs");
    for (f, tag) in [("oct2bin.bin", "bin"), ("oct2bin.proof", "proof")] {
        let shafile = fx.join(format!("{name}.{tag}.sha256"));
        if shafile.exists() {
            let want = fs::read_to_string(&shafile).unwrap().trim().to_string();
            let got = sha256_file(&dir.join(f));
            assert_eq!(got, want, "{name}: {f} sha256 differs");
        }
    }
    if let Ok(want_bs) = fs::read(fx.join(format!("{name}.binsource"))) {
        let got = fs::read(dir.join("oct2bin.binsource")).unwrap();
        assert_eq!(got, want_bs, "{name}: binsource differs");
    }
    cleanup(&dir);
}

fn tempfile(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "ragc-tools-diff-{}-{}",
        tag,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}
fn cleanup(p: &Path) {
    let _ = fs::remove_dir_all(p);
}

#[test]
fn sha256_selfcheck() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn fixture_matrix() {
    let plain = [
        "min_ok",
        "bad_digit",
        "parity_ok",
        "parity_badp",
        "at_unused",
        "checkwords",
        "nine_tok",
        "unaligned",
        "long_line",
        "c055_head",
    ];
    for n in plain {
        run_fixture(n, &[]);
    }
    run_fixture("bad_checksum_v", &["--verbose"]);
    run_fixture("empty_v", &["--verbose"]);
    // invert mode: seed oct2bin.bin, --invert --page=3
    let fx = fixtures_dir();
    let dir = tempfile("invert");
    fs::write(dir.join("oct2bin.bin"), fs::read(fx.join("invert.bin.seed")).unwrap()).unwrap();
    let (so, se, ec) = run(BIN, &dir, b"", &["--invert", "--page=3"]);
    assert_eq!(so, fs::read(fx.join("invert.stdout")).unwrap());
    assert_eq!(se, fs::read(fx.join("invert.stderr")).unwrap());
    assert_eq!(ec, 0);
    assert_eq!(
        fs::read(dir.join("oct2bin.binsource")).unwrap(),
        fs::read(fx.join("invert.binsource")).unwrap()
    );
    cleanup(&dir);
}

#[test]
fn banner_matches_oracle_stamp() {
    // Gate the banner consts against the captured stock banner text.
    let fx = fixtures_dir();
    let want = fs::read(fx.join("bad_checksum_v.stdout")).unwrap();
    assert!(String::from_utf8_lossy(&want)
        .starts_with("(c)2003-2005,2010,2016 Ronald S. Burkey, ver , built Jan  1 2026\n"));
}

/// Gate B: full real ropes + CLI matrix vs a live stock build.
#[test]
fn full_ropes_live_oracle() {
    let stock = match stock_bin_opt("oct2bin") {
        Some(s) => s,
        None => {
            eprintln!("SKIP: stock oct2bin not built (set STOCK_TOOLS_BIN)");
            return;
        }
    };
    let tree = match std::env::var("VIRTUALAGC_TREE") {
        Ok(t) => PathBuf::from(t),
        Err(_) => {
            let d = PathBuf::from("/home/erik/workspace/agc-tools-virtualagc");
            if !d.exists() {
                eprintln!("SKIP: virtualagc tree absent");
                return;
            }
            d
        }
    };
    for rope in [
        "Comanche055",
        "Luminary131",
        "Luminary099",
        "Luminary116",
        "Retread44",
        "Aurora12",
        "Colossus249",
    ] {
        let inp = tree.join(format!("{rope}/{rope}.binsource"));
        let data = fs::read(&inp).unwrap();
        for args in [&[][..], &["--verbose"][..], &["--block1"][..]] {
            let sa = snapshot(tempfile("sa"), &stock, &data, args);
            let ra = snapshot(tempfile("ra"), BIN, &data, args);
            assert_eq!(sa.0, ra.0, "{rope} {args:?}: bin differs");
            assert_eq!(sa.1, ra.1, "{rope} {args:?}: proof differs");
            assert_eq!(sa.2, ra.2, "{rope} {args:?}: stdout differs");
            assert_eq!(sa.3, ra.3, "{rope} {args:?}: stderr differs");
            assert_eq!(sa.4, ra.4, "{rope} {args:?}: exit differs");
        }
    }
}

fn stock_bin_opt(name: &str) -> Option<String> {
    let dir = std::env::var("STOCK_TOOLS_BIN").unwrap_or_default();
    let p = PathBuf::from(dir).join(name);
    if p.exists() {
        Some(p.to_string_lossy().to_string())
    } else {
        None
    }
}

fn snapshot(
    dir: PathBuf,
    bin: &str,
    input: &[u8],
    args: &[&str],
) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>, i32) {
    let (so, se, ec) = run(bin, &dir, input, args);
    let bin_out = fs::read(dir.join("oct2bin.bin")).unwrap_or_default();
    let proof = fs::read(dir.join("oct2bin.proof")).unwrap_or_default();
    cleanup(&dir);
    (bin_out, proof, so, se, ec)
}

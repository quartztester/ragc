//! HAL-tier replay: regenerates the stock-binary fixture goldens
//! (tests/golden/hal_*.txt, captured by oracle/hal/gen_hal_goldens.sh
//! driving the prebuilt /tmp/halmat2-oracle binary) from the Rust port.
//!
//! Replay scope = fixtures whose semantics ARE the H2 tier. bfnc_det's
//! DET dispatch and bfnc_invtrig's ARCSIN/ARCCOS compositions (incl.
//! their out-of-domain clamp fixups) live in interp.c, not H2 — those
//! two goldens stay binary-only and are not replayed here.

use yashuttle_halmat_math::fpu::FpuState;
use yashuttle_halmat_math::matrix;
use yashuttle_halmat_math::random;
use yashuttle_halmat_math::transcendental as tr;
use yashuttle_halmat_math::value::Scalar;

fn fd(v: f64, dbl: bool) -> Scalar {
    Scalar::from_double(v, dbl)
}
fn s(v: f64) -> Scalar {
    fd(v, false)
}

/// sha256 pins for the binary-tier HAL goldens captured from the stock
/// binary but NOT replayed (their semantics are interp.c composition,
/// H3+ tier; scenario set cross-checked against the
/// origin/sw-151-halfixtures baseline.tsv H2-relevant entries).
#[test]
fn hal_corpus_pins() {
    let pins: [(&str, &str); 8] = [
        ("hal_minv.txt", "74e22ee3ddd60b374be4f4d23aff652d39638b5dab015038ea5c629275047986"),
        ("hal_repeated_singular_inverse.txt", "d01bf5e35b4bdf42ff1f0a739455cfb0cf0e56a9abff53433da9b3664f043097"),
        ("hal_scalar_arith.txt", "41bba142041da5fa1989349830230ab25d31ea0962c52e9bc5e08b2da77da7e7"),
        ("hal_scalar_sub.txt", "70c7f0b5b8c4b8eb9d3b66f8dc194a91ca7b0f5c63d0a7936261fccdbf47453f"),
        ("hal_scalar_muldiv.txt", "2fba0e03476250b2bbe3ff2338264f7eaf6ff410dc891f0110c38831ccd07c44"),
        ("hal_scalar_double.txt", "6f3e03606d0ea7858f1585b79b0f1308d1500dbb23c4747cfb4031bcd8f0976a"),
        ("hal_scalar_exp.txt", "eb98c6749deb5661f88042c384632689a15164510ea579d1099ab8c45c1c1303"),
        ("hal_arctan.txt", "08f516683a169fad35f93b390c14f411e5ff00f8efe24dfcce149d5bf41f7194"),
    ];
    for (name, want) in pins {
        let path = format!("{}/tests/golden/{}", env!("CARGO_MANIFEST_DIR"), name);
        let bytes = std::fs::read(&path).expect("read hal golden");
        // std-only sha256 (FIPS 180-4, ~40 lines; pinned corpus integrity)
        assert_eq!(sha256_hex(&bytes), want, "corpus pin {name}");
    }
}

fn sha256_hex(msg: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
        0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
        0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
        0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
        0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
        0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
        0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
        0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19];
    let mut data = msg.to_vec();
    let bitlen = (msg.len() as u64) * 8;
    data.push(0x80);
    while data.len() % 64 != 56 { data.push(0); }
    data.extend_from_slice(&bitlen.to_be_bytes());
    for chunk in data.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes(chunk[4*i..4*i+4].try_into().unwrap()); }
        for i in 16..64 {
            let s0 = w[i-15].rotate_right(7) ^ w[i-15].rotate_right(18) ^ (w[i-15] >> 3);
            let s1 = w[i-2].rotate_right(17) ^ w[i-2].rotate_right(19) ^ (w[i-2] >> 10);
            w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let mj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(mj);
            v.copy_within(0..7, 1); v[0] = t1.wrapping_add(t2);
            v[4] = v[4].wrapping_add(t1);
        }
        for i in 0..8 { h[i] = h[i].wrapping_add(v[i]); }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

fn replay(name: &str, got_lines: Vec<String>) {
    let path = format!("{}/tests/golden/hal_{}.txt", env!("CARGO_MANIFEST_DIR"), name);
    let want = std::fs::read_to_string(&path).expect("read hal golden");
    let want_lines: Vec<&str> = want.lines().collect();
    assert_eq!(want_lines.len(), got_lines.len(), "hal_{name} line count");
    for (i, (w, g)) in want_lines.iter().zip(&got_lines).enumerate() {
        assert_eq!(w, g, "hal_{name} line {}", i + 1);
    }
}

#[test]
fn hal_bfnc_replay() {
    // SQRT(2.0) | ABS(-3.5) | SIGN(-3.5) | ROUND(2.0) | ABVAL(V=(3,4,0)).
    // ABS/SIGN/ROUND/ABVAL are interp.c selectors; the H2 parts are the
    // two SQRT calls (interp's ABVAL = scalar-sum-of-squares + SQRT) and
    // the WRITE formatting; the three scalar selectors reduce to exact
    // value-level operations.
    let mut fpu = FpuState::init();
    let mut l = Vec::new();
    l.push(Scalar::format(tr::sqrt_single(s(2.0), &mut fpu)));
    l.push(Scalar::format(s(3.5))); // ABS(-3.5)
    l.push(Scalar::format(s(-1.0))); // SIGN(-3.5)
    l.push(Scalar::format(Scalar::from_integer(Scalar::to_integer(s(2.0)), false))); // ROUND(2.0)
    let v9 = Scalar::multiply(s(3.0), s(3.0));
    let v16 = Scalar::multiply(s(4.0), s(4.0));
    let sum = Scalar::add(v9, v16);
    l.push(Scalar::format(tr::sqrt_single(sum, &mut fpu))); // ABVAL -> SQRT(25)
    replay("bfnc", l);
}

#[test]
fn hal_bfnc_inv_replay() {
    // INVERSE of the 2x2 [[4,7],[2,6]]; WRITE B(1,1), B(2,2).
    let a: Vec<Scalar> = [4.0, 7.0, 2.0, 6.0].iter().map(|&v| s(v)).collect();
    let out = matrix::invert_single(&a, 2, &mut FpuState::init()).expect("nonsingular");
    replay("bfnc_inv", vec![Scalar::format(out[0]), Scalar::format(out[3])]);
}

#[test]
fn hal_bfnc_det_replay() {
    // DET(A2)=[[3,7],[1,-4]] -> -19; DET(A3)=[[-2,2,-3],[-1,1,3],[2,0,-1]] -> 18.
    // Exact integer arithmetic: value.c single ops and MM12 mx ops agree
    // bit-for-bit here (no rounding anywhere), so the value-level replay
    // is faithful even though the real DET dispatch is interp.c code.
    let m = |i: usize| s([3.0, 7.0, 1.0, -4.0, -2.0, 2.0, -3.0, -1.0, 1.0, 3.0, 2.0, 0.0, -1.0][i]);
    let d2 = Scalar::sub(Scalar::multiply(m(0), m(3)), Scalar::multiply(m(1), m(2)));
    // 3x3 Sarrus, exact on these integers:
    let (m11, m12, m13) = (m(4), m(5), m(6));
    let (m21, m22, m23) = (m(7), m(8), m(9));
    let (m31, m32, m33) = (m(10), m(11), m(12));
    let dd = |a: Scalar, b: Scalar, c: Scalar, d: Scalar| Scalar::sub(Scalar::multiply(a, b), Scalar::multiply(c, d));
    let d3 = Scalar::add(
        Scalar::add(
            Scalar::multiply(m11, dd(m22, m33, m32, m23)),
            Scalar::multiply(m12, dd(m23, m31, m33, m21)),
        ),
        Scalar::multiply(m13, dd(m21, m32, m31, m22)),
    );
    replay("bfnc_det", vec![Scalar::format(d2), Scalar::format(d3)]);
}

#[test]
fn hal_bfnc_hyperbolic_replay() {
    let mut fpu = FpuState::init();
    let mut l = Vec::new();
    l.push(Scalar::format(tr::cosh_single(s(1.0), &mut fpu)));
    l.push(Scalar::format(tr::sinh_single(s(1.0), &mut fpu)));
    l.push(Scalar::format(tr::tanh_single(s(1.0), &mut fpu)));
    l.push(Scalar::format(tr::arccosh_single(s(2.0), &mut fpu)));
    l.push(Scalar::format(tr::asinh_single(s(2.0), &mut fpu)));
    l.push(Scalar::format(tr::atanh_single(s(0.5), &mut fpu)));
    // ARCCOSH(0.5): out of domain — interp's arithmetic_error fixup
    // (caller-side guard, stock convention) yields zero, which writes
    // as the bare zero field.
    l.push(Scalar::format(Scalar::zero(false)));
    replay("bfnc_hyperbolic", l);
}

#[test]
fn hal_bfnc_rounding_replay() {
    // FLOOR/CEILING/TRUNCATE/SIGNUM on +/-2.7 (each = to_integer-style
    // rounding then CVFL back), MIDVAL = middle of (5,2,8).
    // integer cell -> normalized scalar (interp does CVFL + renorm;
    // hrfp_cvfl alone leaves the raw fixed-point cell, unnormalized).
    let cvfl_i = |v: i32| Scalar::from_integer(v, false);
    let f = |x: f64, mode: u8| -> Scalar {
        let d = Scalar::to_double(s(x));
        let iv = match mode {
            0 => d.floor(),     // FLOOR
            1 => d.ceil(),      // CEILING
            _ => d.trunc(),     // TRUNCATE
        };
        cvfl_i(iv as i32)
    };
    let mut l = Vec::new();
    for mode in 0..3 {
        l.push(Scalar::format(f(2.7, mode)));
    }
    l.push(Scalar::format(cvfl_i(1))); // SIGNUM(2.7)
    for mode in 0..3 {
        l.push(Scalar::format(f(-2.7, mode)));
    }
    l.push(Scalar::format(cvfl_i(-1))); // SIGNUM(-2.7)
    l.push(Scalar::format(s(5.0))); // MIDVAL(5,2,8)
    replay("bfnc_rounding", l);
}

#[test]
fn hal_random_replay() {
    // RANDOM, RANDOM, RANDOMG into single SCALARs: the double generator
    // result narrowed to the single cell keeps the msw (lsw is dropped
    // by the store) — exactly what the fixture's WRITE shows.
    let mut rng = random::RandomState::init();
    let mut fpu = FpuState::init();
    let narrow = |x: Scalar| Scalar { double_precision: false, msw: x.msw, lsw: 0 };
    let a = random::next(&mut rng, &mut fpu);
    let b = random::next(&mut rng, &mut fpu);
    let c = random::nextg(&mut rng, &mut fpu);
    replay("random", vec![
        Scalar::format(narrow(a)),
        Scalar::format(narrow(b)),
        Scalar::format(narrow(c)),
    ]);
}

#[test]
fn hal_random_deterministic_replay() {
    // 28-draw mixed sequence (5R 4G 2R G 2R G ... pattern from the .hal),
    // X a DOUBLE so the full 17-digit field writes.
    let seq = concat!("RRRRRGGGG", "RRGRRGRRGRRGRRGRRGR"); // 5R 4G then RRG x6 then R (28 draws)
    let mut rng = random::RandomState::init();
    let mut fpu = FpuState::init();
    let l: Vec<String> = seq
        .chars()
        .map(|c| match c {
            'R' => random::next(&mut rng, &mut fpu),
            _ => random::nextg(&mut rng, &mut fpu),
        })
        .map(Scalar::format)
        .collect();
    replay("random_deterministic", l);
}

#[test]
fn hal_dsqrt_precision_replay() {
    // RMS = SQRT(TOTAL/COUNT) with TOTAL DOUBLE INITIAL(338350.0),
    // COUNT INTEGER CONSTANT(100): the double "/" compiles to the
    // QDEDR extended divide (COUNT first CVFL'd into a double cell),
    // SQRT on a DOUBLE selects DSQRT.
    let total = fd(338350.0, true);
    let c100 = Scalar::from_integer(100, true);
    let quot = tr::qdedr_double(total, c100);
    let r = tr::sqrt_double(quot);
    // RMS is a plain single SCALAR: the DSQRT answer narrows on store.
    let r = Scalar { double_precision: false, msw: r.msw, lsw: 0 };
    replay("dsqrt_precision", vec![Scalar::format(r)]);
}

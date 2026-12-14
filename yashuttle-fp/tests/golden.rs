//! Golden tests: yashuttle-fp vs the stock-C floatIBM oracle, byte-exact.
//!
//! Inputs are harvested from the stock test/floatIBM_fixtures.h corpus
//! (oracle/harvest_inputs.py); goldens are `oracle/probe` output over those
//! inputs (oracle/run_goldens.sh) and additionally cross-check 0-mismatch
//! against the fixture header's own expectations (73,064 rows, see NOTES).
//! Rust formats each result with the same printf layout as the probe.

use yashuttle_fp as fp;

fn lines(name: &str) -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(dir.join("tests/fixtures/inputs").join(name))
        .expect("input file")
        .lines()
        .map(|s| s.to_string())
        .collect()
}

/// Compare a Rust-produced output blob against the committed golden,
/// reporting the first divergence before panicking.
fn check(name: &str, got: &[String]) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let want = std::fs::read_to_string(dir.join("tests/golden").join(format!("{name}.out")))
        .expect("golden (oracle/run_goldens.sh)");
    let want: Vec<&str> = want.lines().collect();
    assert_eq!(got.len(), want.len(), "{name}: line count");
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        if g != w {
            panic!("{name} line {}:\n rust: {g}\n  c: {w}", i + 1);
        }
    }
    assert!(!got.is_empty(), "{name}: empty output");
}

fn parse2(l: &str) -> (fp::FloatIBM, fp::FloatIBM) {
    let w: Vec<&str> = l.split_whitespace().collect();
    (
        fp::from64(u32::from_str_radix(w[0], 16).unwrap(), u32::from_str_radix(w[1], 16).unwrap()),
        fp::from64(u32::from_str_radix(w[2], 16).unwrap(), u32::from_str_radix(w[3], 16).unwrap()),
    )
}

#[test]
fn golden_accessors() {
    let got: Vec<String> = lines("accessors.txt")
        .iter()
        .map(|l| {
            let (a, _) = parse2(&format!("{l} 0 0"));
            let fb = fp::gfracbits(&a);
            format!(
                "{:08x} {:08x} {} {} {:08x} {:08x}",
                fp::to32(&a), fp::to64y(&a), fp::gsign(&a), fp::gexp(&a),
                (fb >> 32) as u32, (fb & 0xFFFF_FFFF) as u32
            )
        })
        .collect();
    check("accessors", &got);
}

#[test]
fn golden_normalize() {
    let got: Vec<String> = lines("normalize.txt")
        .iter()
        .map(|l| {
            let (mut a, _) = parse2(&format!("{l} 0 0"));
            fp::normalize(&mut a);
            format!("{:08x} {:08x}", fp::to64x(&a), fp::to64y(&a))
        })
        .collect();
    check("normalize", &got);
}

#[test]
fn golden_compe() {
    let got: Vec<String> = lines("compe.txt")
        .iter()
        .map(|l| {
            let (a, b) = parse2(l);
            format!("{}", fp::compe_anomalous(&a, &b))
        })
        .collect();
    check("compe", &got);
}

fn golden_binop(name: &str, f: fn(&fp::FloatIBM, &fp::FloatIBM) -> fp::FloatIBMResult) {
    let got: Vec<String> = lines("binops.txt")
        .iter()
        .map(|l| {
            let (a, b) = parse2(l);
            let r = f(&a, &b);
            format!(
                "{} {:08x} {:08x}",
                r.exc, fp::to64x(&r.result), fp::to64y(&r.result)
            )
        })
        .collect();
    check(name, &got);
}

#[test]
fn golden_adde() {
    golden_binop("addE", fp::add_e);
}
#[test]
fn golden_sube() {
    golden_binop("subE", fp::sub_e);
}
#[test]
fn golden_mule() {
    golden_binop("mulE", fp::mul_e);
}
#[test]
fn golden_mulqee() {
    golden_binop("mulQeE", fp::mul_qe_e);
}
#[test]
fn golden_mulqes() {
    golden_binop("mulQeS", fp::mul_qe_s);
}
#[test]
fn golden_dive() {
    golden_binop("divE", fp::div_e);
}

#[test]
fn golden_cvfx() {
    let got: Vec<String> = lines("cvfx.txt")
        .iter()
        .map(|l| {
            let (a, _) = parse2(&format!("{l} 0 0"));
            let r = fp::cvfx(&a);
            format!("{:08x} {}", r.result as u32, r.exc)
        })
        .collect();
    check("cvfx", &got);
}

#[test]
fn golden_cvfl() {
    let got: Vec<String> = lines("cvfl.txt")
        .iter()
        .map(|l| {
            let r = fp::cvfl(l.trim().parse::<i32>().unwrap());
            format!("{:08x} {:08x}", fp::to64x(&r), fp::to64y(&r))
        })
        .collect();
    check("cvfl", &got);
}

#[test]
fn golden_floatrt() {
    let got: Vec<String> = lines("floatrt.txt")
        .iter()
        .map(|l| {
            let bits = u64::from_str_radix(l.trim(), 16).unwrap();
            let r = fp::from_float(f64::from_bits(bits));
            format!(
                "{:08x} {:08x} {:016x}",
                fp::to64x(&r), fp::to64y(&r), fp::to_float(&r).to_bits()
            )
        })
        .collect();
    check("floatrt", &got);
}

#[test]
fn golden_tofloat() {
    let got: Vec<String> = lines("tofloat.txt")
        .iter()
        .map(|l| {
            let (a, _) = parse2(&format!("{l} 0 0"));
            format!("{:016x}", fp::to_float(&a).to_bits())
        })
        .collect();
    check("tofloat", &got);
}

/// Stock quirk pinned (floatIBM.h: "x <= 0 -> negative"): ssign(0) sets
/// the sign bit. No golden corpus path reaches ssign with 0 (gsign only
/// ever yields ±1), so pin the boundary directly — this is what kills the
/// ssign_zero_pos poison mutant that the goldens alone cannot see.
#[test]
fn quirk_ssign_zero_is_negative() {
    let mut f = fp::zero();
    fp::ssign(&mut f, 0);
    assert_eq!(f.data8[0] & 0x80, 0x80);
    fp::ssign(&mut f, 1);
    assert_eq!(f.data8[0] & 0x80, 0);
}

/// Stock quirk pinned: POO 8.11 false equality at fraction-difference
/// exactly 0x08000000. Golden corpus alone cannot see the anomaly constant
/// (no corpus pair reaches that prealigned difference), so the boundary is
/// asserted directly — kills the compe_anom_off mutant.
/// Case: a=0x41000000_01000000 (exp1, X=2^24), b=0x40000000_08000000
/// (exp0, Y=2^27); prealign makes aMant=X<<4=2^28, rMant=2^28-2^27=0x08000000.
#[test]
fn quirk_compe_anomaly_false_equality() {
    let a = fp::from64(0x4100_0000, 0x0100_0000);
    let b = fp::from64(0x4000_0000, 0x0800_0000);
    assert_eq!(fp::compe_anomalous(&a, &b), 0); // POO 8.11: reports EQUAL
    // Just above the anomaly the true order shows: diff 0x10 -> a<b.
    let b2 = fp::from64(0x4000_0000, 0x1000_0010);
    assert_eq!(fp::compe_anomalous(&a, &b2), 3);
}

//! Byte-golden differential tests: mirrors oracle/probe.c line-for-line
//! against the stock H2 C, regenerating every scenario's raw-bits output
//! from the Rust port and byte-comparing with tests/golden/<scenario>.out.
//!
//! Goldens regenerated with: bash oracle/build.sh && for s in value random
//! matrix trig1 trig2; do ./oracle/probe $s > tests/golden/$s.out; done
//! (the committed goldens come from THAT probe, never hand-written).

use yashuttle_halmat_math::fpu::FpuState;
use yashuttle_halmat_math::matrix;
use yashuttle_halmat_math::random;
use yashuttle_halmat_math::transcendental as tr;
use yashuttle_halmat_math::value::{self, Scalar};

fn fd(v: f64, dbl: bool) -> Scalar {
    Scalar::from_double(v, dbl)
}
fn mkw(msw: u32, lsw: u32, dbl: bool) -> Scalar {
    Scalar { double_precision: dbl, msw, lsw }
}

struct Out(String);
impl Out {
    fn pw(&mut self, tag: &str, s: Scalar) {
        self.0.push_str(&format!("{} {:08x} {:08x} {}\n", tag, s.msw, s.lsw, s.double_precision as i32));
    }
    fn pd(&mut self, tag: &str, d: f64) {
        self.0.push_str(&format!("{} {:016x}\n", tag, d.to_bits()));
    }
    fn ps(&mut self, tag: &str, s: &str) {
        self.0.push_str(&format!("{} ~{}~\n", tag, s));
    }
    fn pn(&mut self, tag: &str, v: i64) {
        self.0.push_str(&format!("{} {}\n", tag, v));
    }
    fn pfpu(&mut self, tag: &str, f: &FpuState) {
        self.0.push_str(&format!("{} f1={:08x} f3={:08x} f5={:08x} f7={:08x}\n", tag, f.f1, f.f3, f.f5, f.f7));
    }
    fn raw(&mut self, line: String) {
        self.0.push_str(&line);
        self.0.push('\n');
    }
}

fn check(scenario: &str, got: &str) {
    let path = format!("{}/tests/golden/{}.out", env!("CARGO_MANIFEST_DIR"), scenario);
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e} — regenerate per file header", path));
    let mut diffs = 0;
    let wl: Vec<&str> = want.lines().collect();
    let gl: Vec<&str> = got.lines().collect();
    for i in 0..wl.len().max(gl.len()) {
        let w = wl.get(i).copied().unwrap_or("<EOF>");
        let g = gl.get(i).copied().unwrap_or("<EOF>");
        if w != g {
            println!("line {}: want {:?} got {:?}", i + 1, w, g);
            diffs += 1;
            if diffs >= 10 {
                break;
            }
        }
    }
    assert_eq!((wl.len(), gl.len(), diffs), (wl.len(), wl.len(), 0),
        "scenario {scenario}: byte-diff vs committed golden");
}

#[test]
fn golden_value() {
    let mut o = Out(String::new());
    let ints = [0i32, 1, -1, 15, 16, -16, 32767, -32768, 100000, 2147483647, i32::MIN];
    for &v in &ints {
        for d in 0..2 {
            o.pw(&format!("FROMI{}_{}", v, d), Scalar::from_integer(v, d != 0));
        }
    }
    let tv = [0.5, -0.5, 1.5, 2.5, 3.5, -7.5, -7.2, 7.2, 100.5, 0.9, 2.9, 7.6,
              -50000000000.0, 2000000000.0, -2000000000.0, 2147483648.0, 0.0,
              32766.9, 32767.8, -32767.9, -32768.2, 2147483646.6];
    for &v in &tv {
        for d in 0..2 {
            let s = fd(v, d != 0);
            o.pn(&format!("TOI_{}", d), Scalar::to_integer(s) as i64);
            o.pn(&format!("TOIW_{}", d), Scalar::to_integer_wide(s) as i64);
            o.pn(&format!("TOIWIDE_{}", d), value::double_to_integer_wide(v) as i64);
        }
    }
    let fv = [0.0, -0.0, 0.1, 1.0, 3.75, 3383.5, -2.5, 1e100, 1e-100,
              123456789.0, 16.0, 0.0625, 0.06249999, -1e-300, 268435456.0];
    for &v in &fv {
        for d in 0..2 {
            let s = fd(v, d != 0);
            o.pw(&format!("FD_{}", d), s);
            o.pd(&format!("FD2D_{}", d), Scalar::to_double(s));
        }
    }
    let tw: [(u32, u32, bool); 7] = [
        (0x41200000, 0, false), (0x40200000, 0, false), (0xc1100000, 0, false),
        (0x00000000, 0x10000000, true),
        (0xffffffff, 0xffffffff, true),
        (0x41100000, 0x00000001, true),
        (0x47f00000, 0, false),
    ];
    for (i, &(m, l, d)) in tw.iter().enumerate() {
        o.pd(&format!("TD{}", i), Scalar::to_double(mkw(m, l, d)));
    }

    let ar = [(1.5, 2.25), (2.25, 1.5), (1.0, -1.0), (3.0, 3.0), (1e20, 1.0),
              (1.0, 1e-8), (16777216.0, 1.0), (0.0, 5.0), (5.0, 0.0), (2.0, 4.0),
              (100.0, 0.001), (-7.5, 2.5), (1e30, 1e-30), (1.0, 2.44140625e-5),
              (1.0, 1.0 / 67108864.0)];
    for &(av, bv) in &ar {
        for d in 0..3 {
            let a = fd(av, d != 0);
            let b = fd(bv, d != 2);
            o.pw(&format!("ADD_{}", d), Scalar::add(a, b));
            o.pw(&format!("SUB_{}", d), Scalar::sub(a, b));
            o.pw(&format!("SUBR_{}", d), Scalar::sub(b, a));
            o.pw(&format!("MUL_{}", d), Scalar::multiply(a, b));
            match Scalar::divide(a, b) {
                Some(q) => o.pw(&format!("DIV_{}", d), q),
                None => o.pn(&format!("DIV_{}", d), -1),
            }
            match Scalar::divide(b, a) {
                Some(q) => o.pw(&format!("DIVR_{}", d), q),
                None => o.pn(&format!("DIVR_{}", d), -1),
            }
        }
    }
    {
        let one = mkw(0x41100000, 0, true);
        let zero = Scalar::zero(true);
        o.pw("CANCEL", Scalar::sub(one, one));
        match Scalar::divide(one, zero) {
            Some(q) => o.pw("DIVZERO", q),
            None => o.pn("DIVZERO", 0),
        }
        o.pw("DIVZERODIV", Scalar::divide(zero, one).expect("5/0-style divide must succeed"));
        let big = mkw(0x47f00000, 0, false);
        o.pw("MULOVF", Scalar::multiply(big, big));
        o.pw("ADDNEGU", Scalar::sub(mkw(0x01100000, 0, false), big));
    }
    let fmtv = [0.0, 3.75, 1.4142132, -0.5, 1e100, 1e-8, 12345.678, 268435456.0, -1234.5];
    for (i, &v) in fmtv.iter().enumerate() {
        o.ps(&format!("FMTS{}", i), &Scalar::format(fd(v, false)));
        o.ps(&format!("FMTD{}", i), &Scalar::format(fd(v, true)));
    }
    o.ps("FMT_NEGZERO", &Scalar::format(mkw(0x80000000, 0, false)));
    check("value", &o.0);
}

#[test]
fn golden_random() {
    let mut o = Out(String::new());
    for v in [0i32, 1, -1, 1435, 65539, 2147483647, i32::MIN] {
        o.pn("CVFL_IN", v as i64);
        o.pw("CVFL", random::hrfp_cvfl(v));
    }
    let pr: [(u32, u32, u32, u32); 6] = [
        (0x41100000, 0, 0x41200000, 0),
        (0x41100000, 0, 0xc1100000, 0),
        (0x00000000, 0x10000000, 0x41100000, 0),
        (0x41200000, 0x8000000, 0x3d200000, 0),
        (0xc3100000, 0, 0x41100000, 0x1),
        (0x47100000, 0, 0x3d200000, 0),
    ];
    for (i, &(am, al, bm, bl)) in pr.iter().enumerate() {
        let a = mkw(am, al, true);
        let b = mkw(bm, bl, true);
        o.pw(&format!("ADDE_{}", i), random::hrfp_add_e(&a, &b));
        o.pw(&format!("SUBE_{}", i), random::hrfp_sub_e(&a, &b));
        o.pw(&format!("MULE_{}", i), random::hrfp_mul_e(&a, &b));
        o.pw(&format!("MULQE_{}", i), random::hrfp_mul_qe_e(&a, &b));
        if bm != 0 || bl != 0 {
            o.pw(&format!("DIVE_{}", i), random::hrfp_div_e(&a, &b));
        }
    }
    for sh in 12..=15 {
        let a = mkw(0x41100000, 0x00000001, true);
        let e = 65 - sh;
        let b = mkw(((e as u32) << 24) | 0x400000, 0, true);
        o.pw(&format!("ADDSH{}", sh), random::hrfp_add_e(&a, &b));
        o.pw(&format!("SUBSH{}", sh), random::hrfp_sub_e(&a, &b));
    }
    {
        let mut rng = random::RandomState::init();
        let mut fpu = FpuState::init();
        for i in 0..24 {
            let x = random::next(&mut rng, &mut fpu);
            o.raw(format!("RANU {} {:08x} {:08x} {} seed={:08x}", i, x.msw, x.lsw,
                          x.double_precision as i32, rng.seed as u32));
        }
        o.pfpu("RANU_END", &fpu);
    }
    {
        let mut rng = random::RandomState::init();
        let mut fpu = FpuState::init();
        fpu.f1 = 0x41200000;
        for i in 0..8 {
            let x = random::next(&mut rng, &mut fpu);
            o.raw(format!("RANUL {} {:08x} {:08x} {} f1={:08x}", i, x.msw, x.lsw,
                          x.double_precision as i32, fpu.f1));
        }
    }
    {
        let mut rng = random::RandomState::init();
        let mut fpu = FpuState::init();
        for i in 0..5 {
            let x = random::nextg(&mut rng, &mut fpu);
            o.raw(format!("RANDG {} {:08x} {:08x} {} f1={:08x}", i, x.msw, x.lsw,
                          x.double_precision as i32, fpu.f1));
        }
    }
    {
        let mut rng = random::RandomState::init();
        let mut fpu = FpuState::init();
        for it in 0..3 {
            let x = random::next(&mut rng, &mut fpu);
            let y = random::next(&mut rng, &mut fpu);
            let x2 = Scalar::multiply(x, x);
            let y2 = Scalar::multiply(y, y);
            let z = Scalar::add(x2, y2);
            let v = random::next(&mut rng, &mut fpu);
            o.raw(format!("CHAIN{} {:08x} {:08x} | {:08x} {:08x} | {:08x} {:08x} | {:08x} {:08x} | f1={:08x}",
                it, x.msw, x.lsw, y.msw, y.lsw, z.msw, z.lsw, v.msw, v.lsw, fpu.f1));
        }
    }
    check("random", &o.0);
}

#[test]
fn golden_matrix() {
    let mut o = Out(String::new());
    let print_mat = |o: &mut Out, tag: &str, m: &[Scalar], n: usize| {
        assert_eq!(m.len(), n * n, "print_mat {tag}");
        for i in 0..n * n {
            o.pw(&format!("{}_{}", tag, i), m[i]);
        }
    };
    let fill = |vals: &[i32], dbl: bool| -> Vec<Scalar> {
        vals.iter().map(|&v| Scalar::from_double(v as f64, dbl)).collect()
    };

    {
        let in2 = fill(&[2, 1, 1, 3], false);
        for leak in 0..2 {
            let mut fpu = FpuState::init();
            if leak == 1 {
                fpu.f1 = 0x40800000;
            }
            let out = matrix::invert_single(&in2, 2, &mut fpu);
            o.pn("INV2_OK", out.is_some() as i64);
            print_mat(&mut o, "INV2", out.as_deref().unwrap_or(&[]), 2);
            o.pfpu("INV2_F", &fpu);
        }
    }
    {
        let in3 = fill(&[4, 3, 2, 1, 5, 7, 3, 1, 6], false);
        let mut fpu = FpuState::init();
        let out = matrix::invert_single(&in3, 3, &mut fpu);
        o.pn("INV3_OK", out.is_some() as i64);
        print_mat(&mut o, "INV3", out.as_deref().unwrap_or(&[]), 3);
        o.pfpu("INV3_F", &fpu);
    }
    {
        let in4 = fill(&[2, 1, 0, 0, 1, 3, 1, 0, 0, 1, 4, 1, 0, 0, 1, 5], false);
        let mut fpu = FpuState::init();
        let out = matrix::invert_single(&in4, 4, &mut fpu);
        o.pn("INV4_OK", out.is_some() as i64);
        print_mat(&mut o, "INV4", out.as_deref().unwrap_or(&[]), 4);
        o.pfpu("INV4_F", &fpu);
        let in4d = fill(&[2, 1, 0, 0, 1, 3, 1, 0, 0, 1, 4, 1, 0, 0, 1, 5], true);
        let outd = matrix::invert_double(&in4d, 4);
        o.pn("INVD4_OK", outd.is_some() as i64);
        print_mat(&mut o, "INVD4", outd.as_deref().unwrap_or(&[]), 4);
    }
    {
        let s2 = fill(&[1, 2, 2, 4], false);
        let s3 = fill(&[1, 2, 3, 2, 4, 6, 1, 1, 1], false);
        let z4 = fill(&[0; 16], false);
        let mut fpu = FpuState::init();
        for _ in 0..3 {
            o.pn("SING2", matrix::invert_single(&s2, 2, &mut fpu).is_some() as i64);
        }
        for _ in 0..3 {
            let r = matrix::invert_single(&s3, 3, &mut fpu);
            o.pn("SING3", r.is_some() as i64);
            o.pfpu("SING3_F", &fpu);
        }
        o.pn("SING4", matrix::invert_single(&z4, 4, &mut fpu).is_some() as i64);
        let s2d = fill(&[1, 2, 2, 4], true);
        o.pn("SINGD2", matrix::invert_double(&s2d, 2).is_some() as i64);
        let s3d = fill(&[1, 2, 3, 2, 4, 6, 1, 1, 1], true);
        o.pn("SINGD3", matrix::invert_double(&s3d, 3).is_some() as i64);
    }
    {
        let v4 = fill(&[3, 1, 0, 2, 1, 4, 1, 0, 0, 1, 5, 1, 2, 0, 1, 6], false);
        o.pw("DET4", matrix::determinant_single(&v4, 4));
        let v5 = fill(&[5, 1, 0, 0, 2, 1, 4, 1, 0, 0, 0, 1, 5, 1, 0, 0, 0, 1, 6, 1, 2, 0, 0, 1, 7], false);
        o.pw("DET5", matrix::determinant_single(&v5, 5));
    }
    {
        let d2 = fill(&[2, 1, 1, 3], true);
        let out = matrix::invert_double(&d2, 2);
        o.pn("INVD2_OK", out.is_some() as i64);
        print_mat(&mut o, "INVD2", out.as_deref().unwrap_or(&[]), 2);
        let d3 = fill(&[4, 3, 2, 1, 5, 7, 3, 1, 6], true);
        let out = matrix::invert_double(&d3, 3);
        o.pn("INVD3_OK", out.is_some() as i64);
        print_mat(&mut o, "INVD3", out.as_deref().unwrap_or(&[]), 3);
    }
    {
        let inx = vec![mkw(0x41100000, 0, false)];
        let mut fpu = FpuState::init();
        o.pn("INV0", matrix::invert_single(&inx, 0, &mut fpu).is_some() as i64);
        o.pn("INVD9", matrix::invert_double(&inx, 9).is_some() as i64);
    }
    check("matrix", &o.0);
}

#[test]
fn golden_trig1() {
    let mut o = Out(String::new());
    let one = |o: &mut Out, tag: &str, v: f64, f: fn(Scalar, &mut FpuState) -> Scalar| {
        let mut fpu = FpuState::init();
        let x = fd(v, false);
        let r = f(x, &mut fpu);
        o.pw(tag, r);
        o.pfpu(tag, &fpu);
    };
    for (tag, v) in [("EXP0", 0.0), ("EXP1", 2.0), ("EXPN", -1.0), ("EXPP", 50.0), ("EXPQ", -100.0)] {
        one(&mut o, tag, v, tr::exp_single);
    }
    for (tag, v) in [("LOG1", 1.0), ("LOG2", 2.0), ("LOGH", 0.5), ("LOGL", 0.001), ("LOGM", 0.99999), ("LOGT", 1.5)] {
        one(&mut o, tag, v, tr::log_single);
    }
    {
        let mut fpu = FpuState::init();
        let x = fd(2.0, false);
        o.pw("LOGC1", tr::log_single(x, &mut fpu));
        o.pfpu("LOGC1", &fpu);
        fpu.f1 = 0;
        o.pw("LOGC2", tr::log_single(x, &mut fpu));
        o.pfpu("LOGC2", &fpu);
    }
    for (tag, v) in [("ATANT", 0.00001), ("ATANS", 0.1), ("ATANH1", 0.5), ("ATANH2", -0.5), ("ATANS2", -0.1)] {
        one(&mut o, tag, v, tr::atanh_single);
    }
    for (tag, v) in [("ASINHZ", -0.5), ("ASINHA", 0.5), ("ASINHT", 0.0001), ("ASINHB", 200.0), ("ASINHC", -200.0)] {
        one(&mut o, tag, v, tr::asinh_single);
    }
    for (tag, v) in [("SINH0", 0.0), ("SINHA", 0.5), ("SINHB", 2.0), ("SINHC", -2.0), ("SINHD", 100.0)] {
        one(&mut o, tag, v, tr::sinh_single);
    }
    for (tag, v) in [("COSH0", 0.0), ("COSHA", 0.5), ("COSHB", 100.0)] {
        one(&mut o, tag, v, tr::cosh_single);
    }
    for (tag, v) in [("TANHA", 0.00001), ("TANHB", 0.1), ("TANHC", 0.5), ("TANHD", 2.0), ("TANHE", -2.0), ("TANHF", 10.0)] {
        one(&mut o, tag, v, tr::tanh_single);
    }
    for (tag, v) in [("ACOSHA", 1.0), ("ACOSHB", 1.5), ("ACOSHC", 5.0), ("ACOSHD", 1000000.0)] {
        one(&mut o, tag, v, tr::arccosh_single);
    }
    for (tag, v) in [("SQRTA", 1.25), ("SQRTB", 2.0), ("SQRTC", 0.0625), ("SQRTD", 100.0)] {
        one(&mut o, tag, v, tr::sqrt_single);
    }
    {
        // raw-word inputs at the sweep first-diff points (see oracle/sweep)
        let w = |m: u32| Scalar::from_ibm_words(m, 0, false);
        let mut fpu = FpuState::init();
        o.pw("ATANSW", tr::atanh_single(w(0x4020_0040), &mut fpu));
        o.pfpu("ATANSW", &fpu);
        let mut fpu = FpuState::init();
        o.pw("TANHW", tr::tanh_single(w(0x40A3_4000), &mut fpu));
        o.pfpu("TANHW", &fpu);
        let mut fpu = FpuState::init();
        o.pw("SQRTW1", tr::sqrt_single(w(0x6600_3255), &mut fpu));
        o.pfpu("SQRTW1", &fpu);
        let mut fpu = FpuState::init();
        o.pw("SQRTW2", tr::sqrt_single(w(0x3C01_3871), &mut fpu));
        o.pfpu("SQRTW2", &fpu);
    }
    {
        let mut fpu = FpuState::init();
        o.pw("ASQ_A", tr::asinh_single(fd(-0.5, false), &mut fpu));
        o.pfpu("ASQ_A", &fpu);
        o.pw("ASQ_S", tr::sqrt_single(fd(1.25, false), &mut fpu));
        o.pfpu("ASQ_S", &fpu);
    }
    check("trig1", &o.0);
}

// NOTES: inputs mirror oracle/probe.c trig2 line-for-line (1.5707963/0.7853981/1.5707
// are stock probe arguments near TAN singularities, not constants).
#[allow(clippy::approx_constant)]
#[test]
fn golden_trig2() {
    let mut o = Out(String::new());
    for v in [3383.5, 2.0, 1.0, 0.25] {
        o.pw("DSQRT", tr::sqrt_double(fd(v, true)));
    }
    o.pw("DSQRTW", tr::sqrt_double(Scalar::from_ibm_words(0x4040_8000, 0, true)));
    for v in [0.1, 1.0, 2.0, 3.0, -0.7, 1.5707963, 0.7853981] {
        let mut sing = false;
        let r = tr::tan_single(fd(v, false), &mut sing);
        o.raw(format!("TAN {} {:08x} {:08x} {}", sing as i32, r.msw, r.lsw, r.double_precision as i32));
    }
    for v in [0.25, 1.0, 1.5707, 3.5, -0.3] {
        let mut sing = false;
        let r = tr::tan_double(fd(v, true), &mut sing);
        o.raw(format!("DTAN {} {:08x} {:08x} {}", sing as i32, r.msw, r.lsw, r.double_precision as i32));
    }
    for (a, b) in [(5.0, 3.0), (1.0, 3.0), (7.0, 9.0), (-2.0, 8.0), (1e20, 3.0)] {
        o.pw("QDEDR", tr::qdedr_double(fd(a, true), fd(b, true)));
    }
    for v in [0.0, 0.00001, 0.1, 0.25, 0.268, 1.0, 2.0, 100.0] {
        o.pw("ATAN", tr::atan_single(fd(v, false)));
    }
    for (s, c) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0), (3.0, 4.0), (0.0, 1.0), (1.0, 0.0),
                   (0.5, -0.5), (-2.0, -2.0), (0.00001, 1.0), (100.0, 0.01)] {
        o.pw("ATAN2S", tr::atan2_single(fd(s, false), fd(c, false)));
    }
    for (s, c) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (5.0, 3.0), (0.0, 2.0), (2.0, 0.0)] {
        o.pw("ATAN2D", tr::atan2_double(fd(s, true), fd(c, true)));
    }
    o.pw("ATAN2D_PIO2", tr::atan2_double(fd(1.0, true), fd(16f64.powi(17), true)));
    o.pw("ATAN2D_ZERO", tr::atan2_double(fd(1.0, true), fd(16f64.powi(20), true)));
    o.pw("ATAN2D_SC1", tr::atan2_double(fd(16f64.powi(-60), true), fd(16f64.powi(-52), true)));
    o.pw("ATAN2D_SC2", tr::atan2_double(fd(16f64.powi(61), true), fd(16f64.powi(50), true)));
    o.pw("ATAN2D_NEGS", tr::atan2_double(fd(-1.0, true), fd(-3.0, true)));
    {
        let mut fpu = FpuState::init();
        o.pw("CH_EXP", tr::exp_single(fd(1.0, false), &mut fpu));
        o.pfpu("CH_EXP", &fpu);
        o.pw("CH_LOG", tr::log_single(fd(2.0, false), &mut fpu));
        o.pfpu("CH_LOG", &fpu);
        let mut sing = false;
        o.pw("CH_TAN", tr::tan_single(fd(0.5, false), &mut sing));
        o.pw("CH_SQ", tr::sqrt_single(fd(2.0, false), &mut fpu));
        o.pfpu("CH_SQ", &fpu);
        o.pw("CH_SIN", tr::sinh_single(fd(2.0, false), &mut fpu));
        o.pfpu("CH_SIN", &fpu);
    }
    check("trig2", &o.0);
}

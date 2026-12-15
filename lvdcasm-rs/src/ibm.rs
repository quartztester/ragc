//! Shared IBM-float model for arithmetic360.py / arithmeticIBM.py
//! (wave-2 standalone tools).  One parameterized engine mirrors both stock
//! scripts: base-16/24-bit (IBM 360 single precision) and base-2/27-bit
//! (IBM 7090/7094), including stock's float64 multiply path (Python `/`
//! produces a float64, and the normalize loops compare/step as floats).

use crate::pyfmt::*;

#[derive(Clone, Copy)]
pub struct System {
    pub ebase_bits: i64, // 4 (360) or 1 (7090)
    pub bias: i64,       // 64 (360) or 128 (7090)
    pub mant_bits: i64,  // 24 (360) or 27 (7090)
    pub signed_octal: bool, // 7090 ibmToOctal XORs negatives; 360 does not
}

impl System {
    fn ebase(&self) -> f64 {
        (1i64 << self.ebase_bits) as f64
    }
    fn max_exp(&self) -> i64 {
        self.bias - 1
    }
    fn min_exp(&self) -> i64 {
        -self.bias
    }
    fn max_fraction1(&self) -> f64 {
        (1i128 << self.mant_bits) as f64
    }
    fn max_fraction(&self) -> f64 {
        self.max_fraction1() - 1.0
    }
    fn floor_fraction(&self) -> f64 {
        (1i128 << (self.mant_bits - self.ebase_bits)) as f64
    }
}

pub const IBM360: System =
    System { ebase_bits: 4, bias: 64, mant_bits: 24, signed_octal: false };
pub const IBM7090: System =
    System { ebase_bits: 1, bias: 128, mant_bits: 27, signed_octal: true };

#[derive(Clone, Copy)]
pub struct Ibm {
    pub negative: bool,
    pub exponent: i64,
    pub fraction: f64, // always integral-valued; float matches the stock loops
}

fn zero() -> Ibm {
    Ibm { negative: false, exponent: 0, fraction: 0.0 }
}

impl Ibm {
    pub fn py_repr(&self) -> String {
        pyfmt(
            "{'negative': %s, 'exponent': %d, 'fraction': %d}",
            &[
                FmtArg::st(if self.negative { "True" } else { "False" }),
                FmtArg::I(self.exponent as i128),
                FmtArg::I(self.fraction as i128),
            ],
        )
    }
}

/// toIBM(): float() parse (with the hard-coded P.CSR alias), normalize,
/// round-to-nearest fraction.  None on unparseable input or exponent >max.
pub fn to_ibm(sys: &System, value: &str) -> Option<Ibm> {
    let value = if value == "P.CSR" { "4063.492" } else { value };
    let mut value = py_float(value)?;
    if value == 0.0 {
        return Some(zero());
    }
    let mut negative = false;
    if value < 0.0 {
        negative = true;
        value = -value;
    }
    let mut exponent = 0i64;
    while value >= 1.0 {
        exponent += 1;
        value /= sys.ebase();
    }
    loop {
        let bigger = value * sys.ebase();
        if bigger >= 1.0 {
            break;
        }
        value = bigger;
        exponent -= 1;
    }
    if exponent > sys.max_exp() {
        return None;
    }
    if exponent < sys.min_exp() {
        return Some(zero());
    }
    // stock: int(0.5 + value * maxFraction1)
    let fraction = (0.5f64 + value * sys.max_fraction1()).trunc();
    Some(Ibm { negative, exponent, fraction })
}

/// fromIBM() — stock's try/except means None maps to the string "None".
pub fn from_ibm(sys: &System, v: Option<Ibm>) -> String {
    match v {
        None => "None".to_string(),
        Some(v) => {
            let mut value = v.fraction / sys.max_fraction1();
            value *= 2f64.powi((sys.ebase_bits * v.exponent) as i32);
            if v.negative {
                value = -value;
            }
            py_float_repr(value)
        }
    }
}

/// addIBM(value1, value2, subtract)
pub fn add_ibm(sys: &System, v1: Ibm, v2: Ibm, subtract: bool) -> Option<Ibm> {
    let mut exponent1 = v1.exponent;
    let mut exponent2 = v2.exponent;
    let mut f1 = v1.fraction as i128;
    let mut f2 = v2.fraction as i128;
    if exponent1 > exponent2 {
        let shift = exponent1 - exponent2;
        f2 >>= sys.ebase_bits * shift;
        exponent2 += shift;
    } else if exponent2 > exponent1 {
        let shift = exponent2 - exponent1;
        f1 >>= sys.ebase_bits * shift;
        exponent1 += shift;
    }
    if v1.negative {
        f1 = -f1;
    }
    if v2.negative != subtract {
        f2 = -f2;
    }
    let mut exponent = exponent1;
    let mut fraction = f1 + f2;
    let negative = fraction < 0;
    if negative {
        fraction = -fraction;
    }
    while fraction > sys.max_fraction() as i128 {
        fraction >>= sys.ebase_bits;
        exponent += 1;
    }
    if fraction == 0 {
        return Some(zero());
    }
    while fraction < sys.floor_fraction() as i128 {
        fraction <<= sys.ebase_bits;
        exponent -= 1;
    }
    if exponent < sys.min_exp() {
        return Some(zero());
    }
    if exponent > sys.max_exp() {
        return None;
    }
    Some(Ibm { negative, exponent, fraction: fraction as f64 })
}

/// multiplyIBM() — float64 path exactly like stock's `/`.
pub fn multiply_ibm(sys: &System, v1: Ibm, v2: Ibm) -> Option<Ibm> {
    if v1.fraction == 0.0 || v2.fraction == 0.0 {
        return Some(zero());
    }
    let negative = v1.negative != v2.negative;
    let mut exponent = v1.exponent + v2.exponent;
    let mut fraction = v1.fraction * v2.fraction / sys.max_fraction1();
    while fraction > sys.max_fraction() {
        fraction /= sys.ebase();
        exponent += 1;
    }
    while fraction < sys.floor_fraction() {
        fraction *= sys.ebase();
        exponent -= 1;
    }
    let fraction = (fraction + 0.5).trunc();
    if exponent < sys.min_exp() {
        return Some(zero());
    }
    if exponent > sys.max_exp() {
        return None;
    }
    Some(Ibm { negative, exponent, fraction })
}

/// ibmToOctal(value, scale).  Stock 360 formula `4*e - scale + 2` and stock
/// IBM formula `bits*e - scale + (25-mant)+1` coincide for each machine.
pub fn ibm_to_octal(sys: &System, v: Option<Ibm>, scale: i64) -> String {
    match v {
        None => "None".to_string(),
        Some(v) => {
            let mut vi = v.fraction as i128;
            let shift = sys.ebase_bits * v.exponent - scale + (25 - sys.mant_bits) + 1;
            if shift > 0 {
                vi <<= shift;
            } else if shift < 0 {
                vi >>= -shift;
            }
            if vi & 1 != 0 {
                vi += 1;
            }
            if sys.signed_octal && v.negative {
                vi ^= 0o777777776;
            }
            pyfmt("%09o", &[FmtArg::I(vi)])
        }
    }
}

/// The shared --test REPL.  `allow_subtract` is False for arithmetic360.
/// EOF ends the loop; stock spins forever at EOF, so the oracle goldens are
/// generated through oracle/eof_exit.py (see NOTES.md).
pub fn repl_lines(sys: &System, allow_subtract: bool, text: &str) {
    use std::io::Write;
    // stock prints this usage header once before the REPL loop; the 360
    // script's copy lacks the '-' example and says "IBM 360 single-precision".
    for (i, line) in [
        "Numbers can include E-exponents but not B-scales.",
        "B-scales can optionally appear at the end of a line.",
        "Accepts line inputs in any of the following formats:",
        "\tnumber [Bn]",
        "\tnumber + number [Bn]",
        "\tnumber - number [Bn]",
        "\tnumber * number [Bn]",
        "The default B-scale, affecting only outputs, is B26.",
        "Notice the whitespaces delimiting operators and B-scales.",
        "Also, in place of a number you can use the literal",
        "string P.CSR, which is hard-coded as 4063.492.",
        "Any of these line formats prints out the result of",
        "the desired operation in 3 forms:  my representation",
        "of an IBM 360 single-precision floating-point number,",
        "of an IBM single-precision floating-point number,",
        "a normal fixed-point representation, and a 9-octal-digit",
        "LVDC literal. The example, from p. 190 of AS-512, of",
        "\t31440.2 * P.CSR B27",
        "results in",
        "\t{'negative': False, 'exponent': 7, 'fraction': 7984812}",
        "\t127756992.0",
        "\t363532540",
    ]
    .iter()
    .enumerate()
    {
        // line index 5 is the '-' example, and 13/14 pick the machine name.
        if i == 5 && !allow_subtract {
            continue;
        }
        if (i == 13 && allow_subtract) || (i == 14 && !allow_subtract) {
            continue;
        }
        println!("{}", line);
    }
    for raw in text.lines() {
        {
            let so = std::io::stdout();
            let mut so = so.lock();
            so.write_all(b"> ").ok();
            so.flush().ok();
        }
        let mut fields: Vec<String> =
            raw.trim().split_whitespace().map(|s| s.to_string()).collect();
        let mut scale = 26i64;
        if fields.len() > 1 {
            let last = fields[fields.len() - 1].clone();
            if last.starts_with('B') {
                match py_int(&last[1..], 10) {
                    Some(s) => {
                        scale = s as i64;
                        fields.pop();
                    }
                    None => continue, // stock: bad B-scale skips the line
                }
            }
        }
        let value: Option<Ibm> = if fields.len() == 1 {
            to_ibm(sys, &fields[0])
        } else if fields.len() == 3 {
            let v1 = to_ibm(sys, &fields[0]);
            let v2 = to_ibm(sys, &fields[2]);
            let op = fields[1].as_str();
            if op == "+" || (op == "-" && allow_subtract) {
                binop(v1, v2, |a, b| add_ibm(sys, a, b, op == "-"))
            } else if op == "*" {
                binop(v1, v2, |a, b| multiply_ibm(sys, a, b))
            } else {
                continue;
            }
        } else {
            continue;
        };
        match value {
            None => println!("None"),
            Some(v) => println!("{}", v.py_repr()),
        }
        println!("{}", from_ibm(sys, value));
        println!("{}", ibm_to_octal(sys, value, scale));
    }
    // stock prints the prompt *before* readline, so EOF costs one more prompt.
    print!("> ");
    std::io::stdout().flush().ok();
}

/// addIBM/multiplyIBM subscript their operands: a None operand is stock's
/// uncaught TypeError traceback — shortcut: rc=1 without the path text.
fn binop(
    v1: Option<Ibm>,
    v2: Option<Ibm>,
    f: impl Fn(Ibm, Ibm) -> Option<Ibm>,
) -> Option<Ibm> {
    match (v1, v2) {
        (Some(a), Some(b)) => f(a, b),
        _ => {
            // process::exit skips the stdout flush a normal return would do.
            use std::io::Write;
            std::io::stdout().flush().ok();
            std::process::exit(1)
        }
    }
}

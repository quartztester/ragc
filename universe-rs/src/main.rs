// trace generator mirroring the stock u_probe CLI (dev helper + bin).
use std::path::PathBuf;

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut fix = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut rest = Vec::new();
    let mut it = argv.iter();
    while let Some(a) = it.next() {
        if a == "--fixtures" {
            fix = PathBuf::from(it.next().unwrap());
        } else if let Some(v) = a.strip_prefix("--fixtures=") {
            fix = PathBuf::from(v);
        } else {
            rest.push(a.clone());
        }
    }
    // Stock 4-line banner (NVER + __DATE__ are build-dependent, excluded
    // from the goldens exactly as the oracle's first four lines are).
    println!("Apollo Guidance Computer IMU emulation, version rs, built now");
    println!("(c)2004,2005 Ronald S. Burkey");
    println!("Refer to http://www.ibiblio.org/apollo/index.html for more information.");
    match universe_rs::parse_args(&rest) {
        Err(()) => {
            println!("USAGE: universe-rs [--fixtures DIR] --ephem-read|--ephem-int [--planets=N] [--runge-kutta=2|4] [--timestep=T]");
            std::process::exit(0);
        }
        Ok(args) => {
            let mut out = String::new();
            let rc = universe_rs::run(&args, &fix, &mut out);
            print!("{out}");
            std::process::exit(rc);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: probe mmu|mtu <wsdir>");
        std::process::exit(2);
    }
    if let Err(e) = yashuttle_models_mem::driver::run(&args[1], &args[2]) {
        eprintln!("probe: {}", e);
        std::process::exit(1);
    }
}

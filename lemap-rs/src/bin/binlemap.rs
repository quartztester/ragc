fn main() {
    let argc = std::env::args_os().count();
    let mut stdin_data: Vec<u8> = Vec::new();
    if argc <= 1 {
        use std::io::Read;
        std::io::stdin().read_to_end(&mut stdin_data).ok();
    }
    std::process::exit(lemap_rs::binlemap::run_binlemap(argc, &stdin_data));
}

use std::os::unix::ffi::OsStrExt;

fn main() {
    let argv: Vec<Vec<u8>> = std::env::args_os()
        .map(|a| a.as_os_str().as_bytes().to_vec())
        .collect();
    std::process::exit(lemap_rs::run_lemap(&argv));
}

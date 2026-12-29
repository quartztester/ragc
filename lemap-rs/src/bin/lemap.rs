fn main() {
    // C argv bytes; lossy round-trip keeps this portable (OsStrExt is
    // unix-only) — map/source names are ASCII in every real input.
    let argv: Vec<Vec<u8>> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned().into_bytes())
        .collect();
    std::process::exit(lemap_rs::run_lemap(&argv));
}

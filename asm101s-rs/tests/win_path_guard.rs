//! Guard: no tracked path may use a Windows-reserved basename (nul, con,
//! prn, aux, com1-9, lpt1-9) or end a component in dot/space — such paths
//! break actions/checkout on windows-latest (see sw-186, the nul.xpl fixture).
#[test]
fn no_windows_reserved_paths() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let out = std::process::Command::new("git")
        .args(["-C", root, "ls-files", "-z"])
        .output()
        .expect("git ls-files");
    assert!(out.status.success(), "git ls-files failed");
    let reserved = |s: &str| {
        let s = s.to_ascii_lowercase();
        let ctail = |p: &str| s.len() == p.len() + 1
            && s.starts_with(p)
            && s[p.len()..].bytes().all(|b| (b'1'..=b'9').contains(&b));
        s == "nul" || s == "con" || s == "prn" || s == "aux"
            || ctail("com") || ctail("lpt")
    };
    let bad: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .filter(|p| {
            p.split('/').any(|c| c.ends_with('.') || c.ends_with(' '))
                || reserved(p.rsplit('/').next().unwrap_or(p).split('.').next().unwrap_or(""))
        })
        .map(str::to_string)
        .collect();
    assert!(bad.is_empty(), "Windows-reserved tracked paths: {bad:?}");
}

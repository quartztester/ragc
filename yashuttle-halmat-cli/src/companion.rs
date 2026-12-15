//! Companion-file auto-discovery — port of main.c's find_companion()
//! plus the per-mode candidate tables shared (duplicated, as in stock)
//! by run_single(), load_unit() and write_container().

pub const HALMAT_DEVICE_MAX: usize = 10; // state.h

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnitMode {
    Halmat,
    Opt,
    Py,
}

pub fn halmat_name(mode: UnitMode) -> &'static str {
    match mode {
        UnitMode::Opt => "optmat.bin",
        UnitMode::Py => "FILE1.bin",
        UnitMode::Halmat => "halmat.bin",
    }
}

/// None for --py: HAL_S_FC.py produces no COMMON*.out symbol table.
pub fn sym_name(mode: UnitMode) -> Option<&'static str> {
    match mode {
        UnitMode::Py => None,
        UnitMode::Opt => Some("COMMON3.out"),
        UnitMode::Halmat => Some("COMMON0.out"),
    }
}

/// litfile candidates, in auto-discovery preference order.
pub fn lit_candidates(mode: UnitMode) -> &'static [&'static str] {
    match mode {
        UnitMode::Py => &["FILE2.bin"],
        UnitMode::Opt => &["litfile2.bin"],
        UnitMode::Halmat => &["litfile0.bin", "litfile.bin"],
    }
}

/// memory-image candidates, in auto-discovery preference order.
pub fn mem_candidates(mode: UnitMode) -> &'static [&'static str] {
    match mode {
        UnitMode::Py => &["LIT_CHAR.bin"],
        UnitMode::Opt => &["COMMON2.out.bin.gz", "COMMON2.out.bin"],
        UnitMode::Halmat => &["COMMON0.out.bin.gz", "COMMON0.out.bin"],
    }
}

pub fn file_exists(path: &str) -> bool {
    std::fs::metadata(path).is_ok() // stock stat()==0
}

/// Stock find_companion(): join each candidate onto halmat_path's
/// directory (everything through the last '/'), return the first that
/// exists. The `out_size` cap is stock's snprintf-free memcpy bounds
/// check — a candidate that would not fit is skipped, not truncated.
pub fn find_companion(halmat_path: &str, candidates: &[&str], out_size: usize) -> Option<String> {
    let dir_len = match halmat_path.rfind('/') {
        Some(k) => k + 1,
        None => 0,
    };
    for cand in candidates {
        if dir_len + cand.len() + 1 > out_size {
            continue;
        }
        let joined = format!("{}{}", &halmat_path[..dir_len], cand);
        if file_exists(&joined) {
            return Some(joined);
        }
    }
    None
}

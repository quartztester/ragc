//! Port of debug.c's debug_color_by_name() — the ONLY part of debug.c
//! the H4 CLI tier needs (the debugger REPL itself is document-skipped
//! per the recon verdict / jWiz precedent).

/// Stock debug_color_by_name(): case-insensitive (strcasecmp, ASCII for
/// every name the CLI actually accepts) table lookup, first match wins.
/// Returns the SGR code, or None for an unrecognized name (stock leaves
/// *out untouched in that case — the caller errors out).
pub fn debug_color_by_name(name: &str) -> Option<i32> {
    const TABLE: [(&str, i32); 9] = [
        ("black", 30),
        ("red", 31),
        ("green", 32),
        ("yellow", 33),
        ("blue", 34),
        ("magenta", 35),
        ("cyan", 36),
        ("white", 37),
        ("brown", 33), // no true brown in the base 8-color ANSI palette
    ];
    TABLE
        .iter()
        .find(|(n, _)| {
            n.len() == name.len()
                && n.bytes()
                    .zip(name.bytes())
                    .all(|(a, b)| a.to_ascii_lowercase() == b.to_ascii_lowercase())
        })
        .map(|(_, code)| *code)
}

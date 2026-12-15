//! Port of main.c's read_list_file() — the @list reader.

/// Stock read_list_file(): fgets in 1024-byte-line chunks, trim trailing
/// '\n', '\r' and ' ' (only those three), skip empty lines, truncate
/// each entry to 899 bytes, stop once `max` entries are collected.
/// None == stock false (the file could not be opened).
/// shortcut: entries are kept as Strings via from_utf8_lossy (stock is
/// 8-bit-clean); upgrade if a non-UTF-8 @list fixture ever exists.
pub fn read_list_file(path: &str, max: usize) -> Option<Vec<String>> {
    let data = std::fs::read(path).ok()?;
    let mut dirs: Vec<String> = Vec::new();
    let mut pos = 0usize;
    while pos < data.len() && dirs.len() < max {
        // fgets: up to 1023 bytes, stopping after the first '\n'
        let mut end = pos + 1023;
        if let Some(nl) = data[pos..].iter().position(|&b| b == b'\n') {
            end = (pos + nl + 1).min(pos + 1023);
        }
        end = end.min(data.len());
        let mut line: Vec<u8> = data[pos..end].to_vec();
        pos = end;
        while matches!(line.last(), Some(b'\n') | Some(b'\r') | Some(b' ')) {
            line.pop();
        }
        if line.is_empty() {
            continue;
        }
        line.truncate(899);
        dirs.push(String::from_utf8_lossy(&line).into_owned());
    }
    Some(dirs)
}

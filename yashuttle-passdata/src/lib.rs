//! yashuttle-passdata — pinned yaShuttle PASS-library JSON tier (RAGC #48 row 13).
//!
//! Verbatim data tier for the three PASS-library JSONs the gui-ported-verdict
//! memo (`gui-ported-verdict/NOTES.md` §2) dispositions as pinned DATA:
//! `ported/ACCESS.json`, `ported/ERRORLIB.json`, `ported/TEMPLIB.json` from the
//! stock read-only tree `~/workspace/virtualagc/yaShuttle` (zero runtime
//! consumers per the memo's grep evidence).  This crate pins the bytes
//! (fixtures/ + SHA256SUMS), validates the PASS-library structure with a
//! std-only parser, and exposes the lookups the future PASS tier needs
//! (error-message lookup by code, template lookup by name).  No deserialization
//! crate: the contract is `object -> array of string`, so a ~90-line parser is
//! smaller than any dependency and stays auditable under `forbid(unsafe_code)`.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::Path;

// ---------------------------------------------------------------------------
// sha256 (FIPS 180-4). std-only: the fixture manifest must be checkable
// without pulling a crate into the pinned-data tier. Verified against the
// FIPS vectors in the unit tests below.
// ---------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bitlen = (bytes.len() as u64) * 8;
    let mut msg = bytes.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

/// Lowercase hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    sha256(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------------------
// PASS-library JSON parser/validator.
//
// Contract (measured on the three pinned files, gui-ported-verdict/NOTES.md §2):
// top level is a JSON object; every key is a non-empty string; every value is
// a non-empty array of strings.  shortcut: numbers/true/false/null and nested
// objects are rejected outright — none occur in any PASS library; if a future
// library needs them, extend the parser, do not loosen the contract silently.
// Duplicate keys are rejected (stock consumers are unknown; last-wins would
// silently drop an entry from a 697-row error library).
// ---------------------------------------------------------------------------

/// One PASS library: key -> value lines, kept in byte-sorted key order.
#[derive(Debug, Clone)]
pub struct PassLib {
    name: String,
    entries: BTreeMap<String, Vec<String>>,
}

impl PassLib {
    /// Parse + validate `json` as a PASS library named `name`.
    pub fn parse(name: &str, json: &str) -> Result<Self, String> {
        let mut p = Parser { s: json.as_bytes(), i: 0 };
        p.ws();
        let entries = p.obj()?;
        p.ws();
        if p.i != p.s.len() {
            return Err(format!("{name}: trailing data at offset {}", p.i));
        }
        Ok(PassLib { name: name.into(), entries })
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// Exact-key lookup.
    pub fn get(&self, key: &str) -> Option<&[String]> {
        self.entries.get(key).map(Vec::as_slice)
    }

    /// PASS-code lookup: trims and case-folds against trimmed keys, so
    /// `get_code("da9")` finds ERRORLIB's fixed-width key `"DA9     "`.
    pub fn get_code(&self, code: &str) -> Option<&[String]> {
        let want = code.trim().to_ascii_uppercase();
        self.entries
            .iter()
            .find(|(k, _)| k.trim().to_ascii_uppercase() == want)
            .map(|(_, v)| v.as_slice())
    }

    /// Deterministic normalized dump pinned by tests/golden/*.txt: a header
    /// line with the source sha256 + entry count, then one tab-separated line
    /// per entry, keys in byte order, values verbatim (padding preserved).
    pub fn normalized_dump(&self, src_sha256: &str) -> String {
        let mut out = format!("# {} sha256={src_sha256} entries={}\n", self.name, self.entries.len());
        for (k, v) in &self.entries {
            out.push_str(k);
            for s in v {
                out.push('\t');
                out.push_str(s);
            }
            out.push('\n');
        }
        out
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && (self.s[self.i] as char).is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn obj(&mut self) -> Result<BTreeMap<String, Vec<String>>, String> {
        if self.peek() != Some(b'{') {
            return Err(format!("expected object at offset {}", self.i));
        }
        self.i += 1;
        let mut map = BTreeMap::new();
        self.ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(map);
        }
        loop {
            self.ws();
            let key = self.string()?;
            if key.is_empty() {
                return Err("empty key".to_string());
            }
            self.ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' after key {key:?}"));
            }
            self.i += 1;
            self.ws();
            let val = self.string_array()?;
            if map.insert(key.clone(), val).is_some() {
                return Err(format!("duplicate key {key:?}"));
            }
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(map);
                }
                _ => return Err(format!("expected ',' or '}}' at offset {}", self.i)),
            }
        }
    }
    fn string_array(&mut self) -> Result<Vec<String>, String> {
        if self.peek() != Some(b'[') {
            return Err(format!("expected array of strings at offset {}", self.i));
        }
        self.i += 1;
        let mut v = Vec::new();
        self.ws();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Err("empty value array".to_string()); // contract: 1+ strings
        }
        loop {
            self.ws();
            v.push(self.string()?);
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Ok(v);
                }
                _ => return Err(format!("expected ',' or ']' at offset {}", self.i)),
            }
        }
    }
    fn string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("expected string at offset {}", self.i));
        }
        self.i += 1;
        let start = self.i;
        let mut bytes = Vec::new();
        loop {
            let Some(&c) = self.s.get(self.i) else {
                return Err(format!("unterminated string at offset {start}"));
            };
            self.i += 1;
            match c {
                b'"' => {
                    return String::from_utf8(bytes)
                        .map_err(|e| format!("invalid utf8 in string at offset {start}: {e}"));
                }
                b'\\' => {
                    let Some(&e) = self.s.get(self.i) else {
                        return Err("unterminated escape".to_string());
                    };
                    self.i += 1;
                    match e {
                        b'"' => bytes.push(b'"'),
                        b'\\' => bytes.push(b'\\'),
                        b'/' => bytes.push(b'/'),
                        b'b' => bytes.push(0x08),
                        b'f' => bytes.push(0x0c),
                        b'n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b't' => bytes.push(b'\t'),
                        b'u' => {
                            let cp = self.hex4()?;
                            let cp = if (0xD800..0xDC00).contains(&cp) {
                                // UTF-16 surrogate pair
                                if self.s.get(self.i) == Some(&b'\\')
                                    && self.s.get(self.i + 1) == Some(&b'u')
                                {
                                    self.i += 2;
                                    let lo = self.hex4()?;
                                    0x10000 + ((cp - 0xD800) << 10) + (lo.wrapping_sub(0xDC00))
                                } else {
                                    return Err("lone high surrogate".to_string());
                                }
                            } else {
                                cp
                            };
                            let mut buf = [0u8; 4];
                            let ch = char::from_u32(cp).ok_or_else(|| format!("bad \\u{cp:04X}"))?;
                            bytes.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return Err(format!("bad escape \\{}", e as char)),
                    }
                }
                c if c < 0x20 => return Err(format!("raw control char in string at offset {}", self.i - 1)),
                _ => bytes.push(c),
            }
        }
    }
    fn hex4(&mut self) -> Result<u32, String> {
        if self.i + 4 > self.s.len() {
            return Err("truncated \\u escape".to_string());
        }
        let hex = std::str::from_utf8(&self.s[self.i..self.i + 4])
            .map_err(|_| "bad \\u escape".to_string())?;
        let v = u32::from_str_radix(hex, 16).map_err(|_| format!("bad \\u escape {hex}"))?;
        self.i += 4;
        Ok(v)
    }
}

/// Load `fixtures/<name>` and check it against `fixtures/SHA256SUMS`, then
/// parse + validate. Returns the pinned source bytes alongside the library.
pub fn load_fixture(dir: &Path, name: &str) -> Result<(Vec<u8>, PassLib), String> {
    let bytes = std::fs::read(dir.join(name)).map_err(|e| format!("{name}: read: {e}"))?;
    let sums = std::fs::read_to_string(dir.join("SHA256SUMS")).map_err(|e| format!("SHA256SUMS: {e}"))?;
    let want = sums
        .lines()
        .find_map(|l| {
            let (h, f) = l.split_once("  ")?;
            (f.trim() == name).then_some(h.to_string())
        })
        .ok_or_else(|| format!("SHA256SUMS: no entry for {name}"))?;
    let got = sha256_hex(&bytes);
    if got != want {
        return Err(format!("{name}: sha256 mismatch: manifest {want}, file {got}"));
    }
    let text = std::str::from_utf8(&bytes).map_err(|e| format!("{name}: not utf8: {e}"))?;
    let lib = PassLib::parse(name, text)?;
    Ok((bytes, lib))
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn sha256_fips_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // 56-byte message forces the two-block padding arm
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn parses_contract_shapes() {
        let l = PassLib::parse("t", "{ \"A\": [\"x\"], \"B\": [\"y\",\"z\"] }").unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l.get("B").unwrap(), ["y", "z"]);
        assert!(PassLib::parse("t", "{}").unwrap().is_empty());
    }

    #[test]
    fn escapes_and_unicode() {
        let l = PassLib::parse("t", r#"{"k":["a\"b\\c\/d\ne\tf🦀g"]}"#).unwrap();
        assert_eq!(l.get("k").unwrap()[0], "a\"b\\c/d\ne\tf\u{1F980}g");
        // real surrogate-pair escape (the only path through the <<10 combine)
        let l = PassLib::parse("t", r#"{"k":["\uD83E\uDD80"]}"#).unwrap();
        assert_eq!(l.get("k").unwrap()[0], "\u{1F980}");
        assert!(PassLib::parse("t", "{\"k\":[\"\\uD800\"]}").is_err()); // lone surrogate
    }

    #[test]
    fn rejects_contract_violations() {
        for bad in [
            "[[1]]",            // top level not object
            "",                 // empty document
            "{\"k\":[]}",       // empty value array
            "{\"k\":[1]}",      // non-string element
            "{\"k\":\"s\"}",    // value not array
            "{\"k\":[\"s\"],\"k\":[\"d\"]}", // duplicate key
            "{\"\": [\"x\"]}", // empty key
            "{\"a\":[\"b\"] } x", // trailing data
            "{\"a\":[\"raw\nnewline\"]}", // control char in string
            "{\"a\"",           // truncated
        ] {
            assert!(PassLib::parse("t", bad).is_err(), "must reject: {bad:?}");
        }
    }

    #[test]
    fn code_lookup_trims_and_folds() {
        let l = PassLib::parse("t", "{\"DA9     \":[\"2\",\"MSG\"],\"@@SIMPLE\":[\"l\"]}").unwrap();
        assert_eq!(l.get_code("da9").unwrap()[0], "2");
        assert_eq!(l.get_code("  DA9  ").unwrap()[1], "MSG");
        assert_eq!(l.get_code("@@SIMPLE").unwrap()[0], "l");
        assert!(l.get_code("NOPE").is_none());
        assert!(l.get("da9").is_none()); // exact get() does not fold
    }
}

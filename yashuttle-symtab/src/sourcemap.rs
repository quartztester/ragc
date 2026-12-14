//! Port of stock `sourcemap.c` — HAL/S source-line mapping JSON loader
//! (units per compiled module, statement→lines/halmat, address→nearest
//! <= lookup gated by codeRanges). Load diagnostics go through a sink
//! like `SymbolTable::load`.

use std::path::Path;

use crate::json::{json_parse, JsonValue};
use crate::strnum::{d_to_i32, d_to_u32};

#[derive(Debug, Clone, PartialEq)]
struct StmtEntry {
    stmt: i32,
    lines: Vec<Vec<u8>>,
    /// stock `load_lines` stores `json_arr_count` verbatim: -1 when the
    /// statement has no `lines` array at all (and lookup() then returns
    /// that -1 as its "found" count — quirk pinned by the goldens)
    line_count: i32,
    halmat: Vec<u32>,
    halmat_count: i32,
}

#[derive(Debug, Clone)]
struct SourceUnit {
    module: Vec<u8>,
    addrs: Vec<(u32, i32)>, // sorted by addr (stable; stock qsort)
    stmts: Vec<StmtEntry>,
    ranges: Vec<(u32, u32)>, // [start, end)
}

pub type Sink<'a> = &'a mut dyn FnMut(&[u8]);

#[derive(Debug, Clone)]
pub struct SourceMap {
    units: Vec<SourceUnit>,
}

/// Result of a successful lookup: stock returns lineCount (>0) plus
/// stmt/lines/halmat out-params. Note stock's observable oddity: a hit
/// on a statement with an EMPTY lines array returns count 0 but still
/// fills stmt/halmat — modeled as `Some` with `lines.is_empty()`.
#[derive(Debug, Clone, PartialEq)]
pub struct Lookup {
    pub stmt: i32,
    pub lines: Vec<Vec<u8>>,
    /// stock returns `e->lineCount` verbatim: byte count of the lines
    /// array, -1 when the statement JSON had no `lines` array at all
    pub line_count: i32,
    pub halmat: Vec<u32>,
    pub halmat_count: i32,
}

fn num(v: Option<&JsonValue>, d: f64) -> f64 {
    v.map(|x| x.as_number(d)).unwrap_or(d)
}

impl SourceMap {
    /// Stock `sourcemap_load`: None on any open/read/parse failure or an
    /// empty `units` array, after emitting the stock stderr line to `sink`.
    pub fn load(path: &Path, sink: Sink) -> Option<SourceMap> {
        let buf = match std::fs::read(path) {
            Ok(b) => b,
            Err(_) => {
                let mut m = b"SourceMap: could not open ".to_vec();
                m.extend_from_slice(path.to_string_lossy().as_bytes());
                m.push(b'\n');
                sink(&m);
                return None;
            }
        };
        let root = match json_parse(&buf) {
            Some(r) => r,
            None => {
                let mut m = b"SourceMap: could not parse ".to_vec();
                m.extend_from_slice(path.to_string_lossy().as_bytes());
                m.push(b'\n');
                sink(&m);
                return None;
            }
        };
        let mut units = Vec::new();
        if let Some(junits) = root.obj_get(b"units") {
            let n = junits.arr_count();
            for i in 0..n.max(0) as usize {
                let ju = junits.arr_get(i)?;
                units.push(load_unit(ju));
            }
        }
        if units.is_empty() {
            let mut m = b"SourceMap: ".to_vec();
            m.extend_from_slice(path.to_string_lossy().as_bytes());
            m.extend_from_slice(b" has no units\n");
            sink(&m);
            return None;
        }
        Some(SourceMap { units })
    }

    /// Stock `sourcemap_lookup`. None where C returns 0 *without*
    /// touching out-params; Some(lines-empty) for the found-but-empty
    /// lineCount 0 case (stock fills stmtOut/halmat then).
    pub fn lookup(&self, module: &[u8], addr: u32) -> Option<Lookup> {
        let u = self.units.iter().find(|u| u.module == module)?;
        if u.addrs.is_empty() {
            return None;
        }
        if !u.ranges.iter().any(|(s, e)| addr >= *s && addr < *e) {
            return None;
        }
        let mut lo: i64 = 0;
        let mut hi: i64 = u.addrs.len() as i64 - 1;
        let mut best: i64 = -1;
        while lo <= hi {
            let mid = (lo + hi) / 2;
            if u.addrs[mid as usize].0 <= addr {
                best = mid;
                lo = mid + 1;
            } else {
                hi = mid - 1;
            }
        }
        if best < 0 {
            return None;
        }
        let stmt = u.addrs[best as usize].1;
        let e = u.stmts.iter().find(|s| s.stmt == stmt)?;
        Some(Lookup {
            stmt,
            lines: e.lines.clone(),
            line_count: e.line_count,
            halmat: e.halmat.clone(),
            halmat_count: e.halmat_count,
        })
    }
}

fn load_unit(ju: &JsonValue) -> SourceUnit {
    let module = ju.obj_get(b"module").map(|v| v.as_string(b"").to_vec()).unwrap_or_default();
    let mut stmts = Vec::new();
    if let Some(jstmts) = ju.obj_get(b"statements") {
        for i in 0..jstmts.arr_count().max(0) as usize {
            let st = jstmts.arr_get(i).unwrap();
            let stmt = d_to_i32(num(st.obj_get(b"stmt"), 0.0));
            let mut lines = Vec::new();
            let line_count = match st.obj_get(b"lines") {
                Some(jl) => {
                    for j in 0..jl.arr_count().max(0) as usize {
                        lines.push(jl.arr_get(j).map(|v| v.as_string(b"").to_vec()).unwrap_or_default());
                    }
                    jl.arr_count()
                }
                None => -1,
            };
            let mut halmat = Vec::new();
            let halmat_count = match st.obj_get(b"halmat") {
                Some(jh) => {
                    for j in 0..jh.arr_count().max(0) as usize {
                        halmat.push(d_to_u32(jh.arr_get(j).map(|v| v.as_number(0.0)).unwrap_or(0.0)));
                    }
                    jh.arr_count()
                }
                None => -1,
            };
            stmts.push(StmtEntry { stmt, lines, line_count, halmat, halmat_count });
        }
    }
    let mut addrs = Vec::new();
    if let Some(jaddrs) = ju.obj_get(b"addresses") {
        for i in 0..jaddrs.arr_count().max(0) as usize {
            let e = jaddrs.arr_get(i).unwrap();
            addrs.push((d_to_u32(num(e.obj_get(b"addr"), 0.0)), num(e.obj_get(b"stmt"), 0.0) as i32));
        }
        addrs.sort_by_key(|a| a.0);
    }
    let mut ranges = Vec::new();
    if let Some(jr) = ju.obj_get(b"codeRanges") {
        for i in 0..jr.arr_count().max(0) as usize {
            let r = jr.arr_get(i).unwrap();
            ranges.push((d_to_u32(num(r.obj_get(b"start"), 0.0)), d_to_u32(num(r.obj_get(b"end"), 0.0))));
        }
    }
    SourceUnit { module, addrs, stmts, ranges }
}

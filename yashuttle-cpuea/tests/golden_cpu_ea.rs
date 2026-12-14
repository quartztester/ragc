//! Byte-for-byte goldens: Rust EA/exec traces vs stock-C oracle traces
//! (oracle/probe.c over verbatim stock sources; regeneration recipe in
//! oracle/build.sh + NOTES.md).

use std::path::{Path, PathBuf};
use yashuttle_cpuea::trace;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn check(section: &str, got: String) {
    let golden_path = dir().join("golden").join(format!("{section}.golden"));
    let want = std::fs::read_to_string(&golden_path).expect("golden file");
    assert!(!want.is_empty(), "{section}: empty golden");
    if got != want {
        let gl: Vec<&str> = want.lines().collect();
        let rl: Vec<&str> = got.lines().collect();
        let mut shown = 0;
        for (i, (w, g)) in gl.iter().zip(rl.iter()).enumerate() {
            if w != g {
                eprintln!("line {i}\n  stock: {w}\n  rust : {g}");
                shown += 1;
                if shown == 5 {
                    break;
                }
            }
        }
        panic!(
            "{section}: rust trace != stock oracle ({} stock lines, {} rust lines)",
            gl.len(),
            rl.len()
        );
    }
}

fn fixtures(name: &str) -> Vec<String> {
    trace::read_lines(&dir().join("fixtures").join(format!("{name}.in")))
}

#[test]
fn golden_ea() {
    let b = trace::parse_baseline(&dir().join("fixtures").join("baseline.txt"));
    check("ea", trace::trace_ea(&b, &fixtures("ea")));
}

#[test]
fn golden_ea16() {
    let b = trace::parse_baseline(&dir().join("fixtures").join("baseline.txt"));
    check("ea16", trace::trace_ea16(&b, &fixtures("ea16")));
}

#[test]
fn golden_expand() {
    let b = trace::parse_baseline(&dir().join("fixtures").join("baseline.txt"));
    check("expand", trace::trace_expand(&b, &fixtures("expand")));
}

#[test]
fn golden_expanddse() {
    let b = trace::parse_baseline(&dir().join("fixtures").join("baseline.txt"));
    check("expanddse", trace::trace_expanddse(&b, &fixtures("expanddse")));
}

#[test]
fn golden_shift() {
    let b = trace::parse_baseline(&dir().join("fixtures").join("baseline.txt"));
    check("shift", trace::trace_shift(&b, &fixtures("shift")));
}

#[test]
fn golden_ccarith() {
    let b = trace::parse_baseline(&dir().join("fixtures").join("baseline.txt"));
    check("ccarith", trace::trace_ccarith(&b, &fixtures("ccarith")));
}

#[test]
fn golden_cclogical() {
    let b = trace::parse_baseline(&dir().join("fixtures").join("baseline.txt"));
    check("cclogical", trace::trace_cclogical(&b, &fixtures("cclogical")));
}

/// Stock-quirk pin, self-check (not from the fixture corpus): RS auto-index
/// write-back goes onto the index register's OWN address field, not the EA
/// (cpu.c:808-821) — the gpc bug "drifted by the displacement every step".
#[test]
fn auto_index_writeback_onto_register_not_ea() {
    use yashuttle_cpuea::cpu::{Cpu, DInstr, ADDR_FULLWORD, OPTYPE_DATA};
    let b = trace::parse_baseline(&dir().join("fixtures").join("baseline.txt"));
    let mut cpu = Cpu::new();
    trace::load_baseline(&mut cpu, &b);
    let mut v = DInstr::new();
    v.nia_incr = 2;
    v.op_type = OPTYPE_DATA;
    v.addr_width = ADDR_FULLWORD;
    v.index_width = 1;
    v.df_set(b'd', 4);
    v.df_set(b'b', 0);
    v.df_set(b'i', 1); // R1 named as index
    v.ii = 1; // ia=0 ii=1: auto indexing
    let before = cpu.r(1);
    cpu.g_ea(&v);
    // Write-back adds the modifier to the register's OWN MS-16 address
    // field (raw bits, not the alignment-shifted regx) and the modifier
    // lands in its LS-16 — never onto the EA, never with pea folded in.
    let modif = before & 0xffff;
    assert_eq!(cpu.r(1), ((((before >> 16) + modif) & 0xffff) << 16) + modif);
    // And the DSE-less B2=3 direct form still expands through DSR
    // (superseded-rule pin, cpu.c:982 SUPERSEDED block).
    let mut w = DInstr::new();
    w.nia_incr = 2;
    w.op_type = OPTYPE_DATA;
    w.df_set(b'd', 0x8252);
    w.df_set(b'b', 3);
    let ea = cpu.g_ea(&w);
    assert_eq!(ea, (cpu.psw.dsr() << 15) + 0x252);
}

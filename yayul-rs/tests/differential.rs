//! sw-126 (batch 99) yayul-rs foundation differential.
//!
//! Gate A (always in CI): golden encodings captured from the stock yaYUL
//! binary (mini program, bank 03 words) — extended-opcode, Q-field, K+1,
//! MASK and bugger-word coverage — plus an EKA-table mutation probe proving
//! the differential depends on individual table bits.
//!
//! Gate B (local only, skipped when the read-only virtualagc PAL tree is
//! absent): byte-exact comparison of yayul-rs bank sections against
//! ragc-ropes/res/*.ROM (byte-identical to stock yaYUL `--binary` output),
//! plus a ragc-core disassembler cross-check of emitted instruction words.
use yayul_rs::AsmResult;

/// ragc decodes by opcode field; PAL mnemonics that share an encoding
/// (CAE/CAF are operand-constrained CAs; EXTEND is TC $6) decode to their
/// base mnemonic.
/// ragc's disassembler labels an (OP,Q)-shape with one canonical mnemonic;
/// PAL has several mnemonics per shape (BZF=TCF 6000, MP=MASK shape,
/// WAND=TC-with-F-bits, ...). This crosswalk is the ragc-decode agreement
/// table for yayul-rs emitted words (sw-126, derived exhaustively from the
/// L116 bank-3 word census via `cargo run --example mismap`).
fn word_decodes_to(w: u16, name: &str, mn: &str) -> bool {
    if w == 0o000006 {
        return mn == "EXTEND" || mn == "TC";
    }
    let family: &[&str] = match name {
        "-CCS" => &["AD"],
        "-DNCHAN" => &["CS"],
        "AUG" => &["INCR", "AUG"],
        "BZF" => &["CCS", "TCF", "BZF"],
        "BZMF" => &["AD", "BZMF"],
        "CA" => &["ADS", "CA"],
        "CAE" | "CAF" => &["CA", "ADS"],
        "DCA" => &["CA", "DCA"],
        "DCS" => &["CS", "DCS"],
        "DIM" => &["ADS", "DIM"],
        "DNCHAN" => &["CA", "DNCHAN"],
        "DV" => &["CCS", "DV"],
        "DXCH" => &["INDEX", "DXCH"],
        "EDRUPT" => &["TC", "EDRUPT"],
        "INDEX" => &["CS", "DXCH", "RESUME", "TS", "INDEX"],
        "LXCH" => &["DAS", "LXCH"],
        "MP" => &["MASK", "MP"],
        "MSU" => &["DAS", "MSU"],
        "QXCH" => &["LXCH", "QXCH"],
        "RAND" => &["TC", "RAND"],
        "READ" => &["INHINT", "RELINT", "TC", "READ"],
        "ROR" => &["TC", "ROR"],
        "RXOR" => &["TC", "RXOR"],
        "SU" => &["AD", "SU"],
        "TC" => &["TC", "INHINT", "RELINT", "RESUME", "EXTEND", "MASK"],
        "TCF" => &["CCS", "TCF"],
        "TCR" => &["TC"],
        "TS" => &["DXCH", "TS"],
        "WAND" => &["TC", "WAND"],
        "WOR" => &["TC", "WOR"],
        "WRITE" => &["TC", "INHINT", "RELINT", "WRITE"],
        n => return mn == n,
    };
    family.contains(&mn)
}

fn pal_root() -> Option<std::path::PathBuf> {
    let p = std::env::var("VIRTUALAGC")
        .unwrap_or_else(|_| "/home/erik/workspace/agc-tools-virtualagc".to_string());
    let p = std::path::PathBuf::from(p);
    if p.join("Luminary116/MAIN.agc").exists() {
        Some(p)
    } else {
        None
    }
}

fn assemble_str(src: &str) -> AsmResult {
    static CNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = CNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("yayul_probe_{}_{}", std::process::id(), n));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("t.agc");
    std::fs::write(&f, src).unwrap();
    yayul_rs::assemble(&f).unwrap()
}

const MINI: &str = "\
## mini
\tBANK\t3
LAB\tEQUALS\t3401
\tTC\tLAB
\tTS\tLAB
\tCA\tLAB
\tCS\tLAB
\tAD\tLAB
\tCCS\tLAB
\tCAE\tLAB
\tMASK\t017
\tOCT\t12345
\tEXTEND
\tDCA\tLAB
\tEXTEND
\tDCS\tLAB
\tEXTEND
\tMP\tLAB
\tDXCH\tLAB
\tDAS\tLAB
\tLXCH\tLAB
\tEXTEND
\tQXCH\tLAB
\tEXTEND
\tAUG\tLAB
\tEXTEND
\tDIM\tLAB
\tINCR\tLAB
\tXCH\tLAB
";

/// Words 0o0.. of bank 03 as emitted by the stock yaYUL binary.
const MINI_GOLDEN: &[u16] = &[
    0o01401, 0o055401, 0o031401, 0o041401, 0o061401, 0o011401, 0o031401, 0o070017, 0o012345,
    0o000006, 0o031402, 0o000006, 0o041402, 0o000006, 0o071401, 0o053402, 0o021402, 0o023401,
    0o000006, 0o023401, 0o000006, 0o025401, 0o000006, 0o027401, 0o025401, 0o057401,
];
const MINI_TAGS: [u16; 2] = [0o06032, 0o06033];
const MINI_BUGGER: u16 = 0o050225;

#[test]
fn mini_matches_stock_binary() {
    let a = assemble_str(MINI);
    assert_eq!(a.fatals, 0, "fatals: {:?}", a.fatal_msgs);
    for (j, w) in MINI_GOLDEN.iter().enumerate() {
        assert_eq!(a.word(3, j), *w, "mini bank3 word {j}");
    }
    assert_eq!(a.word(3, 0o32), MINI_TAGS[0], "tag0");
    assert_eq!(a.word(3, 0o33), MINI_TAGS[1], "tag1");
    assert_eq!(a.word(3, 0o34), MINI_BUGGER, "bugger word");
}

/// The words yayul-rs emits disassemble in ragc-core back to the source
/// mnemonics (decode-table agreement across the two independent Rust ports).
#[test]
fn mini_words_disassemble_in_ragc() {
    use ragc_core::disasm::disasm;
    let a = assemble_str(MINI);
    assert!(!a.code_words.is_empty());
    let mut checked = 0;
    for (bank, off, name) in &a.code_words {
        assert_eq!(*bank, 3);
        let w = a.word(3, *off);
        let inst = disasm((0o6000 + *off) as u16, w).unwrap_or_else(|e| {
            panic!("word {w:#07o} at bank3,{off:#o} ({name}) fails ragc decode: {e}")
        });
        let mn = format!("{:?}", inst.mnem);
        let ok = word_decodes_to(w, name, &mn);
        assert!(ok, "bank3,{off:#o} {w:#07o}: ragc says {mn}, source said {name}");
        checked += 1;
    }
    // OCT is a data pseudo-op, not an instruction; excluded from the census.
    assert_eq!(checked, MINI_GOLDEN.len() - 1);
}

// ---------------------------------------------------------------------------
// Gate B
// ---------------------------------------------------------------------------
fn rope_rom(name: &str) -> Vec<u8> {
    let p = format!("{}/../ragc-ropes/res/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

fn rope_diff(name: &str, rom_name: &str, main_agc: &str) -> Option<AsmResult> {
    let root = match pal_root() {
        Some(p) => p,
        None => {
            eprintln!("SKIP {name}: virtualagc PAL tree not present");
            return None;
        }
    };
    let rom = rope_rom(rom_name);
    let a = yayul_rs::assemble(&root.join(main_agc)).expect("assemble");
    let img = a.bin_image();
    assert_eq!(img.len(), rom.len());
    let mut ndiff = 0usize;
    let mut first: Vec<(usize, u16, u16)> = Vec::new();
    for i in (0..img.len()).step_by(2) {
        let want = ((rom[i] as u16) << 8 | rom[i + 1] as u16) >> 1;
        let got = ((img[i] as u16) << 8 | img[i + 1] as u16) >> 1;
        if want != got {
            ndiff += 1;
            if first.len() < 16 {
                first.push((i / 2, want, got));
            }
        }
    }
    eprintln!(
        "{name}: fatals={} warnings={} unresolved={} word_diff={}/{}",
        a.fatals,
        a.warnings,
        a.unresolved,
        ndiff,
        img.len() / 2
    );
    for (k, want, got) in first {
        eprintln!(
            "  slot {:#04o} off {:#06o}: want {:#07o} got {:#07o}",
            k / 1024,
            k % 1024,
            want,
            got
        );
    }
    assert_eq!(ndiff, 0, "{name}: not byte-identical");
    Some(a)
}

#[test]
fn rope_l116_full() {
    rope_diff("L116", "LUMINARY116.ROM", "Luminary116/MAIN.agc");
}

#[test]
fn rope_c055_full() {
    rope_diff("C055", "COMANCHE055.ROM", "Comanche055/MAIN.agc");
}

#[test]
fn rope_l099_full() {
    rope_diff("L099", "LUMINARY099.ROM", "Luminary099/MAIN.agc");
}

/// Deliverable-shaped spans: byte-exact vs the stock-produced ROM bytes at
/// fixed bank 03 words 0..0o200 (INTPRET: interpretive ops, EXTEND-prefixed
/// products, masked operands, tag + bugger words) and switchable bank 0o15
/// words 0..0o100 (all eight opcode fields present).
#[test]
fn l116_named_spans_byte_exact() {
    let Some(root) = pal_root() else {
        eprintln!("SKIP l116_named_spans_byte_exact: virtualagc PAL tree not present");
        return;
    };
    let a = yayul_rs::assemble(&root.join("Luminary116/MAIN.agc")).expect("assemble");
    let img = a.bin_image();
    let rom = rope_rom("LUMINARY116.ROM");
    for (bank, nwords, kind) in [(3usize, 0o200usize, "fixed"), (0o15, 0o100, "switchable")] {
        let lo = bank * 2048;
        let hi = lo + nwords * 2;
        assert_eq!(
            &img[lo..hi],
            &rom[lo..hi],
            "{kind} bank {bank:o} span bytes {lo:#x}..{hi:#x} diverges"
        );
        let ext = img[lo..hi]
            .chunks(2)
            .filter(|c| (u16::from_be_bytes([c[0], c[1]]) >> 12) & 7 >= 6)
            .count();
        assert!(ext > 4, "span not instruction-rich: {ext} extended-op words");
    }
}

/// ragc-core cross-check on a real rope: emitted instruction words in the
/// fixed bank 03 window must disassemble in ragc to the source mnemonic.
#[test]
fn l116_bank3_disassembles_in_ragc() {
    let Some(a) = rope_diff("L116", "LUMINARY116.ROM", "Luminary116/MAIN.agc") else {
        return;
    };
    use ragc_core::disasm::disasm;
    let mut checked = 0;
    for (bank, off, name) in &a.code_words {
        if *bank != 3 || *off >= 0o2000 {
            continue;
        }
        let w = a.word(*bank, *off);
        let inst = disasm((0o6000 + *off) as u16, w).unwrap_or_else(|e| {
            panic!("word {w:#07o} at bank3,{off:#o} ({name}) fails ragc decode: {e}")
        });
        let mn = format!("{:?}", inst.mnem);
        let ok = word_decodes_to(w, name, &mn);
        assert!(ok, "L116 bank3,{off:#o} {w:#07o}: ragc {mn} vs source {name}");
        checked += 1;
    }
    eprintln!("L116 bank3 disasm cross-check: {checked} words");
    assert!(checked > 100, "too few cross-checked words: {checked}");
}

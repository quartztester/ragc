//! Differential test: dsky-rs cfg parser vs the stock-code oracle.
//! Goldens in tests/golden_cfg/*.out were produced by
//! dsky-rs/oracle/cfg_oracle.c (stock ParseCfg/xpm2jpg verbatim) on the
//! .ini files in tests/fixtures_cfg/.

use dsky_rs::cfg::{parse_cfg, Cfg};
use std::fs;

fn stock_stdout(name: &str) -> String {
    let text = fs::read_to_string(format!(
        "{}/tests/fixtures_cfg/{}",
        env!("CARGO_MANIFEST_DIR"),
        name
    ))
    .unwrap_or_else(|_| panic!("fixture {}", name));
    let mut s = String::new();
    match parse_cfg(&text) {
        Ok(cfg) => {
            s.push_str("RetVal=0\n");
            s.push_str(&cfg.dump_table());
        }
        Err((msg, cfg)) => {
            s.push_str(&msg);
            s.push_str("RetVal=1\n");
            s.push_str(&cfg.dump_table());
        }
    }
    s
}

fn check(name: &str) {
    let golden = fs::read_to_string(format!(
        "{}/tests/golden_cfg/{}.out",
        env!("CARGO_MANIFEST_DIR"),
        name
    ))
    .unwrap();
    assert_eq!(stock_stdout(name), golden, "cfg diff for {}", name);
}

#[test]
fn cfg_cm_ini() {
    check("CM.ini");
}
#[test]
fn cfg_lm_ini() {
    check("LM.ini");
}
#[test]
fn cfg_lm0_ini() {
    check("LM0.ini");
}
#[test]
fn cfg_lm1_ini() {
    check("LM1.ini");
}
#[test]
fn cfg_bad_lines_and_edges() {
    for f in [
        "bad5field.ini",
        "badchan.ini",
        "badbit.ini",
        "badpol.ini",
        "badind.ini",
        "unrecog.ini",
        "indentspace.ini",
        "edgecases.ini",
        "crlf.ini",
    ] {
        check(f);
    }
}

#[test]
fn cfg_xpm2jpg_all_occurrences() {
    // Stock loops strstr, so every occurrence converts.
    assert_eq!(dsky_rs::cfg::xpm2jpg("a.xpmb.xpm.xpmx"), "a.jpgb.jpg.jpgx");
    assert_eq!(dsky_rs::cfg::xpm2jpg("ProUp.jpg"), "ProUp.jpg");
}

#[test]
fn cfg_remap_moves_temp_lamp_off_ch11() {
    // Stock DEFAULT has TEMP on ch 011 bit 0o10; CM.ini/LM.ini CHAN 21
    // 163 4 moves it to ch 163 bit 4. A ch-163 write of 0o10 must light
    // TEMP under the .ini but not under defaults, and vice versa.
    let cfg = parse_cfg(
        &fs::read_to_string(format!(
            "{}/tests/fixtures_cfg/CM.ini",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    )
    .unwrap();
    let mut d = dsky_rs::display::Dsky::new();
    d.act_on_io(0o11, 0o10);
    assert!(d.lit_lamps().contains(&"TEMP"), "default: ch11 lights TEMP");

    let mut d2 = dsky_rs::display::Dsky::new();
    d2.apply_cfg(&cfg);
    d2.act_on_io(0o11, 0o10);
    assert!(!d2.lit_lamps().contains(&"TEMP"), "CM.ini: ch11 no longer TEMP");
    d2.act_on_io(0o163, 0o10);
    assert!(d2.lit_lamps().contains(&"TEMP"), "CM.ini: ch163 lights TEMP");
    // CM.ini slots 16/17/26/27 are unused stubs on ch 377: NO ATT row
    // lamp still lives on slot 12 (ch10 bit 4 latched row 60000).
    d2.act_on_io(0o10, 0o60000 | 0o10);
    assert!(d2.lit_lamps().contains(&"NO ATT"));
}

#[test]
fn cfg_lm0_keyrel_oprerr_remap_moves_lamps() {
    // LM0.ini: KeyRel lamp sits in slot 7 (octal 25 -> idx 6, ch 163
    // bit 5) and OprErr in slot 14 (octal 27 -> idx 13, ch 163 bit 7).
    // Default slot-3 KEY REL must then be silent on ch163 0o20.
    let cfg = parse_cfg(
        &fs::read_to_string(format!(
            "{}/tests/fixtures_cfg/LM0.ini",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(cfg.keyrel_ind, Some(6));
    assert_eq!(cfg.oprerr_ind, Some(13));
    assert_eq!(cfg.cm_or_lm, 0);
    let mut d = dsky_rs::display::Dsky::new();
    d.apply_cfg(&cfg);
    d.act_on_io(0o163, 0o20);
    assert!(
        !d.lit_lamps().contains(&"KEY REL"),
        "LM0: default KEY REL slot moved off 163/020"
    );
    d.act_on_io(0o10, 0o50004);
    assert!(
        !d.lit_lamps().contains(&"KEY REL"),
        "LM0: latched KEY REL ignores non-matching row 50000"
    );
    d.act_on_io(0o10, 0o60004);
    assert!(
        d.lit_lamps().contains(&"KEY REL"),
        "LM0: KEY REL rides ch10 bit 3 latched row"
    );
}

#[test]
fn cfg_default_matches_stock_table_when_no_file() {
    // No --cfg: the compiled-in defaults (golden_cfg/none.out).
    let golden = fs::read_to_string(format!(
        "{}/tests/golden_cfg/none.out",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let mut s = String::from("The specified --cfg file does not exist.\nRetVal=1\n");
    s.push_str(&Cfg::new().dump_table());
    assert_eq!(s, golden);
}

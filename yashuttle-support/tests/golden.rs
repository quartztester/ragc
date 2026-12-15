//! Golden tests: yashuttle-support vs the stock-C support-tier oracle,
//! byte-exact. Goldens are `oracle/probe` output (stock sources compiled
//! verbatim) over tests/fixtures (harvested from the stock
//! test/*_fixtures.h coffee-JS corpora + hand-built quirk corpora).
//! Rust re-formats each result with the same printf layout and compares.

use std::sync::Mutex;
use yashuttle_support as sup;

// golden_envcache mutates the process env; keep it serial and clean,
// like one probe process per golden (same lock as models-mem/tests/golden.rs)
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn manifest() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(manifest().join(rel)).expect(rel)
}

fn check(name: &str, got: &[String]) {
    let want = read(&format!("tests/golden/{name}.out"));
    let want: Vec<&str> = want.lines().collect();
    assert_eq!(got.len(), want.len(), "{name}: line count");
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert_eq!(g, w, "{name} line {}", i + 1);
    }
    assert!(!got.is_empty(), "{name}: empty output");
}

// ---------- ebcdic ----------

#[test]
fn golden_ebcdic() {
    let mut got = Vec::new();
    for i in 0..256 {
        got.push(format!("E {i:02X} {}", sup::ebcdic::EBCDIC_TO_ASCII[i]));
    }
    for i in 0..256 {
        got.push(format!("A {i:02X} {}", sup::ebcdic::ASCII_TO_EBCDIC[i]));
    }
    check("ebcdic", &got);
}

/// Second oracle tier: the stock-oracle golden must equal the coffee-JS
/// fixture header's own REF arrays (harvested ebcdic_ref.txt). This is
/// the `JS == stock C == Rust` chain, checked in-test.
#[test]
fn ebcdic_ref_header_matches_golden() {
    let ref_txt = read("tests/fixtures/inputs/ebcdic_ref.txt");
    let gold_txt = read("tests/golden/ebcdic.out");
    let ref_lines: Vec<&str> = ref_txt.lines().collect();
    let gold: Vec<&str> = gold_txt.lines().collect();
    assert_eq!(ref_lines.len(), 512);
    let mut mismatches = 0;
    for (r, g) in ref_lines.iter().zip(&gold) {
        if r != g {
            mismatches += 1;
        }
    }
    assert_eq!(mismatches, 0, "stock tables diverge from coffee-JS fixtures");
}

// ---------- strfmt ----------

#[test]
fn golden_strfmt() {
    let mut got = Vec::new();
    for line in read("tests/fixtures/inputs/strfmt.txt").lines() {
        let f: Vec<&str> = split_tab(line, 4);
        let out = match f[0] {
            "L" => sup::strfmt::str_lpad(256, f[1].as_bytes(), f[2].as_bytes(), f[3].parse().unwrap()),
            "R" => sup::strfmt::str_rpad(256, f[1].as_bytes(), f[2].as_bytes(), f[3].parse().unwrap()),
            "H" => sup::strfmt::as_hex(256, f[1].parse().unwrap(), f[3].parse().unwrap()),
            _ => panic!("bad op"),
        };
        got.push(String::from_utf8(out).unwrap());
    }
    check("strfmt", &got);
}

// ---------- pb ----------

fn tn(t: sup::pb::PbType) -> &'static str {
    use sup::pb::PbType::*;
    match t {
        None => "NONE", RR => "RR", SRS => "SRS", RS => "RS", SI => "SI", RI => "RI",
    }
}

#[test]
fn golden_pb() {
    const DATA: u32 = 0xDEAD_BEEF;
    let mut got = Vec::new();
    let pb_in = read("tests/fixtures/inputs/pb.txt") + &read("tests/fixtures/inputs/pb_extra.txt");
    for line in pb_in.lines() {
        let d = sup::pb::pb_make_desc(line.as_bytes());
        got.push(format!(
            "D {line} | bitLen {} len {} type {} mask {} maskedVal {}",
            d.bit_len, d.len, tn(d.ptype), d.mask, d.masked_val
        ));
        for c in 0..sup::pb::PB_FIELD_TABLE_SIZE {
            let f = d.field(c as u8);
            if !f.present {
                continue;
            }
            got.push(format!(
                "F {c} {} {} {} | get {} fld {} set {}",
                f.mask,
                f.shift,
                f.bitlen,
                sup::pb::pb_get_field(DATA, &f),
                sup::pb::pb_fld(&f, 0x5A5A),
                sup::pb::pb_set_fld(DATA, d.bit_len, &f, 0x1234)
            ));
        }
        let absent = d.field(b'9');
        got.push(format!(
            "N {} {}",
            sup::pb::pb_get_field(DATA, &absent),
            sup::pb::pb_fld(&absent, 7)
        ));
    }
    check("pb", &got);
}

// ---------- compat ----------

#[test]
fn golden_strcasecmp() {
    let mut got = Vec::new();
    // raw bytes: the corpus pins C-locale tolower behavior on high bytes
    let raw = std::fs::read(manifest().join("tests/fixtures/inputs/strcasecmp_pairs.txt")).unwrap();
    for line in raw.split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
        let (a, b): (&[u8], &[u8]) = match line.iter().position(|&c| c == b'\t') {
            Some(i) => (&line[..i], &line[i + 1..]),
            None => (line, b""),
        };
        got.push(format!("{}", sup::compat::yagpc_strcasecmp(a, b)));
    }
    check("compat", &got);
}

// ---------- envcache ----------

#[test]
fn golden_envcache() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // Same fixed environment as oracle/run_goldens.sh.
    std::env::set_var("YAGPC_EC_ONE", "one");
    std::env::set_var("YAGPC_BARRIER_US", "250");
    std::env::remove_var("YAGPC_EC_NULL");
    std::env::remove_var("NSTS_BUS_PORT_BASE");
    sup::envcache::envcache_clear_for_tests();
    let mut got = Vec::new();
    for line in read("tests/fixtures/inputs/envcache_ops.txt").lines() {
        let f: Vec<&str> = split_tab(line, 4);
        if f[0] == "S" && f.len() >= 3 {
            std::env::set_var(f[1], f[2]);
        } else if f[0] == "G" {
            let v = sup::envcache::yagpc_getenv(f[1]);
            got.push(format!("{} {}", f[1], v.as_deref().unwrap_or("(null)")));
        }
    }
    check("envcache", &got);
}

// ---------- json ----------

fn hexdump(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn dump(v: &sup::json::JsonValue, depth: usize, out: &mut Vec<String>) {
    use sup::json::JsonValue::*;
    let ind = "  ".repeat(depth);
    match v {
        Null => out.push(format!("{ind}null")),
        Bool(b) => out.push(format!("{ind}{}", if *b { "true" } else { "false" })),
        Number(n) => out.push(format!("{ind}N {:016x}", n.to_bits())),
        String(s) => {
            // stock dump prints strlen(strVal): bytes stop at the first NUL
            let view = sup::json::cstr_view(s);
            out.push(format!("{ind}S {} {}", view.len(), hexdump(view)));
        }
        Array(a) => {
            out.push(format!("{ind}A {}", a.len()));
            for it in a {
                dump(it, depth + 1, out);
            }
        }
        Object(m) => {
            out.push(format!("{ind}O {}", m.len()));
            for (k, val) in m {
                let kv = sup::json::cstr_view(k);
                out.push(format!("{}  K {} {}", ind, kv.len(), hexdump(kv)));
                dump(val, depth + 2, out);
            }
        }
    }
}

#[test]
fn golden_json() {
    let dir = manifest().join("tests/fixtures/json");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("json corpus")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map(|x| x == "json").unwrap_or(false))
        .collect();
    files.sort();
    let mut got = Vec::new();
    for p in files {
        got.push(format!("FILE {}", p.file_name().unwrap().to_str().unwrap()));
        let bytes = std::fs::read(&p).unwrap();
        match sup::json::json_parse(&bytes) {
            None => got.push("FAIL".into()),
            Some(v) => dump(&v, 0, &mut got),
        }
    }
    check("json", &got);
}

// ---------- opts ----------

/// split into at most n TAB fields; empty middle fields survive (unlike
/// bash `read`, but matching how run_goldens.sh hands argv to the probe).
fn split_tab(line: &str, n: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = line;
    while out.len() + 1 < n {
        match rest.find('\t') {
            Some(i) => {
                out.push(&rest[..i]);
                rest = &rest[i + 1..];
            }
            None => break,
        }
    }
    out.push(rest);
    out
}

fn dump_opts(o: &sup::opts::Options) -> Vec<String> {
    fn ps(v: &mut Vec<String>, n: &str, s: &Option<String>) { v.push(format!("{n} {}", s.as_deref().unwrap_or("null"))); }
    fn pb(v: &mut Vec<String>, n: &str, b: bool) { v.push(format!("{n} {}", b as u8)); }
    let mut v = Vec::new();
    ps(&mut v, "fcm", &o.fcm_path);
    ps(&mut v, "start", &o.start); ps(&mut v, "symbols", &o.symbols); ps(&mut v, "state", &o.state);
    ps(&mut v, "dumpState", &o.dump_state); ps(&mut v, "snapshotDir", &o.snapshot_dir);
    ps(&mut v, "resumeDir", &o.resume_dir);
    pb(&mut v, "ebcdic", o.ebcdic); pb(&mut v, "trapSvcError", o.trap_svc_error);
    pb(&mut v, "halucpSvc", o.halucp_svc);
    v.push(format!("halucpFormatNumBlanks {}", o.halucp_format_num_blanks));
    v.push(format!("lineWidth {}", o.line_width));
    pb(&mut v, "lineWidthSet", o.line_width_set);
    for (i, s) in o.infile.iter().enumerate() { ps(&mut v, &format!("infile{i}"), s); }
    for (i, s) in o.outfile.iter().enumerate() { ps(&mut v, &format!("outfile{i}"), s); }
    v.push(format!("maxSteps {}", o.max_steps));
    ps(&mut v, "breakAddr", &o.break_addr);
    v.push(format!("watchCount {}", o.watch.len()));
    for (i, w) in o.watch.iter().enumerate() {
        v.push(format!("watch {i} {} {}", w.addr, w.count));
    }
    ps(&mut v, "outputPath", &o.output_path);
    v.push(format!("dumpInterval {}", o.dump_interval));
    pb(&mut v, "trace", o.trace); pb(&mut v, "verbose", o.verbose);
    pb(&mut v, "interactive", o.interactive); pb(&mut v, "watchLog", o.watch_log);
    pb(&mut v, "debug", o.debug); ps(&mut v, "sourceMap", &o.source_map);
    pb(&mut v, "fcos", o.fcos); pb(&mut v, "ipl", o.ipl); pb(&mut v, "powerOn", o.power_on);
    v.push(format!("timeScale {}", o.time_scale));
    v.push(format!("pacing {}", o.pacing));
    ps(&mut v, "dateTimeEpoch", &o.date_time_epoch);
    pb(&mut v, "bceNetwork", o.bce_network); pb(&mut v, "deuModel", o.deu_model);
    pb(&mut v, "discretes", o.discretes);
    ps(&mut v, "discreteA", &o.discrete_a); ps(&mut v, "discreteB", &o.discrete_b);
    ps(&mut v, "mmuVolume0", &o.mmu_volume[0]); ps(&mut v, "mmuVolume1", &o.mmu_volume[1]);
    ps(&mut v, "mmuModelUnit", &o.mmu_model_unit);
    ps(&mut v, "portBase", &o.port_base); ps(&mut v, "gpcId", &o.gpc_id); ps(&mut v, "gpcs", &o.gpcs);
    pb(&mut v, "mtuModel", o.mtu_model); ps(&mut v, "deuBus", &o.deu_bus);
    pb(&mut v, "realTime", o.real_time);
    v.push(format!("rtFactor {}", o.rt_factor));
    v.push(format!("rtIdleTimeout {}", o.rt_idle_timeout));
    v.push(format!("rtMinSleepMs {}", o.rt_min_sleep_ms));
    v.push(format!("rtIdlePollMs {}", o.rt_idle_poll_ms));
    ps(&mut v, "barrierUs", &o.barrier_us); ps(&mut v, "barrierSpinUs", &o.barrier_spin_us);
    v.push(format!("timing {}", o.timing));
    v
}

#[test]
fn golden_opts() {
    // one block per case line (empty line = zero-arg case; @EMPTY@ = the
    // empty-string argv entry bash read cannot carry)
    let content = read("tests/fixtures/opts_cases.txt") + &read("tests/fixtures/opts_cases_extra.txt");
    let cases: Vec<Vec<String>> = content
        .strip_suffix('\n')
        .unwrap_or(&content)
        .split('\n')
        .map(|l| {
            if l.is_empty() {
                Vec::new()
            } else {
                l.split('\t').map(|a| if a == "@EMPTY@" { String::new() } else { a.to_string() }).collect()
            }
        })
        .collect();
    let mut got = Vec::new();
    for args in cases {
        let mut argv = vec!["probe".to_string()];
        argv.extend(args);
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = match sup::opts::opts_parse(&argv, &mut out, &mut err) {
            sup::opts::OptsOutcome::Ok(o) => {
                // probe prints the dump to stdout, then run_goldens appends
                // exit=0; keep dump lines first.
                let dump = dump_opts(&o);
                let mut blob = String::from_utf8(out).unwrap();
                blob += &String::from_utf8(err).unwrap();
                for line in blob.lines() {
                    got.push(line.to_string());
                }
                got.extend(dump);
                0
            }
            sup::opts::OptsOutcome::Exit { code } => {
                let mut blob = String::from_utf8(out).unwrap();
                blob += &String::from_utf8(err).unwrap();
                for line in blob.lines() {
                    got.push(line.to_string());
                }
                code
            }
        };
        got.push(format!("exit={code}"));
        got.push("----".into());
    }
    check("opts", &got);
}

/// HELP_TEXT must be exactly the stock block (the --help and -h cases in
/// the golden already prove it; this names the failure directly).
#[test]
fn opts_help_text_pin() {
    assert!(sup::opts::HELP_TEXT.starts_with("Usage: gpc run [options] [<fcm-file>]\n"));
    assert!(sup::opts::HELP_TEXT.ends_with("  -h, --help                      display help for command\n"));
    let gold = read("tests/golden/opts.out");
    assert!(gold.matches(sup::opts::HELP_TEXT).count() >= 2, "help appears for -h and --help");
}

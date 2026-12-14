//! Byte-goldens: the Rust port run over the same scripted tick/op sequences
//! as the stock C oracle (oracle/probe.c + oracle/build.sh) must produce
//! byte-identical dispatch/timing traces. Goldens were generated from the
//! C oracle (UPDATE_GOLDEN=1 regenerates via the Rust side after review).
use yashuttle_timing::schedule::Scheduler;
use yashuttle_timing::seam::Cpu;
use yashuttle_timing::timing::{instr_time_pre_n, instr_time_us, DInstr, InstrDesc};

fn bits(d: f64) -> String {
    format!("{:016x}", d.to_bits())
}

fn tok<'a>(line: &'a str, key: &str) -> Option<String> {
    let pat = format!("{key}=");
    for t in line.split_whitespace() {
        if let Some(v) = t.strip_prefix(&pat) {
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}
fn getd(line: &str, key: &str, dflt: f64) -> f64 {
    tok(line, key).and_then(|v| v.parse::<f64>().ok()).unwrap_or(dflt)
}
fn getl(line: &str, key: &str, dflt: i64) -> i64 {
    tok(line, key).and_then(|v| v.parse::<i64>().ok()).unwrap_or(dflt)
}
fn getx(line: &str, key: &str, dflt: u32) -> u32 {
    tok(line, key).and_then(|v| u32::from_str_radix(&v, 16).ok()).unwrap_or(dflt)
}

struct Runner {
    cpu: Cpu,
    sched: Scheduler,
    tracked: Vec<u32>,
    out: String,
}

impl Runner {
    fn snapshot(&mut self, tag: &str, lineno: usize, rc: bool) {
        let s = &self.sched;
        let c = &self.cpu;
        self.out.push_str(&format!("S {lineno} {tag} rc={}\n", rc as u8));
        self.out.push_str(&format!(
            " EL run={} elapsed={}\n",
            s.running_idx,
            bits(c.elapsed_time_us)
        ));
        self.out
            .push_str(&format!(" EL psw={:08x} {:08x}\n", c.psw.psw1, c.psw.psw2));
        self.out.push_str(&format!(" EL nia={}\n", c.psw.nia()));
        let bank = c.psw.reg_set();
        self.out.push_str(" EL r");
        for i in 0..8 {
            self.out.push(if i == 0 { '=' } else { ',' });
            self.out.push_str(&format!("{:08x}", c.reg_files[bank].regs[i]));
        }
        self.out.push_str("\n EL f");
        for i in 0..8 {
            self.out.push(if i == 0 { '=' } else { ',' });
            self.out.push_str(&format!("{:08x}", c.reg_files[2].regs[i]));
        }
        self.out.push('\n');
        for (i, t) in s.tasks.iter().enumerate() {
            if t.state == 0 {
                continue;
            }
            self.out.push_str(&format!(
                " EL t{i} st={} pri={} pde={} ep={} hr={}  wake={} evd={} rep={}  ival={} hut={}  ut={} hev={} uf={} uev={} c1={} par={} pcd={} canc={} wcl={} wdm={:x} sdm={:x}\n",
                t.state, t.priority, t.pde_addr, t.entry_point, t.has_run as u8,
                bits(t.wake_deadline_us), t.event_desc_addr, t.repeat_mode,
                bits(t.repeat_interval_us), t.has_until_time as u8,
                bits(t.until_time_us), t.has_until_event as u8,
                t.until_event_is_until_form as u8, t.until_event_desc_addr,
                t.completed_first_cycle as u8, t.parent_idx,
                t.pending_close_after_dependents as u8, t.cancelled as u8,
                t.waiting_on_code_lock_id, t.waiting_on_data_lock_mask,
                t.held_data_lock_mask
            ));
        }
        for (i, l) in s.code_locks.iter().enumerate() {
            if l.lock_id != 0 {
                self.out
                    .push_str(&format!(" EL lock={i} id={} holder={}\n", l.lock_id, l.holder_idx));
            }
        }
        for &a in &self.tracked {
            self.out
                .push_str(&format!(" EL mem={a}:{:04x}\n", c.storage.get16(a)));
        }
    }

    fn run(&mut self, script: &str) {
        for (idx, raw) in script.lines().enumerate() {
            let lineno = idx + 1;
            let line = raw.split('#').next().unwrap();
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let c = &mut self.cpu;
            if line.starts_with("CPU") {
                if let Some(v) = tok(line, "elapsed") {
                    c.elapsed_time_us = v.parse().unwrap();
                }
                if let Some(v) = tok(line, "xt") {
                    c.xt_case = v.parse().unwrap();
                }
                if let Some(v) = tok(line, "pass2") {
                    c.timing_pass2 = v != "0";
                }
                if let Some(v) = tok(line, "psw1") {
                    c.psw.psw1 = u32::from_str_radix(&v, 16).unwrap();
                }
                if let Some(v) = tok(line, "psw2") {
                    c.psw.psw2 = u32::from_str_radix(&v, 16).unwrap();
                }
                continue;
            }
            if line.starts_with("R ") {
                let p: Vec<&str> = line.split_whitespace().collect();
                if p.len() == 4 {
                    let (bank, ix) = (p[1].parse().unwrap(), p[2].parse().unwrap());
                    c.set_r(bank, ix, u32::from_str_radix(p[3], 16).unwrap());
                }
                continue;
            }
            if line.starts_with("DSE ") {
                let p: Vec<&str> = line.split_whitespace().collect();
                if p.len() == 4 {
                    let (bank, ix) = (p[1].parse::<usize>().unwrap(), p[2].parse::<usize>().unwrap());
                    c.reg_files[bank].set_dse(ix, p[3].parse::<u32>().unwrap());
                }
                continue;
            }
            if line.starts_with("MEM ") {
                let p: Vec<&str> = line.split_whitespace().collect();
                if p.len() == 3 {
                    let a = p[1].parse::<u32>().unwrap();
                    let v = u32::from_str_radix(p[2], 16).unwrap();
                    c.storage.set16(a, v);
                    if !self.tracked.contains(&a) {
                        self.tracked.push(a);
                    }
                }
                continue;
            }
            if line.starts_with("T ") {
                let p: Vec<&str> = line.split_whitespace().collect();
                if p.len() < 3 {
                    self.out.push_str(&format!("E {lineno} parse\n"));
                    continue;
                }
                c.timing_pass2 = p[1].starts_with('2');
                if let Some(v) = tok(line, "xt") {
                    c.xt_case = v.parse().unwrap();
                }
                let op = getl(line, "op", 1) as i32;
                let desc = InstrDesc::new(p[2], op);
                let mut v = DInstr::new();
                for ch in ['x', 'y', 'i'] {
                    if let Some(t) = tok(line, &ch.to_string()) {
                        v.df_set(ch as u8, t.parse::<u32>().unwrap());
                    }
                }
                v.has_ia = getl(line, "hai", 0) != 0;
                v.has_ii = getl(line, "hii", 0) != 0;
                v.ia = getx(line, "ia", 0);
                v.ii = getx(line, "ii", 0);
                v.nia_incr = getl(line, "ni", 1) as i32;
                let pre = instr_time_pre_n(c, &desc, &v, getx(line, "hw1", 0));
                if let Some(mid) = tok(line, "lxamid") {
                    c.reg_files[c.psw.reg_set()].set_dse(v.df_get(b'x') as usize, mid.parse().unwrap());
                }
                let t = instr_time_us(c, &desc, &v, pre, getl(line, "bt", 0) != 0);
                self.out
                    .push_str(&format!("T {lineno} {} preN={pre}  t={}\n", p[2], bits(t)));
                continue;
            }

            let tag = line.split_whitespace().next().unwrap().to_string();
            let s = &mut self.sched;
            let rc: bool = if line.starts_with("SCHED") {
                s.handle_schedule_svc(
                    c,
                    getl(line, "pri", 0) as i32,
                    getl(line, "pde", 0) as u32,
                    getd(line, "due", c.elapsed_time_us),
                    getl(line, "rep", 0) as u8,
                    getd(line, "ival", 0.0),
                    getl(line, "hut", 0) != 0,
                    getd(line, "ut", 0.0),
                    getl(line, "hev", 0) != 0,
                    getl(line, "uf", 0) != 0,
                    getl(line, "ev", 0) as u32,
                    getl(line, "dep", 0) != 0,
                )
            } else if line.starts_with("ON") {
                s.handle_schedule_on_svc(c, getl(line, "pri", 0) as i32, getl(line, "pde", 0) as u32, getl(line, "ev", 0) as u32)
            } else if line.starts_with("WAIT ") {
                s.handle_wait_svc(c, getd(line, "dt", 0.0))
            } else if line.starts_with("WUNTIL") {
                s.handle_wait_until_svc(c, getd(line, "at", 0.0))
            } else if line.starts_with("WFOR") {
                s.handle_wait_for_svc(c, getl(line, "ev", 0) as u32)
            } else if line.starts_with("WDEP") {
                s.handle_wait_for_dependent_svc(c)
            } else if line.starts_with("CLOSE") {
                s.handle_task_close(c)
            } else if line.starts_with("TERMS") {
                s.handle_terminate_self_svc(c)
            } else if line.starts_with("TERM") {
                let pdes: Vec<u32> = tok(line, "pde")
                    .map(|s| s.split(',').map(|x| x.parse().unwrap()).collect())
                    .unwrap_or_default();
                s.handle_terminate_named_svc(c, &pdes)
            } else if line.starts_with("CANCELS") {
                s.handle_cancel_self_svc(c)
            } else if line.starts_with("CANCEL") {
                let pdes: Vec<u32> = tok(line, "pde")
                    .map(|s| s.split(',').map(|x| x.parse().unwrap()).collect())
                    .unwrap_or_default();
                s.handle_cancel_named_svc(c, &pdes)
            } else if line.starts_with("UPRI") {
                s.handle_update_priority_svc(c, getl(line, "pri", 0) as i32, getl(line, "pde", 0) as u32)
            } else if line.starts_with("RESC") {
                s.handle_reserve_code_svc(c, getx(line, "id", 0))
            } else if line.starts_with("RELC") {
                s.handle_release_code_svc(c, getx(line, "id", 0))
            } else if line.starts_with("RESR") {
                s.handle_reserve_data_svc(c, getx(line, "mask", 0))
            } else if line.starts_with("RELR") {
                s.handle_release_data_svc(c, getx(line, "mask", 0))
            } else {
                self.out.push_str(&format!("E {lineno} unknown\n"));
                continue;
            };
            self.snapshot(&tag, lineno, rc);
        }
    }
}

fn run_script(name: &str) -> String {
    let script = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap();
    let mut r = Runner {
        cpu: Cpu::new(),
        sched: Scheduler::new(),
        tracked: Vec::new(),
        out: String::new(),
    };
    r.run(&script);
    r.out
}

fn golden(name: &str, trace: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{}.out", name.strip_suffix(".txt").unwrap()));
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::write(&path, trace).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).expect("golden missing; run UPDATE_GOLDEN=1");
    if want != trace {
        for (i, (x, y)) in want.lines().zip(trace.lines()).enumerate() {
            if x != y {
                panic!("golden {name} differs at line {}:\n  c: {x}\n  r: {y}", i + 1);
            }
        }
        panic!(
            "golden {name} differs in length: c {} lines, rust {} lines",
            want.lines().count(),
            trace.lines().count()
        );
    }
}

fn check(name: &str) {
    let trace = run_script(name);
    golden(name, &trace);
}

#[test]
fn golden_timing_poo() { check("timing_poo.txt"); }
#[test]
fn golden_timing_pass2() { check("timing_pass2.txt"); }
#[test]
fn golden_sched_repeat() { check("sched_repeat.txt"); }
#[test]
fn golden_sched_depend() { check("sched_depend.txt"); }
#[test]
fn golden_sched_events() { check("sched_events.txt"); }
#[test]
fn golden_sched_locks() { check("sched_locks.txt"); }
#[test]
fn golden_sched_tie() { check("sched_tie.txt"); }
#[test]
fn golden_sched_bank() { check("sched_bank.txt"); }
#[test]
fn golden_sched_cascade() { check("sched_cascade.txt"); }
#[test]
fn golden_sched_until() { check("sched_until.txt"); }
#[test]
fn golden_sched_drift() { check("sched_drift.txt"); }

//! `load_state` (ageharness.c:499-849) — the `--state` half of the codec.
//! Applied over a plain [`Machine`]; `elapsed_time_us` is NOT restored
//! (stock rebases every deadline onto this run's clock instead — see the
//! capturedAtUs comment in ageharness.c). `verbose` matches the parameter
//! `configure_from_opts` passes: opts default false, so every verbose line
//! here is harness-unreachable but ported 1:1 (see NOTES poison recipe).

use std::io::Read;

use crate::json::{
    arr_count, arr_get, as_number, as_string, obj_get, parse, state_word, Value,
};
use crate::machine::Machine;

/// stock `--state` loader. Returns false on open/read/parse failure (same
/// contract as the static C function); a missing protect map exits(1)
/// exactly like stock — resuming without it "runs and answers nothing".
pub fn load_state(m: &mut Machine, path: &str, verbose: bool) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        eprintln!("--state: cannot open {path}");
        return false;
    };
    let mut text = String::new();
    if file.read_to_string(&mut text).is_err() {
        eprintln!("--state: cannot read {path}");
        return false;
    }
    let Some(root) = parse(&text) else {
        eprintln!("--state: {path} is not valid JSON");
        return false;
    };

    let p1 = obj_get(Some(&root), "psw1");
    let p2 = obj_get(Some(&root), "psw2");
    if p1.is_some() || p2.is_some() {
        let w1 = state_word(p1, 0);
        let w2 = state_word(p2, 0);
        m.psw1 = w1; // cpu_load_psw = raw register_set32 pair (regmem.c:231)
        m.psw2 = w2;
        if verbose {
            eprintln!(
                "--state: PSW1={w1:08x} PSW2={w2:08x} NIA={:05x}",
                crate::psw::nia(m.psw1)
            );
        }
    }
    let gr_set = crate::psw::reg_set(m.psw2);
    let r = obj_get(Some(&root), "r");
    for i in 0..8.min(arr_count(r)) {
        m.reg_files[gr_set][i] = state_word(arr_get(r, i), 0);
    }
    let fp = obj_get(Some(&root), "fp");
    for i in 0..8.min(arr_count(fp)) {
        m.reg_files[2][i] = state_word(arr_get(fp, i), 0);
    }
    // AFTER "r", deliberately: the complete pair wins where both exist.
    let rs = obj_get(Some(&root), "rsets");
    for set in 0..2.min(arr_count(rs)) {
        let one = arr_get(rs, set);
        for i in 0..8.min(arr_count(one)) {
            m.reg_files[set][i] = state_word(arr_get(one, i), 0);
        }
    }
    let ds = obj_get(Some(&root), "dse");
    for set in 0..3.min(arr_count(ds)) {
        let one = arr_get(ds, set);
        for i in 0..8.min(arr_count(one)) {
            m.dse[set][i] = (state_word(arr_get(one, i), 0) & 0xf) as u8;
        }
    }

    if let Some(cs) = obj_get(Some(&root), "cpu") {
        m.counter1 = state_word(obj_get(Some(cs), "counter1"), m.counter1);
        m.counter2 = state_word(obj_get(Some(cs), "counter2"), m.counter2);
        for (k, p) in [
            ("counter1Enabled", &mut m.counter1_enabled),
            ("counter2Enabled", &mut m.counter2_enabled),
            ("counter1Deferred", &mut m.counter1_deferred),
            ("counter2Deferred", &mut m.counter2_deferred),
        ] {
            if let Some(Value::Bool(b)) = obj_get(Some(cs), k) {
                *p = *b;
            }
        }
        if let Some(v) = obj_get(Some(cs), "timerAccumUs") {
            m.timer_accum_us = as_number(Some(v), m.timer_accum_us);
        }
        m.int_code = state_word(obj_get(Some(cs), "intCode"), m.int_code);
        if let Some(ip) = obj_get(Some(cs), "int") {
            let q = &mut m.int_pending;
            for (k, p) in [
                ("powerTransient", &mut q.power_transient),
                ("systemReset", &mut q.system_reset),
                ("ipl", &mut q.ipl),
                ("machineCheck", &mut q.machine_check),
                ("programCheck", &mut q.program_check),
                ("svc", &mut q.svc),
                ("clk1", &mut q.clk1),
                ("clk2", &mut q.clk2),
                ("ext2", &mut q.ext2),
                ("instrMonitor", &mut q.instr_monitor),
                ("ext3", &mut q.ext3),
                ("ext4", &mut q.ext4),
                ("iopGrp1", &mut q.iop_grp1),
                ("iopGrp2", &mut q.iop_grp2),
                ("iopProg", &mut q.iop_prog),
                ("age", &mut q.age),
            ] {
                if let Some(Value::Bool(b)) = obj_get(Some(ip), k) {
                    *p = *b;
                }
            }
        }
        if verbose {
            eprintln!(
                "--state: clk1={} clk2={} c1={:08x} c2={:08x} t={:.3}s",
                m.counter1_enabled as u8,
                m.counter2_enabled as u8,
                m.counter1,
                m.counter2,
                m.elapsed_time_us / 1e6
            );
        }
    }

    if let Some(io_) = obj_get(Some(&root), "iop") {
        for (k, p) in [
            ("halt", &mut m.reg_halt),
            ("xmitEna", &mut m.reg_xmit_ena),
            ("recvEna", &mut m.reg_recv_ena),
            ("busyWait", &mut m.reg_busy_wait),
            ("progExcept", &mut m.reg_prog_except),
            ("indicator", &mut m.reg_indicator),
            ("discreteOut", &mut m.reg_discrete_out),
            ("discreteInA", &mut m.reg_discrete_in_a),
            ("discreteInB", &mut m.reg_discrete_in_b),
            ("rmStatus", &mut m.reg_rm_status),
            ("mscFailDisc", &mut m.msc_reg_fail_disc),
            ("mscIntProg", &mut m.msc_reg_int_prog),
        ] {
            if let Some(v) = obj_get(Some(io_), k) {
                *p = state_word(Some(v), 0);
            }
        }
        if let Some(v) = obj_get(Some(io_), "curPE") {
            m.cur_pe = as_number(Some(v), m.cur_pe as f64) as i32;
        }
        if let Some(v) = obj_get(Some(io_), "slice") {
            m.ls_slice = as_number(Some(v), m.ls_slice as f64) as i32;
        }
        if let Some(v) = obj_get(Some(io_), "curBCE") {
            m.ls_cur_bce = as_number(Some(v), m.ls_cur_bce as f64) as i32;
        }
        if let Some(v) = obj_get(Some(io_), "curPage") {
            m.ls_cur_page = as_number(Some(v), m.ls_cur_page as f64) as i32;
        }
        let ls = obj_get(Some(io_), "ls");
        for pg in 0..26.min(arr_count(ls)) {
            let page = arr_get(ls, pg);
            for word in 0..16.min(arr_count(page)) {
                m.ls[pg][word] = state_word(arr_get(page, word), 0);
            }
        }
        let bl = obj_get(Some(io_), "bce");
        for i in 0..24.min(arr_count(bl)) {
            let e = arr_get(bl, i);
            let b = &mut m.bce[i];
            // NOTE the quirk: unlike the bool-only arms below, a
            // PRESENT-but-not-bool value forces these false (C ternary
            // `t->type == JSON_BOOL ? t->boolVal : false`).
            if let Some(t) = obj_get(e, "delayActive") {
                b.delay_active = matches!(t, Value::Bool(true));
            }
            b.delay_pc = state_word(obj_get(e, "delayPC"), b.delay_pc);
            if let Some(t) = obj_get(e, "recvActive") {
                b.recv_active = matches!(t, Value::Bool(true));
            }
            b.recv_pc = state_word(obj_get(e, "recvPC"), b.recv_pc);
            b.recv_addr = state_word(obj_get(e, "recvAddr"), b.recv_addr);
            b.recv_left = state_word(obj_get(e, "recvLeft"), b.recv_left);
            if let Some(t) = obj_get(e, "recvGotAny") {
                b.recv_got_any = matches!(t, Value::Bool(true));
            }
            b.mia.latch = state_word(obj_get(e, "latch"), b.mia.latch);
            if let Some(t) = obj_get(e, "latchValid") {
                b.mia.latch_valid = matches!(t, Value::Bool(true));
            }
            // Rebased onto THIS run's clock (durations travel, absolutes don't).
            if let Some(t) = obj_get(e, "delayRemainUs") {
                b.delay_until_us = m.elapsed_time_us + as_number(Some(t), 0.0);
            }
            if let Some(t) = obj_get(e, "recvElapsedUs") {
                b.recv_since_us = m.elapsed_time_us - as_number(Some(t), 0.0);
            }
            for (k, p) in [
                ("recvAwaitCmd", &mut b.recv_await_cmd),
                ("recvSkippedEcho", &mut b.recv_skipped_echo),
                ("recvErrored", &mut b.recv_errored),
                ("latchCmdSync", &mut b.mia.latch_cmd_sync),
                ("lastFromLatch", &mut b.mia.last_from_latch),
                ("lastCmdSync", &mut b.mia.last_cmd_sync),
            ] {
                if let Some(Value::Bool(t)) = obj_get(e, k) {
                    *p = *t;
                }
            }
            if let Some(t) = obj_get(e, "recvCount") {
                b.recv_count = as_number(Some(t), b.recv_count as f64) as u32;
            }
            if let Some(t) = obj_get(e, "wireHoldRemainUs") {
                b.wire_hold_until_us = m.elapsed_time_us + as_number(Some(t), 0.0);
            }
            if let Some(t) = obj_get(e, "rxNextRemainUs") {
                b.mia.rx_next_us = m.elapsed_time_us + as_number(Some(t), 0.0);
            }
        }
        for (k, p) in [
            ("wdRunning", &mut m.wd_running),
            ("wdTimeout", &mut m.wd_timeout),
            ("rmVoterInhibit", &mut m.rm_voter_inhibit),
            ("rmVoterFail", &mut m.rm_voter_fail),
            ("intForceTest", &mut m.int_force_test),
            ("parityEnabled", &mut m.parity_enabled),
            ("forceHBusParity", &mut m.force_hbus_parity),
            ("forceQueueParity", &mut m.force_queue_parity),
            ("forceDMAParity", &mut m.force_dma_parity),
            ("forceMIAParity", &mut m.force_mia_parity),
            ("mscRepeatActive", &mut m.msc_repeat_active),
        ] {
            if let Some(Value::Bool(t)) = obj_get(Some(io_), k) {
                *p = *t;
            }
        }
        m.wd_count = state_word(obj_get(Some(io_), "wdCount"), m.wd_count);
        m.msc_fail_disc_seen =
            state_word(obj_get(Some(io_), "mscFailDiscSeen"), m.msc_fail_disc_seen);
        m.rm_test_inputs =
            state_word(obj_get(Some(io_), "rmTestInputs"), m.rm_test_inputs);
        m.msc_repeat_pc =
            state_word(obj_get(Some(io_), "mscRepeatPC"), m.msc_repeat_pc);
        if let Some(t) = obj_get(Some(io_), "wdAccumUs") {
            m.wd_accum_us = as_number(Some(t), m.wd_accum_us);
        }
        if let Some(t) = obj_get(Some(io_), "wdSinceLastUs") {
            m.wd_last_us = m.elapsed_time_us - as_number(Some(t), 0.0);
        }
        if let Some(t) = obj_get(Some(io_), "mscRepeatRemainUs") {
            m.msc_repeat_until_us = m.elapsed_time_us + as_number(Some(t), 0.0);
        }
        if let Some(t) = obj_get(Some(io_), "ccData") {
            m.reg_cc_data = state_word(Some(t), 0);
        }
        let ia = obj_get(Some(io_), "interrupts");
        for i in 0..5.min(arr_count(ia)) {
            m.reg_interrupts[i] = state_word(arr_get(ia, i), 0);
        }
        let lb = obj_get(Some(io_), "lsBadParity");
        for i in 0..26.min(arr_count(lb)) {
            m.ls_bad_parity[i] = state_word(arr_get(lb, i), 0);
        }
        let bf = obj_get(Some(io_), "busFreeRemainUs");
        for i in 0..32.min(arr_count(bf)) {
            m.bus_free_us[i] =
                m.elapsed_time_us + as_number(arr_get(bf, i), 0.0);
        }
        let xw = obj_get(Some(io_), "xmitWords");
        for i in 0..32.min(arr_count(xw)) {
            m.xmit_words[i] = as_number(arr_get(xw, i), 0.0) as i64;
        }
        let dq = obj_get(Some(io_), "dmaQueuedRead");
        for i in 0..32.min(arr_count(dq)) {
            m.dma_queued_read[i] = as_number(arr_get(dq, i), 0.0) as i64;
        }
        let cw = obj_get(Some(io_), "clearWatch");
        for i in 0..32.min(arr_count(cw)) {
            m.clear_watch[i] = as_number(arr_get(cw, i), 0.0) as i32;
        }
        // IN ORDER, head first: restore keeps the queue permutation.
        let dma = obj_get(Some(io_), "dma");
        for i in 0..arr_count(dma) {
            let e = arr_get(dma, i);
            let bce_num = as_number(obj_get(e, "bce"), -1.0) as i32;
            m.dma.push(crate::machine::DmaEntry {
                addr: state_word(obj_get(e, "addr"), 0),
                dir: as_number(obj_get(e, "dir"), 0.0) as i32,
                // iop_dma_queue_restore clamps to 1..=24, else none (dump -1)
                bce: if (1..=24).contains(&bce_num) { bce_num } else { -1 },
            });
        }
        if verbose {
            eprintln!(
                "--state: IOP halt={:08x} xmit={:08x} recv={:08x}",
                m.reg_halt, m.reg_xmit_ena, m.reg_recv_ena
            );
        }
    }

    if let Some(pp) = as_string(obj_get(Some(&root), "protect"), None) {
        // BESIDE THE STATE FILE FIRST (snapshots are relocatable), then the
        // recorded path — ageharness.c:786-837.
        let pp_owned = pp.to_string();
        let base = match pp.rfind(['/', '\\']) {
            Some(i) => &pp[i + 1..],
            None => pp,
        };
        let beside = match path.rfind(['/', '\\']) {
            Some(i) => format!("{}/{}", &path[..i], base),
            None => base.to_string(),
        };
        let mut pf = match std::fs::File::open(&beside) {
            Ok(f) => Some(f),
            Err(_) if beside != pp_owned => std::fs::File::open(&pp_owned).ok(),
            Err(_) => None,
        };
        let pf = match pf.take() {
            Some(f) => f,
            None => {
                eprintln!(
                    "--state: CANNOT OPEN THE PROTECT MAP ({base} beside \
                     {path}, nor {pp_owned}).  Refusing to resume: without it the \
                     Instruction Monitor faults on every instruction and the \
                     computer will run and answer nothing."
                );
                std::process::exit(1);
            }
        };
        let hw = state_word(obj_get(Some(&root), "protectHalfwords"), m.hw_count);
        let mut nprot: u32 = 0;
        let mut byte: i32 = 0;
        let mut pf = std::io::BufReader::new(pf);
        let mut one = [0u8; 1];
        for a in 0..hw {
            if a & 7 == 0 {
                if pf.read(&mut one).unwrap_or(0) == 0 {
                    break; // fgetc EOF
                }
                byte = one[0] as i32;
            }
            let v = byte & (0x80 >> (a & 7)) != 0;
            m.set_store_protect(a, v); // bus route: PSA arms are refused
            if v {
                nprot += 1; // stock counts the FILE bits, not the applied ones
            }
        }
        if verbose {
            eprintln!("--state: {nprot} halfword(s) store-protected");
        }
    }

    let c1 = obj_get(Some(&root), "counter1");
    // Absent or non-bool → RUNNING (a resumed machine had its timer going);
    // stock: `(c1 == NULL || c1->type != JSON_BOOL) ? true : c1->boolVal`.
    m.counter1_enabled = match c1 {
        Some(Value::Bool(b)) => *b,
        _ => true,
    };

    if verbose {
        eprintln!(
            "--state: {} general, {} floating register(s) from {path}",
            arr_count(r),
            arr_count(fp)
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dump::dump_state;

    fn tmpdir(tag: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("yashuttle-age-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn load_json(m: &mut Machine, tag: &str, text: &str) -> bool {
        let d = tmpdir(tag);
        let path = d.join("s.json");
        std::fs::write(&path, text).unwrap();
        load_state(m, path.to_str().unwrap(), false)
    }

    #[test]
    fn nonbool_active_forces_false_boolonly_leaves() {
        let mut m = Machine::default();
        m.bce[0].delay_active = true; // stock-true on a resumed machine
        m.bce[0].mia.latch_cmd_sync = true;
        load_json(
            &mut m,
            "quirk",
            r#"{"iop":{"bce":[{"delayActive":5,"latchCmdSync":7}]}}"#,
        );
        assert!(!m.bce[0].delay_active, "present non-bool forces false");
        assert!(m.bce[0].mia.latch_cmd_sync, "bool-only arm leaves untouched");
    }

    #[test]
    fn counter1_absent_or_nonbool_defaults_running() {
        let mut m = Machine::default();
        assert!(!m.counter1_enabled);
        load_json(&mut m, "c1a", r#"{"counter1":"ff"}"#);
        assert!(m.counter1_enabled);
        let mut m2 = Machine::default();
        load_json(&mut m2, "c1b", r#"{"counter2":1}"#);
        assert!(m2.counter1_enabled);
        let mut m3 = Machine::default();
        load_json(&mut m3, "c1c", r#"{"counter1":false}"#);
        assert!(!m3.counter1_enabled);
    }

    #[test]
    fn protect_tail_odd_hw_roundtrips() {
        // Stock's `hw & 7` tail is dead vs the fixed 0x80000 store (524288 %
        // 8 == 0); this unit test pins the ported tail arm's self-consistency
        // (see NOTES dead-arm census).
        let d = tmpdir("tail");
        let mut m = Machine::default();
        m.hw_count = 12;
        m.protect = vec![false; 12];
        // 0x0-0x7 are PSA-refused on the load route; exercise with real arms
        m.protect[10] = true;
        m.protect[11] = true;
        let p = d.join("t.json");
        let ps = p.to_str().unwrap();
        assert!(dump_state(&m, ps));
        let mut m2 = Machine::default();
        m2.hw_count = 12;
        m2.protect = vec![false; 12];
        assert!(load_state(&mut m2, ps, false));
        assert_eq!(m.protect, m2.protect);
    }
}

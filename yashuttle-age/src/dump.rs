//! `ageharness_dump_state` — byte-for-byte port of the fprintf chain in
//! `ageharness.c:874-1222`. Every format spec is carried across unchanged
//! (`%08x` → `{:08x}`, `%.3f` → `{:.3}`, `%ld` → i64, `%d`/`%u` → `{}`).

use std::fs::File;
use std::io::{BufWriter, Write};

use crate::machine::Machine;

fn tf(b: bool) -> &'static str {
    if b {
        "true"
    } else {
        "false"
    }
}

macro_rules! w {
    ($f:expr, $($t:tt)*) => {
        write!($f, $($t)*).expect("dump_state: write failed")
    };
}

/// Returns false on file-open failure (same contract as stock).
pub fn dump_state(m: &Machine, path: &str) -> bool {
    let Ok(file) = File::create(path) else {
        eprintln!("--dump-state: cannot write {path}");
        return false;
    };
    let mut f = BufWriter::new(file);
    dump_json(m, &mut f);
    drop(f);

    // ---- store-protect companion file (ageharness.c:1180-1217) ----
    let pp = format!("{path}.protect.bin");
    let mut json_tail = String::new();
    if let Ok(mut pf) = File::create(&pp) {
        let hw = m.hw_count;
        let mut byte: u8 = 0;
        let mut nprot: u32 = 0;
        for a in 0..hw {
            let v = m.protect[a as usize];
            if v {
                nprot += 1;
            }
            byte = (byte << 1) | (v as u8);
            if a & 7 == 7 {
                pf.write_all(&[byte]).expect("protect write");
                byte = 0;
            }
        }
        if hw & 7 != 0 {
            pf.write_all(&[byte << (8 - (hw & 7))])
                .expect("protect tail write");
        }
        // The NAME, not the path — snapshots are relocatable (see the long
        // comment in ageharness.c around line 1196).
        // Stock runs posix; on Windows the recorded path carries '\\' too —
        // basename must strip both separators or the full path leaks into
        // the JSON (backslashes break it) instead of the relocatable name.
        let pp_name = match pp.rfind(['/', '\\']) {
            Some(i) => &pp[i + 1..],
            None => pp.as_str(),
        };
        use std::fmt::Write as _;
        let _ = writeln!(json_tail, "  \"protect\": \"{pp_name}\",");
        let _ = writeln!(json_tail, "  \"protectHalfwords\": {hw},");
        let _ = writeln!(json_tail, "  \"protectedHalfwords\": {nprot}");
    } else {
        json_tail.push_str("  \"protect\": null\n");
    }

    let Ok(file) = File::options().append(true).open(path) else {
        // stock keeps writing to the already-open FILE here; a failed reopen
        // is a harness-only condition (the file existed a moment ago).
        eprintln!("--dump-state: cannot write {path}");
        return false;
    };
    let mut f = BufWriter::new(file);
    f.write_all(json_tail.as_bytes()).expect("protect tail");
    w!(f, "}}\n");
    drop(f);
    eprintln!("--dump-state: wrote {path}");
    true
}

fn dump_json<W: Write>(m: &Machine, f: &mut W) {
    let gr = crate::psw::reg_set(m.psw2);
    w!(f, "{{\n");
    w!(f, "  \"psw1\": \"{:08x}\",\n", m.psw1);
    w!(f, "  \"psw2\": \"{:08x}\",\n", m.psw2);
    w!(f, "  \"counter1\": {},\n", tf(m.counter1_enabled));
    w!(f, "  \"r\": [");
    for i in 0..8 {
        w!(f, "{}\"{:08x}\"", if i != 0 { ", " } else { "" }, m.reg_files[gr][i]);
    }
    w!(f, "],\n  \"fp\": [");
    for i in 0..8 {
        w!(f, "{}\"{:08x}\"", if i != 0 { ", " } else { "" }, m.reg_files[2][i]);
    }
    w!(f, "],\n");
    w!(f, "  \"rsets\": [");
    for set in 0..2 {
        w!(f, "{}[", if set != 0 { ", " } else { "" });
        for i in 0..8 {
            w!(f, "{}\"{:08x}\"", if i != 0 { ", " } else { "" }, m.reg_files[set][i]);
        }
        w!(f, "]");
    }
    w!(f, "],\n  \"dse\": [");
    for set in 0..3 {
        w!(f, "{}[", if set != 0 { ", " } else { "" });
        for i in 0..8 {
            w!(f, "{}{}", if i != 0 { ", " } else { "" }, m.dse[set][i]);
        }
        w!(f, "]");
    }
    w!(f, "],\n");
    w!(f, "  \"cpu\": {{\n");
    w!(
        f,
        "    \"counter1\": \"{:08x}\", \"counter2\": \"{:08x}\",\n",
        m.counter1, m.counter2
    );
    w!(
        f,
        "    \"counter1Enabled\": {}, \"counter2Enabled\": {},\n",
        tf(m.counter1_enabled),
        tf(m.counter2_enabled)
    );
    w!(
        f,
        "    \"counter1Deferred\": {}, \"counter2Deferred\": {},\n",
        tf(m.counter1_deferred),
        tf(m.counter2_deferred)
    );
    w!(f, "    \"timerAccumUs\": {:.6},\n", m.timer_accum_us);
    w!(f, "    \"capturedAtUs\": {:.3},\n", m.elapsed_time_us);
    w!(f, "    \"intCode\": \"{:08x}\",\n", m.int_code);
    w!(f, "    \"int\": {{");
    {
        let ip = &m.int_pending;
        let fl: [(&str, bool); 16] = [
            ("powerTransient", ip.power_transient),
            ("systemReset", ip.system_reset),
            ("ipl", ip.ipl),
            ("machineCheck", ip.machine_check),
            ("programCheck", ip.program_check),
            ("svc", ip.svc),
            ("clk1", ip.clk1),
            ("clk2", ip.clk2),
            ("ext2", ip.ext2),
            ("instrMonitor", ip.instr_monitor),
            ("ext3", ip.ext3),
            ("ext4", ip.ext4),
            ("iopGrp1", ip.iop_grp1),
            ("iopGrp2", ip.iop_grp2),
            ("iopProg", ip.iop_prog),
            ("age", ip.age),
        ];
        for (i, (k, v)) in fl.iter().enumerate() {
            w!(f, "{}\"{}\": {}", if i != 0 { ", " } else { "" }, k, tf(*v));
        }
    }
    w!(f, "}}\n  }},\n");
    w!(f, "  \"iop\": {{\n");
    w!(f, "    \"halt\": \"{:08x}\",\n", m.reg_halt);
    w!(f, "    \"xmitEna\": \"{:08x}\",\n", m.reg_xmit_ena);
    w!(f, "    \"recvEna\": \"{:08x}\",\n", m.reg_recv_ena);
    w!(f, "    \"busyWait\": \"{:08x}\",\n", m.reg_busy_wait);
    w!(f, "    \"progExcept\": \"{:08x}\",\n", m.reg_prog_except);
    w!(f, "    \"indicator\": \"{:08x}\",\n", m.reg_indicator);
    w!(f, "    \"discreteOut\": \"{:08x}\",\n", m.reg_discrete_out);
    w!(f, "    \"discreteInA\": \"{:08x}\",\n", m.reg_discrete_in_a);
    w!(f, "    \"discreteInB\": \"{:08x}\",\n", m.reg_discrete_in_b);
    w!(f, "    \"rmStatus\": \"{:08x}\",\n", m.reg_rm_status);
    w!(f, "    \"mscFailDisc\": \"{:08x}\",\n", m.msc_reg_fail_disc);
    w!(f, "    \"mscIntProg\": \"{:08x}\",\n", m.msc_reg_int_prog);
    w!(f, "    \"curPE\": {},\n", m.cur_pe);
    w!(f, "    \"slice\": {},\n", m.ls_slice);
    w!(f, "    \"curBCE\": {},\n", m.ls_cur_bce);
    w!(f, "    \"curPage\": {},\n", m.ls_cur_page);
    w!(f, "    \"ls\": [");
    for pg in 0..26 {
        w!(f, "{}\n      [", if pg != 0 { "," } else { "" });
        for word in 0..16 {
            w!(
                f,
                "{}\"{:08x}\"",
                if word != 0 { ", " } else { "" },
                m.ls[pg][word]
            );
        }
        w!(f, "]");
    }
    w!(f, "\n    ],\n    \"bce\": [");
    for (i, b) in m.bce.iter().enumerate() {
        w!(
            f,
            "{}\n      {{\"delayActive\": {}, \"delayPC\": \"{:08x}\", \
             \"recvActive\": {}, \"recvPC\": \"{:08x}\", \
             \"recvAddr\": \"{:08x}\", \"recvLeft\": \"{:08x}\", \
             \"recvGotAny\": {}, \"latch\": \"{:08x}\", \
             \"latchValid\": {}, \"delayRemainUs\": {:.3}, \
             \"recvElapsedUs\": {:.3}, \
             \"recvAwaitCmd\": {}, \"recvSkippedEcho\": {}, \
             \"recvErrored\": {}, \"recvCount\": {}, \
             \"wireHoldRemainUs\": {:.3}, \"rxNextRemainUs\": {:.3}, \
             \"latchCmdSync\": {}, \"lastFromLatch\": {}, \
             \"lastCmdSync\": {}}}",
            if i != 0 { "," } else { "" },
            tf(b.delay_active),
            b.delay_pc,
            tf(b.recv_active),
            b.recv_pc,
            b.recv_addr,
            b.recv_left,
            tf(b.recv_got_any),
            b.mia.latch,
            tf(b.mia.latch_valid),
            b.delay_until_us - m.elapsed_time_us,
            m.elapsed_time_us - b.recv_since_us,
            tf(b.recv_await_cmd),
            tf(b.recv_skipped_echo),
            tf(b.recv_errored),
            b.recv_count as i64, // stock %ld of uint32 (long) cast
            b.wire_hold_until_us - m.elapsed_time_us,
            b.mia.rx_next_us - m.elapsed_time_us,
            tf(b.mia.latch_cmd_sync),
            tf(b.mia.last_from_latch),
            tf(b.mia.last_cmd_sync),
        );
    }
    w!(f, "\n    ],\n");
    w!(
        f,
        "    \"wdCount\": {}, \"wdRunning\": {}, \"wdTimeout\": {},\n",
        m.wd_count,
        tf(m.wd_running),
        tf(m.wd_timeout)
    );
    w!(
        f,
        "    \"wdAccumUs\": {:.3}, \"wdSinceLastUs\": {:.3},\n",
        m.wd_accum_us,
        m.elapsed_time_us - m.wd_last_us
    );
    w!(
        f,
        "    \"rmVoterInhibit\": {}, \"rmTestInputs\": {}, \"rmVoterFail\": {},\n",
        tf(m.rm_voter_inhibit),
        m.rm_test_inputs,
        tf(m.rm_voter_fail)
    );
    w!(
        f,
        "    \"intForceTest\": {}, \"mscFailDiscSeen\": \"{:08x}\",\n",
        tf(m.int_force_test),
        m.msc_fail_disc_seen
    );
    w!(f, "    \"ccData\": \"{:08x}\",\n", m.reg_cc_data);
    w!(f, "    \"interrupts\": [");
    for i in 0..5 {
        w!(
            f,
            "{}\"{:08x}\"",
            if i != 0 { ", " } else { "" },
            m.reg_interrupts[i]
        );
    }
    w!(f, "],\n");
    w!(
        f,
        "    \"parityEnabled\": {}, \"forceHBusParity\": {}, \
         \"forceQueueParity\": {}, \"forceDMAParity\": {}, \
         \"forceMIAParity\": {},\n",
        tf(m.parity_enabled),
        tf(m.force_hbus_parity),
        tf(m.force_queue_parity),
        tf(m.force_dma_parity),
        tf(m.force_mia_parity)
    );
    w!(f, "    \"lsBadParity\": [");
    for i in 0..26 {
        w!(
            f,
            "{}\"{:08x}\"",
            if i != 0 { ", " } else { "" },
            m.ls_bad_parity[i]
        );
    }
    w!(f, "],\n");
    w!(
        f,
        "    \"mscRepeatActive\": {}, \"mscRepeatPC\": \"{:08x}\", \
         \"mscRepeatRemainUs\": {:.3},\n",
        tf(m.msc_repeat_active),
        m.msc_repeat_pc,
        m.msc_repeat_until_us - m.elapsed_time_us
    );
    w!(f, "    \"busFreeRemainUs\": [");
    for i in 0..32 {
        w!(
            f,
            "{}{:.3}",
            if i != 0 { ", " } else { "" },
            m.bus_free_us[i] - m.elapsed_time_us
        );
    }
    w!(f, "],\n    \"xmitWords\": [");
    for i in 0..32 {
        w!(
            f,
            "{}{}",
            if i != 0 { ", " } else { "" },
            m.xmit_words[i]
        );
    }
    w!(f, "],\n    \"dmaQueuedRead\": [");
    for i in 0..32 {
        w!(
            f,
            "{}{}",
            if i != 0 { ", " } else { "" },
            m.dma_queued_read[i]
        );
    }
    w!(f, "],\n    \"clearWatch\": [");
    for i in 0..32 {
        w!(f, "{}{}", if i != 0 { ", " } else { "" }, m.clear_watch[i]);
    }
    w!(f, "],\n");
    w!(f, "    \"dma\": [");
    for (i, q) in m.dma.iter().enumerate() {
        w!(
            f,
            "{}{{\"addr\": \"{:08x}\", \"dir\": {}, \"bce\": {}}}",
            if i != 0 { ", " } else { "" },
            q.addr,
            q.dir,
            q.bce
        );
    }
    w!(f, "]\n  }},\n");
    // protect block + closing brace are appended by dump_state after the
    // companion file is written, mirroring stock's single-FILE ordering.
}

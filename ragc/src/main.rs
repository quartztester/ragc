extern crate clap;

use crossbeam_channel::bounded;
use ctrlc;
use env_logger;
use log::{error, info};

use ragc_core::{cpu, mem};
use ragc_ropes;
use ragc_periph;

mod launchsim;
mod webdsky;

pub const ROM_BANKS_NUM: usize = 36;
pub const ROM_BANK_NUM_WORDS: usize = 1024;

use std::io::Read;
use std::fs::File;

fn fetch_config<'a>() -> clap::ArgMatches<'a> {
    let about =
        "RAGC is a Block-II Apollo Guidance Computer functional emulator written entirely in Rust";
    let c = clap::App::new("Rust Apollo Guidance Computer (RAGC)")
        .version("0.1")
        .about(about)
        .arg(clap::Arg::with_name("downlink-port")
            .long("downlink-port")
            .value_name("PORT")
            .help("TCP port for the DOWNRUPT digital-downlink telemetry stream (yaDSKY-style clients); also RAGC_DOWNRUPT_PORT, default 19637")
            .global(true))
        .arg(clap::Arg::with_name("dsky-web")
            .long("dsky-web")
            .help("Serve the embedded web DSKY panel (browser) in addition to the headless sockets")
            .global(true))
        .arg(clap::Arg::with_name("dsky-web-port")
            .long("dsky-web-port")
            .value_name("PORT")
            .default_value("8080")
            .help("TCP port for the web DSKY panel (0 = ephemeral, printed on stdout); implies --dsky-web")
            .global(true))
        .arg(clap::Arg::with_name("dsky-web-host")
            .long("dsky-web-host")
            .value_name("HOST")
            .default_value("127.0.0.1")
            .help("Bind address for the web DSKY panel (use 0.0.0.0 inside containers)")
            .global(true))
        .arg(clap::Arg::with_name("launch-sim")
            .long("launch-sim")
            .value_name("MODEL")
            .min_values(0)
            .require_equals(true)
            .global(true)
            .help("Enable the AGCNET-style launch environment (issue #59): TCP state-injection server on --launch-sim-port. Bare flag = external simulator only; --launch-sim=sv5 also runs the built-in scripted Saturn V ascent model feeding the Enable IMU / Launch buttons"))
        .arg(clap::Arg::with_name("launch-sim-port")
            .long("launch-sim-port")
            .value_name("PORT")
            .default_value("19638")
            .help("TCP port for the launch-sim JSON state stream (0 = ephemeral, printed on stdout); implies --launch-sim")
            .global(true))
        .subcommand(
            clap::SubCommand::with_name("retread50")
                .help("Run AGC with RETREAD50 ROM and Configuration")
        )
        .subcommand(
            clap::SubCommand::with_name("validation")
                .help("Run AGC with VALIDATION ROM")
        )
        .subcommand(
            clap::SubCommand::with_name("luminary131")
                .help("Run AGC with LUMINARY131 ROM and Configuration")
        )
        .subcommand(
            clap::SubCommand::with_name("comanche055")
                .help("Run AGC with COMANCHE055 (Colossus 2A, CM) ROM and Configuration")
        )
        .subcommand(
            clap::SubCommand::with_name("file")
                .help("Run ROM from agcbin file")
                .arg(clap::Arg::with_name("filename")
                    .index(1)
                    .help("Filename of agcbin to load")
            )
        );
    let a = c.get_matches();
    a
}

fn load_agcbin_file(filename: &str) -> Option<[[u16; ROM_BANK_NUM_WORDS]; ROM_BANKS_NUM]> {
    // Check to make sure we are able to open the file. If we are not
    // able to, throw up the issue up to the caller to know we failed
    // at opening the file.
    let fp = File::open(filename);
    let mut f = match fp {
        Ok(f) => f,
        _ => {
            error!("Unable to open file: {:?}", filename);
            return None;
        }
    };

    let mut buf = [0; ROM_BANK_NUM_WORDS * 2];
    let mut banks = [[0; ROM_BANK_NUM_WORDS]; ROM_BANKS_NUM];

    let mut bank_idx = 0;
    loop {
        match f.read_exact(&mut buf) {
            Ok(_x) => {
                let mut word_idx = 0;
                for c in buf.chunks_exact(2) {
                    let res = (c[1] as u16) << 8 | c[0] as u16;
                    banks[bank_idx][word_idx] = res; //res >> 1;
                    word_idx += 1;
                }
            }
            Err(_x) => {
                break;
            }
        };
        bank_idx += 1;
    }

    Some(banks)
}

/// One full AGC ROM image (36 banks x 1024 words), the shape
/// `AgcMemoryMap::new` consumes.
pub type RomBanks = [[u16; ROM_BANK_NUM_WORDS]; ROM_BANKS_NUM];

/// The built-in programs the web DSKY switcher (issue #56) offers. Single
/// source of truth: the CLI subcommands and the browser dropdown go
/// through this table. File mode (agcbin upload) is deliberately CLI-only
/// and never appears in the web UI.
fn builtin_programs() -> Vec<(String, String)> {
    vec![
        ("validation".to_string(), "MIT Validation ROM".to_string()),
        ("luminary131".to_string(), "Luminary 131 (LM)".to_string()),
        ("comanche055".to_string(), "Comanche 055 / Colossus 2A (CM)".to_string()),
        ("retread50".to_string(), "Retread 50 (Skylab)".to_string()),
    ]
}

/// Built-in ROM lookup for hot switches (issue #56). A match on the name
/// is enough: there are three and they are all `static`.
fn builtin_rope(name: &str) -> Option<&'static RomBanks> {
    match name {
        "validation" => Some(ragc_ropes::VALIDATION_ROPE),
        "luminary131" => Some(ragc_ropes::LUMINARY131_ROPE),
        "comanche055" => Some(ragc_ropes::COMANCHE055_ROPE),
        "retread50" => Some(ragc_ropes::RETREAD50_ROPE),
        _ => None,
    }
}

fn main() {
    env_logger::init();

    // Register for a ctrlc handler which will push a signal to the application.
    // If the signal handler is pushed multiple times without closing, then force
    // closing the application and lose any close-ups of
    let (ctrlc_tx, ctrlc_rx) = bounded(1);
    let res = ctrlc::set_handler(move || {
        if ctrlc_tx.is_full() == true {
            std::process::exit(-1);
        }
        let _res = ctrlc_tx.send(());
    });

    match res {
        Err(x) => {
            error!("Unable to register signal handler. {:?}.", x);
            return;
        }
        _ => {}
    }

    let matches = fetch_config();
    // Initial program from the subcommand (behaviour unchanged since
    // before issue #56). ROMs are referenced, not copied: built-ins are
    // `static`, and the file-mode agcbin is leaked to `'static` so the
    // CPU can later be rebuilt onto a different ROM by the web switcher
    // without fighting lifetimes (issue #56).
    let (program, rope): (String, &'static RomBanks) = match matches.subcommand_name() {
        Some("retread50") => ("retread50".to_string(), ragc_ropes::RETREAD50_ROPE),
        Some("luminary131") => ("luminary131".to_string(), ragc_ropes::LUMINARY131_ROPE),
        Some("comanche055") => ("comanche055".to_string(), ragc_ropes::COMANCHE055_ROPE),
        Some("validation") => ("validation".to_string(), ragc_ropes::VALIDATION_ROPE),
        Some("file") => {
            let sub_matches = matches.subcommand_matches("file").unwrap();
            let filename = sub_matches.value_of("filename").unwrap();
            let rope: &'static RomBanks = Box::leak(Box::new(load_agcbin_file(&filename).unwrap()));
            (format!("file:{}", filename), rope)
        }
        // No subcommand: default to Luminary 131, the Lunar Module
        // operational ROM — the program the launch panel runs (issue
        // #63 follow-up). Explicit subcommands are unchanged; unknown
        // ones are rejected by clap before we ever get here.
        _ => {
            info!("No subcommand given: defaulting to Luminary 131 (LM)");
            ("luminary131".to_string(), ragc_ropes::LUMINARY131_ROPE)
        }
    };

    let mut q1 = heapless::spsc::Queue::new();
    let (rupt_tx, _rupt_rx) = q1.split();

    let mut dsky = ragc_periph::dsky::DskyDisplay::new();
    // Handle on the DSKY packet channel so the CPU loop can forward
    // hardware-composed output events without borrowing `dsky` (the CPU
    // owns it mutably) — issue #61, ch163 lamp register.
    let dsky_out = dsky.output_sender();
    // Uplink ch32 words (PRO key): stock lands them in the InputChannel[32]
    // latch via WriteIO with no interrupt (SocketAPI.c:242-245); the CPU
    // loop below drains this queue into `inject_input_channel` since the
    // socket thread has no bus access (same borrow reason as `dsky_out`).
    let ch32_rx = dsky.take_inject_rx().expect("inject_rx taken once");
    // Telemetry listener port: --downlink-port / RAGC_DOWNRUPT_PORT,
    // default 19637 (issue #8).
    let port_arg = matches
        .value_of("downlink-port")
        .map(|s| s.to_string())
        .or_else(|| std::env::var("RAGC_DOWNRUPT_PORT").ok())
        .unwrap_or_else(|| "19637".to_string());
    let port: u16 = match port_arg.parse() {
        Ok(p) => p,
        Err(_) => {
            error!("Invalid downlink port: {:?}", port_arg);
            return;
        }
    };
    let mut downrupt =
        ragc_periph::downrupt::DownruptPeriph::new_with_addr(&format!("127.0.0.1:{}", port));
    match downrupt.local_addr() {
        Some(a) => info!("DOWNRUPT telemetry listening on {}", a),
        None => {}
    }
    // Pad SDU request model deliberately absent (comanche055 launch stack):
    // the stock c055 harness boots with the engine's DOWNRUPT one-shot
    // CLEAR (c055_key_harness.c zeroes the whole state struct; the
    // DownruptTimeValid arm in agc_engine_init.c is not on that path), and
    // any DOWNRUPT traffic here does more harm than good: mirror A/B
    // (ragc/tests/c055_product_mirror.rs, RAGC_MIRROR_CH10) shows the
    // unarmed arms emit the exact stock ch10 event set (7x60400 key flash,
    // 60410, lamp rows), while a free-running request cadence
    // (SDU_POLL_PERIOD) or even the one-shot boot seed (power_on_boot_downrupt)
    // starves the DSPSERV display scan to ZERO ch10 writes. The post-PRO
    // TC-0/TC-1602 MODECADR churn on the unarmed path is stock behavior
    // (c055_oracle_dump.rs:151-157; keys_stock.txt post-campaign top PCs
    // 00000/01602). Luminary-family untouched (sw-179 LM goldens).

    let mm = mem::AgcMemoryMap::new(rope, &mut downrupt, &mut dsky, rupt_tx);

    // Web DSKY (issue sw-179): opt-in browser panel served by an embedded
    // HTTP+WebSocket bridge to the DSKY socket. Headless sockets keep
    // working unchanged; both may run together.
    // `switch_rx` carries program-switch requests from the panel to the
    // CPU loop below; without `--dsky-web` the sender is dropped here and
    // the loop's try_recv() is a permanent no-op.
    let (switch_tx, switch_rx) = crossbeam_channel::unbounded::<String>();
    // Launch environment (issue #59): off unless --launch-sim[=MODEL] or
    // --launch-sim-port != 19638. The model lives on this (engine) thread;
    // the web server only holds the command-channel handle.
    let mut sim: Option<launchsim::LaunchSim> = None;
    let sim_handle = if matches.is_present("launch-sim")
        || matches.value_of("launch-sim-port") != Some("19638")
    {
        let (s, h) = launchsim::make_handle();
        let sport: u16 = match matches.value_of("launch-sim-port").unwrap().parse() {
            Ok(p) => p,
            Err(_) => {
                error!("Invalid launch-sim port: {:?}", matches.value_of("launch-sim-port"));
                return;
            }
        };
        match launchsim::spawn_server(sport, h.cmd_tx.clone()) {
            Ok(p) => {
                println!("Launch sim listening on tcp://127.0.0.1:{}", p);
            }
            Err(e) => {
                error!("Launch sim: unable to bind port {} ({})", sport, e);
                return;
            }
        }
        let model = matches.value_of("launch-sim").unwrap_or("");
        let mut s = s;
        // The CM (Colossus) ch30 discretes differ from the LM engine-bit
        // synthetic, so the pad-word feed is CM-only (LM runs untouched).
        s.cm = program == "comanche055";
        if model == "sv5" {
            s.model = Some(launchsim::sv5::AscentModel::new());
            sim = Some(s);
            info!("Launch sim: built-in sv5 Saturn V ascent model armed");
        } else if !model.is_empty() {
            error!("Unknown launch-sim model {:?} (supported: sv5)", model);
            return;
        } else {
            sim = Some(s);
        }
        Some(h)
    } else {
        None
    };
    let web = if matches.is_present("dsky-web")
        || matches.value_of("dsky-web-port") != Some("8080")
    {
        let wport: u16 = match matches.value_of("dsky-web-port").unwrap().parse() {
            Ok(p) => p,
            Err(_) => {
                error!("Invalid web port: {:?}", matches.value_of("dsky-web-port"));
                return;
            }
        };
        match webdsky::serve(
            &webdsky::dsky_sock_addr(),
            wport,
            matches.value_of("dsky-web-host").unwrap(),
            builtin_programs(),
            &program,
            switch_tx,
            sim_handle.clone(),
        ) {
            Ok(w) => {
                // println!, not log::info!: it must be visible without
                // RUST_LOG tuning (tests and scripts parse it for the
                // ephemeral port).
                println!("Web DSKY listening on http://{}", w.addr);
                Some(w)
            }
            Err(e) => {
                error!("Web DSKY: unable to bind port {} ({})", wport, e);
                None
            }
        }
    } else {
        None
    };

    let mut _cpu = cpu::AgcCpu::new(mm);
    // Socket-coupled session = stock power-up DOWNRUPT one-shot arm
    // (agc_engine_init.c:285-286). The ch7 engine tier is ROM-dependent:
    // Luminary-family ROMs run the stock SocketAPI tier, where
    // ChannelOutput(7) latches `OutputChannel7 = Value & 0160` on program
    // writes (SocketAPI.c:114-118) — SERVICER's `TS 7` superbank view
    // (agc_engine.c:725/:805) must be live or keystroke servicing wedges
    // (VERB/NOUN never display). COMANCHE055 runs the ch7-inert tier the
    // scripted goldens use: TPSL1's `TS 7` with A = -0 (PINBALL_GAME__
    // BUTTONS_AND_LIGHTS.agc:3445) would latch bit 6, and this ROM image is
    // a 32-bank core dump (ragc-ropes/res/COMANCHE055.ROM, 73728 B), so
    // the +010 FB-030..037 view shift maps to unpopulated banks and PROG
    // 01 never starts (stock-yaAGC co-run with a ch7-latch-only API tier:
    // zero post-PRO restarts). See ragc/tests/c055_pro_start.rs.
    // No power-on DOWNRUPT arm: the stock oracle boots through plain
    // `agc_engine_init` (agc_engine.c), which leaves the one-shot unarmed;
    // the socket-coupled `agc_engine_init.c` arm force-raises a DOWNRUPT
    // the CM never sees, diverging the retire stream at the first
    // interrupt-enable window (issue #61 diff, prod_out.txt oracle).
    _cpu.socket_channel_output(program != "comanche055");

    _cpu.reset();
    let mut last_timestamp = std::time::Instant::now();
    let mut total_cycles: i64 = 0;
    let mut pc_last: u16 = 0xFFFF;
    let mut last_logged: i64 = 0;
    // RAGC_TURBO=1 runs the CPU as fast as the host allows (useful for
    // ROM validation / CI); by default the CPU is paced at the real AGC
    // rate of 85,470 MCT/s.
    let turbo = std::env::var("RAGC_TURBO").is_ok();
    // Throwaway issue-#61 diagnosis switch (read once, zero cost off).
    let cmdbg = std::env::var_os("RAGC_CMDBG").is_some();
    loop {
        // Check to see if we received a ctrlc signal. If we have, we need to
        // exit out of the loop and exit the application.
        if ctrlc_rx.len() > 0 {
            break;
        }

        // Program hot-switch (issue #56 web panel): rebuild the memory
        // map and CPU with the requested built-in ROM. Dropping the old
        // CPU ends its mutable borrow of the DSKY/DOWNRUPT peripherals;
        // both objects stay alive, so their sockets never close and web
        // / telemetry clients stay connected. Keystrokes sent during the
        // rebuild queue on the DSKY channel and replay into the new ROM.
        if let Ok(mut name) = switch_rx.try_recv() {
            // Drain: last-writer-wins, same policy as multi-client
            // keystrokes in the web bridge.
            while let Ok(n) = switch_rx.try_recv() {
                name = n;
            }
            if let Some(new_rope) = builtin_rope(&name) {
                drop(_cpu);
                // Fresh rupture queue per rebuild. Leaking the tiny queue
                // (and forgetting its never-read consumer, exactly like the
                // startup queue above) makes the Producer 'static and side-
                // steps the self-referential borrow a Queue-in-a-loop needs
                // otherwise. A handful of bytes per click; never unloads.
                let q: &'static mut heapless::spsc::Queue<u8, 8> =
                    Box::leak(Box::new(heapless::spsc::Queue::new()));
                let (rupt_tx, rupt_rx) = q.split();
                std::mem::forget(rupt_rx);
                // Pad SDU request model follows the ROM (see boot site):
                // deliberately absent for comanche055; the mirror A/B in
                // ragc/tests/c055_product_mirror.rs shows any DOWNRUPT
                // traffic starves the DSPSERV display scan.
                let mm = mem::AgcMemoryMap::new(new_rope, &mut downrupt, &mut dsky, rupt_tx);
                _cpu = cpu::AgcCpu::new(mm); // AgcCpu::new resets (PC = 0x800)
                // ch7 tier follows the ROM family — see the boot site.
                // No power-on DOWNRUPT arm (see boot site).
                _cpu.socket_channel_output(name != "comanche055");
                info!("Switched to program {}", name);
                if let Some(w) = &web {
                    w.set_program(&name);
                    // Blank stale lamps and push the new program name to
                    // every connected panel right away.
                    w.restart_display();
                }
                // A hot program switch always resets the launch
                // environment too (issue #63): the panel restarts from a
                // clean slate — MET/ST 0, stage OFF, IMU off, telemetry
                // zeroed — via the existing sim reset command path.
                if let Some(h) = &sim_handle {
                    let _ = h.cmd_tx.send(launchsim::SimMsg::Restart);
                }
            }
        }

        if !turbo && last_timestamp.elapsed().as_millis() == 0 {
            std::thread::sleep(std::time::Duration::new(0, 5000000));
            continue;
        }

        let mut cycle_counter = 0;
        let expected_cycles = if turbo {
            4_096
        } else {
            ((last_timestamp.elapsed().as_micros() as f64) / 11.7) as i64
        };
        while cycle_counter < expected_cycles {
            cycle_counter += _cpu.step() as i64;
            if cmdbg {
                let pc = _cpu.read(ragc_core::consts::cpu::REG_PC);
                if pc == 0 && pc_last != 0 {
                    info!("CMDBG entered Z0 from {:05o}", pc_last);
                }
                pc_last = pc;
            }
        }
        total_cycles += cycle_counter;
        // Drain the core's ChannelOutput digest every loop (sw-120
        // contract; it otherwise grows without bound). Stock broadcasts
        // every ChannelOutput to all socket clients, but ragc already has
        // direct emitters for ch10/ch11 (DskyDisplay) and the telemetry
        // channels (DownruptPeriph) — forwarding those here would
        // duplicate packets. The channels below have no other emitter:
        // ch163 is the hardware lamp register (STBY/RESTART/WARNING plus
        // the 1.28 s / 75 % flash phases, stock UpdateDSKY,
        // agc_engine.c:1689-1748) and ch33/ch77 are the alarm-box output
        // writes (issue #61: every lamp must reach the panel through the
        // ROM/hardware path, nothing faked green).
        for (ch, v) in _cpu.take_output_events() {
            if matches!(ch, 0o163 | 0o33 | 0o77) {
                let _ = dsky_out.send(yaagc_protocol::agc::generate_yaagc_packet(
                    ch as usize, v,
                ));
            }
        }
        // Uplink latch writes (ch15 keystroke WriteIO incl. the RSET
        // RESTART-light hard line, ch32 PRO), stock SocketAPI WriteIO.
        while let Ok((ch, v)) = ch32_rx.try_recv() {
            _cpu.inject_input_channel(ch as usize, v);
        }
        // Launch environment pump (issue #59, clock now wall-based #63):
        // consumes sim commands, advances the model clock with wall time
        // and writes the era/PIPA cells on the 2 s cadence. Zero cost
        // when disabled.
        if let Some(s) = &mut sim {
            s.pump(&mut _cpu);
        }
        // Log the program counter periodically so runs can be observed
        // (and regression-checked) without per-instruction tracing.
        if total_cycles - last_logged >= 4096 {
            last_logged = total_cycles;
            info!(
                "MCT: {} Z: {:05o}",
                total_cycles,
                _cpu.read(ragc_core::consts::cpu::REG_PC)
            );
            // Throwaway issue-#61 diagnosis: CM state window.
            if cmdbg {
                let pc = _cpu.read(ragc_core::consts::cpu::REG_PC);
                let eb = _cpu.read(ragc_core::consts::cpu::REG_EB);
                let ch14 = _cpu.read_io(0o14);
                let ch30 = _cpu.read_io(0o30);
                let gyro = _cpu.read_erasable_flat(0o47);
                let c0 = _cpu.read_erasable_flat(0o50);
                let c1 = _cpu.read_erasable_flat(0o51);
                let c2 = _cpu.read_erasable_flat(0o52);
                let u0 = _cpu.read_erasable_flat(0o32);
                let u1 = _cpu.read_erasable_flat(0o33);
                let u2 = _cpu.read_erasable_flat(0o34);
                let m0 = _cpu.read_erasable_flat(0o1600);
                let m1 = _cpu.read_erasable_flat(0o1601);
                let m2 = _cpu.read_erasable_flat(0o1602);
                let m3 = _cpu.read_erasable_flat(0o1603);
                let m4 = _cpu.read_erasable_flat(0o1604);
                let m5 = _cpu.read_erasable_flat(0o1605);
                let m6 = _cpu.read_erasable_flat(0o1606);
                let m7 = _cpu.read_erasable_flat(0o1607);
                info!(
                    "CMDBG Z {:05o} EB {:05o} CH14 {:05o} CH30 {:05o} GYRO {:05o} CMD {:05o} {:05o} {:05o} CDU {:05o} {:05o} {:05o} MCD {:05o} {:05o} {:05o} {:05o} {:05o} {:05o} {:05o} {:05o} A {:05o} L {:05o} Q {:05o}",
                    pc, eb, ch14, ch30, gyro, c0, c1, c2, u0, u1, u2,
                    m0, m1, m2, m3, m4, m5, m6, m7,
                    _cpu.read(ragc_core::consts::cpu::REG_A),
                    _cpu.read(ragc_core::consts::cpu::REG_L),
                    _cpu.read(ragc_core::consts::cpu::REG_Q)
                );
            }
        }
        last_timestamp = std::time::Instant::now();
    }
}

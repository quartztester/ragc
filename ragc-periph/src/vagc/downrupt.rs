use yaagc_protocol::agc::generate_yaagc_packet;

use crossbeam_channel::{unbounded, Receiver, Sender};
use std::io::Write;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use ragc_core::mem::periph::AgcIoPeriph;

/// Default address for the DOWNRUPT telemetry stream. 19637 is the port
/// number used by the VirtualAGC toolchain for telemetry consumers
/// (yaDSKY/yaTelemetry-style clients); it avoids clashing with the DSKY
/// socket, which keeps the yaAGC default 19697.
pub const DEFAULT_DOWNRUPT_ADDR: &str = "127.0.0.1:19637";

pub struct DownruptPeriph {
    tx: Sender<[u8; 4]>,
    local_addr: Option<SocketAddr>,
    word_order: bool,
    // Some(n) while the SDU free-runs: request pulses counted in
    // is_interrupt polls (see arm_sdu). None = SDU not powered.
    sdu_polls: Option<u64>,
}

/// Block II SDU downlink-request period: the SDU hardware asks the AGC for
/// the next 2-word frame every 15 ms (yaAGC models the same thread cadence
/// in downrupt.c). `is_interrupt` is polled once per instruction
/// (cpu.rs:1212/1301); at ~1.3 MCT per instruction average 15 ms ~= 1282
/// polls, matching the engine's own 20 ms downrupt one-shot delay
/// (timer.rs DOWNRUPT_DELAY_MCT).
/// shortcut: counts instruction boundaries, not MCT (AgcIoPeriph has no
/// engine-time view); upgrade if the trait gains one.
const SDU_POLL_PERIOD: u64 = 1282;

fn downrupt_thread(rx: Receiver<[u8; 4]>, listener: TcpListener) {
    // One client at a time (serially), like the DSKY socket. While nobody is
    // listening the channel is drained instead of buffered: telemetry with no
    // receiver is stale by definition, and buffering it would both grow
    // memory without bound and replay a backlog of old frames to the next
    // client that connects (issue #8).
    if listener.set_nonblocking(true).is_err() {
        while rx.recv().is_ok() {}
        return;
    }
    loop {
        let (mut client, peer) = loop {
            match listener.accept() {
                Ok(pair) => break pair,
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    while rx.try_recv().is_ok() {}
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(_) => return,
            }
        };
        log::info!("Downrupt: telemetry client connected from {}", peer);

        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(msg) => {
                    if client.write_all(&msg).is_err() {
                        break;
                    }
                }
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                // All senders dropped: the emulator is shutting down.
                Err(_) => return,
            }
        }
        log::info!("Downrupt: telemetry client disconnected");
    }
}

///
/// ## DownruptPeriph Module
///
/// The DownruptPeriph module mirrors the yaAGC socket interface for the
/// digital downlink: every write the AGC software makes to the downlink
/// output channels 0o34 (DNT M1) and 0o35 (DNT M2) is streamed to a TCP
/// client as one yaAGC 4-byte IO packet each (`yaagc_protocol::agc::
/// generate_yaagc_packet`, byte-for-byte identical to yaAGC's
/// `FormIoPacket`, yaAGC/agc_utilities.c:96). A frame of downlink telemetry
/// is therefore one 0o34 packet followed by one 0o35 packet (8 bytes); the
/// DOWNRUPT interrupt (0o4040) paces how fast software produces them.
///
impl DownruptPeriph {
    pub fn new() -> Self {
        Self::new_with_addr(DEFAULT_DOWNRUPT_ADDR)
    }

    ///
    /// Binds the listener synchronously so callers can inspect
    /// `local_addr()` (e.g. a test binding port 0 to get an ephemeral
    /// port). If the address cannot be bound the emulator continues
    /// without a downlink instead of aborting.
    ///
    pub fn new_with_addr(addr: &str) -> Self {
        let (tx, rx) = unbounded();

        match TcpListener::bind(addr) {
            Ok(listener) => {
                let local_addr = listener.local_addr().ok();
                std::thread::spawn(move || downrupt_thread(rx, listener));
                DownruptPeriph {
                    tx,
                    local_addr,
                    word_order: false,
                    sdu_polls: None,
                }
            }
            Err(e) => {
                log::warn!(
                    "Downrupt: Unable to bind {} ({}). Running without downlink.",
                    addr,
                    e
                );
                // Dropping the Receiver makes tx.send() return Err, which
                // every caller below already ignores.
                DownruptPeriph {
                    tx,
                    local_addr: None,
                    word_order: false,
                    sdu_polls: None,
                }
            }
        }
    }

    /// Address actually bound for the telemetry listener (`None` if the
    /// bind failed and the emulator is running without a downlink).
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.local_addr
    }

    /// Power the SDU: free-run the hardware downlink request every
    /// ~15 ms of engine time (see `SDU_POLL_PERIOD`). The engine's own
    /// DOWNRUPT one-shot (timer.rs) is software-paced — it only arms once
    /// the ROM starts emitting ch34/ch35 pairs; on a real pad the SDU
    /// supplies the first requests, and the MODE/DOWNTLM chain starves
    /// into the TCAD-restart storm without them (see issue #61 notes and
    /// ragc/tests/c055_product_mirror.rs A/B).
    pub fn arm_sdu(&mut self) {
        self.sdu_polls = Some(0);
    }
}

impl AgcIoPeriph for DownruptPeriph {
    ///
    /// Implementing the `read` function for the Peripherial. For the Downrupt
    /// peripherial, there is no `read`s that occur. For this, we just return
    /// 0 to the code.
    ///
    fn read(&self, channel_idx: usize) -> u16 {
        match channel_idx {
            ragc_core::consts::io::CHANNEL_CHAN13 => {
                if self.word_order {
                    1 << 6
                }
                else {
                    0o00000
                }
            }
            ragc_core::consts::io::CHANNEL_CHAN30 |
            ragc_core::consts::io::CHANNEL_CHAN31 |
            ragc_core::consts::io::CHANNEL_CHAN32 |
            ragc_core::consts::io::CHANNEL_CHAN33 |
            ragc_core::consts::io::CHANNEL_CHAN34 |
            ragc_core::consts::io::CHANNEL_CHAN35 => { 0o77777 }
            _ => { 0o00000 }
        }
    }

    ///
    /// Implementing the `write` function for the Peripherial. This write does
    /// not distinguish between DOWNRUPT WORD1 and DOWNRUPT WORD2 addresses.
    /// Whichever order the code writes to the downrupt is reflected in the state
    /// vector.
    ///
    /// Assumption: Code does not write to DOWNRUPT2 before DOWNRUPT1 word
    ///
    fn write(&mut self, channel_idx: usize, value: u16) {
        match channel_idx {
            ragc_core::consts::io::CHANNEL_CHAN13 => {
                if value & (1 << 6) != 0o00000 {
                    self.word_order = true;
                }
                else {
                    self.word_order = false;
                }
            },
            ragc_core::consts::io::CHANNEL_CHAN34 => {
                let packet = generate_yaagc_packet(channel_idx, value);
                let _ = self.tx.send(packet);
            }
            ragc_core::consts::io::CHANNEL_CHAN35 => {
                let packet = generate_yaagc_packet(channel_idx, value);
                let _ = self.tx.send(packet);
            }
            _ => {}
        }
    }

    fn is_interrupt(&mut self) -> u16 {
        // SDU downlink request pulse (bit 8 = RUPT_DOWNRUPT), once per
        // SDU_POLL_PERIOD polls while armed. The request stays latched in
        // the CPU's rupt register until delivered (cpu.rs:1212), so a
        // single-poll pulse is enough.
        match &mut self.sdu_polls {
            None => 0o00000,
            Some(n) => {
                *n += 1;
                if *n % SDU_POLL_PERIOD == 0 {
                    1 << ragc_core::consts::cpu::RUPT_DOWNRUPT
                } else {
                    0o00000
                }
            }
        }
    }
}

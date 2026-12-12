// Issue #8: the DOWNRUPT digital downlink must reach a plain TCP client as
// correctly framed telemetry during a real ROM run.
//
// Contract under test (mirrors yaAGC's socket interface):
//   - the DownruptPeriph listener is bindable on a caller-chosen port
//     (here port 0, read back via local_addr; the CLI default is 19637);
//   - every AGC software write to channels 0o34/0o35 arrives as one 4-byte
//     yaAGC IO packet (Signatures 0x00/0x40/0x80/0xC0 — same layout as
//     yaAGC's FormIoPacket, yaAGC/agc_utilities.c:96);
//   - one downlink word pair = one 0o34 packet followed by one 0o35 packet,
//     paced by the DOWNRUPT interrupt, with no interleaving of same-channel
//     writes.
//
// Runs LUMINARY131 in-process. sw-109 (issue #43) corrected the premise:
// a FRESH engine never streams — verified against stock yaAGC (oracle probe
// l131_downlink: 1,000,000 cycles, 0 DOWNRUPT arms, 0 fires) because
// InterruptRequests[8] has exactly one producer, the CH34+CH35-armed 20 ms
// one-shot (agc_engine.c:665-676, :1894-1898). One external downlink pair
// arms it (as a yaDSKY/uplink would), and LUMINARY131's RUPT8 handler then
// self-sustains the list. The old "streams from fresh start" claim was a
// ragc-only artifact of the phantom periodic DOWNRUPT this batch removed.
//
// batch-84 REWRITE of the phase-1 "zero-stream" premise. Stock oracle dl84
// (scratch sw111_oracle/dl84.c; same rope bytes as LUMINARY131.ROM, same
// idle-uplink seed ch30=037777/ch31..33=077777, Z=04000, 100k cycles)
// STREAMS: LM131 boot with these fixtures enters a restart loop and the
// engine's own restart handler clears ch34/35 through CpuWriteIO, which is
// the same emission path as a software WRITE
// (agc_engine.c:603 CpuWriteIO -> :658 WriteIO + :659 ChannelOutput;
// restart-handler clear at :2280-2281). Oracle dump, verbatim:
//   W cyc=10239 pc=04000 ch=034 val=00000
//   W cyc=10239 pc=04000 ch=035 val=00000
//   W cyc=11946 pc=04000 ch=034 val=00000
//   W cyc=11946 pc=04000 ch=035 val=00000
//   (53 pairs in the 100k-cycle window, first two quoted above; the burst
//    at cyc 10239 is exactly the TriggeredAlarm->GOJAM block
//    agc_engine.c:2266-2282 (ch005,006,010,011,012,013,014,034,035)
//    followed by a ch077 val=00004 write = CH77_TC_TRAP (agc_engine.h:279)
//    — the storm is a TC-TRAP alarm loop, agc_engine.c:2129-2144)
//   arms=0 fires=0 downlink_latch=0 valid=0  (DownruptTimeValid is set by
//   the :2280-81 pair then immediately cleared at :2282, so DOWNRUPT never
//   FIRES — but ChannelOutput frames are still emitted.)
// So the zero-early-bytes assertion was wrong for THIS fixture set, not a
// ragc regression: the original 16 "early bytes" were the first two
// restart-handler pairs (4 packets x 4 bytes); the full 100k window
// streams 124 packets in ragc (62 pairs; stock 53 pairs of zeros plus
// ragc-only software pairs, see phase-1 comment).
#![cfg(feature = "vagc-periph")]

use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
// Address the vagc downrupt by full path so the import is unambiguous
// regardless of which periph feature sets are enabled.
use ragc_periph::vagc::downrupt::DownruptPeriph;
use std::io::Read;
use std::net::TcpStream;
use std::time::Duration;
use yaagc_protocol::agc::parse_yaagc_packet;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

#[test]
fn luminary131_downlink_frames_over_tcp() {
    // Ephemeral port proves the listener is configurable, without racing
    // CI for a fixed one.
    let mut downrupt = DownruptPeriph::new_with_addr("127.0.0.1:0");
    let addr = downrupt.local_addr().expect("telemetry listener bound");

    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mut dsky = NoPeriph;
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();

    // Connect before stepping so no frames can be missed.
    let mut stream = TcpStream::connect(addr).expect("connect to telemetry port");
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();

    // Phase 1: 100k steps, no DOWNRUPT fire. Stock truth (dl84 dump above):
    // the restart storm leaks ch34/35 handler pairs through ChannelOutput
    // every ~1707 cycles (first at cyc 10239), all values 0, strict 34/35
    // order: 53 pairs in the stock 100k-cycle window. Exact pair count
    // tracks restart-loop period parity (LM131 co-run wall, issue #44), so
    // pin well-formedness + non-zero here, not the count.
    for _ in 0..100_000 {
        cpu.step();
    }
    std::thread::sleep(Duration::from_millis(100));
    let mut quiet = [0u8; 4096];
    stream
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let mut early: Vec<u8> = Vec::new();
    loop {
        match stream.read(&mut quiet) {
            Ok(0) | Err(_) => break,
            Ok(n) => early.extend_from_slice(&quiet[..n]),
        }
    }
    assert!(
        early.len() >= 16 && early.len() % 4 == 0,
        "stock emits restart-handler ch34/35 pairs from cyc 10239 (dl84); \
         expected >=16 whole frames, got {} bytes",
        early.len()
    );
    for (i, f) in early.chunks_exact(4).enumerate() {
        let (chan, _val) = parse_yaagc_packet([f[0], f[1], f[2], f[3]])
            .unwrap_or_else(|| panic!("early frame {} not a yaAGC packet: {:02x?}", i, f));
        assert_eq!(chan, 0o34 + (i % 2) as u16, "early frame {} channel", i);
        // Values NOT pinned: ragc's diverged boot path (issue #44 co-run
        // first_diff @315) additionally executes software downlink writes
        // (077777/077340) that stock's tighter TC-trap island never
        // reaches; that parity gap is tracked by the co-run wall, not here.
    }

    // Phase 2: arm with one external downlink pair (the CPU's own CH34/35
    // writes, exactly what the oracle probe found sufficient: 1 arm ->
    // 5 self-sustained pairs per 1M cycles in stock yaAGC).
    cpu.write_io(0o34, 0);
    cpu.write_io(0o35, 0);
    for _ in 0..400_000 {
        cpu.step();
    }
    // Give the network thread time to flush the channel into the socket.
    std::thread::sleep(Duration::from_millis(200));

    // Drain everything pending; the last read eats the timeout because the
    // CPU has stopped producing.
    let mut buf: Vec<u8> = Vec::new();
    stream
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock
                || e.kind() == std::io::ErrorKind::TimedOut => break,
            Err(e) => panic!("telemetry read failed: {}", e),
        }
    }

    assert!(
        buf.len() >= 2 * 4 && buf.len() % 4 == 0,
        "expected >=2 four-byte frames (the arm pair at minimum), got {} bytes",
        buf.len()
    );

    // Every frame must parse, and the stream must be a strict 0o34/0o35
    // alternation starting with 0o34: that is the downlink word rhythm a
    // yaDSKY-style client reassembles.
    let mut pairs = 0;
    for (i, f) in buf.chunks_exact(4).enumerate() {
        let b = [f[0], f[1], f[2], f[3]];
        let (chan, _val) = parse_yaagc_packet(b)
            .unwrap_or_else(|| panic!("frame {} is not a valid yaAGC packet: {:02x?}", i, b));
        let expect = if i % 2 == 0 { 0o34 } else { 0o35 };
        assert_eq!(
            chan, expect,
            "frame {} on channel {:o}, expected {:o}",
            i, chan, expect
        );
        pairs += 1;
    }
    pairs /= 2;
    assert!(
        pairs >= 2,
        "expected >=2 complete downlink pairs, got {}",
        pairs
    );
}

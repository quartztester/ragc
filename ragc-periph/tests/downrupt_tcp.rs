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
// Runs LUMINARY131 in-process (no DSKY key-in needed: the idle-mode downlink
// list streams from fresh start, verified empirically against the CLI).
#![cfg(feature = "vagc-periph")]

use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
// The heapless-periph feature exports a same-named DownruptPeriph, so with
// --all-features the vagc one must be addressed by full path.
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

    // ~400k steps is several hundred DOWNRUPT periods (one every 1706 MCT).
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
        buf.len() >= 100 * 8 && buf.len() % 4 == 0,
        "expected >=100 four-byte frames, got {} bytes",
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
        pairs >= 100,
        "expected >=100 complete downlink pairs, got {}",
        pairs
    );
}

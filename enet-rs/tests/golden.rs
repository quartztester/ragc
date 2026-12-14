//! Byte-identical golden comparisons against the stock-C oracle
//! (oracle/probe.c: stock protocol.c + compress.c compiled VERBATIM).
//! Every assert is a hard 0-diff requirement.

use enet_rs::codec::RangeCoder;
use enet_rs::crc;
use enet_rs::peer::{OutgoingCommand, Peer};
use enet_rs::protocol::Host;
use enet_rs::wire::*;
use enet_rs::PeerState;
use std::fs;

fn golden(name: &str) -> String {
    let p = format!("{}/tests/golden/{}", env!("CARGO_MANIFEST_DIR"), name);
    fs::read_to_string(&p).expect(&format!("missing golden {}", p))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

fn payload(name: &str) -> Vec<u8> {
    fs::read(format!(
        "{}/tests/golden/payloads/{}",
        env!("CARGO_MANIFEST_DIR"),
        name
    ))
    .unwrap()
}

#[test]
fn golden_cmdsize() {
    let g = golden("cmdsize.txt");
    let mut n = 0;
    for line in g.lines().filter(|l| l.starts_with("cmdsize[")) {
        let i: usize = line[8..line.find(']').unwrap()].parse().unwrap();
        let v: usize = line.rsplit('=').next().unwrap().parse().unwrap();
        assert_eq!(v, COMMAND_SIZES[i] as usize, "cmdsize[{}]", i);
        n += 1;
    }
    assert_eq!(n, 13);
}

#[test]
fn golden_structs() {
    let g = golden("structs.txt");
    let mk = |c: u8, ch: u8, seq: u16| CommandHeader { command: c, channel_id: ch, reliable_sequence_number: seq };
    let cf = ConnectFields {
        outgoing_peer_id: 0x0ABC,
        incoming_session_id: 1,
        outgoing_session_id: 2,
        mtu: 1400,
        window_size: 65536,
        channel_count: 3,
        incoming_bandwidth: 0x1111_1111,
        outgoing_bandwidth: 0x2222_2222,
        packet_throttle_interval: 0x3333_3333,
        packet_throttle_acceleration: 0x4444_4444,
        packet_throttle_deceleration: 0x5555_5555,
        connect_id_raw: 0x6666_6666u32.to_be_bytes(),
        data: 0x7777_7777,
    };
    let mut cases: Vec<(String, Vec<u8>)> = Vec::new();
    cases.push((
        "wire.acknowledge".into(),
        Command::Acknowledge { received_reliable_sequence_number: 0x2222, received_sent_time: 0x3333 }
            .encode_frame(&mk(1, 0x21, 0x1111)),
    ));
    cases.push(("wire.connect".into(), Command::Connect(cf).encode_frame(&mk(2, 0x22, 0))));
    cases.push((
        "wire.verify_connect".into(),
        Command::VerifyConnect(VerifyConnectFields {
            outgoing_peer_id: 0x0ABC,
            incoming_session_id: 1,
            outgoing_session_id: 2,
            mtu: 1400,
            window_size: 65536,
            channel_count: 3,
            incoming_bandwidth: 0x1111_1111,
            outgoing_bandwidth: 0x2222_2222,
            packet_throttle_interval: 0x3333_3333,
            packet_throttle_acceleration: 0x4444_4444,
            packet_throttle_deceleration: 0x5555_5555,
            connect_id_raw: 0x6666_6666u32.to_be_bytes(),
        })
        .encode_frame(&mk(3, 0x23, 0)),
    ));
    cases.push((
        "wire.disconnect".into(),
        Command::Disconnect { data: 0xDEAD_BEEF }.encode_frame(&mk(4, 0x24, 0)),
    ));
    cases.push(("wire.ping".into(), Command::Ping.encode_frame(&mk(5, 0xFF, 0))));
    cases.push((
        "wire.send_reliable".into(),
        Command::SendReliable { data_length: 5 }.encode_frame(&mk(6, 0, 0x1234)),
    ));
    cases.push((
        "wire.send_unreliable".into(),
        Command::SendUnreliable { unreliable_sequence_number: 7, data_length: 5 }
            .encode_frame(&mk(7, 1, 0)),
    ));
    // probe union case: command 8 with sendFragment fields (dump cut at 20)
    cases.push((
        "wire.send_fragment".into(),
        Command::SendFragment(SendFragmentFields {
            start_sequence_number: 0x0003,
            data_length: 0x0010,
            fragment_count: 0x1111_1111,
            fragment_number: 0x2222_2222,
            total_length: 0x3333_3333,
            fragment_offset: 0x4444_4444,
        })
        .encode_frame(&mk(8, 2, 0)),
    ));
    cases.push((
        "wire.send_unsequenced".into(),
        Command::SendUnsequenced { unsequenced_group: 0x001F, data_length: 0x0008 }
            .encode_frame(&mk(9, 3, 0)),
    ));
    cases.push((
        "wire.bandwidth_limit".into(),
        Command::BandwidthLimit { incoming_bandwidth: 100_000, outgoing_bandwidth: 200_000 }
            .encode_frame(&mk(10, 0xFF, 0)),
    ));
    cases.push((
        "wire.throttle_configure".into(),
        Command::ThrottleConfigure { interval: 1000, acceleration: 2, deceleration: 3 }
            .encode_frame(&mk(11, 0xFF, 0)),
    ));
    cases.push((
        "wire.send_unreliable_fragment".into(),
        Command::SendUnreliableFragment(SendFragmentFields {
            start_sequence_number: 0x0009,
            data_length: 0x0006,
            fragment_count: 2,
            fragment_number: 1,
            total_length: 0x100,
            fragment_offset: 0x0A,
        })
        .encode_frame(&mk(12, 4, 0)),
    ));
    for (name, frame) in cases {
        let line = g
            .lines()
            .find(|l| l.starts_with(&format!("{}=", name)))
            .unwrap_or_else(|| panic!("no golden line for {}", name));
        assert_eq!(&line[name.len() + 1..], hex(&frame), "{}", name);
    }
    let sz = |k: &str| -> usize {
        g.lines()
            .find(|l| l.starts_with(k))
            .unwrap()
            .rsplit('=')
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    assert_eq!(4, sz("sizeof.header"));
    assert_eq!(4, sz("sizeof.commandHeader"));
    let raw: Vec<usize> = g
        .lines()
        .find(|l| l.starts_with("cmdsize_raw:"))
        .unwrap()
        .split_whitespace()
        .skip(1)
        .map(|x| x.parse().unwrap())
        .collect();
    assert_eq!(raw, COMMAND_SIZES.iter().map(|x| *x as usize).collect::<Vec<usize>>());
}

#[test]
fn golden_crc() {
    let g = golden("crc.txt");
    let lines: Vec<&str> = g.lines().collect();
    assert_eq!(lines.len(), 7);
    let checks: Vec<Vec<Vec<u8>>> = vec![
        vec![vec![]],
        vec![vec![0xDE, 0xAD, 0xBE, 0xEF]],
        vec![vec![0x00, 0x11, 0x22, 0x33, 0x44, 0x55]],
        vec![payload("p_hello.bin")],
        vec![payload("p_binary256.bin")],
        vec![payload("p_ascii512.bin"), payload("p_text315.bin")],
        vec![vec![0xDE], vec![0xAD], vec![0xBE, 0xEF]],
    ];
    for (i, bufs) in checks.iter().enumerate() {
        let refs: Vec<&[u8]> = bufs.iter().map(|b| b.as_slice()).collect();
        // golden prints the native u32 return (`printf %08x`); the wire
        // bytes are that value's host-order memory image (LE here)
        let v: u32 = u32::from_str_radix(lines[i].split('=').nth(1).unwrap(), 16).unwrap();
        assert_eq!(v.to_le_bytes().to_vec(), crc::checksum(&refs).to_vec(), "crc case {}", i);
    }
}

#[test]
fn golden_compress() {
    let g = golden("compress.txt");
    for line in g.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let (name, limit) = (parts[0], parts[1].parse::<usize>().unwrap());
        let ret: usize = parts[2].trim_start_matches("RET=").parse().unwrap();
        let want_hex = parts.get(3).copied().unwrap_or("");
        let pl = payload(name);
        let mut rc = RangeCoder::new();
        let out = rc.compress(&[pl.as_slice()], limit);
        match out {
            None => assert_eq!(ret, 0, "{} {}: rust=0, golden RET={}", name, limit, ret),
            Some(o) => {
                assert_ne!(ret, 0, "{} {}: rust {} bytes, golden RET=0", name, limit, o.len());
                assert_eq!(want_hex, hex(&o), "{} {}", name, limit);
            }
        }
    }
}

fn comp_of(pl: &[u8]) -> Option<Vec<u8>> {
    let mut rc = RangeCoder::new();
    rc.compress(&[pl], 65535)
}

#[test]
fn golden_decompress() {
    let g = golden("decompress.txt");
    for line in g.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let (name, mode, limit) = (parts[0], parts[1], parts[2].parse::<usize>().unwrap());
        let ret: usize = parts[3].trim_start_matches("RET=").parse().unwrap();
        let want_hex = parts.get(4).copied().unwrap_or("");
        let pl = payload(name);
        let comp = comp_of(&pl).unwrap_or_else(|| panic!("{}: rust cannot reproduce oracle input", name));
        let input = match mode {
            "full" | "tight" => comp.clone(),
            "trunc" => comp[..comp.len() / 2].to_vec(),
            _ => panic!("mode {}", mode),
        };
        let mut rc = RangeCoder::new();
        let out = rc.decompress(&input, limit);
        let (got_ret, got_hex) = match out {
            None => (0, String::new()),
            Some(o) => (o.len(), hex(&o)),
        };
        assert_eq!(ret, got_ret, "{} {}: RET", name, mode);
        assert_eq!(want_hex, got_hex, "{} {}", name, mode);
    }
}

// ---------------------------------------------------------------- encode

fn hdr(c: u8, ch: u8, seq: u16) -> CommandHeader {
    CommandHeader { command: c, channel_id: ch, reliable_sequence_number: seq }
}

fn ping_frame() -> Vec<u8> {
    Command::Ping.encode_frame(&hdr(5 | 0x80, 0xFF, 0))
}

#[test]
fn golden_encode() {
    let g = golden("encode.txt");
    // E1: ping|ack, peerID 7, session 2, sentTime + checksum
    let mut pb = PacketBuilder::new(7 | (2 << 12) | HEADER_FLAG_SENT_TIME);
    pb.sent_time = Some(0x1234);
    pb.checksum_seed = Some(0xC0FF_EE);
    let p1 = pb.build(&ping_frame(), None);
    let e1 = g.lines().find(|l| l.starts_with("E1=")).unwrap();
    let (len, want) = e1[3..].split_once(' ').unwrap();
    assert_eq!(p1.len(), len.parse::<usize>().unwrap(), "E1 len");
    assert_eq!(want, hex(&p1), "E1");

    // E2 multi: ack(rsn 9, rst 0xBEEF, ch 1) + bandwidthLimit, no sentTime,
    // checksum seed 0
    let mut frames = Command::Acknowledge { received_reliable_sequence_number: 9, received_sent_time: 0xBEEF }
        .encode_frame(&hdr(1, 1, 0));
    frames.extend_from_slice(
        &Command::BandwidthLimit { incoming_bandwidth: 100_000, outgoing_bandwidth: 200_000 }
            .encode_frame(&hdr(10, 0xFF, 0)),
    );
    let mut pb2 = PacketBuilder::new(3);
    pb2.checksum_seed = Some(0);
    let p2 = pb2.build(&frames, None);
    let e2 = g.lines().find(|l| l.starts_with("E2=")).unwrap();
    let (len, want) = e2[3..].split_once(' ').unwrap();
    assert_eq!(p2.len(), len.parse::<usize>().unwrap(), "E2 len");
    assert_eq!(want, hex(&p2), "E2");

    // E3: compressed ping; CRC over header+UNCOMPRESSED cmd; header word
    // 0x4005 (peerID 5 + COMPRESSED), 6-byte header, seed raw 0x11223344
    let plain = ping_frame();
    let comp = comp_of(&plain).unwrap();
    let mut hd: Vec<u8> = vec![];
    hd.extend_from_slice(&(5u16 | HEADER_FLAG_COMPRESSED).to_be_bytes());
    let seed_at = hd.len();
    hd.extend_from_slice(&0x1122_3344u32.to_ne_bytes());
    let cbytes = crc::checksum(&[&hd, &plain]);
    hd[seed_at..seed_at + 4].copy_from_slice(&cbytes);
    let mut p3 = hd;
    p3.extend_from_slice(&comp);
    let cl = g.lines().find(|l| l.starts_with("compLen=")).unwrap();
    let (cl_part, comp_want) = cl.split_once(" comp=").unwrap();
    assert_eq!(comp_want, hex(&comp), "E3 comp bytes");
    assert_eq!(comp.len(), cl_part.trim_start_matches("compLen=").parse::<usize>().unwrap(), "compLen");
    let e3 = g.lines().find(|l| l.starts_with("E3=")).unwrap();
    let (len, want) = e3[3..].split_once(' ').unwrap();
    assert_eq!(p3.len(), len.parse::<usize>().unwrap(), "E3 len");
    assert_eq!(want, hex(&p3), "E3");
}

// ---------------------------------------------------------------- decode

fn peer_setup(h: &mut Host, i: usize, state: PeerState, channels: u8) {
    let p = &mut h.peers[i];
    p.state = state;
    if channels > 0 {
        p.set_channels(channels);
    }
    p.address_host = 0x0A00_0001;
    p.address_port = 1234;
    p.mtu = MAXIMUM_MTU;
    p.packet_throttle = 32;
    p.packet_throttle_limit = 32;
    p.packet_throttle_interval = 5000;
    p.packet_throttle_acceleration = 2;
    p.packet_throttle_deceleration = 2;
    p.lowest_round_trip_time = 500;
    p.last_round_trip_time = 500;
    p.highest_round_trip_time_variance = 0;
    p.last_round_trip_time_variance = 0;
    p.round_trip_time = 500;
    p.round_trip_time_variance = 0;
}

fn fixture(service_time: u32, checksum: bool, compressor: bool) -> Host {
    let mut h = Host::new(4);
    h.service_time = service_time;
    h.checksum = checksum;
    h.compressor = compressor;
    h.channel_limit = 2;
    h.received_address_host = 0x0A00_0001;
    h.received_address_port = 1234;
    for i in 0..4 {
        let mut p = Peer::blank();
        p.incoming_peer_id = i as u16;
        h.peers[i] = p;
    }
    h
}

fn dump_peer(i: usize, p: &Peer, out: &mut String) {
    let mut s = |k: &str, v: u32| out.push_str(&format!("peer{}.{}={}\n", i, k, v));
    s("state", p.state as u32);
    s("incomingDataTotal", p.incoming_data_total);
    s("outgoingDataTotal", p.outgoing_data_total);
    s("eventData", p.event_data);
    s("roundTripTime", p.round_trip_time);
    s("roundTripTimeVariance", p.round_trip_time_variance);
    s("lastRoundTripTime", p.last_round_trip_time);
    s("lastRoundTripTimeVariance", p.last_round_trip_time_variance);
    s("lowestRoundTripTime", p.lowest_round_trip_time);
    s("highestRoundTripTimeVariance", p.highest_round_trip_time_variance);
    s("packetThrottle", p.packet_throttle);
    s("packetThrottleEpoch", p.packet_throttle_epoch);
    s("lastReceiveTime", p.last_receive_time);
    s("earliestTimeout", p.earliest_timeout);
    s("nextTimeout", p.next_timeout);
    s("connectID", p.connect_id);
    s("mtu", p.mtu);
    s("windowSize", p.window_size);
    s("channelCount", p.channel_count as u32);
    s("incomingSessionID", p.incoming_session_id as u32);
    s("outgoingSessionID", p.outgoing_session_id as u32);
    s("outgoingReliableSequenceNumber", p.outgoing_reliable_sequence_number as u32);
    s("incomingBandwidth", p.incoming_bandwidth);
    s("outgoingBandwidth", p.outgoing_bandwidth);
    s("packetThrottleInterval", p.packet_throttle_interval);
    s("packetThrottleAcceleration", p.packet_throttle_acceleration);
    s("packetThrottleDeceleration", p.packet_throttle_deceleration);
    s("reliableDataInTransit", p.reliable_data_in_transit);
    if p.channel_count > 0 {
        let c = &p.channels[0];
        s("ch0.incomingReliableSequenceNumber", c.incoming_reliable_sequence_number as u32);
        s("ch0.usedReliableWindows", c.used_reliable_windows as u32);
        s("ch0.reliableWindow0", c.reliable_windows[0] as u32);
        s("ch0.outgoingReliableSequenceNumber", c.outgoing_reliable_sequence_number as u32);
    }
    out.push_str(&format!("peer{}.ackCount={}\n", i, p.acknowledgements.len()));
    for (n, a) in p.acknowledgements.iter().enumerate() {
        out.push_str(&format!("peer{}.ack{}.sentTime={}\n", i, n, a.sent_time));
        out.push_str(&format!(
            "peer{}.ack{}.command=0x{:02x} ch={} seq={}\n",
            i, n, a.command_raw, a.channel_id, a.reliable_sequence_number
        ));
        // stock dumps the stored command struct: header bytes + HOST-order
        // (little-endian on x86) reliableSequenceNumber, cut at commandSize
        let mut f = a.frame.clone();
        f[2..4].copy_from_slice(&a.reliable_sequence_number.to_le_bytes());
        let mut fsz = command_size(a.command_raw & COMMAND_MASK) as usize;
        if fsz == 0 {
            fsz = 4;
        }
        out.push_str(&format!("peer{}.ack{}.frame={}\n", i, n, hex(&f[..fsz])));
    }
    out.push_str(&format!("peer{}.sentReliableCount={}\n", i, p.sent_reliable_commands.len()));
    for (n, o) in p.sent_reliable_commands.iter().enumerate() {
        out.push_str(&format!(
            "peer{}.sent{}.seq={}.ch={}.nextTimeout={}\n",
            i, n, o.reliable_sequence_number, o.channel_id, p.next_timeout
        ));
    }
    out.push_str(&format!("peer{}.outgoingReliableCount={}\n", i, p.outgoing_reliable_commands.len()));
    for (n, o) in p.outgoing_reliable_commands.iter().enumerate() {
        out.push_str(&format!(
            "peer{}.outr{}.seq={}.ch={}.cmd=0x{:02x}\n",
            i, n, o.reliable_sequence_number, o.channel_id, o.command_raw
        ));
    }
}

fn dump(h: &Host, ret: i32, ev: &enet_rs::protocol::Event, out: &mut String) {
    out.push_str(&format!("event.type={}\n", ev.kind()));
    match ev {
        enet_rs::protocol::Event::Connect { peer, .. } | enet_rs::protocol::Event::Disconnect { peer } => {
            out.push_str(&format!("event.peerID={}\n", peer))
        }
        _ => {}
    }
    for (i, p) in h.peers.iter().enumerate() {
        dump_peer(i, p, out);
    }
    out.push_str(&format!("ret={}\n", ret));
    out.push_str("host.commandCount=0\nhost.bufferCount=0\n");
    out.push_str(&format!(
        "host.recalculateBandwidthLimits={}\n",
        if h.recalculate_bandwidth_limits { 1 } else { 0 }
    ));
}

/// probe build_packet: sentTime slot written iff SENT_TIME flag set
fn build_packet(field: u16, sent_time: u16, crc_on: bool, seed: u32, frames: &[Vec<u8>]) -> Vec<u8> {
    let mut pb = PacketBuilder::new(field);
    if field & HEADER_FLAG_SENT_TIME != 0 {
        pb.sent_time = Some(sent_time);
    }
    if crc_on {
        pb.checksum_seed = Some(seed);
    }
    let mut cat = Vec::new();
    for f in frames {
        cat.extend_from_slice(f);
    }
    pb.build(&cat, None)
}

#[test]
fn golden_decode() {
    let want = golden("decode.txt");
    let mut got = String::new();
    let mut run = |label: &str, h: &mut Host, p: &[u8]| {
        let (r, ev) = h.handle_incoming(p);
        got.push_str(&format!("### {}\n", label));
        dump(h, r, &ev, &mut got);
    };

    // D1: ping accepted
    {
        let mut h = fixture(5000, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 0);
        h.peers[0].connect_id = 0xC0FF_EE;
        h.peers[0].incoming_session_id = 2;
        let p = build_packet(0 | (2 << 12) | HEADER_FLAG_SENT_TIME, 4500, true, 0xC0FF_EE, &[ping_frame()]);
        run("D1.ping_accept", &mut h, &p);
    }
    // D2: corrupted last command byte -> checksum reject
    {
        let mut h = fixture(5000, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 0);
        h.peers[0].connect_id = 0xC0FF_EE;
        h.peers[0].incoming_session_id = 2;
        let mut p = build_packet(0 | (2 << 12) | HEADER_FLAG_SENT_TIME, 4500, true, 0xC0FF_EE, &[ping_frame()]);
        let m = p.len();
        p[m - 1] ^= 0x01;
        run("D2.checksum_reject", &mut h, &p);
    }
    // D3: session mismatch reject
    {
        let mut h = fixture(5000, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 0);
        h.peers[0].connect_id = 0xC0FF_EE;
        h.peers[0].incoming_session_id = 1;
        h.peers[0].outgoing_peer_id = 0;
        let p = build_packet(0 | (2 << 12) | HEADER_FLAG_SENT_TIME, 4500, true, 0xC0FF_EE, &[ping_frame()]);
        run("D3.session_reject", &mut h, &p);
    }
    // D4: address mismatch reject
    {
        let mut h = fixture(5000, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 0);
        h.peers[0].connect_id = 0xC0FF_EE;
        h.peers[0].address_host = 0x0B0B_0B0B;
        let p = build_packet(0 | HEADER_FLAG_SENT_TIME, 4500, true, 0xC0FF_EE, &[ping_frame()]);
        run("D4.address_reject", &mut h, &p);
    }
    // D5: ack removes sent reliable command, RTT updated
    {
        let mut h = fixture(6000, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 1);
        h.peers[0].connect_id = 42;
        h.peers[0].sent_reliable_commands.push(OutgoingCommand {
            command_raw: 6 | 0x80,
            channel_id: 0,
            reliable_sequence_number: 7,
            sent_time: 5500,
            round_trip_timeout: 3000,
            ..Default::default()
        });
        let ack = Command::Acknowledge { received_reliable_sequence_number: 7, received_sent_time: 5500 }
            .encode_frame(&hdr(1, 0, 0));
        let p = build_packet(0 | HEADER_FLAG_SENT_TIME, 6000, true, 42, &[ack]);
        run("D5.ack_process", &mut h, &p);
    }
    // D5b: ack for unknown seq
    {
        let mut h = fixture(6000, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 1);
        h.peers[0].connect_id = 42;
        let ack = Command::Acknowledge { received_reliable_sequence_number: 99, received_sent_time: 500 }
            .encode_frame(&hdr(1, 0, 0));
        let p = build_packet(0 | HEADER_FLAG_SENT_TIME, 6000, true, 42, &[ack]);
        run("D5b.ack_unknown", &mut h, &p);
    }
    // D6: disconnect, unacked -> zombie dispatch
    {
        let mut h = fixture(7000, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 0);
        h.peers[0].connect_id = 7;
        let d = Command::Disconnect { data: 0xDEAD_BEEF }.encode_frame(&hdr(4, 0xFF, 0));
        let p = build_packet(0 | HEADER_FLAG_SENT_TIME, 7000, true, 7, &[d]);
        run("D6.disconnect_plain", &mut h, &p);
    }
    // D6b: disconnect with ack flag -> ackingDisconnect + ack queued
    {
        let mut h = fixture(7000, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 0);
        h.peers[0].connect_id = 7;
        let d = Command::Disconnect { data: 1 }.encode_frame(&hdr(4 | 0x80, 0xFF, 0));
        let p = build_packet(0 | HEADER_FLAG_SENT_TIME, 7000, true, 7, &[d]);
        run("D6b.disconnect_ack", &mut h, &p);
    }
    // D7: bandwidth limit + throttle configure, no sentTime
    {
        let mut h = fixture(1000, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 0);
        h.peers[0].connect_id = 1;
        h.outgoing_bandwidth = 200_000;
        let bw = Command::BandwidthLimit { incoming_bandwidth: 100_000, outgoing_bandwidth: 200_000 }
            .encode_frame(&hdr(10, 0xFF, 0));
        let th = Command::ThrottleConfigure { interval: 3333, acceleration: 3, deceleration: 4 }
            .encode_frame(&hdr(11, 0xFF, 0));
        let p = build_packet(0, 0, true, 1, &[bw, th]);
        run("D7.bw_throttle_pair", &mut h, &p);
    }
    // D8: compressed ping accepted
    {
        let mut h = fixture(2000, true, true);
        peer_setup(&mut h, 0, PeerState::Connected, 0);
        h.peers[0].connect_id = 0x1122_3344;
        let plain = ping_frame();
        let comp = comp_of(&plain).unwrap();
        let mut pb = PacketBuilder::new(0 | HEADER_FLAG_COMPRESSED);
        pb.checksum_seed = Some(0x1122_3344);
        let p = pb.build(&plain, Some(&comp));
        run("D8.compressed_ping", &mut h, &p);
    }
    // D9: truncated second command ignored
    {
        let mut h = fixture(100, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 0);
        h.peers[0].connect_id = 5;
        let p = build_packet(0 | HEADER_FLAG_SENT_TIME, 100, true, 5, &[ping_frame(), vec![1, 0, 0]]);
        run("D9.truncated_second", &mut h, &p);
    }
    // D10 / D11: connect handling
    {
        let mk_connect = |cid_be: u32, full: bool| {
            let mut f = ConnectFields {
                outgoing_peer_id: 0,
                incoming_session_id: 0,
                outgoing_session_id: 0,
                mtu: 1400,
                window_size: 0,
                channel_count: 2,
                incoming_bandwidth: 0,
                outgoing_bandwidth: 0,
                packet_throttle_interval: 0,
                packet_throttle_acceleration: 0,
                packet_throttle_deceleration: 0,
                connect_id_raw: cid_be.to_be_bytes(),
                data: 0,
            };
            if full {
                f.window_size = 65536;
                f.incoming_bandwidth = 65536;
                f.outgoing_bandwidth = 131072;
                f.packet_throttle_interval = 1000;
                f.packet_throttle_acceleration = 5;
                f.packet_throttle_deceleration = 6;
                f.incoming_session_id = 1;
                f.outgoing_session_id = 2;
                f.outgoing_peer_id = 9;
                f.data = 0xABCD;
            }
            Command::Connect(f).encode_frame(&hdr(2, 0xFF, 0))
        };
        {
            let mut h = fixture(3000, false, false);
            peer_setup(&mut h, 0, PeerState::Connected, 1);
            h.peers[0].connect_id = 555;
            let p = build_packet(MAXIMUM_PEER_ID, 0, false, 0, &[mk_connect(555, false)]);
            run("D10.connect_duplicate_reject", &mut h, &p);
        }
        {
            let mut h = fixture(3000, false, false);
            peer_setup(&mut h, 0, PeerState::Connected, 1);
            h.peers[0].connect_id = 555;
            let p = build_packet(MAXIMUM_PEER_ID, 0, false, 0, &[mk_connect(777, true)]);
            run("D11.connect_accept", &mut h, &p);
        }
    }
    // D12: ack flag without sentTime -> loop break, no ack queued
    {
        let mut h = fixture(5000, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 0);
        h.peers[0].connect_id = 0xC0FF_EE;
        let p = build_packet(0, 0, true, 0xC0FF_EE, &[ping_frame()]);
        run("D12.ping_no_senttime", &mut h, &p);
    }
    // D13: ack queue window-drop policy
    {
        let mut h = fixture(100, true, false);
        peer_setup(&mut h, 0, PeerState::Connected, 1);
        h.peers[0].connect_id = 3;
        h.peers[0].channels[0].incoming_reliable_sequence_number = 0x1000 * 7;
        let f = Command::Ping.encode_frame(&hdr(5 | 0x80, 0, 0x1000 * 7 + 0x1000 * 7));
        let p = build_packet(0 | HEADER_FLAG_SENT_TIME, 100, true, 3, &[f]);
        run("D13.ack_window_drop", &mut h, &p);
    }
    // D14: broadcast peerID, non-connect command -> framing break
    {
        let mut h = fixture(100, true, false);
        let p = build_packet(MAXIMUM_PEER_ID | HEADER_FLAG_SENT_TIME, 100, true, 0, &[ping_frame()]);
        run("D14.null_peer_nonconnect", &mut h, &p);
    }
    // D15: out-of-range peerID
    {
        let mut h = fixture(100, false, false);
        let p = build_packet(MAXIMUM_PEER_ID + 1, 0, false, 0, &[Command::Ping.encode_frame(&hdr(5, 0xFF, 0))]);
        run("D15.peerid_out_of_range", &mut h, &p);
    }

    // per-scenario line-by-line compare
    let wb: Vec<&str> = want.split("### ").filter(|b| !b.trim().is_empty()).collect();
    let gb: Vec<&str> = got.split("### ").filter(|b| !b.trim().is_empty()).collect();
    assert_eq!(wb.len(), gb.len(), "scenario count ({} vs {})", wb.len(), gb.len());
    let mut diffs = 0;
    for (w, gb_) in wb.iter().zip(gb.iter()) {
        let wl: Vec<&str> = w.lines().collect();
        let gl: Vec<&str> = gb_.lines().collect();
        let label = wl[0];
        let n = wl.len().min(gl.len());
        for k in 0..n {
            if wl[k] != gl[k] {
                eprintln!("[{}] line {}: want {:?} got {:?}", label, k, wl[k], gl[k]);
                diffs += 1;
                if diffs > 8 {
                    break;
                }
            }
        }
        if wl.len() != gl.len() {
            eprintln!("[{}] line count: want {} got {}", label, wl.len(), gl.len());
            diffs += 1;
        }
    }
    assert_eq!(diffs, 0, "decode golden diffs");
}

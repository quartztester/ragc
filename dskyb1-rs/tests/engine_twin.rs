//! Golden twin across the wire (batch sw-143): the yaDSKYb1 keystroke
//! layer (`keys::press_frames`-style wire bytes produced with THIS
//! crate's `wire`) drives the yaagcb1-rs Block I engine through the
//! stock SocketAPI channel-input mask model
//! (`yaDSKYb1/SocketAPI.cpp::ChannelInput`: u-bit packet writes the
//! per-channel mask, data packet does
//! `IN = (val & mask) | (IN & !mask)`), one packet batch per instruction
//! — and the resulting full 32000-step engine stream must be
//! byte-identical to the stock b1_probe `--keys` golden already owned by
//! yaagcb1-rs (`validation_s32000.out`, captured from stock
//! `executeOneInstruction.c` VERBATIM).  This is the OTHER side of the
//! pair: dskyb1 keystrokes -> B1 engine reaction, 0-diff.

use dskyb1_rs::keys::Key;
use dskyb1_rs::wire::{form_io_packet, parse_io_packet};
use std::fmt::Write as _;
use yaagcb1_rs::*;

const VAL_ROM: &[u8] = include_bytes!("../../yaagcb1-rs/fixtures/Validation-Block1.bin");

/// Stock ChannelInput mask model, per-client single-register view.
struct SocketIn {
    masks: [u16; 0o400],
}

impl SocketIn {
    fn new() -> Self {
        SocketIn {
            masks: [0; 0o400],
        }
    }
    fn apply(&mut self, cpu: &mut Block1, pkt: [u8; 4]) {
        let (ch, val, ubit) = parse_io_packet(pkt).expect("stock-formed packet");
        if ubit {
            self.masks[ch as usize & 0o377] = val & 0o77777;
        } else {
            let m = self.masks[ch as usize & 0o377];
            cpu.memory[ch as usize] =
                ((val & m) | (cpu.memory[ch as usize] & !m)) & 0o77777;
        }
    }
}

/// ENTER press/release wire frames (the exact bytes the stock
/// `OutputKeycode` puts on the socket, split into the two send calls).
fn entr_press_frames() -> Vec<[u8; 4]> {
    vec![
        form_io_packet(0o404, 0o77).unwrap(),
        form_io_packet(0o4, 0o40 | Key::Entr.keycode()).unwrap(),
    ]
}
fn entr_release_frames() -> Vec<[u8; 4]> {
    vec![
        form_io_packet(0o404, 0o77).unwrap(),
        form_io_packet(0o4, 0).unwrap(),
    ]
}

#[test]
fn validation_s32000_via_wire_bytes() {
    let mut cpu = Block1::new();
    cpu.load_yul(VAL_ROM);
    let mut out = String::new();
    cpu.memory[REG_Z] = 0o2030;
    let mut sock = SocketIn::new();
    for step in 1..=32000u32 {
        // Same step-aligned virtual ENTER schedule as b1_probe --keys,
        // but delivered as real dskyb1-rs wire packets through the
        // stock mask-mix channel-input model.
        if cpu.memory[REG_Z] == 0o6050 {
            for f in entr_release_frames() {
                sock.apply(&mut cpu, f);
            }
        } else if cpu.memory[REG_Z] == 0o6046 {
            for f in entr_press_frames() {
                sock.apply(&mut cpu, f);
            }
        }
        cpu.execute_one_instruction(&mut out);
        let mut ck: u32 = 0;
        for w in &cpu.memory[..0o2000] {
            ck = (ck + (*w as u32 & 0o77777)) & 0o777777;
        }
        let mut ek: u32 = 0;
        for w in &cpu.memory[0o2000..MEMORY_SIZE] {
            ek = (ek + *w as u32) & 0o777777;
        }
        let m = |i: usize| cpu.memory[i];
        let _ = write!(
            out,
            "S {step:05o} Z={:06o} A={:06o} Q={:06o} LP={:06o} X={:06o} BK={:06o} \
             IH={} IP={} T3o={} T4o={} UL={} DL={} \
             IN0={:06o} IN2={:06o} B={:06o} ZR={:06o} BR={:06o} \
             MCT={} TM={:05o},{:05o},{:05o},{:05o} OC={:06o} \
             CK={:06o} EK={:06o}\n",
            m(REG_Z), m(REG_A), m(REG_Q), m(REG_LP), cpu.index, m(REG_BANK),
            m(REG_INHINT), cpu.interrupted, cpu.overflowed_time3,
            cpu.overflowed_time4, cpu.uplink_ready, cpu.downlink_ready,
            m(REG_IN0), m(REG_IN2), cpu.b, m(REG_ZRUPT), m(REG_BRUPT),
            cpu.count_mct, m(REG_TIME1), m(REG_TIME2), m(REG_TIME3),
            m(REG_TIME4), m(REG_OVCTR), ck, ek,
        );
    }
    let theirs = std::fs::read_to_string(format!(
        "{}/../yaagcb1-rs/tests/golden/validation_s32000.out",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    if out != theirs {
        let a: Vec<&str> = out.lines().collect();
        let b: Vec<&str> = theirs.lines().collect();
        let idx = a
            .iter()
            .zip(b.iter())
            .position(|(x, y)| x != y)
            .unwrap_or(a.len().min(b.len()));
        panic!(
            "wire-twin diverges at line {}: {} vs {}\n rust: {}\nstock: {}",
            idx + 1,
            a.len(),
            b.len(),
            a.get(idx).unwrap_or(&"<eof>"),
            b.get(idx).unwrap_or(&"<eof>")
        );
    }
}

//! RSET hard-line contract: a keystroke word 0o22 driven onto ch15 (the
//! bus-side `WriteIO` stock performs for every uplink write,
//! agc_engine.c:587-591 as reached from SocketAPI.c:242) must clear the
//! RESTART-lamp flip-flop, so the next ChannelOutput(0163) from the
//! stock-ported UpdateDSKY (agc_engine.c:1703-1705) drops bit 0o200.
//!
//! Whether the lamp RELIGHTS afterwards is program behavior, not flip-flop
//! behavior: on Luminary131 the RSET keystroke itself runs the restart
//! routine (COMPACTY/KEY REL re-lights and GOJAM re-arms the lamp), and in
//! this bare socket-free harness the un-serviced restart storm re-lights it
//! within ~440 steps — matching stock, whose bare-harness L131 run
//! (c055_key_harness.c + LUMINARY131.ROM) restart-storms with the same
//! EB=01000 FB=60000 signature. So this test pins only the clear event.
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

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
fn rset_hardline_clears_restart_lamp() {
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.power_on_boot_downrupt();
    cpu.reset();

    // Boot until the RESTART lamp is lit (restart monitor tripped).
    let mut lit = false;
    for _ in 0..120_000 {
        cpu.step();
        for (ch, v) in cpu.take_output_events() {
            if ch == 0o163 && v & 0o200 != 0 {
                lit = true;
            }
        }
        if lit {
            break;
        }
    }
    assert!(lit, "RESTART lamp never lit during L131 boot");

    // RSET: stock uplink path writes the keycode word to the input latch.
    cpu.inject_input_channel(0o15, 0o22);
    let mut cleared = false;
    for _ in 0..20_000 {
        cpu.step();
        for (ch, v) in cpu.take_output_events() {
            if ch == 0o163 && v & 0o200 == 0 {
                cleared = true;
            }
        }
        if cleared {
            break;
        }
    }
    assert!(
        cleared,
        "no ch163 event cleared the RESTART lamp after the 0o22 hard line"
    );
}

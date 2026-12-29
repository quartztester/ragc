// Issue #61 lamp-fidelity contract: the core's stock-ported UpdateDSKY
// (mem/timer.rs, agc_engine.c:1689-1748) must be the single owner of the
// channel-163 lamp register, and its recompositions must leave the engine
// as on-change ChannelOutput(0163) events — the exact stream the CLI CPU
// loop forwards to DSKY clients (main.rs drain) and the web panel decodes
// (webdsky.rs). Socket-free by design (issue #16: fixed-port tests were
// the flakiness source); key-driven flash composition itself is pinned
// byte-exact by the sw120 campaign goldens.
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
fn ch163_lamp_events_are_on_change_and_start_with_restart_light() {
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.power_on_boot_downrupt();
    cpu.socket_channel_output(true);
    cpu.reset();

    // Stock lights RESTART on the first engine call (agc_engine.c:
    // 1901-1903) and emits ChannelOutput(0163) because LastChannel163
    // starts at -1 (:1691). The first ch163 event must therefore be the
    // RESTART lamp word, never a repeat of a value already emitted.
    let mut evs: Vec<(u16, u16)> = Vec::new();
    for _ in 0..120_000 {
        cpu.step();
        evs.extend(cpu.take_output_events().into_iter().filter(|(c, _)| *c == 0o163));
        if !evs.is_empty() {
            break;
        }
    }
    assert!(!evs.is_empty(), "no ch163 lamp event at boot (RESTART expected)");
    assert_eq!(evs[0].1 & 0o200, 0o200, "first lamp event must carry RESTART (:2296)");

    // On-change discipline: run several 1.28 s flash periods and require
    // the emitted stream never repeats a value back-to-back (stock emits
    // only `DskyChannel163 != LastChannel163`, :1746-1747) and every word
    // stays inside the 15-bit register.
    let mut last: Option<u16> = Some(evs[0].1);
    for _ in 0..600_000 {
        cpu.step();
        for (ch, v) in cpu.take_output_events() {
            if ch != 0o163 {
                continue;
            }
            assert_ne!(
                last,
                Some(v),
                "ch163 event repeated value {:06o} (stock is on-change)",
                v
            );
            assert_eq!(v & !0o77777, 0, "ch163 word {:06o} exceeds 15 bits", v);
            last = Some(v);
            evs.push((ch, v));
        }
    }
    // A quiet DEDA idle with no caution reset keeps RESTART lit; the
    // register must be a legal lamp word at every sample point.
    let reg = cpu.fetch_timers().dsky_163();
    assert_eq!(reg & 0o200, 0o200, "RESTART lamp stays lit without CAUTION RESET");
}

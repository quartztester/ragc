// Issue #7 regression: the interval-timer (TIME1..TIME5) registers must
// advance while a real ROM runs, so UPTIME-style displays (e.g. LUMINARY
// VERB 37 reading TIME1/TIME2 via the fixed erasable addresses 0o25/0o24,
// which ragc routes to the timer module in mem/mod.rs) have nonzero,
// increasing values to show. Both LUMINARY131 and RETREAD50 are pinned:
// the issue report claimed only RETREAD50 showed uptime in ragc, but the
// differential runs against yaAGC showed identical TIME-register advance
// for both ROMs; this test guards that property.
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

fn uptime_advances(rope: &'static [[u16; 1024]; 36], label: &str) {
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mm = AgcMemoryMap::new(rope, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();

    let mut sample = |steps: u64| -> (u16, u16) {
        for _ in 0..steps {
            cpu.step();
        }
        (cpu.read(0o25), cpu.read_io(0o4)) // TIME1, LOSCALAR
    };

    let (t1_mid, _) = sample(20_000);
    let (t1_end, scaler_end) = sample(20_000);

    assert!(
        t1_mid > 0 && t1_end > t1_mid,
        "{label}: TIME1 must be nonzero and increasing (got {t1_mid} -> {t1_end}, scaler {scaler_end})"
    );
    // TIME1 is pinned to one increment per 32 scaler ticks by
    // mem::timer::timer_phases_and_rates_match_yaagc (yaAGC
    // agc_engine.c:2156); check that ratio holds end-to-end here.
    assert_eq!(
        t1_end as u32,
        (scaler_end as u32 - 16) / 32 + 1,
        "{label}: TIME1 lost sync with the scaler ({t1_end} ticks, scaler {scaler_end})"
    );
}

#[test]
fn luminary131_time1_uptime_advances() {
    uptime_advances(ragc_ropes::LUMINARY131_ROPE, "LUMINARY131");
}

#[test]
fn retread50_time1_uptime_advances() {
    uptime_advances(ragc_ropes::RETREAD50_ROPE, "RETREAD50");
}

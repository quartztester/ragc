//! Trace runner mirroring the oracle driver's main loop:
//! load CPM EPROMs, load AGC memory, one genAGCStates(), then
//! per cycle: scripted front-panel events, clkAGC, genAGCStates, dump.

use crate::dump::dump;
use crate::eprom::{load_agc_memory, load_cpm_eproms};
use crate::machine::Machine;
use crate::subsystems::{gen_agc_states, keypress};

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Purst0,
    Run1,
    Key,
    Step1,
}

#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub cyc: i64,
    pub kind: Kind,
    pub code: u32,
}

pub struct Images<'a> {
    pub cpm: [&'a [u8]; 7],
    pub agc_h: &'a [u8],
    pub agc_l: &'a [u8],
}

pub fn run_trace(images: &Images, cycles: i64, events: &[Event]) -> String {
    let mut m = Machine::new();
    load_cpm_eproms(&mut m, images.cpm).expect("CPM EPROM load");
    load_agc_memory(&mut m, images.agc_h, images.agc_l).expect("AGC load");
    let mut out = String::with_capacity((cycles + 1) as usize * 832);
    // stock main(): genAGCStates() once before the loop
    gen_agc_states(&mut m);
    dump(&m, 0, &mut out);
    for cyc in 1..=cycles {
        for e in events {
            if e.cyc != cyc {
                continue;
            }
            match e.kind {
                Kind::Purst0 => m.mon.purst = 0,
                Kind::Run1 => m.mon.run = 1,
                Kind::Key => keypress(&mut m, e.code),
                Kind::Step1 => m.mon.step = 1,
            }
        }
        m.clk_agc();
        gen_agc_states(&mut m);
        dump(&m, cyc, &mut out);
    }
    out
}

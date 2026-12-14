//! THE MAIN PROPULSION VALVES AND THE VENT DOORS — port of valvemodel.c.
//! Each valve or door moves as the GPCs' discrete OUTPUTS drive it and
//! reports its position on the discrete INPUTS.  Commands are levels; a
//! spring-open valve opens with no close command; ground-held valves stay
//! closed until the LPS gives GO FOR AUTO SEQUENCE (`lps`).
//!
//! Stock keeps pos/lastT in file globals plus a function-pointer output
//! source; the thread-local mirrors them and takes a Rust closure.

use std::cell::RefCell;

use crate::lps;

#[derive(Clone, Copy)]
pub struct Out {
    mdm: u8, // b'F' / b'A', 0 = end of list
    units: u32,
    card: u32,
    ch: u32,
    mask: u16,
}

#[derive(Clone, Copy)]
pub struct In {
    mdm: u8,
    units: u32,
    word: i32,
    mask: u16,
}

const NO: Out = Out { mdm: 0, units: 0, card: 0, ch: 0, mask: 0 };
const NI: In = In { mdm: 0, units: 0, word: 0, mask: 0 };

const fn o(mdm: u8, units: u32, card: u32, ch: u32, mask: u16) -> Out {
    Out { mdm, units, card, ch, mask }
}
const fn i(mdm: u8, units: u32, word: i32, mask: u16) -> In {
    In { mdm, units, word, mask }
}
const fn u(a: u32) -> u32 {
    1 << a
}

const U12: u32 = u(1) | u(2);
const U123: u32 = u(1) | u(2) | u(3);
const U1234: u32 = u(1) | u(2) | u(3) | u(4);
const U124: u32 = u(1) | u(2) | u(4);
const U23: u32 = u(2) | u(3);
const U234: u32 = u(2) | u(3) | u(4);
const U24: u32 = u(2) | u(4);
const U34: u32 = u(3) | u(4);
const U13: u32 = u(1) | u(3);

#[derive(Clone, Copy)]
struct Valve {
    name: &'static str,
    open: [Out; 6],
    close: [Out; 6],
    spring_open: bool,
    ground_held: bool,
    stroke: f64,
    pad_pos: f64,
    open_ind: [In; 4],
    closed_ind: [In; 4],
}

// clang-format off
const V: [Valve; 32] = [
    Valve { name: "L RCS TK ISOL 1/2",
        open: [o(b'A', u(1), 7, 2, 0x1400), o(b'A', u(3), 7, 2, 0x0400), NO, NO, NO, NO],
        close: [o(b'A', u(1), 7, 2, 0x2800), o(b'A', u(3), 7, 2, 0x0800), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 1.0,
        open_ind: [i(b'A', u(1), 25, 0x0A00), NI, NI, NI],
        closed_ind: [i(b'A', u(1), 25, 0x0500), NI, NI, NI] },
    Valve { name: "R RCS TK ISOL 1/2",
        open: [o(b'A', u(3), 15, 2, 0x1400), o(b'A', u(1), 15, 2, 0x0400), NO, NO, NO, NO],
        close: [o(b'A', u(3), 15, 2, 0x2800), o(b'A', u(1), 15, 2, 0x0800), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 1.0,
        open_ind: [i(b'A', u(3), 20, 0x0A00), NI, NI, NI],
        closed_ind: [i(b'A', u(3), 20, 0x0500), NI, NI, NI] },
    Valve { name: "L RCS TK ISOL 3/4/5",
        open: [o(b'A', U24, 7, 2, 0x1400), NO, NO, NO, NO, NO],
        close: [o(b'A', U24, 7, 2, 0x2800), NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 1.0,
        open_ind: [i(b'A', U24, 25, 0x0A00), NI, NI, NI],
        closed_ind: [i(b'A', U24, 25, 0x0500), NI, NI, NI] },
    Valve { name: "R RCS TK ISOL 3/4/5",
        open: [o(b'A', U24, 15, 2, 0x1400), NO, NO, NO, NO, NO],
        close: [o(b'A', U24, 15, 2, 0x2800), NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 1.0,
        open_ind: [i(b'A', U24, 20, 0x0A00), NI, NI, NI],
        closed_ind: [i(b'A', U24, 20, 0x0500), NI, NI, NI] },
    Valve { name: "L RCS XFEED 1/2",
        open: [o(b'A', U34, 7, 2, 0x4000), o(b'A', u(3), 15, 2, 0x0020), NO, NO, NO, NO],
        close: [o(b'A', U34, 7, 2, 0x8000), o(b'A', u(3), 15, 2, 0x0040), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(3), 20, 0x00A0), i(b'A', u(3), 19, 0x0080), NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "R RCS XFEED 1/2",
        open: [o(b'A', U34, 15, 2, 0x4000), o(b'A', u(4), 15, 2, 0x0020), NO, NO, NO, NO],
        close: [o(b'A', U34, 15, 2, 0x8000), o(b'A', u(4), 15, 2, 0x0040), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(4), 25, 0x00A0), i(b'A', u(4), 19, 0x0080), NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "L RCS XFEED 3/4/5",
        open: [o(b'A', U34, 7, 2, 0x0040), o(b'A', u(4), 7, 2, 0x0020), NO, NO, NO, NO],
        close: [o(b'A', u(3), 7, 2, 0x0020), o(b'A', u(4), 7, 2, 0x0018), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(3), 20, 0x000A), i(b'A', u(3), 19, 0x0040), NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "R RCS XFEED 3/4/5",
        open: [o(b'A', u(3), 15, 2, 0x0014), o(b'A', u(4), 15, 2, 0x0010), NO, NO, NO, NO],
        close: [o(b'A', u(3), 15, 2, 0x0003), o(b'A', u(4), 15, 2, 0x0008), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(4), 25, 0x000A), i(b'A', u(4), 19, 0x0040), NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "L OMS XFEED A",
        open: [o(b'A', U12, 7, 1, 0x0010), o(b'A', u(1), 7, 1, 0x0100), NO, NO, NO, NO],
        close: [o(b'A', U12, 7, 1, 0x0008), o(b'A', u(1), 7, 1, 0x0080), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(1), 24, 0x0280), NI, NI, NI],
        closed_ind: [i(b'A', u(1), 24, 0x0140), NI, NI, NI] },
    Valve { name: "R OMS XFEED A",
        open: [o(b'A', U12, 7, 1, 0x0004), o(b'A', u(1), 7, 1, 0x0040), NO, NO, NO, NO],
        close: [o(b'A', U12, 7, 1, 0x0002), o(b'A', u(1), 7, 1, 0x0020), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(1), 19, 0x00A0), NI, NI, NI],
        closed_ind: [i(b'A', u(1), 19, 0x0050), NI, NI, NI] },
    Valve { name: "L OMS XFEED B",
        open: [o(b'A', U12, 15, 1, 0x0010), o(b'A', u(2), 15, 1, 0x0100), NO, NO, NO, NO],
        close: [o(b'A', U12, 15, 1, 0x0008), o(b'A', u(2), 15, 1, 0x0080), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(2), 24, 0x0280), NI, NI, NI],
        closed_ind: [i(b'A', u(2), 24, 0x0140), NI, NI, NI] },
    Valve { name: "R OMS XFEED B",
        open: [o(b'A', U12, 15, 1, 0x0004), o(b'A', u(2), 15, 1, 0x0040), NO, NO, NO, NO],
        close: [o(b'A', U12, 15, 1, 0x0002), o(b'A', u(2), 15, 1, 0x0020), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(2), 19, 0x00A0), NI, NI, NI],
        closed_ind: [i(b'A', u(2), 19, 0x0050), NI, NI, NI] },
    Valve { name: "LO2 POGO RECIRC PV20",
        open: [NO, NO, NO, NO, NO, NO],
        close: [o(b'A', U1234, 12, 0, 0x8000), NO, NO, NO, NO, NO],
        spring_open: true, ground_held: true, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(3), 22, 0x0200), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "LO2 POGO RECIRC PV21",
        open: [NO, NO, NO, NO, NO, NO],
        close: [o(b'A', U1234, 12, 0, 0x8000), NO, NO, NO, NO, NO],
        spring_open: true, ground_held: true, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(4), 22, 0x0200), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "E1 LH2 PREVALVE PV4",
        open: [o(b'A', U123, 7, 0, 0x0040), NO, NO, NO, NO, NO],
        close: [o(b'A', U123, 7, 0, 0x0020), NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', U13, 18, 0x0010), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "E2 LH2 PREVALVE PV5",
        open: [o(b'A', U124, 15, 0, 0x0040), NO, NO, NO, NO, NO],
        close: [o(b'A', U124, 15, 0, 0x0020), NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', U24, 18, 0x0010), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "E3 LH2 PREVALVE PV6",
        open: [o(b'A', U124, 12, 0, 0x0040), NO, NO, NO, NO, NO],
        close: [o(b'A', U124, 12, 0, 0x0020), NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', U34, 22, 0x0100), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "LO2 OVERBOARD BLEED PV19",
        open: [NO, NO, NO, NO, NO, NO],
        close: [o(b'A', U234, 12, 0, 0x4000), NO, NO, NO, NO, NO],
        spring_open: true, ground_held: false, stroke: 0.5, pad_pos: 1.0,
        open_ind: [NI, NI, NI, NI],
        closed_ind: [i(b'A', U23, 23, 0x0008), NI, NI, NI] },
    Valve { name: "E1 LO2 PREVALVE",
        open: [o(b'A', U123, 7, 0, 0x0100), o(b'A', u(4), 7, 1, 0x0080), NO, NO, NO, NO],
        close: [o(b'A', U123, 7, 0, 0x0080), o(b'A', u(4), 7, 1, 0x0040), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 1.0,
        open_ind: [i(b'A', u(1), 23, 0x0040), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "E2 LO2 PREVALVE",
        open: [o(b'A', U123, 15, 0, 0x0100), o(b'A', u(4), 7, 1, 0x0010), NO, NO, NO, NO],
        close: [o(b'A', U123, 15, 0, 0x0080), o(b'A', u(4), 7, 1, 0x0008), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 1.0,
        open_ind: [i(b'A', u(2), 23, 0x0040), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "E3 LO2 PREVALVE",
        open: [o(b'A', U124, 12, 0, 0x0100), o(b'A', u(3), 7, 1, 0x0080), NO, NO, NO, NO],
        close: [o(b'A', U124, 12, 0, 0x0080), o(b'A', u(3), 7, 1, 0x0040), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 1.0,
        open_ind: [i(b'A', u(4), 23, 0x0040), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "LO2 17-IN FEEDLINE DISCONNECT",
        open: [o(b'A', U234, 15, 0, 0x0004), NO, NO, NO, NO, NO],
        close: [o(b'A', U234, 15, 0, 0x0008), NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 1.0,
        open_ind: [NI, NI, NI, NI],
        closed_ind: [i(b'A', U23, 23, 0x0020), NI, NI, NI] },
    Valve { name: "LH2 17-IN FEEDLINE DISCONNECT",
        open: [o(b'A', U234, 7, 0, 0x0004), NO, NO, NO, NO, NO],
        close: [o(b'A', U234, 7, 0, 0x0008), NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 1.0,
        open_ind: [i(b'A', U24, 18, 0x0004), NI, NI, NI],
        closed_ind: [i(b'A', U24, 18, 0x0008), NI, NI, NI] },
    // The ET umbilical disconnect latches, LO2 and LH2 together: "open"
    // is UNLOCKED.  FA1/FA2 report LOCKED, FA3/FA4 UNLOCKED.
    Valve { name: "ET UMBILICAL LATCHES",
        open: [o(b'A', U234, 12, 1, 0x0600), NO, NO, NO, NO, NO],
        close: [NO, NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 0.5, pad_pos: 0.0,
        open_ind: [i(b'A', U34, 24, 0x000C), NI, NI, NI],
        closed_ind: [i(b'A', U12, 24, 0x000C), NI, NI, NI] },
    // THE VENT DOORS, by sequencer group (GSQASC/GSOVEN).  Feedback ON =
    // OPEN.  On the pad they stand at PURGE: not open.
    Valve { name: "VENT DOORS GRP 1 (FWD 1&2)",
        open: [o(b'F', U1234, 2, 0, 0x4000), o(b'F', U1234, 10, 0, 0x4000), NO, NO, NO, NO],
        close: [o(b'F', U1234, 10, 0, 0x8000), o(b'F', U12, 2, 0, 0x8000), o(b'F', U34, 2, 2, 0x0100), NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 5.0, pad_pos: 0.3,
        open_ind: [i(b'F', U1234, 2, 0x0100), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "VENT DOORS GRP 2 (PB 3,4,7)",
        open: [o(b'F', u(1), 2, 2, 0x0040), o(b'F', u(1), 10, 2, 0x0040), o(b'F', u(2), 2, 2, 0x0100),
               o(b'F', u(2), 10, 2, 0x0100), o(b'F', U34, 2, 0, 0x8000), o(b'F', U34, 10, 0, 0x2000)],
        close: [o(b'F', U234, 2, 2, 0x0200), o(b'F', U234, 10, 2, 0x0200), o(b'F', u(1), 2, 2, 0x0080),
                o(b'F', u(1), 10, 2, 0x0080), NO, NO],
        spring_open: false, ground_held: false, stroke: 5.0, pad_pos: 0.3,
        open_ind: [i(b'F', U234, 2, 0x0400), i(b'F', u(1), 2, 0x0004), NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "VENT DOORS GRP 3 (PB 5)",
        open: [o(b'F', U1234, 2, 2, 0x0001), o(b'F', U1234, 10, 2, 0x0001), NO, NO, NO, NO],
        close: [o(b'F', U13, 2, 2, 0x0002), o(b'F', U1234, 10, 2, 0x0002), o(b'F', U24, 2, 1, 0x0200), NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 5.0, pad_pos: 0.3,
        open_ind: [i(b'F', U1234, 2, 0x0001), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "VENT DOORS GRP 5 (PB 6)",
        open: [o(b'F', U1234, 2, 2, 0x0010), o(b'F', U1234, 10, 2, 0x0010), NO, NO, NO, NO],
        close: [o(b'F', U1234, 2, 2, 0x0020), o(b'F', U1234, 10, 2, 0x0020), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 5.0, pad_pos: 0.3,
        open_ind: [i(b'F', U1234, 2, 0x0020), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "VENT DOORS GRP 6 (AFT 8&9)",
        open: [o(b'A', U1234, 7, 0, 0x0400), o(b'A', U1234, 15, 0, 0x0800), NO, NO, NO, NO],
        close: [o(b'A', U1234, 7, 0, 0x0800), o(b'A', U1234, 15, 0, 0x1000), NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 5.0, pad_pos: 0.3,
        open_ind: [i(b'A', U1234, 23, 0x0002), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    // THE MPS TVC ISOLATION VALVES 1-3 (GSHHYD, the SSME drag-chute
    // reposition).  Last in the table by stock design, so a capture saved
    // before they existed still loads.
    Valve { name: "MPS TVC ISOL VALVE 1",
        open: [o(b'A', u(1), 7, 2, 0x0004), NO, NO, NO, NO, NO],
        close: [o(b'A', u(1), 7, 2, 0x0008), NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(1), 22, 0x0001), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "MPS TVC ISOL VALVE 2",
        open: [o(b'A', u(2), 12, 0, 0x0001), NO, NO, NO, NO, NO],
        close: [o(b'A', u(2), 12, 0, 0x0002), NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(2), 25, 0x0080), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
    Valve { name: "MPS TVC ISOL VALVE 3",
        open: [o(b'A', u(3), 15, 1, 0x0001), NO, NO, NO, NO, NO],
        close: [o(b'A', u(3), 15, 1, 0x0002), NO, NO, NO, NO, NO],
        spring_open: false, ground_held: false, stroke: 1.0, pad_pos: 0.0,
        open_ind: [i(b'A', u(3), 24, 0x4000), NI, NI, NI],
        closed_ind: [NI, NI, NI, NI] },
];
// clang-format on

pub const NV: usize = V.len();

type OutSrc = Box<dyn Fn(u8, i32, u32, u32) -> u16>;

#[derive(Default)]
struct ValveState {
    pos: [f64; NV],
    last_t: f64,
    started: bool,
    out_word: Option<OutSrc>,
}

thread_local! {
    static ST: RefCell<ValveState> = RefCell::new(ValveState { last_t: -1.0, ..ValveState::default() });
}

/// Restore the fresh-process state (for tests).
pub fn reset() {
    ST.with(|s| *s.borrow_mut() = ValveState { last_t: -1.0, ..ValveState::default() });
}

fn start(st: &mut ValveState) {
    if st.started {
        return;
    }
    st.started = true;
    for i in 0..NV {
        st.pos[i] = V[i].pad_pos;
    }
}

pub fn valve_set_output_source<F: Fn(u8, i32, u32, u32) -> u16 + 'static>(f: F) {
    ST.with(|s| s.borrow_mut().out_word = Some(Box::new(f)));
}

fn any_set(st: &ValveState, o: &[Out; 6]) -> bool {
    let Some(src) = st.out_word.as_ref() else {
        return false;
    };
    for slot in o.iter() {
        if slot.mdm == 0 {
            break;
        }
        for unit in 1..=4 {
            if (slot.units & u(unit)) != 0 && src(slot.mdm, unit as i32, slot.card, slot.ch) & slot.mask != 0 {
                return true;
            }
        }
    }
    false
}

/// Move every valve and door to vehicle time t under the commands now set.
pub fn valve_update(t: f64) {
    ST.with(|cell| {
        let st = &mut *cell.borrow_mut();
        start(st);
        if st.last_t < 0.0 {
            st.last_t = t;
            return;
        }
        let dt = t - st.last_t;
        if dt <= 0.0 {
            return;
        }
        st.last_t = t;
        let auto = lps::lps_auto_sequence_given();
        for i in 0..NV {
            let v = &V[i];
            let op = any_set(st, &v.open);
            let cl = any_set(st, &v.close);
            let mut drive: f64 = 0.0;
            if cl && !op {
                drive = -1.0;
            } else if op && !cl {
                drive = 1.0;
            } else if !op && !cl && v.spring_open {
                drive = 1.0;
            }
            if v.ground_held && !auto {
                drive = -1.0;
            }
            st.pos[i] += drive * dt / v.stroke;
            if st.pos[i] > 1.0 {
                st.pos[i] = 1.0;
            }
            if st.pos[i] < 0.0 {
                st.pos[i] = 0.0;
            }
        }
    });
}

fn put(ins: &[In; 4], mdm: u8, unit: i32, w: &mut [u16], on: bool) {
    if !on {
        return;
    }
    for slot in ins.iter() {
        if slot.mdm == 0 {
            break;
        }
        if slot.mdm == mdm && (slot.units & u(unit as u32)) != 0 && (slot.word as usize) < w.len() {
            w[slot.word as usize] |= slot.mask;
        }
    }
}

/// OR the position indications into an input read's words: b'A' the FA
/// HFE read (54 words), b'F' the FF discretes (13 words, DSCRT1-13).
pub fn valve_inputs(mdm: u8, unit: i32, w: &mut [u16]) {
    ST.with(|cell| {
        let st = &mut *cell.borrow_mut();
        start(st);
        for i in 0..NV {
            put(&V[i].open_ind, mdm, unit, w, st.pos[i] >= 1.0);
            put(&V[i].closed_ind, mdm, unit, w, st.pos[i] <= 0.0);
        }
    });
}

pub fn valve_save(b: &mut [f64]) -> usize {
    ST.with(|cell| {
        let st = &mut *cell.borrow_mut();
        start(st);
        let mut n = 0;
        for i in 0..NV {
            if n < b.len() {
                b[n] = st.pos[i];
            }
            n += 1;
        }
        n
    })
}

pub fn valve_load(b: &[f64], n: usize) {
    if n < 1 || n > NV {
        return;
    }
    ST.with(|cell| {
        let st = &mut *cell.borrow_mut();
        st.started = true;
        for i in 0..NV {
            // a capture from a shorter table: the rest at their pad state
            st.pos[i] = if i < n { b[i] } else { V[i].pad_pos };
        }
        st.last_t = -1.0;
    });
}

/// A valve's position, 0 closed .. 1 open, by its table name; -1 unknown.
pub fn valve_open_fraction(name: &str) -> f64 {
    for i in 0..NV {
        if V[i].name == name {
            return ST.with(|s| s.borrow().pos[i]);
        }
    }
    -1.0
}

pub fn valve_names() -> [&'static str; NV] {
    let mut out = [""; NV];
    let mut i = 0;
    while i < NV {
        out[i] = V[i].name;
        i += 1;
    }
    out
}

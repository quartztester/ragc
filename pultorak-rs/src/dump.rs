//! Trace dump: byte-exact port of the oracle driver's dump() lines
//! (probe.cpp), including SEQ::getControlPulses() via the stock
//! cpTypeString table (SEQ.cpp).

use crate::machine::{Machine, MAXPULSES, REG_NAMES};

pub const CP_TYPE_STRINGS: [&str; 102] = [
    "NO_PULSE", "CI", "CLG", "CLCTR", "CTR", "GP", "KRPT", "NISQ", "RA", "RB", "RB14", "RC",
    "RG", "RLP", "RP2", "RQ", "RRPA", "RSB", "RSCT", "RU", "RZ", "R1", "R1C", "R2", "R22", "R24",
    "ST1", "ST2", "TMZ", "TOV", "TP", "TRSM", "TSGN", "TSGN2", "WA", "WALP", "WB", "WGx", "WLP",
    "WOVC", "WOVI", "WOVR", "WP", "WPx", "WP2", "WQ", "WS", "WX", "WY", "WYx", "WZ", "RSC", "WSC",
    "WG", "SDV1", "SMP1", "SRSM3", "RA0", "RA1", "RA2", "RA3", "RA4", "RA5", "RA6", "RA7", "RA10",
    "RA11", "RA12", "RA13", "RA14", "RBK", "WA0", "WA1", "WA2", "WA3", "WA10", "WA11", "WA12",
    "WA13", "WA14", "WBK", "WGn", "W20", "W21", "W22", "W23", "GENRST", "CLINH", "CLINH1", "CLSTA",
    "CLSTB", "CLISQ", "CLRP", "INH", "RPT", "SBWG", "SETSTB", "WE", "WPCTR", "WSQ", "WSTB",
    "R2000",
];

/// SEQ::getControlPulses(): each asserted pulse name followed by one space.
pub fn get_control_pulses(m: &Machine) -> String {
    let mut s = String::new();
    for i in 0..MAXPULSES {
        if m.cp[i] == 0 {
            break;
        }
        s.push_str(CP_TYPE_STRINGS[m.cp[i] as usize]);
        s.push(' ');
    }
    s
}

/// One five-block dump identical in bytes to the oracle probe's dump().
pub fn dump(m: &Machine, cyc: i64, out: &mut String) {
    use std::fmt::Write;
    let _ = write!(out, "C {}", cyc);
    for i in 0..REG_NAMES.len() {
        let _ = write!(out, " {}={:06o}", REG_NAMES[i], m.reg_dump_value(i));
    }
    out.push('\n');
    let _ = write!(
        out,
        "B {} R={:06o} W={:06o} A={:06o} MD={:06o} MP={:01o} SSN={} CP={}\n",
        cyc, m.read_bus, m.write_bus, m.alu_bus, m.mem_data_bus, m.mem_parity_bus,
        m.glbl_subseq,
        get_control_pulses(m)
    );
    let _ = write!(
        out,
        "M {} RUN={} PURST={} STEP={} INST={} FCLK={} SA={} SCL_ENAB={} kbd={:02o} \
rupt={}{}{}{}{} pcU={}{}{}{}{}{}{}{} pcD={}{}{}{}{}{}{}{}\n",
        cyc, m.mon.run, m.mon.purst, m.mon.step, m.mon.inst, m.mon.fclk, m.mon.sa,
        m.mon.scl_enab, m.kbd,
        m.rupt[0], m.rupt[1], m.rupt[2], m.rupt[3], m.rupt[4],
        m.pc_up[0], m.pc_up[1], m.pc_up[2], m.pc_up[3],
        m.pc_up[4], m.pc_up[5], m.pc_up[6], m.pc_up[7],
        m.pc_dn[0], m.pc_dn[1], m.pc_dn[2], m.pc_dn[3],
        m.pc_dn[4], m.pc_dn[5], m.pc_dn[6], m.pc_dn[7]
    );
    let _ = write!(
        out,
        "D {} MEM20={:06o} TIME1={:06o} TIME2={:06o} TIME3={:06o} TIME4={:06o} \
OV={:06o} UPLINK={:06o} ZRUPT={:06o} BRUPT={:06o} CADR={:06o}\n",
        cyc,
        m.read_memory(0o20), m.read_memory(0o36), m.read_memory(0o35),
        m.read_memory(0o37), m.read_memory(0o40), m.read_memory(0o34),
        m.read_memory(0o41), m.read_memory(0o24), m.read_memory(0o25),
        m.get_effective_address()
    );
    let d = &m.dsp;
    let chars: [u8; 20] = [
        d.md1, d.md2, d.vd1, d.vd2, d.nd1, d.nd2, d.r1s, d.r1d1, d.r1d2, d.r1d3, d.r1d4, d.r1d5,
        d.r2s, d.r2d1, d.r2d2, d.r3s, d.r3d4, d.r3d5, d.r3sp as u8, d.r3sm as u8,
    ];
    let _ = write!(out, "S {} DSP=", cyc);
    for c in chars {
        let _ = write!(out, "{:02x}", c);
    }
    let _ = write!(
        out,
        " flash={} sp={}{}{}{}{}{}\n",
        d.flash, d.r1sp, d.r1sm, d.r2sp, d.r2sm, d.r3sp, d.r3sm
    );
}

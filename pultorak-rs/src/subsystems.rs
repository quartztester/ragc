//! Control-pulse subsystems: verbatim port of the stock per-subsystem
//! execRP_*/execWP_* functions (CRG, ADR, ALU, PAR, MBF, MEM, CTR, INT,
//! INP, OUT, SEQ, SCL, TPG), the CLK dispatch tables, and the CPM
//! A/B/C control-pulse matrix.
use crate::machine::cp::*;
use crate::machine::*;
use crate::machine::tp::*;

// ---------------------------------------------------------------- CPM pulse list

/// CPM::clearControlPulses()
fn clear_control_pulses(m: &mut Machine) {
    for i in 0..MAXPULSES {
        m.cp[i] = NO_PULSE;
    }
}

/// CPM::assert(cpType)
fn assert_pulse(m: &mut Machine, pulse: u16) {
    for i in 0..MAXPULSES {
        if m.cp[i] == NO_PULSE {
            m.cp[i] = pulse;
            break;
        }
    }
}

/// SEQ::isAsserted()
pub fn is_asserted(m: &Machine, pulse: u16) -> bool {
    (0..MAXPULSES).any(|i| m.cp[i] == pulse)
}

// ---------------------------------------------------------------- ADR address tests

pub fn gtr_17(m: &Machine) -> bool {
    m.regs[R_S].read() > 0o17
}
pub fn gtr_27(m: &Machine) -> bool {
    m.regs[R_S].read() > 0o27
}
pub fn equ_16(m: &Machine) -> bool {
    m.regs[R_S].read() == 0o16
}
pub fn equ_17(m: &Machine) -> bool {
    m.regs[R_S].read() == 0o17
}
pub fn gtr_1777(m: &Machine) -> bool {
    m.regs[R_S].read() > 0o1777
}

// ---------------------------------------------------------------- BUS

pub fn test_overflow(bus: u32) -> u32 {
    // ovfState: 0=NO_OVF 1=POS_OVF 2=NEG_OVF
    if (bus & 0o100000) != 0 && (bus & 0o40000) == 0 {
        2 // NEG_OVF
    } else if (bus & 0o100000) == 0 && (bus & 0o40000) != 0 {
        1 // POS_OVF
    } else {
        0
    }
}

// ---------------------------------------------------------------- CTR

/// CTR.cpp getPriority(): cached priority encoder, 0..7, 7 = none.
pub fn get_priority(m: &mut Machine) -> u32 {
    if !m.new_priority {
        return m.priority_cache;
    }
    let mut priority = 7u32;
    for i in 0..8u32 {
        if m.regs[R_UPCELL].read_field(i + 1, i + 1)
            | m.regs[R_DNCELL].read_field(i + 1, i + 1)
            != 0
        {
            priority = i;
            break;
        }
    }
    m.priority_cache = priority;
    m.new_priority = false;
    priority
}

/// CTR::getSubseq()
pub fn get_subseq(m: &mut Machine) -> u32 {
    let pc = get_priority(m);
    let up = m.regs[R_UPCELL].read_field(pc + 1, pc + 1);
    let dn = m.regs[R_DNCELL].read_field(pc + 1, pc + 1);
    if up == 1 && dn == 0 {
        PINCSEL
    } else if up == 0 && dn == 1 {
        MINCSEL
    } else {
        NOPSEL
    }
}

// ---------------------------------------------------------------- INT

/// INT::getPriorityRupt()
pub fn get_priority_rupt(m: &Machine) -> u32 {
    for i in 0..5 {
        if m.rupt[i] != 0 {
            return (i + 1) as u32;
        }
    }
    0
}

/// INT::IRQ()
pub fn irq(m: &Machine) -> bool {
    let rupt = (0..5).any(|i| m.rupt[i] != 0);
    rupt && m.regs[R_RPCELL].read() == 0 && m.regs[R_INHINT1].read() == 0
        && m.regs[R_INHINT].read() == 0
}

// ---------------------------------------------------------------- SCL one-shots

fn one_shot(m: &mut Machine, freg: usize, scl_bit: u32, ctr_f10: bool) {
    // oneShotType: 0=WAIT_FOR_TRIGGER 1=OUTPUT_PULSE 2=WAIT_FOR_RESET
    let bit = m.regs[R_SCL].read_field(scl_bit, scl_bit);
    match m.regs[freg].read() {
        0 => {
            if bit == 1 {
                m.regs[freg].write(1);
            }
        }
        1 => {
            m.regs[freg].write(2);
            if ctr_f10 {
                m.pc_up[PC_TIME1] = 1;
                m.pc_up[PC_TIME3] = 1;
                m.pc_up[PC_TIME4] = 1;
            }
        }
        2 => {
            if bit == 0 {
                m.regs[freg].write(0);
            }
        }
        _ => {}
    }
}

pub fn doexec_wp_scl(m: &mut Machine) {
    if m.mon.scl_enab != 0 {
        let v = m.regs[R_SCL].read() + 1;
        m.regs[R_SCL].write(v);
    }
}
pub fn doexec_wp_f17(m: &mut Machine) {
    one_shot(m, R_F17, 17, false);
}
pub fn doexec_wp_f13(m: &mut Machine) {
    one_shot(m, R_F13, 13, false);
}
pub fn doexec_wp_f10(m: &mut Machine) {
    one_shot(m, R_F10, 10, true);
}

// ---------------------------------------------------------------- TPG

pub fn doexec_wp_tpg(m: &mut Machine) {
    let mut mystate = m.regs[R_SG].read();
    if m.mon.purst != 0 {
        mystate = STBY;
    } else {
        let f17x = m.regs[R_F17].read_field(1, 1);
        let f13x = m.regs[R_F13].read_field(1, 1);
        mystate = match mystate {
            STBY => {
                if m.mon.purst == 0 && (m.mon.fclk == 0 || f17x == 1) {
                    PWRON
                } else {
                    STBY
                }
            }
            PWRON => {
                if m.mon.fclk == 0 || f13x == 1 {
                    TP1
                } else {
                    PWRON
                }
            }
            TP1 => TP2,
            TP2 => TP3,
            TP3 => TP4,
            TP4 => TP5,
            TP5 => TP6,
            TP6 => TP7,
            TP7 => TP8,
            TP8 => TP9,
            TP9 => TP10,
            TP10 => TP11,
            TP11 => TP12,
            TP12 => {
                if m.regs[R_SNI].read() != 0
                    && m.regs[R_OUT1].read_field(8, 8) != 0
                    && m.mon.sa != 0
                {
                    STBY
                } else if m.mon.run != 0
                    || (m.regs[R_SNI].read() == 0 && m.mon.inst != 0)
                {
                    TP1
                } else {
                    SRLSE
                }
            }
            SRLSE => {
                if m.mon.step == 0 {
                    WAIT
                } else {
                    SRLSE
                }
            }
            WAIT => {
                if m.mon.step != 0 || m.mon.run != 0 {
                    TP1
                } else {
                    WAIT
                }
            }
            other => other,
        };
    }
    m.regs[R_SG].write(mystate);
}

// ---------------------------------------------------------------- read pulses

fn rp_ra(m: &mut Machine) {
    m.read_bus = m.regs[R_A].read();
}
fn rp_rq(m: &mut Machine) {
    m.read_bus = m.regs[R_Q].read();
}
fn rp_rz(m: &mut Machine) {
    m.read_bus = m.regs[R_Z].read();
}
fn rp_rlp(m: &mut Machine) {
    m.read_bus = m.regs[R_LP].read();
}
fn rp_ra0(m: &mut Machine) {
    rp_ra(m);
}
fn rp_ra1(m: &mut Machine) {
    rp_rq(m);
}
fn rp_ra2(m: &mut Machine) {
    rp_rz(m);
}
fn rp_ra3(m: &mut Machine) {
    rp_rlp(m);
}
fn rp_ra4(m: &mut Machine) {
    m.regs[R_IN0].write_field(5, 1, m.kbd);
    m.regs[R_IN0].write_field(6, 6, 0);
    m.regs[R_IN0].write_field(14, 14, m.mon.sa);
    m.regs[R_IN0].clk();
    m.read_bus = m.regs[R_IN0].read();
}
fn rp_ra5(m: &mut Machine) {
    m.read_bus = m.regs[R_IN1].read();
}
fn rp_ra6(m: &mut Machine) {
    m.read_bus = m.regs[R_IN2].read();
}
fn rp_ra7(m: &mut Machine) {
    m.read_bus = m.regs[R_IN3].read();
}
fn rp_ra11(m: &mut Machine) {
    m.read_bus = m.regs[R_OUT1].read();
}
fn rp_ra12(m: &mut Machine) {
    m.read_bus = m.regs[R_OUT2].read();
}
fn rp_ra13(m: &mut Machine) {
    m.read_bus = m.regs[R_OUT3].read();
}
fn rp_ra14(m: &mut Machine) {
    m.read_bus = m.regs[R_OUT4].read();
}
fn rp_rbk(m: &mut Machine) {
    m.read_bus = m.regs[R_BNK].read() << 10;
}
fn rp_rg(m: &mut Machine) {
    if gtr_17(m) {
        m.read_bus = m.regs[R_G].shift_data(0, m.regs[R_G].read(), &CONV_RG);
    }
}
fn rp_rrpa(m: &mut Machine) {
    m.read_bus = 0o2000 + (m.regs[R_RPCELL].read() << 2);
}
fn rp_rsct(m: &mut Machine) {
    let p = get_priority(m);
    m.read_bus = 0o34 + p;
}
fn rp_sbwg(m: &mut Machine) {
    // MEM::execRP_SBWG: read memory addressed by S
    let v = mem_read_current(m);
    m.mem_data_bus = v & 0o77777;
    m.mem_parity_bus = (v & 0o100000) >> 15;
}
fn rp_we(m: &mut Machine) {
    // execR_WE wrapper = MBF::execRP_WE() then PAR::execRP_WE()
    m.mem_data_bus = m.regs[R_G].shift_data(0, m.regs[R_G].read(), &CONV_WE);
    m.mem_parity_bus = m.regs[R_G15].read();
}

pub fn doexec_r(m: &mut Machine, pulse: u16) {
    match pulse {
        RA => rp_ra(m),
        RB => alu_rb(m),
        RC => alu_rc(m),
        RG => rp_rg(m),
        RLP => rp_rlp(m),
        RQ => rp_rq(m),
        RRPA => rp_rrpa(m),
        RSCT => rp_rsct(m),
        RU => alu_ru(m),
        RZ => rp_rz(m),
        RA0 => rp_ra0(m),
        RA1 => rp_ra1(m),
        RA2 => rp_ra2(m),
        RA3 => rp_ra3(m),
        RA4 => rp_ra4(m),
        RA5 => rp_ra5(m),
        RA6 => rp_ra6(m),
        RA7 => rp_ra7(m),
        RA11 => rp_ra11(m),
        RA12 => rp_ra12(m),
        RA13 => rp_ra13(m),
        RA14 => rp_ra14(m),
        RBK => rp_rbk(m),
        SBWG => rp_sbwg(m),
        WE => rp_we(m),
        _ => {}
    }
}

// ALU read pulses run in their own pass (ALU.cpp header comment).
fn alu_rb(m: &mut Machine) {
    m.read_bus = m.regs[R_B].read();
}
fn alu_rc(m: &mut Machine) {
    m.alu_bus |= m.regs[R_B].outmask() & !(m.regs[R_B].read());
    m.read_bus = m.alu_bus;
}
fn alu_ru(m: &mut Machine) {
    m.alu_bus |= m.read_u();
    m.read_bus = m.alu_bus;
}
pub fn doexec_r_alu(m: &mut Machine, pulse: u16) {
    match pulse {
        RB => alu_rb(m),
        RC => alu_rc(m),
        RU => alu_ru(m),
        _ => {}
    }
}

// ALU read-to-write OR pulses.
pub fn doexec_r_alu_or(m: &mut Machine, pulse: u16) {
    let r = m.read_bus;
    m.write_bus |= match pulse {
        RB14 => 0o020000 | r,
        R1 => 0o000001 | r,
        R1C => 0o177776 | r,
        R2 => 0o000002 | r,
        RSB => 0o100000 | r,
        R22 => 0o000022 | r,
        R24 => 0o000024 | r,
        R2000 => 0o002000 | r,
        _ => return,
    };
}

// ---------------------------------------------------------------- memory access via S

/// MEM::readMemory() (design-side, S-addressed)
fn mem_read_current(m: &Machine) -> u32 {
    let low = m.regs[R_S].read_field(10, 1);
    if m.bank_decoder() == 0 {
        m.emem[low as usize].read()
    } else {
        let high = m.bank_decoder() << 10;
        m.fmem[(high | low) as usize].read()
    }
}

/// MEM::writeMemory(data) (design-side, S-addressed, erasable only)
fn mem_write_current(m: &mut Machine, data: u32) {
    let low = m.regs[R_S].read_field(10, 1);
    if m.bank_decoder() == 0 {
        m.emem[low as usize].write(data);
        m.emem[low as usize].clk(); // asynchronous latch
    }
}

// ---------------------------------------------------------------- write pulses

fn wp_genrst(m: &mut Machine) {
    // execW_GENRST wrapper order: SEQ MBF CRG PAR ALU CTR INT OUT
    // SEQ::execWP_GENRST
    m.regs[R_SQ].write(0);
    m.regs[R_BR1].write(0);
    m.regs[R_BR2].write(0);
    m.regs[R_SNI].write(0);
    m.regs[R_LOOPCTR].write(0);
    m.regs[R_STA].write(0);
    m.regs[R_STB].write(0);
    // MBF::execWP_GENRST
    m.regs[R_G].write(0);
    // CRG::execWP_GENRST
    m.regs[R_Q].write(0);
    m.regs[R_Z].write(0);
    m.regs[R_LP].write(0);
    m.regs[R_A].write(0);
    // PAR::execWP_GENRST
    m.regs[R_PALM].write(0);
    // ALU::execWP_GENRST: empty
    // CTR::execWP_GENRST
    m.regs[R_UPCELL].write(0);
    m.regs[R_DNCELL].write(0);
    m.pc_up = [0; 8];
    m.pc_dn = [0; 8];
    // INT::execWP_GENRST
    m.regs[R_RPCELL].write(0);
    m.regs[R_INHINT].write(1);
    m.rupt = [0; 5];
    // OUT::execWP_GENRST
    dsp_clear_out0(m);
    m.regs[R_OUT1].write(0);
    m.regs[R_OUT2].write(0);
}

pub fn dsp_clear_out0(m: &mut Machine) {
    let d = &mut m.dsp;
    d.md1 = b' '; d.md2 = b' '; d.vd1 = b' '; d.vd2 = b' '; d.nd1 = b' '; d.nd2 = b' ';
    d.r1s = b' '; d.r1d1 = b' '; d.r1d2 = b' '; d.r1d3 = b' '; d.r1d4 = b' '; d.r1d5 = b' ';
    d.r2s = b' '; d.r2d1 = b' '; d.r2d2 = b' '; d.r2d3 = b' '; d.r2d4 = b' '; d.r2d5 = b' ';
    d.r3s = b' '; d.r3d1 = b' '; d.r3d2 = b' '; d.r3d3 = b' '; d.r3d4 = b' '; d.r3d5 = b' ';
    d.r1sp = 0; d.r1sm = 0; d.r2sp = 0; d.r2sm = 0; d.r3sp = 0; d.r3sm = 0;
}

fn wp_ci(m: &mut Machine) {
    m.regs[R_CI].write_field(1, 1, 1);
}
fn wp_clg(m: &mut Machine) {
    m.regs[R_G15].write(0);
}
fn wp_clctr(m: &mut Machine) {
    m.regs[R_LOOPCTR].write(0);
}
fn wp_ctr(m: &mut Machine) {
    let v = m.regs[R_LOOPCTR].read() + 1;
    m.regs[R_LOOPCTR].write(v);
}
fn wp_gp(m: &mut Machine) {
    let p = gen_15_parity(m.regs[R_P].read());
    m.regs[R_G15].write(p);
}
fn wp_krpt(m: &mut Machine) {
    let rp = m.regs[R_RPCELL].read();
    // Stock indexes rupt[RPCELL-1]; RPCELL==0 would be OOB UB in C++. KRPT is
    // only ever asserted inside RUPT sequences, where RPT latched RPCELL>=1.
    debug_assert!(rp >= 1, "KRPT with RPCELL==0 is stock UB");
    if rp >= 1 {
        m.rupt[rp as usize - 1] = 0;
    }
}
fn wp_nisq(m: &mut Machine) {
    m.regs[R_SNI].write_field(1, 1, 1);
}
fn wp_rp2(m: &mut Machine) {
    let v = m.regs[R_P2].read();
    m.regs[R_G15].write(v);
}
fn wp_rpt(m: &mut Machine) {
    let p = get_priority_rupt(m);
    m.regs[R_RPCELL].write(p);
}
fn wp_clrp(m: &mut Machine) {
    m.regs[R_RPCELL].write(0);
}
fn wp_wovi(m: &mut Machine) {
    if test_overflow(m.write_bus) != 0 {
        m.regs[R_INHINT1].write(1);
    }
}
fn wp_clinh1(m: &mut Machine) {
    m.regs[R_INHINT1].write(0);
}
fn wp_inh(m: &mut Machine) {
    m.regs[R_INHINT].write(1);
}
fn wp_clinh(m: &mut Machine) {
    m.regs[R_INHINT].write(0);
}
fn wp_clsta(m: &mut Machine) {
    m.regs[R_STA].write_field(2, 1, 0);
}
fn wp_clstb(m: &mut Machine) {
    m.regs[R_STB].write_field(2, 1, 0);
}
fn wp_setstb(m: &mut Machine) {
    m.regs[R_STB].write_field(2, 1, 1);
}
fn wp_st1(m: &mut Machine) {
    m.regs[R_STA].write_field(1, 1, 1);
}
fn wp_st2(m: &mut Machine) {
    m.regs[R_STA].write_field(2, 2, 1);
}
fn wp_trsm(m: &mut Machine) {
    if m.regs[R_S].read() == 0o25 {
        m.regs[R_STA].write_field(2, 2, 1);
    }
}
fn wp_wstb(m: &mut Machine) {
    let v = m.regs[R_STA].read();
    m.regs[R_STB].write(v);
}
fn wp_tsgn(m: &mut Machine) {
    let v = if m.write_bus & 0o100000 != 0 { 1 } else { 0 };
    m.regs[R_BR1].write(v);
}
fn wp_tsgn2(m: &mut Machine) {
    let v = if m.write_bus & 0o100000 != 0 { 1 } else { 0 };
    m.regs[R_BR2].write(v);
}
fn wp_tov(m: &mut Machine) {
    let b1 = if m.write_bus & 0o140000 == 0o100000 { 1 } else { 0 };
    m.regs[R_BR1].write(b1);
    let b2 = if m.write_bus & 0o140000 == 0o40000 { 1 } else { 0 };
    m.regs[R_BR2].write(b2);
}
fn wp_tmz(m: &mut Machine) {
    let v = if m.write_bus == 0o177777 { 1 } else { 0 };
    m.regs[R_BR2].write(v);
}
fn wp_wsq(m: &mut Machine) {
    m.regs[R_SQ].write(m.write_bus >> 12);
}
fn wp_wp(m: &mut Machine) {
    m.regs[R_P].write_shift(m.write_bus, &CONV_WP);
    if is_asserted(m, RG) {
        let g15 = m.regs[R_G15].read();
        m.regs[R_P].write_field(16, 16, g15);
    } else {
        m.regs[R_P].write_field(16, 16, 0);
    }
}
fn wp_wpx(m: &mut Machine) {
    // PAR.cpp: identical body to WP (stock NOTE documents the equivalence)
    wp_wp(m);
}
fn wp_wp2(m: &mut Machine) {
    let p = gen_15_parity(m.regs[R_P].read());
    m.regs[R_P2].write(p);
}
fn wp_wgx(m: &mut Machine) {
    // execW_WGx = MBF::execWP_WGx then PAR::execWP_WGx
    m.regs[R_G].write(m.write_bus);
    let p = gen_15_parity(m.regs[R_P].read());
    m.regs[R_G15].write(p);
}
fn wp_wgn(m: &mut Machine) {
    m.regs[R_G].write(m.write_bus);
}
fn wp_sbwg(m: &mut Machine) {
    // execW_SBWG = MBF::execWP_SBWG then PAR::execWP_SBWG
    m.regs[R_G].write_shift(m.mem_data_bus, &CONV_SBWG);
    let p = m.mem_parity_bus;
    m.regs[R_G15].write(p);
}
fn wp_w20(m: &mut Machine) {
    m.regs[R_G].write_shift(m.write_bus, &CONV_W20);
}
fn wp_w21(m: &mut Machine) {
    m.regs[R_G].write_shift(m.write_bus, &CONV_W21);
}
fn wp_w22(m: &mut Machine) {
    m.regs[R_G].write_shift(m.write_bus, &CONV_W22);
}
fn wp_w23(m: &mut Machine) {
    m.regs[R_G].write_shift(m.write_bus, &CONV_W23);
}
fn wp_we(m: &mut Machine) {
    // MEM::execWP_WE
    let data = (m.mem_parity_bus << 15) | m.mem_data_bus;
    mem_write_current(m, data);
}
fn wp_wa(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_A].write(v);
}
fn wp_wa0(m: &mut Machine) {
    wp_wa(m);
}
fn wp_wa1(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_Q].write(v);
}
fn wp_wa2(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_Z].write(v);
}
fn wp_wa3(m: &mut Machine) {
    // CRG::execWP_WA3 == WLP
    m.regs[R_LP].write_shift(m.write_bus, &CONV_WLP);
}
fn wp_wq(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_Q].write(v);
}
fn wp_wz(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_Z].write(v);
}
fn wp_walp(m: &mut Machine) {
    m.regs[R_LP].write_shift(m.write_bus, &CONV_WALP_LP);
    m.regs[R_A].write_shift(m.write_bus, &CONV_WALP_A);
}
fn wp_wlp(m: &mut Machine) {
    m.regs[R_LP].write_shift(m.write_bus, &CONV_WLP);
}
fn wp_wb(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_B].write(v);
}
fn wp_wx(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_X].write(v);
}
fn wp_wy(m: &mut Machine) {
    if !is_asserted(m, CI) {
        m.regs[R_CI].write_field(1, 1, 0);
    }
    m.regs[R_X].write(0);
    let v = m.write_bus;
    m.regs[R_Y].write(v);
}
fn wp_wyx(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_Y].write(v);
}
fn wp_ws(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_S].write(v);
}
fn wp_wbk(m: &mut Machine) {
    m.regs[R_BNK].write_shift(m.write_bus, &CONV_WBK);
}
fn wp_wa10(m: &mut Machine) {
    dsp_decode_relay_word(m, m.write_bus);
}
fn wp_wa11(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_OUT1].write(v);
}
fn wp_wa12(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_OUT2].write(v);
}
fn wp_wa13(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_OUT3].write(v);
}
fn wp_wa14(m: &mut Machine) {
    let v = m.write_bus;
    m.regs[R_OUT4].write(v);
}
fn wp_wovr(m: &mut Machine) {
    let pc = get_priority(m) as usize;
    if m.regs[R_UPCELL].read_field(pc as u32 + 1, pc as u32 + 1) != 0 {
        m.pc_up[pc] = 0;
    }
    if m.regs[R_DNCELL].read_field(pc as u32 + 1, pc as u32 + 1) != 0 {
        m.pc_dn[pc] = 0;
    }
    if test_overflow(m.write_bus) == 1 {
        // POS_OVF: counter-specific side effects
        match get_priority(m) as usize {
            PC_TIME1 => m.pc_up[PC_TIME2] = 1,
            PC_TIME3 => m.rupt[T3RUPT] = 1,
            PC_TIME4 => m.rupt[DSRUPT] = 1,
            _ => {}
        }
    }
}
fn wp_wovc(m: &mut Machine) {
    match test_overflow(m.write_bus) {
        1 => m.pc_up[PC_OVCTR] = 1,
        2 => m.pc_dn[PC_OVCTR] = 1,
        _ => {}
    }
}
fn wp_wpctr(m: &mut Machine) {
    for i in 0..8usize {
        m.regs[R_UPCELL].write_field(i as u32 + 1, i as u32 + 1, m.pc_up[i]);
        m.regs[R_DNCELL].write_field(i as u32 + 1, i as u32 + 1, m.pc_dn[i]);
    }
    m.new_priority = true;
}
fn wp_tp(m: &mut Machine) {
    if gtr_27(m) {
        let p = gen_p_15_parity(m.regs[R_P].read());
        if p != 0 {
            m.regs[R_PALM].write(p);
        }
    }
}

pub fn gen_15_parity(r: u32) -> u32 {
    // odd parity over bits 1..15 (bit 16 ignored) — stock XOR chain.
    let mut even = 0u32;
    for i in 0..15 {
        even ^= (r >> i) & 1;
    }
    !even & 1
}

pub fn gen_p_15_parity(r: u32) -> u32 {
    // odd parity over all 16 bits.
    let mut even = 0u32;
    for i in 0..16 {
        even ^= (r >> i) & 1;
    }
    !even & 1
}

pub fn doexec_w(m: &mut Machine, pulse: u16) {
    match pulse {
        CI => wp_ci(m),
        CLG => wp_clg(m),
        CLCTR => wp_clctr(m),
        CTR => wp_ctr(m),
        GP => wp_gp(m),
        KRPT => wp_krpt(m),
        NISQ => wp_nisq(m),
        RP2 => wp_rp2(m),
        ST1 => wp_st1(m),
        ST2 => wp_st2(m),
        TMZ => wp_tmz(m),
        TOV => wp_tov(m),
        TP => wp_tp(m),
        TRSM => wp_trsm(m),
        TSGN => wp_tsgn(m),
        TSGN2 => wp_tsgn2(m),
        WA => wp_wa(m),
        WALP => wp_walp(m),
        WB => wp_wb(m),
        WGX => wp_wgx(m),
        WLP => wp_wlp(m),
        WOVC => wp_wovc(m),
        WOVI => wp_wovi(m),
        WOVR => wp_wovr(m),
        WP => wp_wp(m),
        WPX => wp_wpx(m),
        WP2 => wp_wp2(m),
        WQ => wp_wq(m),
        WS => wp_ws(m),
        WX => wp_wx(m),
        WY => wp_wy(m),
        WYX => wp_wyx(m),
        WZ => wp_wz(m),
        RA0..=RA3 | RA10 => {} // WA group handled via WSC decode; read-only in W pass
        WA0 => wp_wa0(m),
        WA1 => wp_wa1(m),
        WA2 => wp_wa2(m),
        WA3 => wp_wa3(m),
        WA10 => wp_wa10(m),
        WA11 => wp_wa11(m),
        WA12 => wp_wa12(m),
        WA13 => wp_wa13(m),
        WA14 => wp_wa14(m),
        WBK => wp_wbk(m),
        WGN => wp_wgn(m),
        W20 => wp_w20(m),
        W21 => wp_w21(m),
        W22 => wp_w22(m),
        W23 => wp_w23(m),
        GENRST => wp_genrst(m),
        CLINH => wp_clinh(m),
        CLINH1 => wp_clinh1(m),
        CLSTA => wp_clsta(m),
        CLSTB => wp_clstb(m),
        CLISQ => m.regs[R_SNI].write_field(1, 1, 0),
        CLRP => wp_clrp(m),
        INH => wp_inh(m),
        RPT => wp_rpt(m),
        SBWG => wp_sbwg(m),
        SETSTB => wp_setstb(m),
        WE => wp_we(m),
        WPCTR => wp_wpctr(m),
        WSQ => wp_wsq(m),
        WSTB => wp_wstb(m),
        _ => {}
    }
}

// ---------------------------------------------------------------- DSP

fn dsp_sign_conv(p: u32, mm: u32) -> u8 {
    if p != 0 && mm == 0 {
        b'+'
    } else if mm != 0 && p == 0 {
        b'-'
    } else {
        b' '
    }
}

fn dsp_out_conv(inp: u32) -> u8 {
    match inp {
        0o000 => b' ',
        0o025 => b'0',
        0o003 => b'1',
        0o031 => b'2',
        0o033 => b'3',
        0o017 => b'4',
        0o036 => b'5',
        0o034 => b'6',
        0o023 => b'7',
        0o035 => b'8',
        0o037 => b'9',
        _ => b' ',
    }
}

/// DSP::decodeRelayWord()
pub fn dsp_decode_relay_word(m: &mut Machine, inp: u32) {
    let char_select = (inp & 0o74000) >> 11;
    let b11 = (inp & 0o2000) >> 10;
    let b_high = (inp & 0o1740) >> 5;
    let b_low = inp & 0o37;
    let d = &mut m.dsp;
    match char_select {
        0o13 => {
            d.md1 = dsp_out_conv(b_high);
            d.md2 = dsp_out_conv(b_low);
        }
        0o12 => {
            d.vd1 = dsp_out_conv(b_high);
            d.vd2 = dsp_out_conv(b_low);
            d.flash = b11;
        }
        0o11 => {
            d.nd1 = dsp_out_conv(b_high);
            d.nd2 = dsp_out_conv(b_low);
        }
        0o10 => {
            d.r1d1 = dsp_out_conv(b_low);
        }
        0o07 => {
            d.r1sp = b11;
            d.r1s = dsp_sign_conv(d.r1sp, d.r1sm);
            d.r1d2 = dsp_out_conv(b_high);
            d.r1d3 = dsp_out_conv(b_low);
        }
        0o06 => {
            d.r1sm = b11;
            d.r1s = dsp_sign_conv(d.r1sp, d.r1sm);
            d.r1d4 = dsp_out_conv(b_high);
            d.r1d5 = dsp_out_conv(b_low);
        }
        0o05 => {
            d.r2sp = b11;
            d.r2s = dsp_sign_conv(d.r2sp, d.r2sm);
            d.r2d1 = dsp_out_conv(b_high);
            d.r2d2 = dsp_out_conv(b_low);
        }
        0o04 => {
            d.r2sm = b11;
            d.r2s = dsp_sign_conv(d.r2sp, d.r2sm);
            d.r2d3 = dsp_out_conv(b_high);
            d.r2d4 = dsp_out_conv(b_low);
        }
        0o03 => {
            d.r2d5 = dsp_out_conv(b_high);
            d.r3d1 = dsp_out_conv(b_low);
        }
        0o02 => {
            d.r3sp = b11;
            d.r3s = dsp_sign_conv(d.r3sp, d.r3sm);
            d.r3d2 = dsp_out_conv(b_high);
            d.r3d3 = dsp_out_conv(b_low);
        }
        0o01 => {
            d.r3sm = b11;
            d.r3s = dsp_sign_conv(d.r3sp, d.r3sm);
            d.r3d4 = dsp_out_conv(b_high);
            d.r3d5 = dsp_out_conv(b_low);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- CPM

/// CPM::instructionSubsequenceDecoder() — display-only subseq name index.
pub fn instruction_subsequence_decoder(
    counter_subseq: u32,
    sq_field: usize,
    stb_field: usize,
) -> u32 {
    #[rustfmt::skip]
    static DECODE: [[u32; 4]; 16] = [
        [0, 17, 19, 18],   // 00 TC: TC0 RUPT1 STD2 RUPT3
        [1, 2, 23, 23],    // 01 CCS
        [3, 4, 23, 5],     // 02 INDEX (RSM3)
        [6, 23, 19, 23],   // 03 XCH
        [23; 4],           // 04
        [23; 4],           // 05
        [23; 4],           // 06
        [23; 4],           // 07
        [23; 4],           // 10
        [11, 12, 23, 13],  // 11 MP
        [14, 15, 19, 23],  // 12 DV
        [16, 23, 19, 23],  // 13 SU
        [7, 23, 19, 23],   // 14 CS
        [8, 23, 19, 23],   // 15 TS
        [9, 23, 19, 23],   // 16 AD
        [10, 23, 19, 23],  // 17 MASK
    ];
    if counter_subseq == PINCSEL {
        20 // PINC0
    } else if counter_subseq == MINCSEL {
        21 // MINC0
    } else {
        DECODE[sq_field][stb_field]
    }
}

/// CPM::checkEPROM() + getControlPulses_EPROM(): expand the 7 EPROM chips'
/// 8 bits each into asserted pulses (bit set -> cpType lowbit+n).
fn get_control_pulses_eprom(m: &mut Machine, address: usize) {
    let lowbits = [1, 9, 17, 25, 33, 41, 49];
    for chip in 0..7 {
        let inval = m.eprom[chip][address];
        let mut lowbit = lowbits[chip];
        let mut mask = 1i32;
        // stock iterates all 8 masks while `inval` stays nonzero (it is NEVER
        // cleared), bumping lowbit on every iteration, set bit or not.
        while mask != 0x100 {
            if inval & mask != 0 {
                assert_pulse(m, lowbit as u16);
            }
            lowbit += 1;
            mask <<= 1;
            if inval == 0 {
                break;
            }
        }
    }
}

/// CPM::get_CPM_A()
fn get_cpm_a(m: &mut Machine, address: usize) {
    get_control_pulses_eprom(m, address);
    if m.regs[R_LOOPCTR].read() == 6 {
        assert_pulse(m, ST2);
        assert_pulse(m, CLCTR);
    }
    m.glbl_subseq = instruction_subsequence_decoder(
        get_subseq(m),
        m.regs[R_SQ].read() as usize,
        m.regs[R_STB].read() as usize,
    );
    match m.regs[R_SG].read() {
        PWRON => assert_pulse(m, WB),
        TP12 => {
            if m.regs[R_SNI].read() == 1 && !irq(m) {
                assert_pulse(m, RB);
            }
        }
        _ => {}
    }
}

/// CPM::controlPulseMatrix()
pub fn control_pulse_matrix(m: &mut Machine) {
    clear_control_pulses(m);
    // SUBSYSTEM A
    let subseq_sel = get_subseq(m);
    let (sb2_field, sb1_field) = match subseq_sel {
        PINCSEL => (0, 1),
        MINCSEL => (1, 0),
        _ => (0, 0),
    };
    let cpm_a_address = (sb2_field << 13)
        | (sb1_field << 12)
        | (m.regs[R_SQ].read() << 8)
        | (m.regs[R_STB].read() << 6)
        | (m.regs[R_SG].read() << 2)
        | (m.regs[R_BR1].read() << 1)
        | m.regs[R_BR2].read();
    get_cpm_a(m, cpm_a_address as usize);
    // SUBSYSTEM B
    if is_asserted(m, WG) {
        match m.regs[R_S].read() {
            0o20 => assert_pulse(m, W20),
            0o21 => assert_pulse(m, W21),
            0o22 => assert_pulse(m, W22),
            0o23 => assert_pulse(m, W23),
            _ => {
                if gtr_17(m) {
                    assert_pulse(m, WGN);
                }
            }
        }
    }
    if is_asserted(m, RSC) {
        match m.regs[R_S].read() {
            0o00 => assert_pulse(m, RA0),
            0o01 => assert_pulse(m, RA1),
            0o02 => assert_pulse(m, RA2),
            0o03 => assert_pulse(m, RA3),
            0o04 => assert_pulse(m, RA4),
            0o05 => assert_pulse(m, RA5),
            0o06 => assert_pulse(m, RA6),
            0o07 => assert_pulse(m, RA7),
            0o10 => assert_pulse(m, RA10),
            0o11 => assert_pulse(m, RA11),
            0o12 => assert_pulse(m, RA12),
            0o13 => assert_pulse(m, RA13),
            0o14 => assert_pulse(m, RA14),
            0o15 => assert_pulse(m, RBK),
            _ => {}
        }
    }
    if is_asserted(m, WSC) {
        match m.regs[R_S].read() {
            0o00 => assert_pulse(m, WA0),
            0o01 => assert_pulse(m, WA1),
            0o02 => assert_pulse(m, WA2),
            0o03 => assert_pulse(m, WA3),
            0o10 => assert_pulse(m, WA10),
            0o11 => assert_pulse(m, WA11),
            0o12 => assert_pulse(m, WA12),
            0o13 => assert_pulse(m, WA13),
            0o14 => assert_pulse(m, WA14),
            0o15 => assert_pulse(m, WBK),
            _ => {}
        }
    }
    // SUBSYSTEM C
    match m.regs[R_SG].read() {
        STBY => assert_pulse(m, GENRST),
        PWRON => assert_pulse(m, R2000),
        TP1 => {
            // NOTE: stock CPM.cpp has NO break here — TP1 falls through to TP5.
            assert_pulse(m, CLISQ);
            cpm_tp5(m);
        }
        TP5 => cpm_tp5(m),
        TP6 => {
            if gtr_1777(m) && !is_asserted(m, SDV1) && !is_asserted(m, SMP1) {
                assert_pulse(m, SBWG);
            }
        }
        TP11 => {
            if gtr_17(m) && !gtr_1777(m) && !is_asserted(m, SDV1) && !is_asserted(m, SMP1) {
                assert_pulse(m, WE);
            }
            if is_asserted(m, SRSM3) {
                assert_pulse(m, CLRP);
            }
        }
        TP12 => {
            assert_pulse(m, WPCTR);
            if m.regs[R_SNI].read() == 1 {
                if irq(m) {
                    assert_pulse(m, RPT);
                    assert_pulse(m, SETSTB);
                } else {
                    assert_pulse(m, CLSTB);
                }
                assert_pulse(m, WSQ);
                assert_pulse(m, CLSTA);
                // STOCK QUIRK: the intended assert(CLINH1) is written in the
                // source as `instruction assert(CLINH1);` which MSVC parses as
                // a local variable declaration. CLINH1 is NEVER asserted here.
                // (Mirror of oracle patch 2 in oracle/build.sh; poison-tested.)
            } else if get_subseq(m) == NOPSEL {
                assert_pulse(m, WSTB);
                assert_pulse(m, CLSTA);
            }
        }
        _ => {}
    }
}

fn cpm_tp5(m: &mut Machine) {
    if gtr_17(m) && !gtr_1777(m) && !is_asserted(m, SDV1) && !is_asserted(m, SMP1) {
        assert_pulse(m, SBWG);
    }
    if equ_17(m) {
        assert_pulse(m, INH);
    }
    if equ_16(m) {
        assert_pulse(m, CLINH);
    }
}

// ---------------------------------------------------------------- AGC state loop

/// AGCmain.cpp genAGCStates(), duplicated verbatim by the oracle driver.
pub fn gen_agc_states(m: &mut Machine) {
    control_pulse_matrix(m);
    m.read_bus = 0;
    m.mem_data_bus = 0;
    m.mem_parity_bus = 0;
    let mut i = 0;
    while i < MAXPULSES && m.cp[i] != NO_PULSE {
        doexec_r(m, m.cp[i]);
        i += 1;
    }
    m.alu_bus = 0;
    let mut i = 0;
    while i < MAXPULSES && m.cp[i] != NO_PULSE {
        doexec_r_alu(m, m.cp[i]);
        i += 1;
    }
    m.write_bus = m.read_bus;
    let mut i = 0;
    while i < MAXPULSES && m.cp[i] != NO_PULSE {
        doexec_r_alu_or(m, m.cp[i]);
        i += 1;
    }
    let mut i = 0;
    while i < MAXPULSES && m.cp[i] != NO_PULSE {
        doexec_w(m, m.cp[i]);
        i += 1;
    }
    doexec_wp_scl(m);
    doexec_wp_f17(m);
    doexec_wp_f13(m);
    doexec_wp_f10(m);
    doexec_wp_tpg(m);
}

/// KBD::keypress()
pub fn keypress(m: &mut Machine, code: u32) {
    m.kbd = code;
    m.rupt[KEYRUPT] = 1;
}

/// PAR::CLR_PALM()
pub fn clr_palm(m: &mut Machine) {
    m.regs[R_PALM].clear();
}

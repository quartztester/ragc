//! BCE instruction set — port of iop_bce_instr.c. Dispatch shape pinned from
//! the stock file: descriptors with mask > 0xffff match the (hw1<<16)|hw2
//! fullword first, the rest match hw1; buckets sorted lexicographically
//! descending on the decimal mask string (all keys within a bucket compare
//! equal in practice and every maskedVal is distinct, so scan order cannot
//! change the match — qsort instability is moot).

use crate::instr::DInstr;
use crate::iop::*;
use crate::pb::{self, PBDesc};

#[derive(Clone)]
struct BceDesc {
    nm: &'static str,
    pb: PBDesc,
    e: u8,
}

#[allow(dead_code)]
mod h {
    pub const LTOI: u8 = 0;
    pub const LTO: u8 = 1;
    pub const RIB: u8 = 2;
    pub const SIB: u8 = 3;
    pub const SSC: u8 = 4;
    pub const SST: u8 = 5;
    pub const LBR: u8 = 6;
    pub const LBRAT: u8 = 7;
    pub const BU: u8 = 8;
    pub const BUAT: u8 = 9;
    pub const WIX: u8 = 10;
    pub const CMDI: u8 = 11;
    pub const CMD: u8 = 12;
    pub const TDS: u8 = 13;
    pub const TDLI: u8 = 14;
    pub const TDL: u8 = 15;
    pub const MOUT: u8 = 16;
    pub const MOUTAT: u8 = 17;
    pub const RDS: u8 = 18;
    pub const RDLI: u8 = 19;
    pub const RDL: u8 = 20;
    pub const MIN: u8 = 21;
    pub const MINAT: u8 = 22;
    pub const DLYI: u8 = 23;
    pub const DLY: u8 = 24;
    pub const WAT: u8 = 25;
    pub const STP: u8 = 26;
}

const OPS: [(&str, &str, u8); 27] = [
    ("#LTOI", "10110ddddddddddd", h::LTOI),
    ("#LTO", "10111ddddddddddd", h::LTO),
    ("#RIB", "11100___________", h::RIB),
    ("#SIB", "11101___________", h::SIB),
    ("#SSC", "0100mddddddddddd", h::SSC),
    ("#SST", "0101mddddddddddd", h::SST),
    ("#LBR", "11110010000000aaaaaaaaaaaaaaaaaa", h::LBR),
    ("#LBR@", "11111010000000aaaaaaaaaaaaaaaaaa", h::LBRAT),
    ("#BU", "11110000000000aaaaaaaaaaaaaaaaaa", h::BU),
    ("#BU@", "11111000000000aaaaaaaaaaaaaaaaaa", h::BUAT),
    ("#WIX", "00100ddddddddddd", h::WIX),
    ("#CMDI", "11110110uuuuuiiiiiiiiiiiiiiiiiii", h::CMDI),
    ("#CMD", "11111110000000aaaaaaaaaaaaaaaaaa", h::CMD),
    ("#TDS", "100cccccdddddddd", h::TDS),
    ("#TDLI", "11110100000000cccccccccccccccccc", h::TDLI),
    ("#TDL", "11111100000000aaaaaaaaaaaaaaaaaa", h::TDL),
    ("#MOUT", "11110101ddddddddcccccccccccccccc", h::MOUT),
    ("#MOUT@", "11111101000000aaaaaaaaaaaaaaaaaa", h::MOUTAT),
    ("#RDS", "011cccccdddddddd", h::RDS),
    ("#RDLI", "11110011000000cccccccccccccccccc", h::RDLI),
    ("#RDL", "11111011000000cccccccccccccccccc", h::RDL),
    ("#MIN", "11110001ddddddddcccccccccccccccc", h::MIN),
    ("#MIN@", "11111001000000aaaaaaaaaaaaaaaaaa", h::MINAT),
    ("#DLYI", "11000iiiiiiiiiii", h::DLYI),
    ("#DLY", "11001ddddddddddd", h::DLY),
    ("#WAT", "00001___________", h::WAT),
    ("#STP", "0001I__________f", h::STP),
];

fn descs() -> Vec<BceDesc> {
    OPS.iter()
        .map(|(nm, pat, e)| BceDesc { nm, pb: pb::make_desc(pat), e: *e })
        .collect()
}

fn sorted(d: &[BceDesc], long: bool) -> Vec<usize> {
    // cmp_mask_lex_desc: strcmp(decimal(mask)) reversed; stable, see header
    let mut idx: Vec<usize> = (0..d.len())
        .filter(|&i| (d[i].pb.mask > 0xffff) == long)
        .collect();
    idx.sort_by(|&a, &b| d[b].pb.mask.to_string().cmp(&d[a].pb.mask.to_string()));
    idx
}

fn df(v: &DInstr, c: u8) -> u32 {
    v.df_get(c)
}

fn bce_decode(word: u32, d: &BceDesc, v: &mut DInstr) {
    *v = DInstr::default();
    v.nm = d.nm;
    for c in 0..128u8 {
        if d.pb.field[c as usize].present {
            v.df_set(c, pb::get_field(word, &d.pb.field[c as usize]));
        }
    }
}

// SELF TEST - BCE: signature fullwords at STP_BCE_BASE + 2*(n-1)
const STP_BCE_BASE: u32 = 0x010a;

fn mio_command_at(t: &mut Iop, addr: u32) {
    if proc_get(&t.reg_xmit_ena, t.cur_pe) == 0 {
        return; // gated: xmit disabled
    }
    let cmd_word = iop_g_eaf(t, addr & 0x3fff_f) & 0x00ff_ffff;
    let p = t.cur_page;
    t.set_ls32(p, 2, 5, (cmd_word >> 19) & 0x1f); // IUAR
    if let Some(bi) = iop_cur_bce_idx(t) {
        mia_xmit_cmd(t, bi, cmd_word);
    }
}

pub fn bce_instr_exec(iop: &mut Iop, hw1: u32, hw2: u32) {
    let d = descs();
    let combined = ((hw1 & 0xffff) << 16) | (hw2 & 0xffff);
    let mut v = DInstr::default();
    for i in sorted(&d, true) {
        let e = &d[i];
        if combined & e.pb.mask == e.pb.masked_val {
            bce_decode(combined, e, &mut v);
            exec(iop, e.e, &v);
            return;
        }
    }
    let h1 = hw1 & 0xffff;
    for i in sorted(&d, false) {
        let e = &d[i];
        if h1 & e.pb.mask == e.pb.masked_val {
            bce_decode(h1, e, &mut v);
            exec(iop, e.e, &v);
            return;
        }
    }
    // unknown opcode error-terminates the BCE (stock, with stderr line)
    let pc = get_pc(iop) & 0x3fff_f;
    eprintln!(
        "BCE{}: unknown instruction {:04x} at {:05x} (GPC{}) t={:.1}",
        iop.cur_pe,
        hw1,
        pc,
        iop.cpu.gpc_id,
        iop.cpu.elapsed / 1e6
    );
    iop_bce_error_terminate(iop, iop.cur_pe, BST_I);
}

fn exec(t: &mut Iop, e: u8, v: &DInstr) {
    let p = t.cur_page;
    match e {
        h::LTOI => {
            t.set_ls32(p, 1, 3, df(v, b'd')); // MTO (== ACC hi cell — stock collision)
            incr_nia(t, 1);
        }
        h::LTO => {
            let ea = iop_bce_ea(t, df(v, b'd'), true) & !1u32;
            let mto = iop_g_eaf(t, ea) & 0x3fff_f;
            t.set_ls32(p, 1, 3, mto);
            incr_nia(t, 1);
        }
        h::RIB => {
            proc_set(&mut t.reg_indicator, t.cur_pe, 0);
            incr_nia(t, 1);
        }
        h::SIB => {
            proc_set(&mut t.reg_indicator, t.cur_pe, 1);
            incr_nia(t, 1);
        }
        h::SSC => {
            let ea = iop_bce_ea(t, df(v, b'd'), df(v, b'm') != 0) & !1u32;
            let bst = get_bst(t);
            iop_s_eaf(t, ea, bst);
            set_bst(t, 0);
            proc_set(&mut t.reg_prog_except, t.cur_pe, 1);
            incr_nia(t, 1);
        }
        h::SST => {
            let ea = iop_bce_ea(t, df(v, b'd'), df(v, b'm') != 0) & !1u32;
            let bst = get_bst(t);
            iop_s_eaf(t, ea, bst);
            incr_nia(t, 1);
        }
        h::LBR => {
            t.set_ls32(p, 2, 3, df(v, b'a')); // BASE (== AL cell)
            incr_nia(t, 2);
        }
        h::LBRAT => {
            let addr = df(v, b'a') + 2 * t.cur_pe as u32;
            let base = iop_g_eaf(t, addr) & 0x3fff_f;
            t.set_ls32(p, 2, 3, base);
            incr_nia(t, 2);
        }
        h::BU => set_nia(t, df(v, b'a')),
        h::BUAT => {
            let addr = df(v, b'a') + 2 * t.cur_pe as u32;
            let nia = iop_g_eaf(t, addr) & 0x3fff_f;
            set_nia(t, nia);
        }
        h::WIX => {
            let a00 = t.ls32(p, 0, 0);
            if a00 == 0 {
                let mut table = get_pc(t) + 1 + df(v, b'd');
                if table & 1 != 0 {
                    table += 1;
                }
                t.set_ls32(p, 0, 0, table);
            }
            if proc_get(&t.reg_xmit_ena, t.cur_pe) != 0 {
                t.set_ls32(p, 0, 0, 0);
                incr_nia(t, 1);
                proc_set(&mut t.reg_busy_wait, t.cur_pe, 0);
            } else if let Some(bi) = iop_cur_bce_idx(t) {
                if mia_data_available(t, bi) {
                    let data = mia_get_data(t, bi);
                    let listen_iua = (data >> 19) & 0x1f;
                    let sync_ok =
                        ((t.bus_marks_sync >> t.cur_pe) & 1) == 0 || t.bce[bi].mia.last_cmd_sync;
                    if listen_iua == 0x8 && sync_ok {
                        let iua = (data >> 8) & 0x1f;
                        t.set_ls32(p, 2, 5, iua); // IUAR
                        let index = data & 0xff;
                        let table = t.ls32(p, 0, 0) + index;
                        let nia = iop_g_eaf(t, table);
                        set_nia(t, nia);
                    }
                }
            }
            // quirk pinned: #WIX never touches NIA on the listen path
        }
        h::CMDI => {
            t.set_ls32(p, 2, 5, df(v, b'u')); // IUAR loaded even when xmit disabled
            if proc_get(&t.reg_xmit_ena, t.cur_pe) != 0 {
                let cmd = (df(v, b'u') << 19) | df(v, b'i');
                if let Some(bi) = iop_cur_bce_idx(t) {
                    mia_xmit_cmd(t, bi, cmd);
                }
            }
            incr_nia(t, 2);
        }
        h::CMD => {
            let addr = df(v, b'a') + 2 * t.cur_pe as u32;
            let cmd = iop_g_eaf(t, addr) & 0x00ff_ffff;
            t.set_ls32(p, 2, 5, (cmd >> 19) & 0x1f);
            if proc_get(&t.reg_xmit_ena, t.cur_pe) != 0 {
                if let Some(bi) = iop_cur_bce_idx(t) {
                    mia_xmit_cmd(t, bi, cmd);
                }
            }
            incr_nia(t, 2);
        }
        h::TDS => {
            let count = df(v, b'c') + 1;
            let base = t.ls32(p, 2, 3); // BASE
            let bi = iop_cur_bce_idx(t).map(|x| x as i32).unwrap_or(-1);
            for i in 0..count {
                let addr = base + df(v, b'd') + i;
                iop_queue_dma(t, addr, DmaDir::Read, bi);
            }
            incr_nia(t, 1);
        }
        h::TDLI => {
            let count = df(v, b'c') + 1;
            let base = t.ls32(p, 2, 3);
            let bi = iop_cur_bce_idx(t).map(|x| x as i32).unwrap_or(-1);
            for i in 0..count {
                iop_queue_dma(t, base + i, DmaDir::Read, bi);
            }
            incr_nia(t, 2);
        }
        h::TDL => {
            let addr = df(v, b'a') + 2 * t.cur_pe as u32;
            let count = (iop_g_eaf(t, addr) & 0xffff) + 1;
            let base = t.ls32(p, 2, 3);
            let bi = iop_cur_bce_idx(t).map(|x| x as i32).unwrap_or(-1);
            for i in 0..count {
                iop_queue_dma(t, base + i, DmaDir::Read, bi);
            }
            incr_nia(t, 2);
        }
        h::MOUT => {
            let pc = get_pc(t);
            mio_command_at(t, (pc + 2) & 0x3fff_f);
            let count = df(v, b'c') + 1;
            let base = t.ls32(p, 2, 3);
            let bi = iop_cur_bce_idx(t).map(|x| x as i32).unwrap_or(-1);
            for i in 0..count {
                let addr = base + df(v, b'd') + i;
                iop_queue_dma(t, addr, DmaDir::Read, bi);
            }
            incr_nia(t, 4);
        }
        h::MOUTAT => {
            let addr = df(v, b'a') + 2 * t.cur_pe as u32;
            let entry = iop_g_eaf(t, addr);
            let disp = (entry >> 16) & 0x7ff;
            let count = (entry & 0xffff) + 1;
            mio_command_at(t, df(v, b'a') + 48 + 2 * t.cur_pe as u32);
            let base = t.ls32(p, 2, 3);
            let bi = iop_cur_bce_idx(t).map(|x| x as i32).unwrap_or(-1);
            for i in 0..count {
                iop_queue_dma(t, base + disp + i, DmaDir::Read, bi);
            }
            incr_nia(t, 2);
        }
        h::RDS => {
            let count = df(v, b'c') + 1;
            let base = t.ls32(p, 2, 3);
            if iop_bce_receive(t, base + df(v, b'd'), count) {
                incr_nia(t, 1);
            }
        }
        h::RDLI => {
            let count = df(v, b'c') + 1;
            let base = t.ls32(p, 2, 3);
            if iop_bce_receive(t, base, count) {
                incr_nia(t, 2);
            }
        }
        h::RDL => {
            let addr = (df(v, b'c') + 2 * t.cur_pe as u32) & !1u32;
            let count = (iop_g_eaf(t, addr) & 0x3fff_f) + 1;
            let base = t.ls32(p, 2, 3);
            if iop_bce_receive(t, base, count) {
                incr_nia(t, 2);
            }
        }
        h::MIN => {
            let count = df(v, b'c') + 1;
            if iop_bce_receive_starting(t) {
                let pc = get_pc(t);
                if let Some(bi) = iop_cur_bce_idx(t) {
                    t.bce[bi].arming_words = count as i32;
                }
                mio_command_at(t, (pc + 2) & 0x3fff_f);
            }
            let base = t.ls32(p, 2, 3);
            if iop_bce_receive(t, base + df(v, b'd'), count) {
                incr_nia(t, 4);
            }
        }
        h::MINAT => {
            let addr = df(v, b'a') + 2 * t.cur_pe as u32;
            let entry = iop_g_eaf(t, addr);
            let disp = (entry >> 16) & 0x7ff;
            let count = (entry & 0xffff) + 1;
            if iop_bce_receive_starting(t) {
                if let Some(bi) = iop_cur_bce_idx(t) {
                    t.bce[bi].arming_words = count as i32;
                }
                mio_command_at(t, df(v, b'a') + 48 + 2 * t.cur_pe as u32);
            }
            let base = t.ls32(p, 2, 3);
            if iop_bce_receive(t, base + disp, count) {
                incr_nia(t, 2);
            }
        }
        h::DLYI => {
            if iop_bce_delay(t, df(v, b'i')) {
                incr_nia(t, 1);
            }
        }
        h::DLY => {
            let count = iop_g_eaf(t, iop_bce_ea(t, df(v, b'd'), true) & !1u32) & 0x3fff_f;
            if iop_bce_delay(t, count) {
                incr_nia(t, 1);
            }
        }
        h::WAT => {
            // discretes_note_io_done: peer absent, inert
            proc_set(&mut t.reg_busy_wait, t.cur_pe, 0);
            incr_nia(t, 1);
        }
        h::STP => {
            if df(v, b'I') != 0 {
                if proc_get(&t.reg_xmit_ena, t.cur_pe) != 0 {
                    proc_set(&mut t.reg_prog_except, t.cur_pe, 0);
                    proc_set(&mut t.reg_busy_wait, t.cur_pe, 0);
                    let bst = get_bst(t);
                    set_bst(t, bst | BST_ST);
                    incr_nia(t, 1);
                    return;
                }
                // transmit that never reaches the bus; parity check only
                iop_check_mia_parity(t);
                incr_nia(t, 1);
                return;
            }
            let fw = STP_BCE_BASE + 2 * (t.cur_pe as u32 - 1);
            let v16 = iop_g_eah(t, fw);
            iop_s_eah(t, fw + 1, v16);
            incr_nia(t, 1);
        }
        _ => unreachable!(),
    }
}

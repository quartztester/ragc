//! MSC (Master Sequence Controller) instruction set — port of iop_msc_instr.c.
//! Table split by descriptor string length (>16 chars = long format), sorted
//! by decimal-mask STRING compare descending (replicating JS Array#sort().reverse()).
//! Unrecognized instruction: advance NIA by 1 (asymmetric with BCE, which
//! leaves NIA untouched and logs — see bce.rs).
use std::sync::OnceLock;

use crate::instr::DInstr;
use crate::iop::*;
use crate::pb::{self, PBDesc};

#[derive(Clone)]
pub struct MscEntry {
    pub nm: &'static str,
    pub pb: PBDesc,
    pub e: u8, // handler index, dispatched in exec_ms
}

fn sign_extend(val: u32, bits: u32) -> i32 {
    let mask = 1u32 << (bits - 1);
    if val & mask != 0 {
        (val | (!0u32 << bits)) as i32
    } else {
        val as i32
    }
}
struct Raw(&'static str, &'static str, u8);

// OPS[] verbatim, in stock order.
const OPS: &[Raw] = &[
    Raw("@L", "0100iddddddddddd", 0),
    Raw("@A", "0101iddddddddddd", 1),
    Raw("@N", "0110iddddddddddd", 2),
    Raw("@X", "0111iddddddddddd", 3),
    Raw("@ST", "1000iddddddddddd", 4),
    Raw("@LF", "1111i100000000aaaaaaaaaaaaaaaaaa", 5),
    Raw("@LH", "1111i100000010aaaaaaaaaaaaaaaaaa", 6),
    Raw("@STF", "1111i101000000aaaaaaaaaaaaaaaaaa", 7),
    Raw("@STH", "1111i101000010aaaaaaaaaaaaaaaaaa", 8),
    Raw("@BC", "00100cccdddddddd", 9),
    Raw("@BXC", "00101cccdddddddd", 10),
    Raw("@BU", "1111i000_____0aaaaaaaaaaaaaaaaaa", 11),
    Raw("@BU@", "1111i000_____1aaaaaaaaaaaaaaaaaa", 12),
    Raw("@CALL", "1111i001ttttt0aaaaaaaaaaaaaaaaaa", 13),
    Raw("@CALL@", "1111i001ttttt1aaaaaaaaaaaaaaaaaa", 14),
    Raw("@REC", "1010iddddddddddd", 15),
    Raw("@TSZ", "1001iddddddddddd", 16),
    Raw("@CI", "1111i110_____0aaaaaaaaaaaaaaaaaa", 17),
    Raw("@C", "1111i110_____1aaaaaaaaaaaaaaaaaa", 18),
    Raw("@TMI", "1111i111_____0aaaaaaaaaaaaaaaaaa", 19),
    Raw("@TM", "1111i111_____1aaaaaaaaaaaaaaaaaa", 20),
    Raw("@LBB", "1111i010bbbbb0aaaaaaaaaaaaaaaaaa", 21),
    Raw("@LBB@", "1111i010bbbbb1aaaaaaaaaaaaaaaaaa", 22),
    Raw("@LBP", "1111i011bbbbb0aaaaaaaaaaaaaaaaaa", 23),
    Raw("@LBP@", "1111i011bbbbb1aaaaaaaaaaaaaaaaaa", 24),
    Raw("@LAR", "11100000dddddddd", 25),
    Raw("@SFD", "1110000100000000", 26),
    Raw("@RFD", "1110001000000000", 27),
    Raw("@LMS", "1110001100000000", 28),
    Raw("@SIO", "1110010000000000", 29),
    Raw("@XAX", "1110010100000000", 30),
    Raw("@SEC", "1110011000000000", 31),
    Raw("@RBI", "11100111bbbbb000", 32),
    Raw("@NIX", "11101000iiiiiiii", 33),
    Raw("@TAX", "11101001iiiiiiii", 34),
    Raw("@TXI", "11101010iiiiiiii", 35),
    Raw("@LXI", "11101011iiiiiiii", 36),
    Raw("@TXA", "11101100iiiiiiii", 37),
    Raw("@TI", "11101101iiiiiiii", 38),
    Raw("@SAI", "11101110iiiiiiii", 39),
    Raw("@LI", "11101111iiiiiiii", 40),
    Raw("@RAI", "1101i100dddddddd", 41),
    Raw("@RAW", "1101i000dddddddd", 42),
    Raw("@RNI", "1101i101dddddddd", 43),
    Raw("@RNW", "1101i001dddddddd", 44),
    Raw("@WAT", "0000100000000000", 45),
    Raw("@DLY", "1100iddddddddddd", 46),
    Raw("@INT", "0011Illlllllllll", 47),
    Raw("@STP", "00010cccdddddddd", 48),
];

fn tables() -> &'static (Vec<MscEntry>, Vec<MscEntry>) {
    static T: OnceLock<(Vec<MscEntry>, Vec<MscEntry>)> = OnceLock::new();
    T.get_or_init(|| {
        let descs: Vec<MscEntry> = OPS
            .iter()
            .map(|r| MscEntry { nm: r.0, pb: pb::make_desc(r.1), e: r.2 })
            .collect();
        let is_long: Vec<bool> = OPS.iter().map(|r| r.1.len() > 16).collect();
        // same shadowing rule as the BCE table (later duplicate wins within a bucket)
        let n = descs.len();
        let mut shadowed = vec![false; n];
        for i in 0..n {
            for j in (i + 1)..n {
                if is_long[j] == is_long[i]
                    && descs[j].pb.mask == descs[i].pb.mask
                    && descs[j].pb.masked_val == descs[i].pb.masked_val
                {
                    shadowed[i] = true;
                    break;
                }
            }
        }
        let key = |d: &MscEntry| d.pb.mask.to_string();
        let mut s16: Vec<MscEntry> =
            (0..n).filter(|&i| !shadowed[i] && !is_long[i]).map(|i| descs[i].clone()).collect();
        let mut s32: Vec<MscEntry> =
            (0..n).filter(|&i| !shadowed[i] && is_long[i]).map(|i| descs[i].clone()).collect();
        s16.sort_by(|a, b| key(b).cmp(&key(a))); // JS sort().reverse(): lex descending
        s32.sort_by(|a, b| key(b).cmp(&key(a)));
        (s16, s32)
    })
}

fn decode(word: u32, d: &MscEntry, v: &mut DInstr) {
    *v = DInstr::default();
    v.nm = d.nm;
    for c in 0..128usize {
        if d.pb.field[c].present {
            v.df_set(c as u8, pb::get_field(word, &d.pb.field[c]));
        }
    }
}

pub fn msc_instr_exec(iop: &mut Iop, hw1: u32, hw2: u32) {
    let (s16, s32) = tables();
    if hw1 >> 12 == 0xf {
        let fullword = ((hw1 & 0xffff) << 16) | (hw2 & 0xffff);
        let hit = s32.iter().find(|d| (fullword & d.pb.mask) == d.pb.masked_val);
        if let Some(d) = hit {
            let mut v = DInstr::default();
            decode(fullword, d, &mut v);
            exec_ms(iop, d.e, &v);
            return;
        }
    }
    let h1 = hw1 & 0xffff;
    let hit = s16.iter().find(|d| (h1 & d.pb.mask) == d.pb.masked_val);
    if let Some(d) = hit {
        let mut v = DInstr::default();
        decode(h1, d, &mut v);
        exec_ms(iop, d.e, &v);
        return;
    }
    // Unrecognized instruction — no-op, advance PC (stock quirk: BCE differs)
    incr_nia(iop, 1);
}

// Self-test signatures (POO): fixed PSA fullwords + Proc 25 local store.
const STP_MSC_READ: u32 = 0x0106;
const STP_MSC_WRITE: u32 = 0x0108;
const STP_P25_A0: u32 = 0x0001_0000;
const STP_P25_B1: u32 = 0;
const STP_P25_C1: u32 = 0x0003_7fff;

fn exec_ms(t: &mut Iop, e: u8, v: &DInstr) {
    match e {
        0 => {
            let ea = iop_msc_ea(t, v.df_get(b'd'), v.df_get(b'i') != 0);
            let v1 = iop_g_eaf(t, ea);
            set_acc(t, v1);
            incr_nia(t, 1);
        }
        1 => {
            let ea = iop_msc_ea(t, v.df_get(b'd'), v.df_get(b'i') != 0);
            let v1 = iop_g_eaf(t, ea);
            let v3 = v1.wrapping_add(get_acc(t));
            set_acc(t, v3);
            incr_nia(t, 1);
        }
        2 => {
            let ea = iop_msc_ea(t, v.df_get(b'd'), v.df_get(b'i') != 0);
            let v1 = iop_g_eaf(t, ea);
            set_acc(t, v1 & get_acc(t));
            incr_nia(t, 1);
        }
        3 => {
            let ea = iop_msc_ea(t, v.df_get(b'd'), v.df_get(b'i') != 0);
            let v1 = iop_g_eaf(t, ea);
            set_acc(t, v1 ^ get_acc(t));
            incr_nia(t, 1);
        }
        4 => {
            let ea = iop_msc_ea(t, v.df_get(b'd'), v.df_get(b'i') != 0);
            let v2 = get_acc(t);
            iop_s_eaf(t, ea, v2);
            incr_nia(t, 1);
        }
        5 => {
            // long format: PC must advance past the operand word (fixed quirk)
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let v1 = iop_g_eaf(t, ea);
            set_acc(t, v1);
            incr_nia(t, 2);
        }
        6 => {
            // @LH SIGN-EXTENDS (negative halfword operands; see NOTES quirk list)
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let v1 = iop_g_eah(t, ea);
            set_acc(t, sign_extend(v1, 16) as u32);
            incr_nia(t, 2);
        }
        7 => {
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let v2 = get_acc(t);
            iop_s_eaf(t, ea, v2);
            incr_nia(t, 2);
        }
        8 => {
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let v2 = t.ls16(t.cur_page, 2, 3); // iopls_AL (shared cell with BASE)
            iop_s_eah(t, ea, v2);
            incr_nia(t, 2);
        }
        9 | 10 => {
            let mut do_branch = false;
            let v1 = if e == 9 { get_acc(t) as i32 } else { t.ls32(t.cur_page, 0, 3) as i32 };
            let c = v.df_get(b'c');
            if c & 0x4 != 0 && v1 == 0 {
                do_branch = true;
            }
            if c & 0x2 != 0 && v1 < 0 {
                do_branch = true;
            }
            if c & 0x1 != 0 && v1 > 0 {
                do_branch = true;
            }
            if do_branch {
                // displacement is relative to the UPDATED PC: 1 + d8, not d8
                let d8 = sign_extend(v.df_get(b'd'), 8);
                incr_nia(t, 1 + d8);
            } else {
                incr_nia(t, 1);
            }
        }
        11 => {
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            set_nia(t, ea);
        }
        12 => {
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let addr = iop_g_eaf(t, ea);
            set_nia(t, addr & 0x3fff_f);
        }
        13 => {
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let pc = get_pc(t);
            let ret_addr = (pc + v.df_get(b't')) & 0x3fff_f;
            iop_s_eaf(t, ea & 0x3fffe, ret_addr);
            set_nia(t, ea + 2);
        }
        14 => {
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let addr = iop_g_eaf(t, ea) & 0x3fff_f;
            let pc = get_pc(t);
            let ret_addr = (pc + v.df_get(b't')) & 0x3fff_f;
            iop_s_eaf(t, addr & 0x3fffe, ret_addr);
            set_nia(t, addr + 2);
        }
        15 => {
            let ea = iop_msc_ea(t, v.df_get(b'd'), v.df_get(b'i') != 0);
            let acc = iop_g_eaf(t, ea + 2);
            set_acc(t, acc);
            let xval = iop_g_eaf(t, ea + 4);
            t.set_ls32(t.cur_page, 0, 3, xval & 0x3fff_f);
            let pcval = iop_g_eaf(t, ea + 6);
            set_nia(t, pcval & 0x3fff_f);
            let stval = iop_g_eaf(t, ea + 8);
            t.set_ls32(t.cur_page, 2, 7, stval & 0x3fff_f); // MST
            if stval & 0x0001_0000 != 0 {
                proc_set(&mut t.reg_prog_except, PROC_MSC, 1);
            } else {
                proc_set(&mut t.reg_prog_except, PROC_MSC, 0);
            }
        }
        16 => {
            let ea = iop_msc_ea(t, v.df_get(b'd'), v.df_get(b'i') != 0);
            let v2 = iop_g_eaf(t, ea).wrapping_add(1);
            iop_s_eaf(t, ea, v2);
            if v2 == 0 {
                incr_nia(t, 2);
            } else {
                incr_nia(t, 1);
            }
        }
        17 => {
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let val = ea as i32;
            let acc = get_acc(t) as i32;
            if acc < val {
                incr_nia(t, 3);
            } else if acc == val {
                incr_nia(t, 4);
            } else {
                incr_nia(t, 2);
            }
        }
        18 => {
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let val = iop_g_eaf(t, ea) as i32;
            let acc = get_acc(t) as i32;
            if acc < val {
                incr_nia(t, 3);
            } else if acc == val {
                incr_nia(t, 4);
            } else {
                incr_nia(t, 2);
            }
        }
        19 => {
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            if (get_acc(t) & ea) != 0 {
                incr_nia(t, 3);
            } else {
                incr_nia(t, 2);
            }
        }
        20 => {
            let ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let mask = iop_g_eaf(t, ea);
            if (get_acc(t) & mask) != 0 {
                incr_nia(t, 3);
            } else {
                incr_nia(t, 2);
            }
        }
        21 | 22 | 23 | 24 => {
            // @LBB/@LBB@/@LBP/@LBP@ — mbit differs: LBB uses 1<<(17-13), LBP 1<<(17-12)
            let at = e == 22 || e == 24; // @LBB@ / @LBP@
            let is_lbp = e >= 23;
            let tbl_ea = iop_msc_long_ea(t, v.df_get(b'a'), v.df_get(b'i') != 0);
            let ea = if at { iop_g_eaf(t, tbl_ea) & 0x3fff_f } else { tbl_ea & 0x3fff_f };
            let mut bce_num = v.df_get(b'b');
            if bce_num == 0 {
                bce_num = get_acc(t) & 0x1f;
            }
            let mst_mbit = if is_lbp { 1u32 << (17 - 12) } else { 1u32 << (17 - 13) };
            if bce_num > 0 && bce_num <= 24 {
                if proc_get(&t.reg_busy_wait, bce_num as usize) != 0
                    || proc_get(&t.reg_halt, bce_num as usize) == 0
                {
                    let st = t.ls32(t.cur_page, 2, 7) | mst_mbit;
                    t.set_ls32(t.cur_page, 2, 7, st);
                    proc_set(&mut t.reg_prog_except, PROC_MSC, 0);
                } else {
                    let saved = t.cur_page;
                    t.cur_page = bce_num as usize;
                    if is_lbp {
                        t.set_ls32(bce_num as usize, 0, 2, ea);
                    } else {
                        t.set_ls32(bce_num as usize, 2, 3, ea); // BASE cell
                    }
                    t.cur_page = saved;
                }
            } else {
                let st = t.ls32(t.cur_page, 2, 7) | mst_mbit;
                t.set_ls32(t.cur_page, 2, 7, st);
                proc_set(&mut t.reg_prog_except, PROC_MSC, 0);
            }
            incr_nia(t, 2);
        }
        25 => {
            match v.df_get(b'd') & 3 {
                0 => {
                    let a = t.reg_prog_except.get32();
                    set_acc(t, a);
                }
                1 => {
                    let a = t.reg_indicator.get32();
                    set_acc(t, a);
                }
                2 => {
                    let a = t.msc.reg_fail_disc.get32();
                    set_acc(t, a);
                }
                _ => {
                    let a = t.reg_busy_wait.get32();
                    set_acc(t, a);
                }
            }
            incr_nia(t, 1);
        }
        26 => {
            let acc = get_acc(t);
            let fd = (t.msc.reg_fail_disc.get32() | (acc >> 27)) & 0x1f;
            t.msc.reg_fail_disc.set32(fd);
            t.msc.fail_disc_seen |= (acc >> 27) & 0x1f;
            incr_nia(t, 1);
        }
        27 => {
            let acc = get_acc(t);
            let mask = (acc >> 27) & 0x1f;
            let fd = t.msc.reg_fail_disc.get32() & !mask;
            t.msc.reg_fail_disc.set32(fd);
            incr_nia(t, 1);
        }
        28 => {
            let st = t.ls32(t.cur_page, 2, 7);
            set_acc(t, st);
            incr_nia(t, 1);
        }
        29 => {
            // @SIO: conflict check, busy OR-in, latch clear for newly-busy BCEs
            let acc = get_acc(t);
            let bw = t.reg_busy_wait.get32();
            let conflict = acc & bw & PROC_ALL_BCE;
            if conflict != 0 {
                let st = t.ls32(t.cur_page, 2, 7) | (1u32 << (17 - 11)) | (1u32 << (17 - 16));
                t.set_ls32(t.cur_page, 2, 7, st);
                proc_set(&mut t.reg_prog_except, PROC_MSC, 0);
            }
            let mut was_busy = [false; 25];
            for p in 1..=24 {
                was_busy[p] = proc_get(&t.reg_busy_wait, p) != 0;
            }
            let nb = bw | acc;
            t.reg_busy_wait.set32(nb);
            for p in 1..=24 {
                if !was_busy[p] && proc_get(&t.reg_busy_wait, p) != 0 {
                    t.bce[p - 1].mia.latch_valid = false;
                    t.bce[p - 1].mia.last_from_latch = false;
                }
            }
            incr_nia(t, 1);
        }
        30 => {
            let acc = get_acc(t);
            let xval = t.ls32(t.cur_page, 0, 3);
            t.set_ls32(t.cur_page, 0, 3, acc & 0x3fff_f);
            set_acc(t, sign_extend(xval, 18) as u32);
            incr_nia(t, 1);
        }
        31 => {
            let ecr = t.ls32(t.cur_page, 2, 6); // ECR cell
            if ecr == 0 {
                incr_nia(t, 1);
            } else {
                let acc = get_acc(t);
                iop_s_eaf(t, ecr + 2, acc);
                let xv = t.ls32(t.cur_page, 0, 3);
                iop_s_eaf(t, ecr + 4, xv);
                let pc = get_pc(t);
                iop_s_eaf(t, ecr + 6, pc + 1);
                let st = t.ls32(t.cur_page, 2, 7);
                let pe_bit = proc_get(&t.reg_prog_except, PROC_MSC);
                iop_s_eaf(t, ecr + 8, st | (pe_bit << 16));
                t.set_ls32(t.cur_page, 2, 7, 0);
                proc_set(&mut t.reg_prog_except, PROC_MSC, 1);
                t.set_ls32(t.cur_page, 2, 6, 0);
                set_nia(t, ecr + 8);
            }
        }
        32 => {
            // @RBI names b-field + ACC low 5 (fixed quirk: field-only reset BCE 0 forever)
            let p = (v.df_get(b'b') + (get_acc(t) & 0x1f)) & 0x1f;
            proc_set(&mut t.reg_indicator, p as usize, 0);
            incr_nia(t, 1);
        }
        33 => {
            let imm = sign_extend(v.df_get(b'i'), 8);
            let mut acc = get_acc(t) as i32;
            let mut xval = t.ls32(t.cur_page, 0, 3);
            if acc == 0 {
                t.set_ls32(t.cur_page, 0, 3, 0);
            } else {
                loop {
                    acc = (acc as u32).wrapping_mul(2) as i32;
                    xval = (xval.wrapping_add(imm as u32)) & 0x3fff_f;
                    if acc & 0x8000_0000u32 as i32 != 0 {
                        break;
                    }
                    if acc == 0 {
                        break;
                    }
                }
                set_acc(t, acc as u32);
                t.set_ls32(t.cur_page, 0, 3, if acc == 0 { 0 } else { xval });
            }
            incr_nia(t, 1);
        }
        34 => {
            let imm = sign_extend(v.df_get(b'i'), 8);
            let result = (get_acc(t).wrapping_add(imm as u32)) & 0x3fff_f;
            t.set_ls32(t.cur_page, 0, 3, result);
            incr_nia(t, 1);
        }
        35 => {
            let imm = sign_extend(v.df_get(b'i'), 8);
            let xval = sign_extend(t.ls32(t.cur_page, 0, 3), 18);
            let result = xval + imm;
            t.set_ls32(t.cur_page, 0, 3, (result as u32) & 0x3fff_f);
            if result <= 0 {
                incr_nia(t, 2);
            } else {
                incr_nia(t, 1);
            }
        }
        36 => {
            let imm = sign_extend(v.df_get(b'i'), 8);
            t.set_ls32(t.cur_page, 0, 3, (imm as u32) & 0x3fff_f);
            incr_nia(t, 1);
        }
        37 => {
            let imm = sign_extend(v.df_get(b'i'), 8);
            let xval = sign_extend(t.ls32(t.cur_page, 0, 3), 18);
            set_acc(t, (xval + imm) as u32);
            incr_nia(t, 1);
        }
        38 => {
            let imm = sign_extend(v.df_get(b'i'), 8);
            let result = get_acc(t).wrapping_add(imm as u32);
            set_acc(t, result);
            incr_nia(t, 1);
        }
        39 => {
            let imm = sign_extend(v.df_get(b'i'), 8);
            let result = (imm as u32).wrapping_sub(get_acc(t));
            set_acc(t, result);
            incr_nia(t, 1);
        }
        40 => {
            let imm = sign_extend(v.df_get(b'i'), 8);
            set_acc(t, imm as u32);
            incr_nia(t, 1);
        }
        41 => {
            let m = get_acc(t) & PROC_ALL_BCE;
            let met = (t.reg_indicator.get32() & m) == m;
            iop_msc_repeat(t, v, met);
        }
        42 => {
            // @RAW: PROC_ALL default — the MSC bit in the mask makes it a full-count delay
            let m = get_acc(t) & PROC_ALL;
            let met = (t.reg_busy_wait.get32() & m) == 0;
            iop_msc_repeat(t, v, met);
        }
        43 => {
            let m = get_acc(t) & PROC_ALL_BCE;
            let met = (t.reg_indicator.get32() & m) != 0;
            iop_msc_repeat(t, v, met);
        }
        44 => {
            let m = get_acc(t) & PROC_ALL_BCE;
            let met = ((!t.reg_busy_wait.get32()) & m) != 0;
            iop_msc_repeat(t, v, met);
        }
        45 => {
            proc_set(&mut t.reg_busy_wait, PROC_MSC, 0);
            let st = t.ls32(t.cur_page, 2, 7) & !1u32;
            t.set_ls32(t.cur_page, 2, 7, st);
            incr_nia(t, 1);
        }
        46 => incr_nia(t, 1),
        47 => {
            let mut il = v.df_get(b'l') & 0xfff;
            if v.df_get(b'I') != 0 {
                let xval = t.ls32(t.cur_page, 0, 3);
                il |= xval & 0xfff;
            }
            let c = t.reg_interrupts.regs[2].get32() | (il << 20);
            t.reg_interrupts.regs[2].set32(c);
            t.msc.reg_int_prog.set32(il);
            if il != 0 {
                t.cpu.int_pending.iop_prog = true;
            }
            incr_nia(t, 1);
        }
        48 => {
            let opx = v.df_get(b'c');
            if opx == 1 {
                let b = t.reg_interrupts.regs[1].get32() | INTB_QUEUE_OVF;
                t.reg_interrupts.regs[1].set32(b);
                t.cpu.int_pending.iop_grp2 = true;
                return; // program loops on this instruction
            }
            if opx == 2 {
                t.reg_halt.set32(0);
                t.reg_busy_wait.set32(0);
                iop_signal_group1(t, INTA_ROS_PAR);
                incr_nia(t, 1);
                return;
            }
            if opx == 3 {
                // Diagnostic 25 error latch: left inert by stock (unmodelled machinery)
                incr_nia(t, 1);
                return;
            }
            proc_set(&mut t.reg_prog_except, PROC_MSC, 1);
            t.set_ls32(t.cur_page, 2, 7, 0); // MST
            let rd = iop_g_eaf(t, STP_MSC_READ);
            iop_s_eaf(t, STP_MSC_WRITE, rd);
            let (p25_00, p25_11, p25_21) = (PROC_SELFTEST, PROC_SELFTEST, PROC_SELFTEST);
            t.store_page[p25_00].regs[0].set32(STP_P25_A0);
            t.store_page[p25_11].regs[1 * 4 + 1].set32(STP_P25_B1);
            t.store_page[p25_21].regs[2 * 4 + 1].set32(STP_P25_C1);
            incr_nia(t, 1);
        }
        _ => unreachable!(),
    }
}

//! `ControlPulseSim` — CPU control-pulse effect simulator, byte-exact port
//! of `ControlPulseSim/ControlPulseSim.c` (Ronald S. Burkey, GPL-2+).
//!
//! Interactive REPL on stdin -> stdout: registers G/WL/B/Y/X/U/S/SQ,
//! 64-word simulated memory (octal), `HELP`/`FILE`/`MEM`/`NEW`/`S`/`TIME`/
//! `QUIT` commands, BR1/BR2 conditional gates, and the implemented control
//! pulses from Blair-Smith AGC MEMO #9. Oracle: stock binary built from the
//! pinned read-only tree (see ragc-tools/NOTES.md, batch 119 / ragc#48
//! rows 7-8). Every upstream quirk is replicated, not fixed:
//! - uppercasing stops at the first whitespace and never strips it;
//! - `NEW` range-checks against DECIMAL 177777 (`Value > 177777`, line 184);
//! - `TIME` error string says "{decimal)";
//! - `HELP` advertises `TPZG`/`TPZG`-family names the dispatcher does not
//!   implement (code matches `TPGZ`), so the shipped .txt tables print
//!   "Unimplemented or unrecognized command." for `TPZG`, `CI`, `NISQ`...
//! - `fgets` 127-byte window splits long lines;
//! - `FILE` chains (never nests); a bad filename message ends "... ..."
//!   while the file-EOF message ends "keyboard." — different strings.
//!
//! The C registers are all `int16_t`: every assignment truncates to i16 and
//! every read goes through C's int promotion (sign-extension) first.

use ragc_tools::Sscan;
use std::io::{Read, Write};

const MEMSIZE: usize = 64;

/// One input source: piped stdin bytes or a `FILE`-included script.
#[derive(PartialEq)]
enum Src {
    Stdin,
    File { data: Vec<u8>, pos: usize },
}

struct Sim {
    g: i16,
    wl: i16,
    b: i16,
    y: i16,
    x: i16,
    s: i16,
    sq: i16,
    carry: i16,
    mem: [i16; MEMSIZE],
    st1: i16,
    st2: i16,
    itime: i16,
    br1: i16,
    br2: i16,
    cond: [u8; 2],
    src: Src,
    stdin: Vec<u8>,
    stdin_pos: usize,
    out: Vec<u8>,
}

/// C `u()`: ones'-complement sum of carry + X + Y with end-around carry,
/// computed in C `int` and returned as C `int` (callers truncate on store).
fn u_carry(carry: i16, x: i16, y: i16) -> i32 {
    let mut result =
        (0o177777 & carry as i32) + (0o177777 & x as i32) + (0o177777 & y as i32);
    if result & 0o200000 != 0 {
        result += 1;
        result &= 0o177777;
    }
    result
}

/// C `printf("%06o", 0177777 & (int)v)` of an int16_t register.
fn o6(v: i16) -> String {
    format!("{:06o}", (v as i32 & 0o177777) as u32)
}

impl Sim {
    fn w(&mut self, s: &str) {
        self.out.extend_from_slice(s.as_bytes());
    }

    /// C `fgets(ss, 128, fin)`: at most 127 bytes, stopping after `\n`.
    /// `None` models the NULL return (EOF, 0 bytes read).
    fn fgets(&mut self) -> Option<Vec<u8>> {
        let (data, pos): (&[u8], &mut usize) = match &mut self.src {
            Src::Stdin => (&self.stdin[..], &mut self.stdin_pos),
            Src::File { data, pos } => (&data[..], pos),
        };
        if *pos >= data.len() {
            return None;
        }
        let start = *pos;
        let end = start + 127.min(data.len() - start);
        let mut chunk = &data[start..end];
        if let Some(i) = chunk.iter().position(|&c| c == b'\n') {
            chunk = &chunk[..=i];
        }
        *pos += chunk.len();
        Some(chunk.to_vec())
    }

    /// C post-fgets transform: truncate at first `\n`; uppercase each byte
    /// until (exclusive of effect) the first whitespace byte seen so far.
    /// Whitespace itself is kept and stops all further uppercasing.
    fn xform(chunk: &[u8]) -> Vec<u8> {
        let mut up = true;
        let mut ss = Vec::with_capacity(chunk.len());
        for &c in chunk {
            if c == b'\n' {
                break;
            }
            if ragc_tools::c_isspace(c) {
                up = false;
                ss.push(c);
            } else {
                ss.push(if up { c.to_ascii_uppercase() } else { c });
            }
        }
        ss
    }

    fn dump(&mut self) {
        self.w(&format!(
            " G={} WL={}  B={}  Y={}  X={}  U={}  S={} SQ={}\n",
            o6(self.g),
            o6(self.wl),
            o6(self.b),
            o6(self.y),
            o6(self.x),
            format!("{:06o}", (u_carry(self.carry, self.x, self.y) as u32) & 0o177777),
            o6(self.s),
            o6(self.sq),
        ));
        self.w(&format!(
            " C={:06o} TIME={},ST1={:o},ST2={:o},BR1={:o},BR2={:o}\n",
            // C `printf("%06o", carry)` of the int16_t promoted to int:
            // bit pattern reinterpreted as unsigned.
            self.carry as i32 as u32,
            self.itime,
            self.st1,
            self.st2,
            self.br1,
            self.br2,
        ));
        for i in 0..MEMSIZE {
            self.w(&format!("{:02o}={} ", i, o6(self.mem[i])));
            if 7 == i % 8 {
                self.w("\n");
            }
        }
        self.w("> ");
    }

    /// One `fgets`+transform cycle incl. C's empty-line skip loop and the
    /// file-EOF -> keyboard fallback. `None` models "read loop broke" (EOF
    /// on stdin), which the caller turns into `Bye!` + exit.
    fn read_command(&mut self) -> Option<Vec<u8>> {
        loop {
            match self.fgets() {
                None => {
                    let closing = std::mem::replace(&mut self.src, Src::Stdin);
                    if let Src::File { .. } = closing {
                        self.w("Control returned to keyboard.\n");
                        continue;
                    }
                    return None;
                }
                Some(chunk) => {
                    let ss = Self::xform(&chunk);
                    if !ss.is_empty() {
                        return Some(ss);
                    }
                }
            }
        }
    }

    fn help(&mut self) {
        for line in [
            "HELP      Displays this menu.",
            "FILE F    Begin taking input from a file F rather than the",
            "          keyboard.  After the file is exhausted, control",
            "          will return to the keyboard.  If the FILE command",
            "          appears within a file already being included by the",
            "          FILE command, then the files will be chained rather",
            "          than nested.",
            "MEM A V   Stores octal value V at octal address A.",
            "NEW V     Start a new instruction, whose octal value is V.",
            "          The 16th bit is the extracode bit.  Note, though,",
            "          that only the address field will be used.",
            "S A       Loads the S register with a memory address.  Usually",
            "          should follow a NEW.",
            "TIME T    Time period (1-12 decimal) in which the control",
            "          pulses occur.",
            "QUIT      Quit from this program.",
            "The following control-pulse names are accepted, but it is not",
            "necessarily true that all of them have been implemented yet:",
            "A2X     B15X    CI      CLXC    DVST    EXT     G2LS    KRPT",
            "L16     L2GD    MONEX   MOUT    NEACOF  NEACON  NISQ    PIFL",
            "PONEX   POUT    PTWOX   R15     R1C     R6      RA      RAD",
            "RB      RB1     RB1F    RB2     RBBK    RC      RCH     RG",
            "RL      RL10BB  RQ      RRPA    RSC     RSCT    RSTRT   RSTSTG",
            "RU      RUS     RZ      ST1     ST2     STAGF   TL15    TMZ",
            "TOV     TPZG    TRSM    TSGN    TSGN2   TSGU    U2BBK   WA",
            "WALS    WB      WCH     WG      WL      WOVR    WQ      WS",
            "WSC     WSQ     WY      WY12    WYD     WZ      Z15     Z16",
            "ZAP     ZIP     ZOUT",
            "The following commands are conditionals (on the BR1 and BR2 flags,",
            "are set by some of the control pulses), causing the following",
            "command to be either accepted or rejected.  The first character",
            "relates to the BR1 flag, and the second to the BR2 flag.  Each flag",
            "can have any of the values 0, 1, or X, meaning that the flag is 0,",
            "or is 1, or that we don't care about it:",
            "00      01      10      11      0X      1X      X0      X1",
        ] {
            self.w(line);
            self.w("\n");
        }
    }

    /// `FILE` dispatch: chain, not nest. `name` is the raw %s bytes.
    fn do_file(&mut self, name: &[u8]) {
        use std::os::unix::ffi::OsStrExt;
        if self.src != Src::Stdin {
            self.w("Closing the already-open input file.\n");
            self.src = Src::Stdin;
        }
        match std::fs::read(std::ffi::OsStr::from_bytes(name)) {
            Ok(data) => {
                self.src = Src::File { data, pos: 0 };
                self.w("Input now being taken from file ");
                self.out.extend_from_slice(name);
                self.w(".\n");
            }
            Err(_) => {
                self.w("Cannot open file ");
                self.out.extend_from_slice(name);
                self.w(".\n");
                self.w("Control returned to keyboard ...\n");
                self.src = Src::Stdin;
            }
        }
    }

    /// `goto DoS` target shared by `S A` and `NEW V`.
    fn do_s(&mut self, address: i32) {
        if address < 0 || address >= MEMSIZE as i32 {
            self.w("The address must be in the range 0-100 (octal).\n");
        } else {
            self.s = address as i16;
            self.g = self.mem[self.s as usize];
        }
    }

    fn run(&mut self) {
        loop {
            self.dump();
            let ss = match self.read_command() {
                Some(ss) => ss,
                None => {
                    self.w("Bye!\n");
                    break;
                }
            };
            self.w("Command: ");
            self.out.extend_from_slice(&ss);
            self.w("\n");
            if ss == b"HELP" {
                self.help();
                continue;
            }
            let mut sc = Sscan::new(&ss);
            if sc.literal(b"FILE") {
                if let Some(name) = sc.str() {
                    self.do_file(name);
                    continue;
                }
            }
            let mut sc = Sscan::new(&ss);
            if sc.literal(b"MEM") {
                if let (Some(a), Some(v)) = (sc.oct(), sc.oct()) {
                    if a < 0 || a >= MEMSIZE as i32 {
                        self.w("The address must be in the range 0-100 (octal).\n");
                    } else if v < 0 || v > 0o177777 {
                        self.w("The value must be in the range 0-177777 (octal).\n");
                    } else {
                        self.mem[a as usize] = v as i16;
                    }
                    continue;
                }
            }
            let mut sc = Sscan::new(&ss);
            if sc.literal(b"NEW") {
                if let Some(v) = sc.oct() {
                    // Upstream compares against DECIMAL 177777, not octal.
                    if v < 0 || v > 177777 {
                        self.w("Instruction codes are in the range 0-177777 (octal).\n");
                    } else {
                        self.g = 0;
                        self.wl = 0;
                        self.y = 0;
                        self.x = 0;
                        self.s = 0;
                        self.carry = 0;
                        self.itime = 0;
                        self.sq = v as i16;
                        self.b = v as i16;
                        self.st1 = 0;
                        self.st2 = 0;
                        self.br1 = 0;
                        self.br2 = 0;
                        let address = v & 0o777;
                        self.do_s(address);
                    }
                    continue;
                }
            }
            let mut sc = Sscan::new(&ss);
            if sc.literal(b"S") {
                if let Some(a) = sc.oct() {
                    self.do_s(a);
                    continue;
                }
            }
            let mut sc = Sscan::new(&ss);
            if sc.literal(b"TIME") {
                if let Some(v) = sc.dec() {
                    if v < 1 || v > 12 {
                        self.w("The time must be in the range 1-12 {decimal).\n");
                    } else {
                        self.itime = v as i16;
                    }
                    continue;
                }
            }
            if matches!(
                ss.as_slice(),
                b"00" | b"01" | b"10" | b"11" | b"0X" | b"X0" | b"1X" | b"X1"
            ) {
                self.cond.copy_from_slice(&ss[..2]);
                continue;
            }
            if ss == b"QUIT" {
                break;
            }
            // Control-pulse dispatch behind the BR1/BR2 conditional gate.
            if self.cond[0] != b'X' && self.cond[0] != b'0' + self.br1 as u8 {
                self.cond = [b'X', b'X'];
                continue;
            }
            if self.cond[1] != b'X' && self.cond[1] != b'0' + self.br2 as u8 {
                self.cond = [b'X', b'X'];
                continue;
            }
            self.cond = [b'X', b'X'];
            let ss = ss.as_slice();
            let mem = |m: &[i16; MEMSIZE], i: usize| m[i];
            // C `l` and `z` and `a` are Mem[1], Mem[5], Mem[0].
            let (a, l, z) = (self.mem[0], self.mem[1], self.mem[5]);
            if ss == b"MONEX" {
                self.x = ((self.x as i32) | 0o177776) as i16;
            } else if ss == b"RL10BB" {
                self.wl = (((self.wl as i32) & !0o1777) | ((self.b as i32) & 0o1777)) as i16;
            } else if ss == b"RA" {
                self.wl = a;
            } else if ss == b"RAD" {
                self.wl = self.g;
            } else if ss == b"RB" {
                self.wl = self.b;
            } else if ss == b"RC" {
                self.wl = !(self.b as i32) as i16;
            } else if ss == b"RG" {
                self.wl = self.g;
            } else if ss == b"RL" {
                self.wl = (((l as i32) & 0o137777) | (0o40000 & ((l as i32) >> 1))) as i16;
            } else if ss == b"RSC" {
                if self.s >= MEMSIZE as i16 {
                    self.w("The address is outside the range of simulated memory.\n");
                } else {
                    self.wl = mem(&self.mem, self.s as usize);
                }
            } else if ss == b"RU" {
                self.wl = u_carry(self.carry, self.x, self.y) as i16;
            } else if ss == b"RZ" {
                self.wl = z;
            } else if ss == b"ST1" {
                self.st1 = 1;
            } else if ss == b"ST2" {
                self.st2 = 1;
            } else if ss == b"TMZ" {
                if self.wl == (0o177777 as i32) as i16 {
                    self.br2 = 1;
                }
            } else if ss == b"TPGZ" {
                if self.g == 0 {
                    self.br2 = 1;
                }
            } else if ss == b"TSGN" {
                self.br1 = (((self.wl as i32) >> 15) & 1) as i16;
            } else if ss == b"TSGN2" {
                self.br2 = (((self.wl as i32) >> 15) & 1) as i16;
            } else if ss == b"WA" {
                self.mem[0] = self.wl;
            } else if ss == b"WB" {
                self.b = self.wl;
            } else if ss == b"WG" {
                let wl = self.wl as i32;
                self.g = match self.s {
                    0o20 => ((0o77777 & (wl >> 1)) | (0o100000 & (wl << 14))) as i16,
                    0o21 => ((0o77777 & (wl >> 1)) | (0o100000 & wl)) as i16,
                    0o22 => ((0o177776 & (wl << 1)) | (1 & (wl >> 14))) as i16,
                    0o23 => (0o177 & (wl >> 7)) as i16,
                    _ => self.wl,
                };
            } else if ss == b"WL" {
                self.mem[1] = self.wl;
            } else if ss == b"WS" {
                self.s = (0o7777 & (self.wl as i32)) as i16;
            } else if ss == b"WSC" {
                if self.s >= MEMSIZE as i16 {
                    self.w("The address is outside the range of simulated memory.\n");
                } else {
                    self.mem[self.s as usize] = self.wl;
                }
            } else if ss == b"WY" {
                self.x = 0;
                self.y = self.wl;
            } else if ss == b"WY12" {
                self.x = 0;
                self.y = (0o7777 & (self.wl as i32)) as i16;
            } else if ss == b"WZ" {
                self.mem[5] = self.wl;
            } else {
                self.w("Unimplemented or unrecognized command.\n");
            }
        }
    }
}

fn main() {
    let mut stdin = Vec::new();
    std::io::stdin().lock().read_to_end(&mut stdin).ok();
    let mut sim = Sim {
        g: 0,
        wl: 0,
        b: 0,
        y: 0,
        x: 0,
        s: 0,
        sq: 0,
        carry: 0,
        mem: [0; MEMSIZE],
        st1: 0,
        st2: 0,
        itime: 0,
        br1: 0,
        br2: 0,
        cond: [b'X', b'X'],
        src: Src::Stdin,
        stdin,
        stdin_pos: 0,
        out: Vec::new(),
    };
    sim.run();
    let mut so = std::io::stdout().lock();
    so.write_all(&sim.out).ok();
    so.flush().ok();
}

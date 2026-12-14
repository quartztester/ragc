//! yaPanel ENet decoder core — port of stock `yaPanel/yaPanel.cpp`
//! (VirtualAGC, pinned tree).  Deterministic tier: TimerEvent RX packet
//! decoder (MDIU latches + MDR select/magnitude digit routing),
//! SendR/SendD/SendP encoders, the leftDown/leftUp widget action
//! machines, the `yaPanel.coordinates` parser (stock i1>i3 swap bug
//! preserved verbatim, yaPanel.cpp:1595-1601), and the render-resize
//! integer math.  Document-skipped: paint compositing, PNG loading,
//! wx event plumbing (GUI precedent).  Field/Graphics/enum tables
//! machine-extracted from the pinned source (byte-verified order).

use crate::halsock::{self, CScanf};

pub const FIELD_NAMES: [&str; 99] = [
    "mdr-digit-1",
    "mdr-digit-2",
    "mdr-digit-3",
    "mdr-digit-4",
    "mdr-digit-5",
    "mdr-digit-6",
    "mdr-digit-7",
    "mdr-power",
    "mdr-power-on",
    "mdr-power-off",
    "mdr-readout",
    "mdr-clear",
    "mdr-enter",
    "mdk-digit-zero",
    "mdk-digit-1",
    "mdk-digit-2",
    "mdk-digit-3",
    "mdk-digit-4",
    "mdk-digit-5",
    "mdk-digit-6",
    "mdk-digit-7",
    "mdk-digit-8",
    "mdk-digit-9",
    "ivi-indicator1-fwd",
    "ivi-indicator1-aft",
    "ivi-indicator2-l",
    "ivi-indicator2-r",
    "ivi-indicator3-up",
    "ivi-indicator3-dn",
    "ivi-digits1-1",
    "ivi-digits1-2",
    "ivi-digits1-3",
    "ivi-digits2-1",
    "ivi-digits2-2",
    "ivi-digits2-3",
    "ivi-digits3-1",
    "ivi-digits3-2",
    "ivi-digits3-3",
    "ivi-rotary1",
    "ivi-rotary2",
    "ivi-rotary3",
    "ivi-rotary1-aft",
    "ivi-rotary1-fwd",
    "ivi-rotary2-l",
    "ivi-rotary2-r",
    "ivi-rotary3-dn",
    "ivi-rotary3-up",
    "pcdp-indicator-comp",
    "pcdp-indicator-malf",
    "pcdp-power",
    "pcdp-rotary",
    "pcdp-start",
    "pcdp-reset",
    "pcdp-power-on",
    "pcdp-power-off",
    "pcdp-rotary-rndz",
    "pcdp-rotary-ctchup",
    "pcdp-rotary-asc",
    "pcdp-rotary-pre-ln",
    "pcdp-rotary-td",
    "pcdp-rotary-pre-re-ent",
    "trs-et-toggle1",
    "trs-et-toggle2",
    "trs-et-rotary",
    "trs-et-digit-1",
    "trs-et-digit-2",
    "trs-et-digit-3",
    "trs-et-digit-4",
    "trs-et-toggle1-stby",
    "trs-et-toggle1-stop",
    "trs-et-toggle2-up",
    "trs-et-toggle2-dn",
    "trs-et-rotary-decr-3",
    "trs-et-rotary-decr-2",
    "trs-et-rotary-decr-1",
    "trs-et-rotary-0",
    "trs-et-rotary-incr-1",
    "trs-et-rotary-incr-2",
    "trs-et-rotary-incr-3",
    "trs-metdc-toggle",
    "trs-metdc-rotary",
    "trs-metdc-digit-1",
    "trs-metdc-digit-2",
    "trs-metdc-digit-3",
    "trs-metdc-digit-4",
    "trs-metdc-digit-5",
    "trs-metdc-digit-6",
    "trs-metdc-digit-7",
    "trs-metdc-toggle-start",
    "trs-metdc-toggle-stop",
    "trs-metdc-rotary-decr-3",
    "trs-metdc-rotary-decr-2",
    "trs-metdc-rotary-decr-1",
    "trs-metdc-rotary-0",
    "trs-metdc-rotary-incr-1",
    "trs-metdc-rotary-incr-2",
    "trs-metdc-rotary-incr-3",
    "trs-ac-hands",
    "trs-ac-set",
];

pub const GRAPHIC_NAMES: [&str; 97] = [
    "dummy",
    "ivi-rotary-middle.png",
    "ivi-rotary-right.png",
    "ivi-rotary-left.png",
    "ivi-disp-digit-blank.png",
    "ivi-disp-digit-0.png",
    "ivi-disp-digit-1.png",
    "ivi-disp-digit-2.png",
    "ivi-disp-digit-3.png",
    "ivi-disp-digit-4.png",
    "ivi-disp-digit-5.png",
    "ivi-disp-digit-6.png",
    "ivi-disp-digit-7.png",
    "ivi-disp-digit-8.png",
    "ivi-disp-digit-9.png",
    "ivi-indicator1-aft-off.png",
    "ivi-indicator1-aft-on.png",
    "ivi-indicator1-fwd-off.png",
    "ivi-indicator1-fwd-on.png",
    "ivi-indicator2-l-off.png",
    "ivi-indicator2-l-on.png",
    "ivi-indicator2-r-off.png",
    "ivi-indicator2-r-on.png",
    "ivi-indicator3-up-off.png",
    "ivi-indicator3-up-on.png",
    "ivi-indicator3-dn-off.png",
    "ivi-indicator3-dn-on.png",
    "mdk-digit-zero-pressed.png",
    "mdk-digit-1-pressed.png",
    "mdk-digit-2-pressed.png",
    "mdk-digit-3-pressed.png",
    "mdk-digit-4-pressed.png",
    "mdk-digit-5-pressed.png",
    "mdk-digit-6-pressed.png",
    "mdk-digit-7-pressed.png",
    "mdk-digit-8-pressed.png",
    "mdk-digit-9-pressed.png",
    "mdr-clear-pressed.png",
    "mdr-enter-pressed.png",
    "mdr-readout-pressed.png",
    "mdr-disp-digit-blank.png",
    "mdr-disp-digit-0.png",
    "mdr-disp-digit-1.png",
    "mdr-disp-digit-2.png",
    "mdr-disp-digit-3.png",
    "mdr-disp-digit-4.png",
    "mdr-disp-digit-5.png",
    "mdr-disp-digit-6.png",
    "mdr-disp-digit-7.png",
    "mdr-disp-digit-8.png",
    "mdr-disp-digit-9.png",
    "pcdp-rotary-0.png",
    "pcdp-rotary-1.png",
    "pcdp-rotary-2.png",
    "pcdp-rotary-3.png",
    "pcdp-rotary-4.png",
    "pcdp-rotary-5.png",
    "pcdp-rotary-6.png",
    "pcdp-rotary-7.png",
    "pcdp-start-pressed.png",
    "pcdp-reset-pressed.png",
    "pcdp-indicator-comp-on.png",
    "pcdp-indicator-comp-off.png",
    "pcdp-indicator-malf-on.png",
    "pcdp-indicator-malf-off.png",
    "toggle-middle.png",
    "toggle-up.png",
    "toggle-down.png",
    "trs-ac-hands-hours.png",
    "trs-ac-hands-minutes.png",
    "trs-ac-hands-seconds.png",
    "trs-ac-set-pressed.png",
    "trs-et-rotary-middle.png",
    "trs-et-rotary-right1.png",
    "trs-et-rotary-right2.png",
    "trs-et-rotary-right3.png",
    "trs-et-rotary-left1.png",
    "trs-et-rotary-left2.png",
    "trs-et-rotary-left3.png",
    "trs-metdc-rotary-middle.png",
    "trs-metdc-rotary-right1.png",
    "trs-metdc-rotary-right2.png",
    "trs-metdc-rotary-right3.png",
    "trs-metdc-rotary-left1.png",
    "trs-metdc-rotary-left2.png",
    "trs-metdc-rotary-left3.png",
    "trs-disp-digit-blank.png",
    "trs-disp-digit-0.png",
    "trs-disp-digit-1.png",
    "trs-disp-digit-2.png",
    "trs-disp-digit-3.png",
    "trs-disp-digit-4.png",
    "trs-disp-digit-5.png",
    "trs-disp-digit-6.png",
    "trs-disp-digit-7.png",
    "trs-disp-digit-8.png",
    "trs-disp-digit-9.png",
];


/// GraphicIndex_t values (indices into GRAPHIC_NAMES).
pub const GI_NONE: i32 = 0; // dummy
pub const IVI_ROTARY_MIDDLE: i32 = 1; // ivi-rotary-middle.png
pub const TOGGLE_UP: i32 = 66; // toggle-up.png
pub const TOGGLE_MIDDLE: i32 = 65; // toggle-middle.png
pub const TOGGLE_DOWN: i32 = 67; // toggle-down.png
pub const IVI_DISP_DIGIT_BLANK: i32 = 4; // ivi-disp-digit-blank.png
pub const IVI_DISP_DIGIT_0: i32 = 5; // ivi-disp-digit-0.png
pub const MDR_DISP_DIGIT_BLANK: i32 = 40; // mdr-disp-digit-blank.png
pub const MDR_DISP_DIGIT_0: i32 = 41; // mdr-disp-digit-0.png
pub const TRS_DISP_DIGIT_BLANK: i32 = 86; // trs-disp-digit-blank.png
pub const TRS_DISP_DIGIT_0: i32 = 87; // trs-disp-digit-0.png
pub const PCDP_ROTARY_5: i32 = 56; // pcdp-rotary-5.png

// FieldIndex_t (aliases resolved to their aliased value)
pub const MDR_DIGIT_1: usize = 0;
pub const MDR_DIGIT_2: usize = 1;
pub const MDR_DIGIT_3: usize = 2;
pub const MDR_DIGIT_4: usize = 3;
pub const MDR_DIGIT_5: usize = 4;
pub const MDR_DIGIT_6: usize = 5;
pub const MDR_DIGIT_7: usize = 6;
pub const MDR_POWER: usize = 7;
pub const MDR_POWER_ON: usize = 8;
pub const MDR_POWER_OFF: usize = 9;
pub const MDR_READOUT: usize = 10;
pub const MDR_CLEAR: usize = 11;
pub const MDR_ENTER: usize = 12;
pub const MDK_DIGIT_ZERO: usize = 13;
pub const MDK_DIGIT_1: usize = 14;
pub const MDK_DIGIT_2: usize = 15;
pub const MDK_DIGIT_3: usize = 16;
pub const MDK_DIGIT_4: usize = 17;
pub const MDK_DIGIT_5: usize = 18;
pub const MDK_DIGIT_6: usize = 19;
pub const MDK_DIGIT_7: usize = 20;
pub const MDK_DIGIT_8: usize = 21;
pub const MDK_DIGIT_9: usize = 22;
pub const IVI_INDICATOR1_FWD: usize = 23;
pub const IVI_INDICATOR1_AFT: usize = 24;
pub const IVI_INDICATOR2_L: usize = 25;
pub const IVI_INDICATOR2_R: usize = 26;
pub const IVI_INDICATOR3_UP: usize = 27;
pub const IVI_INDICATOR3_DN: usize = 28;
pub const IVI_DIGITS1_1: usize = 29;
pub const IVI_DIGITS1_2: usize = 30;
pub const IVI_DIGITS1_3: usize = 31;
pub const IVI_DIGITS2_1: usize = 32;
pub const IVI_DIGITS2_2: usize = 33;
pub const IVI_DIGITS2_3: usize = 34;
pub const IVI_DIGITS3_1: usize = 35;
pub const IVI_DIGITS3_2: usize = 36;
pub const IVI_DIGITS3_3: usize = 37;
pub const IVI_ROTARY1: usize = 38;
pub const IVI_ROTARY2: usize = 39;
pub const IVI_ROTARY3: usize = 40;
pub const IVI_ROTARY1_AFT: usize = 41;
pub const IVI_ROTARY1_FWD: usize = 42;
pub const IVI_ROTARY2_L: usize = 43;
pub const IVI_ROTARY2_R: usize = 44;
pub const IVI_ROTARY3_DN: usize = 45;
pub const IVI_ROTARY3_UP: usize = 46;
pub const PCDP_INDICATOR_COMP: usize = 47;
pub const PCDP_INDICATOR_MALF: usize = 48;
pub const PCDP_POWER: usize = 49;
pub const PCDP_ROTARY: usize = 50;
pub const PCDP_START: usize = 51;
pub const PCDP_RESET: usize = 52;
pub const PCDP_POWER_ON: usize = 53;
pub const PCDP_POWER_OFF: usize = 54;
pub const PCDP_ROTARY_RNDZ: usize = 55;
pub const PCDP_ROTARY_CTCHUP: usize = 56;
pub const PCDP_ROTARY_ASC: usize = 57;
pub const PCDP_ROTARY_PRE_LN: usize = 58;
pub const PCDP_ROTARY_TD: usize = 59;
pub const PCDP_ROTARY_PRE_RE_ENT: usize = 60;
pub const TRS_ET_TOGGLE1: usize = 61;
pub const TRS_ET_TOGGLE2: usize = 62;
pub const TRS_ET_ROTARY: usize = 63;
pub const TRS_ET_DIGIT_1: usize = 64;
pub const TRS_ET_DIGIT_2: usize = 65;
pub const TRS_ET_DIGIT_3: usize = 66;
pub const TRS_ET_DIGIT_4: usize = 67;
pub const TRS_ET_TOGGLE1_STBY: usize = 68;
pub const TRS_ET_TOGGLE1_STOP: usize = 69;
pub const TRS_ET_TOGGLE2_UP: usize = 70;
pub const TRS_ET_TOGGLE2_DN: usize = 71;
pub const TRS_ET_ROTARY_DECR_3: usize = 72;
pub const TRS_ET_ROTARY_DECR_2: usize = 73;
pub const TRS_ET_ROTARY_DECR_1: usize = 74;
pub const TRS_ET_ROTARY_0: usize = 75;
pub const TRS_ET_ROTARY_INCR_1: usize = 76;
pub const TRS_ET_ROTARY_INCR_2: usize = 77;
pub const TRS_ET_ROTARY_INCR_3: usize = 78;
pub const TRS_METDC_TOGGLE: usize = 79;
pub const TRS_METDC_ROTARY: usize = 80;
pub const TRS_METDC_DIGIT_1: usize = 81;
pub const TRS_METDC_DIGIT_2: usize = 82;
pub const TRS_METDC_DIGIT_3: usize = 83;
pub const TRS_METDC_DIGIT_4: usize = 84;
pub const TRS_METDC_DIGIT_5: usize = 85;
pub const TRS_METDC_DIGIT_6: usize = 86;
pub const TRS_METDC_DIGIT_7: usize = 87;
pub const TRS_METDC_TOGGLE_START: usize = 88;
pub const TRS_METDC_TOGGLE_STOP: usize = 89;
pub const TRS_METDC_ROTARY_DECR_3: usize = 90;
pub const TRS_METDC_ROTARY_DECR_2: usize = 91;
pub const TRS_METDC_ROTARY_DECR_1: usize = 92;
pub const TRS_METDC_ROTARY_0: usize = 93;
pub const TRS_METDC_ROTARY_INCR_1: usize = 94;
pub const TRS_METDC_ROTARY_INCR_2: usize = 95;
pub const TRS_METDC_ROTARY_INCR_3: usize = 96;
pub const TRS_AC_HANDS: usize = 97;
pub const TRS_AC_SET: usize = 98;


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldType {
    None = 0,
    In = 1,
    Out = 2,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub ftype: FieldType,
    pub x: i32,
    pub y: i32,
    pub state: i32,
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

impl Field {
    fn new() -> Self {
        Field { ftype: FieldType::None, x: 0, y: 0, state: 0, left: 0, right: 0, top: 0, bottom: 0 }
    }
}

/// Stock `Fields[]` + `wxImagePanel` peripheral state.
pub struct Panel {
    pub background_width: i32,
    pub background_height: i32,
    pub fields: Vec<Field>,
    pub widget_index: i32,
    /// Scaled canvas size (render() result; -1 before first render).
    pub w: i32,
    pub h: i32,
    pub verbosity: i32,
    // yaPanel.cpp:548-553.
    pub instruction_count: u64,
    pub mdr_power: i32,
    pub mdk_key_buffer: i32,
    pub mdr_display_drive: i32,
    pub mdr_select1: i32,
    pub mdr_select2: i32,
    pub mdr_select4: i32,
    pub mdr_magnitude1: i32,
    pub mdr_magnitude2: i32,
    pub mdr_magnitude4: i32,
    pub mdr_magnitude8: i32,
    /// Deterministic subset of stock stderr (Verbosity): the three
    /// decoder lines at yaPanel.cpp:783-792.  The address/port-bearing
    /// RECEIVE/connect lines are transport noise (see NOTES).
    pub vlog: Vec<String>,
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

impl Panel {
    /// Field defaults from the wxImagePanel constructor
    /// (yaPanel.cpp:850-868).
    pub fn new() -> Self {
        let mut p = Panel {
            background_width: 0,
            background_height: 0,
            fields: (0..FIELD_NAMES.len()).map(|_| Field::new()).collect(),
            widget_index: -1,
            w: -1,
            h: -1,
            verbosity: 0,
            instruction_count: 0,
            mdr_power: 0,
            mdk_key_buffer: -1,
            mdr_display_drive: 0,
            mdr_select1: 0,
            mdr_select2: 0,
            mdr_select4: 0,
            mdr_magnitude1: 0,
            mdr_magnitude2: 0,
            mdr_magnitude4: 0,
            mdr_magnitude8: 0,
            vlog: Vec::new(),
        };
        p.fields[MDR_POWER].state = TOGGLE_DOWN;
        p.fields[IVI_ROTARY1].state = IVI_ROTARY_MIDDLE;
        p.fields[IVI_ROTARY2].state = IVI_ROTARY_MIDDLE;
        p.fields[IVI_ROTARY3].state = IVI_ROTARY_MIDDLE;
        p.fields[IVI_INDICATOR1_AFT].state = 15; // ivi-indicator1-aft-off
        p.fields[IVI_INDICATOR1_FWD].state = 17; // ivi-indicator1-fwd-off
        p.fields[IVI_INDICATOR2_L].state = 19; // ivi-indicator2-l-off
        p.fields[IVI_INDICATOR2_R].state = 21; // ivi-indicator2-r-off
        p.fields[IVI_INDICATOR3_UP].state = 23; // ivi-indicator3-up-off
        p.fields[IVI_INDICATOR3_DN].state = 25; // ivi-indicator3-dn-off
        p.fields[PCDP_POWER].state = TOGGLE_DOWN;
        p.fields[PCDP_ROTARY].state = PCDP_ROTARY_5;
        p.fields[PCDP_INDICATOR_COMP].state = 62; // pcdp-indicator-comp-off
        p.fields[PCDP_INDICATOR_MALF].state = 64; // pcdp-indicator-malf-off
        p.fields[TRS_ET_TOGGLE1].state = TOGGLE_MIDDLE;
        p.fields[TRS_ET_TOGGLE2].state = TOGGLE_MIDDLE;
        p.fields[TRS_ET_ROTARY].state = 72; // trs-et-rotary-middle
        p.fields[TRS_METDC_TOGGLE].state = TOGGLE_MIDDLE;
        p.fields[TRS_METDC_ROTARY].state = 79; // trs-metdc-rotary-middle
        p
    }

    // ---- SendR/SendD/SendP encoders (yaPanel.cpp:642-672) ----
    // NOTE: stock TimerEvent's "S %lu" branch is EMPTY (yaPanel.cpp:737),
    // so InstructionCount is never updated and every Send stamp is 0.
    // Faithfully preserved.

    pub fn send_packet(&self, pkt: &str, out: &mut dyn FnMut(&str)) {
        out(pkt);
    }

    pub fn send_r(&self, x: f64, out: &mut dyn FnMut(&str)) {
        let pkt = format!("R {:.6}", x); // sprintf "R %lf"
        self.send_packet(&pkt, out);
    }

    pub fn send_d(&self, yx: i32, b: i32, out: &mut dyn FnMut(&str)) {
        // sprintf "D%02o%1o %lu"
        let pkt = format!("D{:02o}{:o} {}", yx as u32, (b as u32) & 7, self.instruction_count);
        self.send_packet(&pkt, out);
    }

    pub fn send_p(&self, yx: i32, d: i32, out: &mut dyn FnMut(&str)) {
        // sprintf "P%02o %09o %lu"
        let pkt = format!("P{:02o} {:09o} {}", yx as u32, d as u32, self.instruction_count);
        self.send_packet(&pkt, out);
    }

    // ---- TimerEvent RX decoder (yaPanel.cpp:728-812) ----

    /// One received host packet.  Returns ReRender.
    pub fn on_host_packet(&mut self, data: &str, out: &mut dyn FnMut(&str)) -> bool {
        if halsock::panel_parse_r(data).is_some() {
            return false; // empty branch (yaPanel.cpp:733-736)
        }
        if halsock::panel_parse_s(data).is_some() {
            return false; // empty branch (yaPanel.cpp:737-740)
        }
        if let Some((yx, d, _c)) = halsock::panel_parse_p(data) {
            if self.mdr_power == 0 {
                return false;
            }
            if yx == 0o40 {
                self.mdk_key_buffer = -1;
                self.send_d(0o01, 0, out); // MDIU key-buffer status
                self.send_d(0o02, 0, out); // MDIU ENTER-key latch
                self.send_d(0o03, 0, out); // MDIU READOUT-key latch
                self.send_d(0o04, 0, out); // MDIU CLEAR-key latch
            } else if yx == 0o41 {
                self.mdr_display_drive = d;
                return self.mdr_display_digit();
            } else if yx == 0o50 {
                self.mdr_select1 = if d != 0 { 1 } else { 0 };
            } else if yx == 0o51 {
                self.mdr_select2 = if d != 0 { 2 } else { 0 };
            } else if yx == 0o52 {
                self.mdr_select4 = if d != 0 { 4 } else { 0 };
            } else if yx == 0o30 {
                self.mdr_magnitude1 = if d != 0 { 1 } else { 0 };
                return self.mdr_display_digit();
            } else if yx == 0o31 {
                self.mdr_magnitude2 = if d != 0 { 2 } else { 0 };
                return self.mdr_display_digit();
            } else if yx == 0o32 {
                self.mdr_magnitude4 = if d != 0 { 4 } else { 0 };
                return self.mdr_display_digit();
            } else if yx == 0o33 {
                self.mdr_magnitude8 = if d != 0 { 8 } else { 0 };
                return self.mdr_display_digit();
            }
        }
        false
    }

    /// The `MdrDisplayDigit:` label (yaPanel.cpp:768-793).  Stock reads
    /// a possibly-uninitialised `Magnitude` on the Select>=7 verbosity
    /// branch (UB); we print 0 there and goldens avoid that corner
    /// (documented in NOTES).
    pub fn mdr_display_digit(&mut self) -> bool {
        let select = self.mdr_select1 | self.mdr_select2 | self.mdr_select4;
        if select < 7 {
            if self.mdr_display_drive != 0 {
                let mut magnitude = self.mdr_magnitude1
                    | self.mdr_magnitude2
                    | self.mdr_magnitude4
                    | self.mdr_magnitude8;
                if magnitude > 9 {
                    magnitude = -1;
                }
                self.fields[MDR_DIGIT_1 + select as usize].state = MDR_DISP_DIGIT_0 + magnitude;
                if self.verbosity > 0 {
                    self.vlog.push(format!("Display {} -> {}", select, magnitude));
                }
                return true;
            } else if self.verbosity > 0 {
                self.vlog.push("Display drive is off.".to_string());
            }
        } else if self.verbosity > 0 {
            self.vlog.push(format!("Select/Magnitude out of range {}/0.", select));
        }
        false
    }

    /// ClearMdrDisplay (yaPanel.cpp:906-917).
    pub fn clear_mdr_display(&mut self) {
        self.mdr_select1 = 0;
        self.mdr_select2 = 0;
        self.mdr_select4 = 0;
        self.mdr_magnitude1 = 0;
        self.mdr_magnitude2 = 0;
        self.mdr_magnitude4 = 0;
        self.mdr_magnitude8 = 0;
        for i in 0..7 {
            self.fields[MDR_DIGIT_1 + i].state = MDR_DISP_DIGIT_BLANK;
        }
    }

    // ---- leftDown action machine (yaPanel.cpp:921-1304) ----
    // ButtonIsPressed()/render() internals are pure drawing — skipped.

    pub fn left_down(&mut self, mouse_x: i32, mouse_y: i32, out: &mut dyn FnMut(&str)) -> bool {
        let (width, height) = (self.w, self.h);
        let x = (self.background_width * mouse_x + width / 2) / width;
        let y = (self.background_height * mouse_y + height / 2) / height;
        let mut i = 0usize;
        while i < self.fields.len() {
            let f = &self.fields[i];
            if f.ftype == FieldType::In
                && x >= f.left
                && x <= f.right
                && y >= f.top
                && y <= f.bottom
            {
                break;
            }
            i += 1;
        }
        let mut re_render = false;
        if i < self.fields.len() {
            self.widget_index = i as i32;
            match i {
                MDK_DIGIT_ZERO..=MDK_DIGIT_9 => {
                    if self.mdr_power != 0 {
                        if self.mdk_key_buffer == -1 {
                            self.mdk_key_buffer = i as i32 - MDK_DIGIT_ZERO as i32;
                            let k = self.mdk_key_buffer;
                            self.send_p(0o43, k, out);
                            self.send_d(0o01, 1, out);
                        }
                    }
                }
                MDR_READOUT => {
                    if self.mdr_power != 0 {
                        self.send_d(0o03, 1, out);
                    }
                }
                MDR_CLEAR => {
                    if self.mdr_power != 0 {
                        self.send_d(0o04, 1, out);
                        self.clear_mdr_display();
                        re_render = true;
                    }
                }
                MDR_ENTER => {
                    if self.mdr_power != 0 {
                        self.send_d(0o02, 1, out);
                    }
                }
                PCDP_START | PCDP_RESET | TRS_AC_SET => {
                    // ButtonIsPressed() drawing only.
                }
                MDR_POWER_ON => {
                    re_render = true;
                    self.fields[MDR_POWER].state = TOGGLE_UP;
                    self.mdr_power = 1;
                }
                MDR_POWER_OFF => {
                    re_render = true;
                    self.fields[MDR_POWER].state = TOGGLE_DOWN;
                    self.clear_mdr_display();
                    self.mdr_power = 0;
                    self.mdk_key_buffer = -1;
                    self.send_d(0o01, 0, out);
                    self.send_d(0o02, 0, out);
                    self.send_d(0o03, 0, out);
                    self.send_d(0o04, 0, out);
                }
                PCDP_POWER_ON => {
                    re_render = true;
                    self.fields[PCDP_POWER].state = TOGGLE_UP;
                }
                PCDP_POWER_OFF => {
                    re_render = true;
                    self.fields[PCDP_POWER].state = TOGGLE_DOWN;
                }
                TRS_ET_TOGGLE1_STBY => {
                    re_render = true;
                    self.fields[TRS_ET_TOGGLE1].state = TOGGLE_UP;
                }
                TRS_ET_TOGGLE1_STOP => {
                    re_render = true;
                    self.fields[TRS_ET_TOGGLE1].state = TOGGLE_DOWN;
                }
                TRS_ET_TOGGLE2_UP => {
                    re_render = true;
                    self.fields[TRS_ET_TOGGLE2].state = TOGGLE_UP;
                }
                TRS_ET_TOGGLE2_DN => {
                    re_render = true;
                    self.fields[TRS_ET_TOGGLE2].state = TOGGLE_DOWN;
                }
                TRS_METDC_TOGGLE_START => {
                    re_render = true;
                    self.fields[TRS_METDC_TOGGLE].state = TOGGLE_UP;
                }
                TRS_METDC_TOGGLE_STOP => {
                    re_render = true;
                    self.fields[TRS_METDC_TOGGLE].state = TOGGLE_DOWN;
                }
                IVI_ROTARY1_AFT => {
                    re_render = true;
                    self.fields[IVI_ROTARY1].state = 3; // ivi-rotary-left
                }
                IVI_ROTARY1_FWD => {
                    re_render = true;
                    self.fields[IVI_ROTARY1].state = 2; // ivi-rotary-right
                }
                IVI_ROTARY2_L => {
                    re_render = true;
                    self.fields[IVI_ROTARY2].state = 3;
                }
                IVI_ROTARY2_R => {
                    re_render = true;
                    self.fields[IVI_ROTARY2].state = 2;
                }
                IVI_ROTARY3_DN => {
                    re_render = true;
                    self.fields[IVI_ROTARY3].state = 3;
                }
                IVI_ROTARY3_UP => {
                    re_render = true;
                    self.fields[IVI_ROTARY3].state = 2;
                }
                PCDP_ROTARY_RNDZ => {
                    re_render = true;
                    self.fields[PCDP_ROTARY].state = 51; // pcdp-rotary-0
                }
                PCDP_ROTARY_TD => {
                    re_render = true;
                    self.fields[PCDP_ROTARY].state = 52; // pcdp-rotary-1
                }
                PCDP_ROTARY_PRE_RE_ENT => {
                    re_render = true;
                    self.fields[PCDP_ROTARY].state = 53; // pcdp-rotary-2
                }
                PCDP_ROTARY_PRE_LN => {
                    re_render = true;
                    self.fields[PCDP_ROTARY].state = 56; // pcdp-rotary-5
                }
                PCDP_ROTARY_ASC => {
                    re_render = true;
                    self.fields[PCDP_ROTARY].state = 57; // pcdp-rotary-6
                }
                PCDP_ROTARY_CTCHUP => {
                    re_render = true;
                    self.fields[PCDP_ROTARY].state = 58; // pcdp-rotary-7
                }
                TRS_ET_ROTARY_0 => {
                    re_render = true;
                    self.fields[TRS_ET_ROTARY].state = 72;
                }
                TRS_ET_ROTARY_INCR_1 => {
                    re_render = true;
                    self.fields[TRS_ET_ROTARY].state = 73;
                }
                TRS_ET_ROTARY_INCR_2 => {
                    re_render = true;
                    self.fields[TRS_ET_ROTARY].state = 74;
                }
                TRS_ET_ROTARY_INCR_3 => {
                    re_render = true;
                    self.fields[TRS_ET_ROTARY].state = 75;
                }
                TRS_ET_ROTARY_DECR_1 => {
                    re_render = true;
                    self.fields[TRS_ET_ROTARY].state = 76;
                }
                TRS_ET_ROTARY_DECR_2 => {
                    re_render = true;
                    self.fields[TRS_ET_ROTARY].state = 77;
                }
                TRS_ET_ROTARY_DECR_3 => {
                    re_render = true;
                    self.fields[TRS_ET_ROTARY].state = 78;
                }
                TRS_METDC_ROTARY_0 => {
                    re_render = true;
                    self.fields[TRS_METDC_ROTARY].state = 79;
                }
                TRS_METDC_ROTARY_INCR_1 => {
                    re_render = true;
                    self.fields[TRS_METDC_ROTARY].state = 80;
                }
                TRS_METDC_ROTARY_INCR_2 => {
                    re_render = true;
                    self.fields[TRS_METDC_ROTARY].state = 81;
                }
                TRS_METDC_ROTARY_INCR_3 => {
                    re_render = true;
                    self.fields[TRS_METDC_ROTARY].state = 82;
                }
                TRS_METDC_ROTARY_DECR_1 => {
                    re_render = true;
                    self.fields[TRS_METDC_ROTARY].state = 83;
                }
                TRS_METDC_ROTARY_DECR_2 => {
                    re_render = true;
                    self.fields[TRS_METDC_ROTARY].state = 84;
                }
                TRS_METDC_ROTARY_DECR_3 => {
                    re_render = true;
                    self.fields[TRS_METDC_ROTARY].state = 85;
                }
                _ => {}
            };
        } else {
            self.widget_index = self.fields.len() as i32; // C loop-exhaustion value
        }
        re_render
    }

    /// leftUp spring-back (yaPanel.cpp:1347-1363).
    pub fn left_up(&mut self) -> bool {
        if self.widget_index >= 0 {
            self.fields[TRS_ET_TOGGLE1].state = TOGGLE_MIDDLE;
            self.fields[TRS_ET_TOGGLE2].state = TOGGLE_MIDDLE;
            self.fields[TRS_METDC_TOGGLE].state = TOGGLE_MIDDLE;
            self.fields[IVI_ROTARY1].state = IVI_ROTARY_MIDDLE;
            self.fields[IVI_ROTARY2].state = IVI_ROTARY_MIDDLE;
            self.fields[IVI_ROTARY3].state = IVI_ROTARY_MIDDLE;
            return true;
        }
        false
    }

    /// render() aspect-ratio math (yaPanel.cpp:1407-1434, the
    /// deterministic integer part before the drawing calls).
    pub fn render_resize(&mut self, dc_w: i32, dc_h: i32) -> bool {
        let mut neww = dc_w;
        let mut newh = dc_h;
        if self.background_width * newh > neww * self.background_height {
            newh = (neww * self.background_height) / self.background_width;
        } else {
            neww = (newh * self.background_width) / self.background_height;
        }
        if neww != self.w || newh != self.h {
            self.w = neww;
            self.h = newh;
            return true; // rescale happened (drawing tier)
        }
        false
    }

    // ---- yaPanel.coordinates parser (yaPanel.cpp:1565-1643) ----

    pub fn parse_coordinates(&mut self, text: &str) {
        for line in text.split('\n') {
            if self.sscanf_count(line, 4) == 5 {
                let name = self.name_of(line);
                let v = self.ints_of(line);
                let (mut i1, mut i2, mut i3, mut i4) = (v[0], v[1], v[2], v[3]);
                if i2 < 0 {
                    i2 += self.background_height - 1;
                }
                if i4 < 0 {
                    i4 += self.background_height - 1;
                }
                if i1 > i3 {
                    // STOCK SWAP BUG (yaPanel.cpp:1596-1601) preserved:
                    // `i = i1; i1 = i3; i3 = i1;` leaves i3 == i1.
                    let _i = i1;
                    i1 = i3;
                    i3 = i1;
                }
                if i2 > i4 {
                    let i = i2;
                    i2 = i4;
                    i4 = i;
                }
                if let Some(f) = self.lookup_mut(&name) {
                    f.ftype = FieldType::In;
                    f.left = i1;
                    f.top = i2;
                    f.right = i3;
                    f.bottom = i4;
                }
            } else if self.sscanf_count(line, 2) == 3 {
                let name = self.name_of(line);
                let v = self.ints_of(line);
                let (i1, mut i2) = (v[0], v[1]);
                if name == "size" {
                    self.background_width = i1;
                    self.background_height = i2;
                    continue;
                }
                if i2 < 0 {
                    i2 += self.background_height - 1;
                }
                if let Some(f) = self.lookup_mut(&name) {
                    f.ftype = FieldType::Out;
                    f.x = i1;
                    f.y = i2;
                }
            }
        }
    }

    fn lookup_mut(&mut self, name: &str) -> Option<&mut Field> {
        let idx = FIELD_NAMES.iter().position(|&n| n == name)?;
        Some(&mut self.fields[idx])
    }

    /// Number of assignments stock sscanf("%40s%d...", NAME_FIELD_WIDTH)
    /// would make on this line.
    fn sscanf_count(&self, line: &str, nints: usize) -> usize {
        let mut f = CScanf::new(line.as_bytes());
        if f.scan_name40().is_none() {
            return 0;
        }
        let mut n = 1;
        for _ in 0..nints {
            f.skip_ws_pub();
            match f.scan_dec_pub() {
                Some(_) => n += 1,
                None => break,
            }
        }
        n
    }

    fn name_of(&self, line: &str) -> String {
        let mut f = CScanf::new(line.as_bytes());
        f.scan_name40().unwrap_or_default()
    }

    fn ints_of(&self, line: &str) -> Vec<i32> {
        let mut f = CScanf::new(line.as_bytes());
        f.scan_name40();
        let mut v = Vec::new();
        loop {
            f.skip_ws_pub();
            match f.scan_dec_pub() {
                Some(x) => v.push(x),
                None => break,
            }
        }
        v
    }
}

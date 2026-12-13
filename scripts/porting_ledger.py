#!/usr/bin/env python3
"""Generate docs/PORTING_LEDGER.md: the machine-checkable routine inventory
for Luminary 131 and Comanche 055 plus ported/verified statuses.

Counting rule (a "routine entry" label):
  a label in PAL column 1 whose line carries a PAL instruction mnemonic in
  column 2 (real opcodes, not pseudo-ops like EQU/CONSTANT/DEC/OCT/EVEN and
  not label-only lines). Multi-line label definitions (label alone, code on
  the following line, common in Comanche) count too if the next
  non-comment, non-blank line has a mnemonic in col 2.
Counts are counts of labels, not of routines' instructions.

Usage: python3 scripts/porting_ledger.py > docs/PORTING_LEDGER.md
"""
import os
import sys

PAL = os.environ.get(
    "AGC_PAL",
    os.path.expanduser("~/workspace/agc-tools-virtualagc"),
)  # clone of https://github.com/chrislgarry/Apollo-11 (virtualagc layout)
PROGS = {"Luminary131": "Luminary131", "Comanche055": "Comanche055"}

# Column-2 PAL opcodes (subset sufficient for col-1 label => code detection;
# anything not here and not a known pseudo-op is left uncounted on purpose).
OPS = set("""TC TCF TS Q XCH LXCH DXCH QXCH CA CAF AUG CC CS SU MP DV AD ADS
BZMF BZF INDEX EXTEND ZL RS DC DCA DCS DXCH RESUME RUS TT TL TLX EXIT
OCT DEC EBANK FC FLAG VAD VAD1 VAD2 VAM VS VSC VXM VS1 DV1 DV2 DVP MXV
COMP SETO CLEAR GOPLUS REL SHIFT LEFT RIGHT BN BZ BP BZE BO BID ABS INHINT
STORE VLOAD VSTORE OVER PRINT NOV TIME ALV ALARM WAIT CALL FIND WAITD
""".split())
PSEUDO = set("EQU CONSTANT DEC OCT EVEN ADR RESERVED TAG BLOCK END".split())

# Ports shipped on this branch: label -> (module)
PORTED = {
    "LODSAMPT": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",  # pilot, uptime_differential.rs
    "ZEROICDU": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "SETNCADR": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "SETEBANK": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "KILMONON": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "MAKECADR": "INTER-BANK_COMMUNICATION.agc",
    "NOULLAGE": "BURN,_BABY,_BURN_--_MASTER_IGNITION_ROUTINE.agc",
    "ONULLAGE": "BURN,_BABY,_BURN_--_MASTER_IGNITION_ROUTINE.agc",
    "LASTCHG": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "ZAPTJ": "SPS_BACK-UP_RCS_CONTROL.agc",
    "MARKTYPE": "AOTMARK.agc",
    # sw-89 batch 58 (sw89_differential.rs): FINETIME COMANCHE DIFFERS
    # (C055 uses BZF FINETIME+1 chain vs L131 BZMF +4); FWCOMP/DOPIF/
    # FASTCHNG COMANCHE-ABSENT (THROTTLE_CONTROL_ROUTINES is L132-only).
    "FINETIME": "IMU_PERFORMANCE_TESTS_2.agc",
    "FWCOMP": "THROTTLE_CONTROL_ROUTINES.agc",
    "DOPIF": "THROTTLE_CONTROL_ROUTINES.agc",
    "FASTCHNG": "THROTTLE_CONTROL_ROUTINES.agc",
    # sw-90 batch 59 (sw90_differential.rs): DRIFTSUB COMANCHE SHARED
    # VERBATIM; DVBYCOSM/LOOPRATE COMANCHE-ABSENT.  MASSMON culled: census
    # symtab cell 0o2233@b33 word-0 SELFCHECK fails (bogus address).
    "DRIFTSUB": "IMU_COMPENSATION_PACKAGE.agc",
    "DVBYCOSM": "FINDCDUW_-_GUIDAP_INTERFACE.agc",
    "LOOPRATE": "KALMAN_FILTER.agc",
    # sw-91 batch 60 (sw91_differential.rs): GCOMPSUB SHARED-DIVERGES
    # (Comanche scales MP BIT12, Luminary BIT9); INCRDCDU DIFFERS (Comanche
    # restructured with KDPNDX/QUADROT).  ARCOMP, RATELOOP COMANCHE-ABSENT.
    "GCOMPSUB": "IMU_COMPENSATION_PACKAGE.agc",
    "ARCOMP": "LANDING_ANALOG_DISPLAYS.agc",
    "RATELOOP": "KALMAN_FILTER.agc",
    "INCRDCDU": "KALCMANU_STEERING.agc",
    # sw-93 batch 62 (sw93_differential.rs): PEGI COMANCHE-ABSENT
    # (P-AXIS_RCS_AUTOPILOT has no Comanche counterpart).  CULLS this
    # batch: QUICTRIG b23:0o3617 (ragc CCS cell has NO writeback -> its
    # `CCS ITEMP2 / TCF QUICTRIG+4` constant-cell loop is ragc-infinite,
    # DACLOOP/1-GYRO class, KEEP-CULLED); NVDSP b10:0o3071 (head `TC
    # COPYPACS` + live-chained glue into NVMONOPT/CLEANEND/FLASHOFF/
    # COPYTOGO, not self-contained per rule 5b).  ALGORTHM COMANCHE-ABSENT;
    # root = prefix 0o3142..0o3176 + HUGEQUOT island 0o3177..0o3201, land
    # pin 0o3202 (HAVEQUOT, ported).  VUPDAT b33:0o3375 CULLED (TCF-jungle:
    # head DCS A / MP BIT8 then TCF 0o3426/0o3431/0o3441/0o3454 islands, none
    # ported - not self-contained per rule 5b).  CDUWXFR b30:0o3431 DEFERRED
    # to batch 63: finite 121-step root (probe-proven closes at TC 0o6042
    # raw pin, TEM2 2->1->0 walk via CCS-A/DCS self-decrement + TC 0o2 = TC
    # Q island returns), spans ONESTO2S(0o3734)/LIMITSUB(0o3720) islands +
    # four INDEX-fold sites per pass; ~120-step state machine, budget-cut.
    "PEGI": "P-AXIS_RCS_AUTOPILOT.agc",
    "ALGORTHM": "TRIM_GIMBAL_ALGORITHM.agc",
    # sw-95 batch 64 (sw95_differential.rs): SUPDACAL SHARED-VERBATIM with
    # Comanche055 INTER-BANK_COMMUNICATION (section diff word-verbatim).
    # LAST/SETINFL/ZONE1 COMANCHE-ABSENT (no C055 module counterpart).
    # SUPDACAL b2 fixed 0o4651..0o4673, 19 steps closing at the TC-Q RETURN
    # dispatch (Z:=2, Q:=0o4674); fetch = FB-window 0o2000+reladr at the
    # INDEX-folded `CA 0o2000` word 0o32000; TS-clamp skip legs for
    # FCADR/old-FBANK banks >= 0o20 are caller-contract-out (01 band).
    # ZONE1 CULL REVERSAL (batch-44/45 verdict corrected): DDOUBL 0o20001
    # unlatched = plain DAS k=1 onto the (A,L) register pair, NOT a broken
    # mid-body TC; 9-step closure probe-traced (sw-91 pair formula, engine-
    # verified incl. end-around fold-ew vectors).
    "SUPDACAL": "INTER-BANK_COMMUNICATION.agc",
    "LAST": "P-AXIS_RCS_AUTOPILOT.agc",
    "SETINFL": "FRESH_START_AND_RESTART.agc",
    "ZONE1": "TJET_LAW.agc",
    # sw-94 batch 63 (sw94_differential.rs): CDUWXFR COMANCHE-ABSENT
    # (FINDCDUW_-_GUIDAP_INTERFACE is L131-only).  Root CA TWO 0o3431..TC
    # INTPRET 0o3470 raw-land 0o6042 + ONESTO2S/LIMITSUB islands; ONESTO2S
    # -0 arm skips AD+TC 2 to 0o3740 TC 2 (same cost as zero arm), neg arm
    # lands EXT MP k=0 @0o3737 self-square then its own TC 2.
    "CDUWXFR": "FINDCDUW_-_GUIDAP_INTERFACE.agc",
    # sw-94 batch 63 cont: COMADRS/NXTSUPR SHARED-VERBATIM
    # (AGC_BLOCK_TWO_SELF-CHECK identical in Comanche055).  MASK word
    # 0o74350 k-field = 12-bit 0o4350 (HI5 pool 0o76000), NOT 0o0350.
    # CULL INDEXI b23:0o3765 (pool word `DEC 4`, not a routine).  CULL
    # GRP2OFF b21:0o2141 kept-candidate (4-step constant-ROM-output root,
    # no seed variety: DCA overwrites A/L before DXCH swaps window ROM
    # words; window writes invisible) - parked, not ported this batch.
    # DEGCOM SHARED-VERBATIM with Comanche055 PINBALL. Engine quirks:
    # ec_flag survives INDEX (DCA decodes EXTENDED); DXCH k = 11-bit
    # get_kaddr_ram -> MPAC era pair 0o154/155, NOT 0o2154/55.
    "DEGCOM": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "COMADRS": "AGC_BLOCK_TWO_SELF-CHECK.agc",
    "NXTSUPR": "AGC_BLOCK_TWO_SELF-CHECK.agc",
    # sw-96 batch 65 (sw96_differential.rs): tier-pivot first port, first
    # survivor of the >30-word census band (65 true-body >30 labels probed).
    # DELGMBLP COMANCHE-ABSENT (FINDCDUW L131-only).  Multi-island root
    # 0o3271..0o3431 b30: TEM2 countdown loop (19-dispatch passes, +1 TCF
    # re-entry), TC 0o3720 limit island x3 (8 steps incl. cell-2 bounce,
    # DV -0 -> CCS-A skip-3 leg), OMEGA tail.  Engine quirks: word 0o54321
    # k-field = 0o4321 -> RAM alias cell 0o321 (12-bit k & 0o1777); EXTEND
    # @0o3420 costs 2 dispatch cycles (probe st106/107); bare second
    # `ADS 7642` at 0o3376 with no product refresh; loop TEM2 = 2 shifts
    # the -DELGMB fold onto 0o1676 (pair doubles as countdown scratch).
    # TS clamp at 0o3271 (seed 0o40000) left engine-probe-only.
    "DELGMBLP": "FINDCDUW_-_GUIDAP_INTERFACE.agc",
    # sw-96 batch 65 port 2 (same suite): FLTRSUB COMANCHE-ABSENT.  Root
    # 0o3474..0o3513 b30 (17 words): QXCH TEM2 save + computed `TC TEM2`
    # terminal (raw land 0o142, harness stop pin, Q := 0o3514); MASK word
    # 0o73753 re-decodes MP after ec-surviving INDEX (ndx 0 -> window-ROM
    # GAINFLTR cell 0o3753 = 0o06315; ndx 0o75260 folds to era 0o1234);
    # two TC-LIMITSUB clamp passes, all four CCS-A arms vectorized (pos/
    # zero/-0/neg; ragc DV truncation makes small negative dividends land
    # on the -0 arm via cpu_to_agc_sp(0) = -0).  Island2 pos arm
    # structurally unreachable with ROM limits (clamped A <= 0o71 + a_in
    # can never reach UNFVLIM 0o2041 before the value clamps neg) —
    # modeled, documented unasserted.  TS clamp arms unarmable (limits
    # < 0o20000).  >30-band census: 192 anchor-gap/PAL>30 candidates,
    # scripted triage culled 122 (67 data-tail gap, 13 w0-TC, 11
    # interpreter-module, 17 INTPRET/NOVAC calls, 5 timer-opaque, 14
    # misc), 70 survivors probed-by-hand ranking; 2 ported this batch
    # (DELGMBLP, FLTRSUB), 3 candidates confirmed foreign-exit glue on
    # bounded probe (SETBANK EBANK-hazard, R21LEM7/R29 INTPRET re-entry).
    "FLTRSUB": "FINDCDUW_-_GUIDAP_INTERFACE.agc",
    # sw-97 batch 66 (sw97_differential.rs): b16/b17 RCS autopilot family,
    # all four COMANCHE-ABSENT (no C055 counterpart module).  PAXIS
    # @b16 0o2213 (19 words incl CDUSAVE island 0o2224): ADS TIME5 +
    # four CCS DAPZRUPT arms.  PJETSLEC @0o3362 + SELECTP @0o3535 loop +
    # tail to TC WRITEP (raw land 0o5744): TS ABSTJ word 0o55736 -> RAM
    # alias cell 0o1736 (probe read of symtab 0o1525 is an artifact).
    # DAMPING @b17 0o2374 / RHCACTIV @0o2377: per-axis CCS RHSHx arms +
    # DXCH 0o3437 pair (0o1436,0o1437).  RATERROR @0o3232 + ZEROENBL
    # @0o3201 island, QXCH 0o1265, TC 0o6022 raw-land stop pin.
    # Engine quirks ratified: TCF jumps iff A bit15 clear (else own+1,
    # never parks Q); CCS cell read = rd15 so 0o76000 raw lands the NEG
    # arm (A := (val^0xFFFF)-1); CCS on raw A has a 5th pass-through
    # region (0o40000..0o77776 matches no arm: A untouched, own+1);
    # cell stores = raw & 0o77777 (no overflow_correction); pool words
    # SIX@0o6245=6, TWO@0o4752=2, 0o4751=4 (misnamed FIVE).
    "PAXIS": "P-AXIS_RCS_AUTOPILOT.agc",
    "PJETSLEC": "P-AXIS_RCS_AUTOPILOT.agc",
    "RATERROR": "P-AXIS_RCS_AUTOPILOT.agc",
    "DAMPING": "Q,R-AXES_RCS_AUTOPILOT.agc",
    # sw-98 batch 67 (sw98_differential.rs): >30-band pivot, all four
    # COMANCHE-ABSENT.  QUADGUID @b31 0o3066 (32-word linear coefficient
    # chain, TS-L clamp leg + EXT DV + SQUARE + XCH + 3x INDEX FIXLOC
    # folded stores, tail TC INTPRETX raw land 0o3636 Q=0o3126).
    # BACKP @b16 0o2316 (37-word linear DAP rate head, 3 MP + 2 MSU +
    # 3 ADS + 2 LXCH + DXCH 0o3427 pair (0o1426,0o1427), tail TC
    # SUBDIVDE+3 raw land 0o2266 Q=0o2363; TS clamp structurally
    # unarmed: all TS inputs se-images).  ZEROING1 @b37 0o2371 (countdown
    # loop: ragc TCF unconditional -> exit only via CCS arms; pos arm
    # re-stores the decremented A each pass; INCR L walks folded TS 0
    # stores; neg/-0 arms raw-land 0o2401/0o2402 not-entered).
    # ENDBALL @b26 0o2352 (CA BALLEXIT + TC 0o4640 full-12 raw land).
    # CULLS this batch: CGCALC @b31 (CAF EBANK5/TS EBANK head =
    # EBANK-hazard prefix + double-INDEX DCA + NOVAC INTPRETX tail);
    # BALLANGS @b26 (head TC MAKECADR dead-tail + NOVAC INTPRET body);
    # ENTERJMP @b40 (1-word TC POSTJUMP = constant-output glue, GRP2OFF
    # class).  >30-band census: 61 survivors entering batch 67, 4
    # ported, 3 culled -> 54 left for batch 68.
    "QUADGUID": "LUNAR_LANDING_GUIDANCE_EQUATIONS.agc",
    "BACKP": "P-AXIS_RCS_AUTOPILOT.agc",
    "ZEROING1": "IMU_PERFORMANCE_TESTS_2.agc",
    "ENDBALL": "R60,R62.agc",
    # sw-99 batch 68 (>30-band re-mine, sw99_differential.rs): survivor
    # list regenerated by the batch-65 scripted triage pipeline (192 census
    # rows: 10 already-PORTED, 7 later-batch culls, 120 misc/interp/data
    # culls -> 55 survivors probed).  6 ported this batch: R29DPAS2/REMODE
    # COMANCHE-ABSENT (no label in C055 P20-P25); BOTHAXES/ACCTHERE/ZONE5
    # COMANCHE-ABSENT (AOSTASK/TJET_LAW modules absent); SGNTST1
    # SHARED-VERBATIM (C055 PINBALL section word-identical).  49 survivors
    # left for batch 69.
    "R29DPAS2": "P20-P25.agc",
    "BOTHAXES": "AOSTASK_AND_AOSJOB.agc",
    "ACCTHERE": "AOSTASK_AND_AOSJOB.agc",
    "REMODE": "P20-P25.agc",
    "ZONE5": "TJET_LAW.agc",
    "SGNTST1": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    # sw-100 batch 69 (>30-band named pool, sw100_differential.rs):
    # IMUOP2/CDUTRIGS/CD*TR*GS/UPEND70/RESTARTS SHARED-VERBATIM with
    # Comanche055; SKIPDB1/RRZEROSB COMANCHE-ABSENT; TSTLTS3 COMANCHE
    # DIFFERS (C055 lacks the TC C13STALL in the leg).  HMSOUT culled:
    # TC BANKCALL/CADR glue head, zero self-contained arithmetic.
    # Cull re-checks: CDUTRIGS TS words k 0o47xx land era 0o7xx (bit-11
    # drop), CDUSPOT = era 0o765.
    # sw-101 batch 70 (>30-band survivor re-mine, sw101_differential.rs):
    # GOTOGTS/C33TEST both COMANCHE-ABSENT (no label in any Comanche055
    # module).  GOTOGTS = GOCLOSE-shape 2CADR DTCB dispatch; C33TEST scan
    # loop exits via TS-A self-clamp eating TCF 0o2423 (prior cull rested
    # on unlatched-misread grounds — re-probe proved finite).  STORV
    # deferred: GENTRAN INDEX-Q/cell-2-bounce chain needs a dedicated
    # probe.  Census: 41 survivors after batch 69 (triage-OK stable).
    # sw-102 batch 71 (>30-band, STORV probe chain, sw102_differential.rs):
    # STORV COMANCHE-ABSENT (Luminary-only AOSTASK).  GENTRAN block move:
    # bank-3 TCF Q+2 = 0o6744 INDEX Q / TC 2 trampoline (Q folded into the
    # literal TC, return = Q+2 entered, Q re-parked own+1 = 0o6746; no
    # cell-2 bounce).  One MCT bubble step inside the 10-iter GENTRAN loop.
    # CCS FLAT arm driven by the DXCH FLAT A-side store = oc(se(C FLATEMP)):
    # pos TCF DRFDB 150 steps / zero 162 / neg 161 / -0 160 (land 0o3676).
    # Era-window RAM-slot alias: TS ACCSWV (0o1547) clobbers plain cell
    # 0o147 (AXDSTEM) — engine-true, modeled port-side.  Census: 38
    # survivors after batch 70 (triage stable), 36 left for batch 72.
    # DSPLYTOT COMANCHE-ABSENT: 40 ROM words but engine-close at 19 —
    # OVERSUB2 word 0o2452 is the literal `TC 2`: ragc jumps LITERALLY to
    # cell 0o0002 and parks Q at own+1 (0o2453), clobbering the return
    # address; the remaining 23 words are unreachable (TC-Q close, sw-90/
    # sw-95 family).  CDUY/CDUZ special-window operands captured from the
    # engine view, never the harness seeds.
    # sw-103 batch 72 (>30-band, three probe chains, sw103_differential.rs):
    # all three COMANCHE-ABSENT (Luminary131-only).  RCSMON 0o3164: CH32
    # reads HARDWIRED 0o57777 (engine read_io view; harness read(0o32)==0),
    # RXOR/MASK-LOW8 collapse to Q := 0 and A = rd15(pv); BZF leg 13 steps
    # Z=0o5270 pin; VOPENED leg TS-A-clamp bit-walk L = 8 - bmax(pv),
    # steps = 32 + 4L, Z = 0o3244.  JACCUV 0o2647: MP/AD/MP scaling with
    # TS-self-read AD (seed dead), CCS MPAC four arms 15/14/13/17, pins
    # 0o3234/0o2553.  P-RATE 0o2510: OVERSUB `TS 7 / TC 2` RETURN WORKS
    # (IR latched from cell 2 = Q value at the TC 2 step, before Q parks
    # 0o2312 — engine steps at Z=0o0002 with IR 0o2312; unlike DSPLYTOT's
    # OVERSUB2 literal jump): CCS TRAPEDQ 9 (zero) / 10 (-0, BZMF taken on
    # A:=0) / 32 (neg) / 33 (pos) steps, Z = 0o2544 pin, BZMF-taken 12.
    # Census: 36 survivors after batch 71.  UPERROR CULLED batch 72: entry
    # 0o3765 word is `TC 0o4635` — exits the bank-0o43 window at step 1 into
    # the fixed-pool view (row 35 is the rope end; body spans a second bank
    # view), ENTERJMP-family multi-bank head, not self-contained arithmetic.
    # sw-104 batch 73 (>30-band, probe-first, sw104_differential.rs): both
    # COMANCHE-ABSENT (Luminary131-only).  STARTDAP @b0o16:0o2046
    # (DAPIDLER_PROGRAM.agc, 69 PAL words): DAP init; CDUX/CDUY/CDUZ
    # read_io views (channel cells read 0 in the plain view, sw-103);
    # RCSGTS sign gate (MASK/CCS), MP pair scaling, Q-park return legs,
    # 3 legs.  ABRTJASK @0o3417 (P70-P71.agc, TCF head, 44 PAL words):
    # engine CA-F is s15_add(IR, idx_val) added into the INSTRUCTION WORD
    # (cpu.rs calculate_instr_data) — a big index re-decodes the op: q0 =
    # 0o37777 turns CA 033476 into 0o73475 = MASK 0o3475 (fold leg runs
    # MASK, A = 17 & C(3475) = 000007); q0 = 0o100000 end-arounds to
    # 0o133477 data 0o3477 = CA +27.  TS MODREG/DISPDEX clamp arms leave
    # the cell on the OLD A (write_s16(addr, a_raw & 0o77777)).  EXT
    # WRITE ch11 (DSALMOUT) is one-word-delayed: the channel finally reads
    # the AD result (A &= 0o7777 at the WRITE step, store lands after the
    # AD), engine-pinned at A = 0o147777 -> io = 0o017777.  ABTKLEAN
    # DCA/DXCH save pairs + TC 2 bounce-return (cell-2 dispatch of the
    # parked Q word, P-RATE family).  Census: 31 survivors entering batch
    # 73, 29 left for batch 74 (sw104_triage.py).
    "STARTDAP": "DAPIDLER_PROGRAM.agc",
    "ABRTJASK": "P70-P71.agc",
    "RCSMON": "RCS_FAILURE_MONITOR.agc",
    "JACCUV": "AOSTASK_AND_AOSJOB.agc",
    "P-RATE": "P-AXIS_RCS_AUTOPILOT.agc",
    "STORV": "AOSTASK_AND_AOSJOB.agc",
    "DSPLYTOT": "DAPIDLER_PROGRAM.agc",
    "GOTOGTS": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "R29DPAS1": "P20-P25.agc",
    "C33TEST": "T4RUPT_PROGRAM.agc",
    "IMUOP2": "T4RUPT_PROGRAM.agc",
    "CDUTRIGS": "POWERED_FLIGHT_SUBROUTINES.agc",
    "CD*TR*GS": "POWERED_FLIGHT_SUBROUTINES.agc",
    "SKIPDB1": "AOSTASK_AND_AOSJOB.agc",
    "UPEND70": "UPDATE_PROGRAM.agc",
    "RRZEROSB": "P20-P25.agc",
    "TSTLTS3": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "RESTARTS": "RESTARTS_ROUTINE.agc",
    # sw-105 batch 74 (>30-band final sweep, sw105_differential.rs): all five
    # COMANCHE-ABSENT (Luminary131-only).  NETNEG @b0o20:0o3744 (3 words):
    # CS ONE/Q-park/TCF computed landing 0o6006.  DOFSTRT1 @b5:0o2477 (11):
    # CAF/TS init block, store cells = TS k&0o1777 (054245->0o245, NOT
    # 0o1245 — the 0o1xxx k-fields keep bit 10: 055262->0o1262; window/read
    # row = bank+page, FETCH row = bank no-page, distinct paths re 0o4355).
    # MXMYMZ @b0o26:0o2763 (9-word head; census 86w = data tail): CAF AIGBANK
    # window const 0o54067 (window READ masks offset to 10 bits: row 0o27
    # off 0o332 — fetch view differs), TS BBANK re-encodes ebank := 7 AND
    # fbank := 0o26 (unchanged, regs.rs), three CA-era/TS-era loads, TC
    # INTPRET raw land Z = 0o6042.  CHECKCTR @b0o12:0o2644 (7): double INDEX
    # FIXLOC folds C(FIXLOC) into AD+TS operands; FIXLOC vectors >= 0o40 so
    # the folded cell clears the 0o32..=0o60 special opaque window; TS clamp
    # arm (cell -0 -> A = 0xFFFE) stores OLD A, skips TS MPAC, TC DANZIG
    # still runs (land 0o6064).  READCDUK @b0o22:0o2403 (5): CA/TS/EXTEND
    # READ ch14 (read_io view 0 in harness, cell-view unasserted per sw-103
    # channel rule), TCF TLOAD+6 land.  CULLS this batch: REDESIG
    # @b0o31:0o2654 (63w) — leg-1 ends `TC 0o6042` (INTPRET) @0o2700 after
    # `TC 0o3677` (FASTCHNG) @0o2670 mid-body: multi-leg interpreter/glue
    # walk, not self-contained.  VELUPDAT @b0o33:0o3255 (82w) culled —
    # `TC 0o4616` (BANKCALL) @0o3274 bank-swap with Q-park return + `TC 0o6042`
    # (INTPRET) @0o3300 second leg: BANKCALL/INTPRET glue head, culled.
    # Census: 28 survivors entering batch 74, 5 ported, 2 culled -> 21 left
    # for batch 75 (sw105_triage.py; AVESTAR single-TCF-INTPRET-land shape
    # looks MXMYMZ-portable next).
    # sw-106 batch 75 (>30-band CLOSEOUT, sw106_differential.rs): AVESTAR
    # @b0o7:0o2241 (AOTMARK.agc, COMANCHE-ABSENT) PORTED — MXMYMZ-shape:
    # CA BIT12 / ADS MKDEX (slot 0o152) / CS MARKCNTR / EXT-MP SIX / CS
    # XYMARK / AD L / INDEX FIXLOC / TS X1 (fold cell 0o46+FIXLOC; armed
    # clamp stores OLD A through the write_s16 oc-port: A=0o40005 lands as
    # 0o000005 — sw-97 'raw & 0o77777' shorthand WRONG for TS/ADS cell
    # stores, wr15 is the true path) / CA FIXLOC / TS PUSHLOC / TC INTPRET
    # Z=0o6042 Q=0o2255, 12 steps (11 clamp-arm).  Both clamp arms + opaque
    # fold (FIXLOC 0) vectored.  EVIDENCE-CULLED the remaining 20 survivors
    # (blocking word @octal + mechanism, ROM-disasm pinned):
    # DISINDAT @b21:0o2315 — `TCF 0o3052` @0o2323 (CCS A pos-arm -> TCF
    #   window-exit land DISPRSET; tail `TCF 0o5261` TASKOVER @0o2355).
    # PUTCOM @b41:0o3120 — `EXT BZF 0o2133` @0o3123 taken-leg exits; fall
    #   leg ends `TC 0o3410` @0o3127 window-exit into sibling b41 section.
    # PUTXYZ @b41:0o2636 — `TC 0o3057` @0o2642 mid-body window-exit; tail
    #   is a CADR/`TC 2` data block.
    # IMUATTCK @b43:0o2733 — head word `TC 0o5155` @0o2733 raw-lands the
    #   fixed-b2 pool view (exits step 1); `TC 0o4616` BANKCALL @0o2734.
    # CHARIN2 @b40:0o2112 — `INDEX A / TC 0o2116` @0o2115 computed
    #   dispatch: land = 0o2116 + A walks 28-entry TC table @0o2116..
    #   0o2156 to unported siblings (A=0 lands `TC 0o3470` CHARALRM).
    # ENTERUV @b17:0o2500 — head `TC 0o6022` @0o2500 raw-lands fixed-b3
    #   view (step-1 exit, ZEROENBL-pin family).
    # P40LM @b36:0o3153 — head `TC 0o6042` @0o3153 = INTPRET re-entry.
    # LOOP1 @b23:0o3720 — `TC 0o1130` @0o3721 raw-lands era RAM cell
    #   0o1130 (non-ROM, broken TC-data).
    # MOVEPLEM @b13:0o2767 — `TC 0o2032` @0o2772 mid-body window-exit
    #   (ADRES-style TC chain; `TC 0o7112` DMPSUB @0o3000).
    # VERB69 @b43:0o2037 — entry word `TC 0o2037` @0o2037 is a VERBS
    #   jump-vector self-loop; sibling legs @0o2040 = V70UPDAT/V71UPDAT.
    # VACSTOR @b7:0o2525 — `EXTEND / INDEX FIXLOC / DAS 0o10` @0o2534-6:
    #   ec survives INDEX (sw-94) and the folded DAS pair straddles the
    #   0o32..=0o60 special window (cell 0o7 REG_ZERO hazard at FIXLOC 0);
    #   `TC 0o6042` INTPRET @0o2541.
    # LRVJOB @b33:0o3556 — head `TC 0o1761` @0o3556 era-RAM land (waitlist
    #   job table); `TC 0o5203` WAITLIST @0o3572.
    # GOTANGLS @b32:0o2630 — `TC 0o1676` @0o2631 era-RAM land (DANZIG
    #   microcode TC chain).
    # DSPOFF @b5:0o3305 — head `TC 0o1341` @0o3305 era-RAM land (DSP
    #   switch table).
    # SPSLOOP2 @b20:0o3127 — head `TCF 0o2131` @0o3127 unconditional
    #   TCF-head window-exit.
    # VBFANDIR @b41:0o2146 — `TC 0o4640` BANKJUMP @0o2150 (step-3 exit).
    # TERMASC @b34:0o3464 — head `TC 0o4467` @0o3464 fixed-b2-view land.
    # STARTSB2 @b5:0o3157 — head `TC 0o7021` @0o3157 fixed-b3-view land;
    #   body interleaved TC-table/CADR soup.
    # CHKSRCH @b26:0o3444 — `TC 0o0001` @0o3446 raw-lands register cell 1
    #   (broken TC-data); root riddled with `TC 0o4616` BANKCALL
    #   @0o3476/0o3501/0o3510 and `TC 0o6042` INTPRET @0o3467/0o3513.
    # NEWLOAD @b30:0o2160 — `TC 0o4616` BANKCALL @0o2161 (step-2 bank
    #   swap); GOTOPOOH TCF @0o2163, INTPRET @0o2172, IBNKCALL @0o2243.
    # Census: 21 entering batch 75 -> 1 ported, 20 culled -> >30-band
    # CLOSED (0 survivors).
    "AVESTAR": "AOTMARK.agc",
    "NETNEG": "AOSTASK_AND_AOSJOB.agc",
    "DOFSTRT1": "FRESH_START_AND_RESTART.agc",
    "MXMYMZ": "P20-P25.agc",
    "CHECKCTR": "CONIC_SUBROUTINES.agc",
    "READCDUK": "ATTITUDE_MANEUVER_ROUTINE.agc",
    # KEYRUPT/UPRUPT + DISPLAY_INTERFACE batch (keyrupt_differential.rs):
    "KEYCOM": "KEYRUPT,_UPRUPT.agc",
    "KEYRUPT1": "KEYRUPT,_UPRUPT.agc",
    "UPRUPT": "KEYRUPT,_UPRUPT.agc",
    "UPOK": "KEYRUPT,_UPRUPT.agc",
    "CLUPLOCK": "KEYRUPT,_UPRUPT.agc",
    "TMFAIL2": "KEYRUPT,_UPRUPT.agc",
    "UPTEST": "KEYRUPT,_UPRUPT.agc",
    "BLANKET": "DISPLAY_INTERFACE_ROUTINES.agc",
    "CLEARMRK": "DISPLAY_INTERFACE_ROUTINES.agc",
    "COPYPACS": "DISPLAY_INTERFACE_ROUTINES.agc",
    "COPYTOGO": "DISPLAY_INTERFACE_ROUTINES.agc",
    "PURRS4": "DISPLAY_INTERFACE_ROUTINES.agc",
    "SKIPADD": "DISPLAY_INTERFACE_ROUTINES.agc",
    "WITCHONE": "DISPLAY_INTERFACE_ROUTINES.agc",
    "XCHTOEND": "DISPLAY_INTERFACE_ROUTINES.agc",
    "XCHNYLOC": "DISPLAY_INTERFACE_ROUTINES.agc",
    # SINGLE_PRECISION_SUBROUTINES batch (singles_differential.rs) — all
    # five labels in the module, plus the unlabeled SPT tail leg @0o5041:
    "SPCOS": "SINGLE_PRECISION_SUBROUTINES.agc",
    "SPSIN": "SINGLE_PRECISION_SUBROUTINES.agc",
    "SPT": "SINGLE_PRECISION_SUBROUTINES.agc",
    "POLLEY": "SINGLE_PRECISION_SUBROUTINES.agc",
    "ARG90": "SINGLE_PRECISION_SUBROUTINES.agc",
    # DISPLAY_INTERFACE second wave (display_differential.rs): the tail of
    # the module's NV/MARK/PRIORITY chains plus the 1STOR2ND entry.
    "ENDOUT": "DISPLAY_INTERFACE_ROUTINES.agc",
    "OKTOENT": "DISPLAY_INTERFACE_ROUTINES.agc",
    "TERMATE": "DISPLAY_INTERFACE_ROUTINES.agc",
    "PROCEED": "DISPLAY_INTERFACE_ROUTINES.agc",
    "TIMECHEK": "DISPLAY_INTERFACE_ROUTINES.agc",
    "MARKRET": "DISPLAY_INTERFACE_ROUTINES.agc",
    "MARKOVER": "DISPLAY_INTERFACE_ROUTINES.agc",
    "NORMRET": "DISPLAY_INTERFACE_ROUTINES.agc",
    "MARSLEEP": "DISPLAY_INTERFACE_ROUTINES.agc",
    "ISITPRIO": "DISPLAY_INTERFACE_ROUTINES.agc",
    "REST": "DISPLAY_INTERFACE_ROUTINES.agc",
    "ISITN00": "DISPLAY_INTERFACE_ROUTINES.agc",
    "PERFCHEK": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GOANIDLE": "DISPLAY_INTERFACE_ROUTINES.agc",
    "1STOR2ND": "DISPLAY_INTERFACE_ROUTINES.agc",
    "LINUSCHR": "DISPLAY_INTERFACE_ROUTINES.agc",
    "LOADITIS": "DISPLAY_INTERFACE_ROUTINES.agc",
    "NVDSP1": "DISPLAY_INTERFACE_ROUTINES.agc",
    "NV50DSP": "DISPLAY_INTERFACE_ROUTINES.agc",
    "V50PASTE": "DISPLAY_INTERFACE_ROUTINES.agc",
    "UNSETR1": "DISPLAY_INTERFACE_ROUTINES.agc",
    "IMMEDRET": "DISPLAY_INTERFACE_ROUTINES.agc",
    # SERVICER batch (servicer_differential.rs): PIPASR family + GNUTARG +
    # R29 housekeeping roots.  The TIME6/WAITLIST handler itself is deferred
    # (needs a live multi-timer waitlist loop firing; see test header).
    "READACCS": "SERVICER.agc",
    "PIPASR": "SERVICER.agc",
    "BIBIBIAS": "SERVICER.agc",
    "REPIP1": "SERVICER.agc",
    "REPIP3": "SERVICER.agc",
    "REPIP4": "SERVICER.agc",
    "DODELVZ": "SERVICER.agc",
    "GNUTFAZ5": "SERVICER.agc",
    "GNUFAZE5": "SERVICER.agc",
    "TMPTOSPT": "SERVICER.agc",
    "GNURVST": "SERVICER.agc",
    "QUIKFAZ5": "SERVICER.agc",
    "R29NODES": "SERVICER.agc",
    # WAITLIST/PINBALL executive queue-plumbing batch
    # (executive_differential.rs): monitor-queue + wait-list entry roots.
    "KILLMON": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "MONREQ": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "TASKOVER": "WAITLIST.agc",
    "RESUME": "WAITLIST.agc",
    "DLY2": "WAITLIST.agc",
    "FIXDELAY": "WAITLIST.agc",
    "VARDELAY": "WAITLIST.agc",
    "WAITLIST": "WAITLIST.agc",
    # executive second wave: job/end-of-job legs + waitlist service helpers.
    "TWIDDLE": "WAITLIST.agc",
    "SVCT3X": "WAITLIST.agc",
    "GETCADR": "WAITLIST.agc",
    "LONGPOOH": "WAITLIST.agc",
    "WAITPOOH": "WAITLIST.agc",
    "SUPDXCHZ": "EXECUTIVE.agc",
    "ENDOFJOB": "EXECUTIVE.agc",
    "ENDFIND": "EXECUTIVE.agc",
    "SETLOC": "EXECUTIVE.agc",
    # INTERPRETER fixed-bank-3 batch (interpreter_differential.rs): the
    # TC/TS/ADS instruction-interpreter helper legs. SUBSUMED BY ragc-core
    # DECODE (documented in the test header, not ported): INTPRET/NEWOPS/
    # DANZIG head, the `INDEX CYR` + 076276 re-decode dispatch legs
    # (ITR15/ITR0), the INDJUMP/MISCJUMP/OPJUMP tables, the EXTEND-ed MP
    # word at 0o6372 (DOSTORE boundary) and the INDEX-folded 0o6442 jump
    # (STORE + arms boundary) — those only run as ragc's own re-issue.
    "NETZERO": "INTERPRETER.agc",
    "IERASTST": "INTERPRETER.agc",
    "GEADDR": "INTERPRETER.agc",
    "DLOAD": "INTERPRETER.agc",
    "ADDRESS": "INTERPRETER.agc",
    "DIRADRES": "INTERPRETER.agc",
    "PUSHUP": "INTERPRETER.agc",
    "DOSTORE": "INTERPRETER.agc",
    "STORE": "INTERPRETER.agc",
    # WAITLIST third wave (waitlist3_differential.rs): long-delay + T3RUPT
    # chain. LONGCYCL DEFERRED: DAS/CCS data-word re-decode corner.
    "WAIT2": "WAITLIST.agc",
    "WTLST2": "WAITLIST.agc",
    "WTLST4": "WAITLIST.agc",
    "WTLST5": "WAITLIST.agc",
    "WTABORT": "WAITLIST.agc",
    "FILLED": "WAITLIST.agc",
    "T3RUPT": "WAITLIST.agc",
    "T3RUPT2": "WAITLIST.agc",
    "LNGCALL2": "WAITLIST.agc",
    "LASTTIME": "WAITLIST.agc",
    "MUCHTIME": "WAITLIST.agc",
    "LONGRTRN": "WAITLIST.agc",
    "LVWTLIST": "WAITLIST.agc",
    # EXTENDED_VERBS batch (verbs_differential.rs): superbunk bank-43 DSKY
    # guard machine. GOEXTVB/VERB69/VERB85/VERB96/VERB67/V16N56 fan-in is
    # SUBSUMED (entered only through the instruction-decode INDEX MPAC +
    # TC-word folding, same corner as the INTERPRETER batch). RRZEROK/
    # IMUZEROK/RWAITK chain behind that subsumed dispatch — DEFER with it.
    "TESTXACT": "EXTENDED_VERBS.agc",
    "SETXTACT": "EXTENDED_VERBS.agc",
    "CHKPOOH": "EXTENDED_VERBS.agc",
    "CKMODCAD": "EXTENDED_VERBS.agc",
    "OP/INERT": "EXTENDED_VERBS.agc",
    "RDRUSECK": "EXTENDED_VERBS.agc",
    "CHECKRR": "EXTENDED_VERBS.agc",
    "ALM/END": "EXTENDED_VERBS.agc",
    "GOPIN": "EXTENDED_VERBS.agc",
    # sw-12 batch (branch sw-12-sweep): WAITLIST/EXECUTIVE tails in
    # executive_differential.rs, FORCEONE in verbs_differential.rs, the two
    # SERVICER pool-CA legs in servicer_differential.rs. LONGCALL/LONGCYCL
    # stay DEFERRED (long-delay list mechanics + DAS/CCS data-word
    # re-decode corner, same note as the sw-10 batch).
    "DELAYEX": "WAITLIST.agc",
    "NOQRSM": "WAITLIST.agc",
    "NOQBRSM": "WAITLIST.agc",
    "SPVAC": "EXECUTIVE.agc",
    "SPVACIN": "EXECUTIVE.agc",
    "CHANG1": "EXECUTIVE.agc",
    "FORCEONE": "EXTENDED_VERBS.agc",
    "PIPSDONE": "SERVICER.agc",
        "MAKEACCS": "SERVICER.agc",
    # sw-13 sweep-2 batch (branch sw-13-sweep2, sweep13_differential.rs):
    # the twelve smallest self-contained unported roots across the partial
    # modules. INTERPRETER leftovers ARGZERO (`TS MPAC+2 / TCF ARGZERO2`)
    # stays unported: its TCF target is the suspect 0o6000+ BANK_IDX_REF
    # path (issue #19 corner). GOSERV/RUPDATED/COPYCYC1/VUPDATED (SERVICER)
    # and the 1-word DISPLAY fall-in glues (GOMARK/KLEENEX/CLEANDSP...) are
    # not roots — they fall into or call the live POSTJUMP/MAKEPLAY/job
    # chains: DEFER with those chains.
    "SETOVF2": "INTERPRETER.agc",
    "ARGZERO2": "INTERPRETER.agc",
    "FIXROOT": "INTERPRETER.agc",
    "TCQBNK00": "INTERPRETER.agc",
    "SVCT3": "WAITLIST.agc",
    "RELINTQ": "DISPLAY_INTERFACE_ROUTINES.agc",
    "SETNADD": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "FALTON": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "FALTOF": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "RELDSPON": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "FLASHON": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "FLASHOFF": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    # sw-14 sweep-3 batch (branch sw-14-sweep3, sweep14_differential.rs):
    # twelve smallest self-contained roots. ragc TC Q never returns, so
    # MONBUSY/GOPERF4/MARKEND/GOREADAX second legs are DEAD (mirrored).
    # REQDATY/Z + REQCOM chain, COPYCYC/NORMLIZE, MARKOVER, VARDELAY,
    # GOFLASH2 join their live chains (DEFER). ARGZERO stays unported:
    # 0o6000+ BANK_IDX_REF TCF target (issue #19). Pool cells 0o47xx are
    # ROM-backed on ragc (writes ignored): ROUNDSUB's TS clamp-skip arm is
    # unreachable from the real words.
    "GOQ": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "MONBUSY": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "ENDALL": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "CLR5": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "REQDATX": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "GOPERF4": "DISPLAY_INTERFACE_ROUTINES.agc",
    "MARKEND": "DISPLAY_INTERFACE_ROUTINES.agc",
    "ROUNDSUB": "INTERPRETER.agc",
    "VROUND": "INTERPRETER.agc",
    "GOREADAX": "SERVICER.agc",
    "NORMLIZ2": "SERVICER.agc",
    "LRON": "EXTENDED_VERBS.agc",
    # sw-15 sweep-4 batch (branch sw-15-sweep4, sweep15_differential.rs):
    # eleven smallest self-contained roots (INTERPRETER + PINBALL leftovers;
    # P51-P53 surveyed: every small section chains through INTPRET/BANKCALL
    # live machinery -> DEFER). GETCOMP dropped: its INDEX A leg folds raw
    # C(A) into the `CA 0` word and ragc re-decodes the folded word across
    # the opcode nibble (issue #19 class, subsumed). DMPSUB2 deferred:
    # EXT/MP double-precision pair semantics not yet pinned. UPNEG's
    # no-clamp arm runs ragc's 12-bit TCF +2 wrap (PC := 0o7572, Q parks
    # 0o7575) — mirrored, never patched.
    "UPPOS": "INTERPRETER.agc",
    "UPNEG": "INTERPRETER.agc",
    "TSTORE": "INTERPRETER.agc",
    "VSTORE": "INTERPRETER.agc",
    "MPACVBUF": "INTERPRETER.agc",
    "GETINREL": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "SETAUG": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "RRSPTODP": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "RIGHT5": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "LEFT5": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "2ROUND": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    # sw-16 sweep-5 batch (branch sw-16-sweep5, sweep16_differential.rs):
    # twelve smallest self-contained roots across eight modules. ISITAUTO
    # skipped (READ CHAN31 root subsumed by the G+N,AUTO chan-30 shape; its
    # ragc ch31 read is the same hard-coded path). ragc quirks mirrored,
    # never patched: channel 30 read is HARD-CODED 0o37775|engine bits
    # (write_io seed dead); TC Q parks own-pc+1 into Q, overwriting INCR Q;
    # CS complements first so CAGETSTQ/LAMPTEST BIT legs fire when the
    # IMODES bit is CLEAR; ADSUM's post-(-2-clamp) AD re-decode is a ragc
    # corner — that vector unasserted; pool 0o47xx reads resolve live to the
    # fixed rope pool under every window.
    "SETTRKF": "P20-P25.agc",
    "UPACTOFF": "UPDATE_PROGRAM.agc",
    "NOATTOFF": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "CAGETEST": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "CAGETSTQ": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "LAMPTEST": "T4RUPT_PROGRAM.agc",
    "G+N,AUTO": "R60,R62.agc",
    "TAGSUB": "INTERPRETER.agc",
    "CAGESUB2": "T4RUPT_PROGRAM.agc",
    "ISSWOFF": "T4RUPT_PROGRAM.agc",
    "ADSUM": "AGC_BLOCK_TWO_SELF-CHECK.agc",
    "FLAGS": "ALARM_AND_ABORT.agc",
    # sw-17 sweep-6 batch (branch sw-17-sweep6, sweep17_differential.rs):
    # INTERPRETER bank-3 leftovers located by rope scan (DANZIG @0o6064,
    # NEWMODE @0o6063, BRANCH @0o6726, MPAC+2 = cell 0o156). Entry-location
    # failures documented in the test header: ENDDPUSH/TPUSH/ENDTPUSH region
    # located at 0o6553-0o6557 but TPUSH/ENDTPUSH bodies did not pin-match
    # the PAL word-for-word (mid-table bank layout); SIZETST/SUBTR/BLANKCHK/
    # LONGCYCL/DAD candidates never pinned uniquely -> left unported rather
    # than guessed. ragc quirks mirrored: `ts` clamp arm unreachable from
    # `cs` results (DCOMP); `tc` parks Q at own+2 in the fetch view; `lxch`
    # swaps the L register through the oc port (0o77777 -> 0o37777).
    "DCOMP": "INTERPRETER.agc",
    "ENDDPUSH": "INTERPRETER.agc",
    "DPAGREE": "INTERPRETER.agc",
    "TPAGREE": "INTERPRETER.agc",
    # sw-18 sweep-7 batch (branch sw-18-symtab, sweep18_differential.rs):
    # roots the sw-17 signature scan could not pin uniquely, located instead
    # by yaYUL SYMTAB anchoring (scripts/rom_locate.py --symtab: symtab
    # (bank, win) -> rope cell, opcode-class self-check against the source).
    # SUBTR @b0:0o3702 was rejected by the initial self-check, then
    # RE-ADMITTED after the CLASS table learned EXTEND = word 0o6 (cls 0)
    # and EXTEND-prefixed ops carry their own 15-bit opbits (DCS cls 4):
    # rope reads 0o6 0o40155 0o64736 0o52155 0o137 = the exact source. ragc quirks mirrored: word 0o6 = EXTEND; tail word
    # 0o53777 decodes as DXCH k = get_kaddr_ram()-1 = 0o1776 (swaps L <->
    # C(1777) then A <-> C(1776), not the listing's XCH 0-1); `tc` parks Q
    # while `tcf` does not; BZMF/TC land Z on the raw k operand.
    "TPUSH": "INTERPRETER.agc",
    "ENDTPUSH": "INTERPRETER.agc",
    "SUBTR": "INTERPRETER.agc",
    "SIZETST": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "BLANKCHK": "DISPLAY_INTERFACE_ROUTINES.agc",
    # sw-19 sweep-8 batch (branch sw-19-symtab2, sweep19_differential.rs):
    # the 12 smallest self-terminating sections among the 1965 SELFCHECK-OK
    # unported labels from the symtab sweep (candidates/filter/bodies
    # scans).  Skipped by design: NOVAC/FINDVAC/INTPRET tail legs,
    # OVERSUB-style INDEX folds, SYNCT4 packed-timer ADS, P51-P53 chains.
    "ZEROOT": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "CONTABRT": "P70-P71.agc",
    "TSL&TCQ": "FINDCDUW_-_GUIDAP_INTERFACE.agc",
    "SUPERSW": "INTER-BANK_COMMUNICATION.agc",
    "CA+ECE": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "RMODINV": "P20-P25.agc",
    "ALTSYST": "P-AXIS_RCS_AUTOPILOT.agc",
    "CLRADMOD": "P20-P25.agc",
    "GOODMANU": "KALCMANU_STEERING.agc",
    "MIDORLST": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "GOESTIMS": "IMU_PERFORMANCE_TESTS_2.agc",
    "AVEGOUT": "SERVICER.agc",
    # sw-20 sweep-9 batch (branch sw-20-symtab3, sweep20_differential.rs):
    # the 12 smallest self-terminating sections among the 1951 SELFCHECK-OK
    # unported labels from the symtab sweep.  Skipped by design:
    # OVERSUB2/STARTSTO (INDEX-fold re-decode, issue #19), ACCEPTUP/
    # R21LEM1/CALCRGVG/REDOMANC/REDOMANN (live NOVAC/INTPRET chain legs),
    # TPSL1 (ADS-into-MPAC re-decode, ADSUM class), R21LEM9 (TC KILLTASK
    # chain head), P51-P53 chains.  New quirk mirrored: ragc `ccs` is a
    # skip-armed scanner (zero skips the next instruction, nonzero small
    # A is DECREMENTED) — proven by TICKTEST.
    "2RNDEND": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "ENGOFTSK": "P40-P47.agc",
    "P20LEMD2": "P20-P25.agc",
    "P25LEM2": "P20-P25.agc",
    "R61C+L2": "P20-P25.agc",
    "STARTPIP": "IMU_PERFORMANCE_TESTS_2.agc",
    "SURFJOB": "AOTMARK.agc",
    "TSTLTS2": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "UPDTCALL": "KALCMANU_STEERING.agc",
    "FLIP": "P20-P25.agc",
    "TICKTEST": "R30.agc",
    "ROLLOVER": "P40-P47.agc",
    # sw-21 sweep-4 batch (branch sw-21-symtab4, sweep21_differential.rs):
    # the 12 smallest SELFCHECK-OK roots of the 1929-label unported list
    # (sweep-3 list continued past the sw-20 skips).  Skipped by design:
    # OVERSUB2/STARTSTO (INDEX-fold re-decode, issue #19), ACCEPTUP/
    # R21LEM1/CALCRGVG/REDOMANC/REDOMANN (live NOVAC/INTPRET legs), TPSL1
    # (ADS re-decode corner), P51-P53 chains.  Quirks mirrored: every
    # cls-1 word with nonzero exb nibble is an unconditional TCF raw-
    # landing on inst_data & 0o7777; CA/CS operands go through the 13-bit
    # mask (windowed-ROM constants fed live); armed `ts` pre-arms Z to
    # own+2; `CA Z` reads its own pc+1.
    "ABRTJADR": "P70-P71.agc",
    "ASCTERM3": "ASCENT_GUIDANCE.agc",
    "PRIO12": "INTER-BANK_COMMUNICATION.agc",
    "TCFINDVC": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "+RMIN": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "-XMIN": "P-AXIS_RCS_AUTOPILOT.agc",
    "COMFAIL3": "BURN,_BABY,_BURN_--_MASTER_IGNITION_ROUTINE.agc",
    "GODSP2": "DISPLAY_INTERFACE_ROUTINES.agc",
    "DECQTIMR": "P-AXIS_RCS_AUTOPILOT.agc",
    "DECRTIMR": "P-AXIS_RCS_AUTOPILOT.agc",
    "NEGSHAFT": "P20-P25.agc",
    "BRSPOT1": "LUNAR_LANDING_GUIDANCE_EQUATIONS.agc",
    # sw-22 sweep-5 batch (branch sw-22-symtab5, sweep22_differential.rs):
    # the 12 smallest SELFCHECK-OK roots of the 1917-label unported list
    # (sweep-4 list continued past the sw-21 skips).  Skipped by design:
    # BRSPOT2/BRSPOT3/BRSPOT4/COMFAIL1/EXITSPOT/FRSTZERO (INDEX-fold
    # re-decode, issue #19/#20), TCNOVAC (live NOVAC leg), P51-P53 chains,
    # ADS re-decode corners.  Quirks mirrored: cls-1 exb!=0 words are
    # unconditional TCFs raw-landing on inst_data & 0o7777; `tc` lands on
    # the RAW operand (TC Q -> Z = 0o2, the Q cell) and parks own+1;
    # CAF/CS pool operands read the 0o47xx cells live.
    "360-CDUE": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "ACCHERE": "AOSTASK_AND_AOSJOB.agc",
    "ADR77770": "ALARM_AND_ABORT.agc",
    "DISPNOT": "BURN,_BABY,_BURN_--_MASTER_IGNITION_ROUTINE.agc",
    "ENTERDAT": "AOTMARK.agc",
    "IMUGOOD": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "SNAPEND": "DOWN-TELEMETRY_PROGRAM.agc",
    "STARTSW": "FRESH_START_AND_RESTART.agc",
    "TCTSKOVR": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "IMUBAD": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "GOMARS": "DISPLAY_INTERFACE_ROUTINES.agc",
    "P70A": "P70-P71.agc",
    # sw-25 sweep-6 batch (branch sw-23-symtab6, sweep25_differential.rs):
    # the 12 smallest SELFCHECK-OK roots of the 1898-label unported list
    # (sweep-5 list continued past the sw-22 skips).  Skipped by design:
    # INDEX-fold/EXT-MP re-decode class (issue #19/#20), live NOVAC/
    # INTPRET legs (STARTSIM/GENMARK/SGNAGREE/RRZ2/IMUFINED/STOPCLOK),
    # P51-P53 chains, ADS re-decode corners.  Quirks mirrored: CAF/CA of
    # pool or in-window ROM cells reads the live cell (erasable seeds
    # alias only on writes); cls-1 exb!=0 words are unconditional TCFs
    # raw-landing on inst_data & 0o7777 with yaYUL-resolved offset
    # operands (own+3 for `+2`, backward and mid-routine lands); armed
    # `ts` clamps A, stores wr15(pre-clamp) and pre-arms Z own+2,
    # skipping the following TCF.
    "KEEPPRIO": "DISPLAY_INTERFACE_ROUTINES.agc",
    "MARKCOP": "DISPLAY_INTERFACE_ROUTINES.agc",
    "SETPRIO": "DISPLAY_INTERFACE_ROUTINES.agc",
    "MARKFORM": "DISPLAY_INTERFACE_ROUTINES.agc",
    "PRIOPLAY": "DISPLAY_INTERFACE_ROUTINES.agc",
    "NEGDRIVE": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "POS1CHK": "SERVICER.agc",
    "GUIDSUB": "LUNAR_LANDING_GUIDANCE_EQUATIONS.agc",
    "JOBSLP2": "EXECUTIVE.agc",
    "NOSHIFT": "RTB_OP_CODES.agc",
    "NORMUNX1": "RTB_OP_CODES.agc",
    "SETMINDB": "DAP_INTERFACE_SUBROUTINES.agc",
    # sw-26 sweep-7 batch: twelve smallest selfcheck-passing unported
    # roots of the 1880 SELFCHECK-OK labels (symtab-anchored rom_locate).
    # Skipped by design: INDEX-fold/EXT-MP re-decode (issues #19/#20),
    # live NOVAC/INTPRET legs, P51-P53 chains, ADS re-decode corners,
    # ZDATA2 (extended DXCH kaddr corner), ZEROING (TS L clamp corner).
    # Quirks mirrored: pool aliases UP70/71/72 = ZERO/ONE/TWO cells and
    # BIT1 = ONE; CAF/CA live-cell reads (erasable 0o1750 seedable);
    # unconditional cls-1 TCFs incl. forward land into fixed bank 3
    # (TPMODE 0o6063) and yaYUL offset operands; armed TS clamp skips
    # the TCF (TSENSE own+2); SUPERBANK 0o43 for V7xUPDAT.
    "GTSGO+ON": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "LRPOSCAN": "P20-P25.agc",
    "POSFNCT1": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "SCALSTRT": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "SETMARK": "DISPLAY_INTERFACE_ROUTINES.agc",
    "SETNORM": "DISPLAY_INTERFACE_ROUTINES.agc",
    "TPMODE": "RTB_OP_CODES.agc",
    "TRANS4": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "TSENSE": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "V70UPDAT": "UPDATE_PROGRAM.agc",
    "V71UPDAT": "UPDATE_PROGRAM.agc",
    "V72UPDAT": "UPDATE_PROGRAM.agc",
    # sw-27 symtab sweep-8 batch: DISPLAY_INTERFACE size-3 TS+CAF+TCF roots.
    "GOMARK3": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GOMARK4": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GOMARKF": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GOMARK3R": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GOMARKFR": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GOMARKR": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GOPERF2": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GOPERFS": "DISPLAY_INTERFACE_ROUTINES.agc",
    "REFLASH": "DISPLAY_INTERFACE_ROUTINES.agc",
    "REFLASHR": "DISPLAY_INTERFACE_ROUTINES.agc",
    "REGODSP": "DISPLAY_INTERFACE_ROUTINES.agc",
    "REGODSPR": "DISPLAY_INTERFACE_ROUTINES.agc",
    # sw-28 symtab sweep-9 batch: size-3 TS/CAF/TCF + CAF/TS/TCF roots.
    "CLOCPLAY": "DISPLAY_INTERFACE_ROUTINES.agc",
    "EXDSPRET": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GODSPRET": "DISPLAY_INTERFACE_ROUTINES.agc",
    "PRIODSPR": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GOPERF2R": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GOPERFRS": "DISPLAY_INTERFACE_ROUTINES.agc",
    "GODSPR2": "DISPLAY_INTERFACE_ROUTINES.agc",
    "RRTONLY": "P20-P25.agc",
    "NORDSTAL": "P20-P25.agc",
    "RATEDAMP": "P-AXIS_RCS_AUTOPILOT.agc",
    "NORLITE": "SERVICER.agc",
    "POOFIZZ": "FRESH_START_AND_RESTART.agc",
    # sw-29 symtab sweep-10 batch (branch sw-29-symtab10,
    # sweep29_differential.rs): twelve smallest self-contained roots — the
    # SIZE-1 `TC <land>` tier (one step: Z = word & 0o7777, Q cell parks
    # own+1, A untouched). Culled from the size-1 pool: OCT/DEC/EQU data
    # words (ALLREAD, DT/TAU, CHRPRIO, ... — not code), `CAF/CA/TS <cell>`
    # fall-in glues (GODSP, GODSPR, GOMARK2, COPYNORM, ... — the tail word
    # belongs to the next label's live chain, DEFER with it), INTERPRETER/
    # P51-P53 TC-into-INTPRET chains (DOT, R51F, LDANZIG — DEFER), and
    # ledger-DEFER'd chain members (DORSTART->STARTSUB, SELFCHK targets).
    "ENDLRH": "SERVICER.agc",
    "ENDPASTE": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "UPDTMEND": "EXTENDED_VERBS.agc",
    "THDUMP": "THROTTLE_CONTROL_ROUTINES.agc",
    "ULLAGOFF": "BURN,_BABY,_BURN_--_MASTER_IGNITION_ROUTINE.agc",
    "P72": "P32-P35,_P72-P75.agc",
    "P73": "P32-P35,_P72-P75.agc",
    "MIXAD": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "TCWAIT": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "SELFCHK": "AGC_BLOCK_TWO_SELF-CHECK.agc",
    "GEOIMUTT": "IMU_PERFORMANCE_TESTS_2.agc",
    "GOALMCYC": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    # sw-28 symtab sweep-11 batch (branch sw-28-symtab11,
    # sweep30_differential.rs): twelve size-3/4 roots from the sweep29
    # clean-tail pool — CS/TS/TS-TS/MASK helper shapes added. Culled from
    # the pool (ledger notes, not ported): WRITEV (TS L + numeric CA +
    # TCF -9D negative-label corner), IRIG1 (TS EBANK bank-register
    # re-encode), MARKPERF (standalone MASK re-decode), POSCHECK/SETTIME/
    # ENDMODE (INDEX-fold, issue #19 class), CHKLIST/POSEC (EXTEND
    # re-decode), and the first-word-jumps-away dead-tail set (GOPERF4R,
    # WHATEXIT, C33JMP, C*MM*N3, GLAMPTST, NODESSM, PIPFREE2, RTRNCADR).
    # ragc quirks mirrored: bit11 of a memory-operand word is address
    # (14MS = window ROM cell 0o3136, read live); CS image keeps
    # bit15 == bit14 so its TS clamp cannot arm; MASK reads the store
    # cell's seed before the TS overwrites it (SERVICER pair).
    "BADEND": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "DEFUNCT": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "FCOMPSET": "THROTTLE_CONTROL_ROUTINES.agc",
    "IGNITE1": "BURN,_BABY,_BURN_--_MASTER_IGNITION_ROUTINE.agc",
    "POS2CHK": "SERVICER.agc",
    "ZERODATA": "LANDING_ANALOG_DISPLAYS.agc",
    "+QMIN": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "-QMIN": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "DOWNGTS": "AOSTASK_AND_AOSJOB.agc",
    "CHECKIN": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "NODVMON1": "SERVICER.agc",
    "USEGTS": "SERVICER.agc",
    # sw-29 symtab sweep-12 batch (branch sw-29-symtab12,
    # sweep31_differential.rs): twelve SIZE-1 `TC <land>` roots, the
    # smallest remaining SELFCHECK-OK unported sections — same one-step
    # shape as sweep-10 (Z = raw operand field, Q parks own+1, A
    # untouched). Culled from the size-1 pool (ledger notes, not ported):
    # the `CAF/CA/TS <cell>` fall-in glues whose tail word belongs to the
    # next label's live chain (2SECDELY, CNTRCHK, COPIES, FLATOUT,
    # FLATOUT2, FULLTIME, GODSPR1, GOPROG3, IMUSTALL, MARKWAKE,
    # MMDSPLAY, NEWMODEA, NEEDLES, PLAYJUM1, PREMON1, PRIODSP, RDLONOR,
    # REQDATZ, SETPOS2, SETUP71, VBAD, ZACCDOT, DOCKED, BORTENT, NVSUB,
    # DP1OUTSF's L14/OUT tail... — DEFER with their chains, sweep-10
    # rule), OCT/DEC data-word labels (6SECS, DT/TAU, ELRCODE1, RNDCON,
    # VNDSPCON), SPT arithmetic fall-throughs (2.0SPT, 2.11SPT), the
    # INDEX-fold corner Q+10000 (issue #19 class), the AGC self-check
    # SOPTION1-7/SOPTON10 chain (TC into SELFCHK targets — DEFER),
    # P57OPT2/R51.2 (P51-P53 live chains), NDCMPTST (`TC L` lands on
    # register cell 0o1, unseedable next fetch), DOSUBLST/CHECKTAB/
    # LOOP2/SETTIME4/STCLOK1/STCLOK2 fall-in glues.
    "CL1/NET+": "AOSTASK_AND_AOSJOB.agc",
    "DKALT": "P-AXIS_RCS_AUTOPILOT.agc",
    "DP1OUTSF": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "END2DEC": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "ENDCHKG": "IMU_PERFORMANCE_TESTS_2.agc",
    "GOPROG2": "FRESH_START_AND_RESTART.agc",
    "LOADLV1": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "LRALT": "P20-P25.agc",
    "NVSUBB": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "P70": "P70-P71.agc",
    "P71": "P70-P71.agc",
    "P74": "P34-P35,_P74-P75.agc",
    # sw-30 real-logic batch (branch sw-30-logic1, sweep32_differential.rs):
    # EIGHT self-contained SIZE-4..8 arithmetic/logic bodies — the tier
    # above the exhausted jump/glue shapes: INDEX folds, CA/CS/AD/ADS/TS/
    # XCH math, CCS-cell scanner, EXT BZMF arms; every landing is a raw
    # TC/TCF/BZMF operand at a ledger-verified label cell (NEXTCDU,
    # LVMINLM, ZEROLSTY(+3), POSALPH(+2), GOODARG+1, FUNCT2/DEFUNCT/
    # NEGFNCT2, RESETRPT). Culled from the size-4..8 SELFCHECK-OK pool
    # (ledger notes, not ported): live-chain fall-ins (COUNT'EM and
    # +AZ/-AZ/-EL end on CCS A and fall through to the next label;
    # BOTHSGN->FIXCLPAS, ADDITIN->NEGUSUM (ADDITIN later ported sw-79
    # with its own harness entry: the fall-in chain is fully ROM-asserted),
    # NEGEDOT tail, ZEROPLUS->
    # GOODNEG chain, SIGNMPAC fall-in — DEFER with their chains),
    # INTERPRETER/INTPRET+NOVAC legs (the whole bank-0/1/3 INTERPRETER
    # pool: ABS, DDV, DMP, DSU, REGUP, VLOAD, LXA, LXC, XSU, RIGHT-,
    # LEFT-, DOSSHFT, VSHRRND, POLY*, TLOAD, EXIT... — DEFER), the
    # INDEX/TCF re-decode corners (+XMIN's TCF PJETSLEC-6 computed leg,
    # ENDSCALE's INDEX-folded TC words, ROOTSTOR's `TCF 2` = C(Q)
    # register landing — issue #19/#20 class), DEGCOM (TC SHORTMP,
    # unported INTERPRETER multiply), GLINVERT (TCF lands via EQUALS
    # RESUME on register cell 0o17, NDCMPTST rule), the AGC
    # self-check/DEFER chains (CHECKNJ, FXADRS, 2EBANK, BNKOPTN,
    # COMADRS, NXTBNK, NXTSUPR, BNKCHK, 27TO30, PASTEVB, COMPTST1/
    # DCOMPTST/DECTEST chain), and label-boundary data words (3990DEC).
    "COMZERO": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "COMNEG": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "LATVNEG": "LANDING_ANALOG_DISPLAYS.agc",
    "NEGVMAXY": "LANDING_ANALOG_DISPLAYS.agc",
    "SETNEGU": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "ZEROHIGH": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "NEGFNCT1": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "+EL": "LUNAR_LANDING_GUIDANCE_EQUATIONS.agc",
    # sw-31 real-logic batch 2 (branch sw-31-logic2, sweep33_differential.rs):
    # SEVEN more self-contained SIZE-4..8 roots, all bank 0o21 — siblings of
    # the sw-30 tier: EXT BZMF arms (LASTNEGY lands the ported NEGVMAXY,
    # LASTPOSY's `+2` operand is its own CS word and the in-root tail runs
    # to ZEROLSTY), pool-CAF/INDEX-folded TS stores (TGOFFNOW, NEGFIRE),
    # straight-line CS/AD/XCH/CAF math (POSVMAXY, NEGVMAXY's positive
    # twin), the ragc ccs four-band scanner fully vectorized (CTRCHECK:
    # pos chain lands via `TCF +2` == the `TCF ZAPTJ` word, zero -> first
    # TC Q park 0o3711, neg -> TCF ZAPTJ, -0 -> second TC Q park 0o3713),
    # and NEGCHECK whose -0 arm falls through the straight-line SETCTR +
    # ported ZAPTJ tail (11 steps, Z := 2, park 0o3702). Probe-proven:
    # ragc's INDEX fold is ONE-SHOT (idx_val clears at the following
    # fetch), so `INDEX / CS / CCS A` scans RAW A. Culled from this
    # batch's size-4..8 pool (ledger notes, not ported): NOTALLOW (CA
    # operand 0o6010 = BANK_IDX_REF path, issue #19 class), SPSRCS and
    # POSTHRST (ccs -0/zero arms cascade into unported SPSSTART MP /
    # NEGCHECK-chain legs — DEFER with that chain), TIMEGMBL/TIMQGMBL
    # (LXCH Q save-shuffle + fall into ALPHATRY chain), MULBUSH (SCALLOOP
    # fall-in), ZEROLOUP/REVERSAL (fall into LOUPE/CCS QRCNTR live chain).
    "POSVMAXY": "LANDING_ANALOG_DISPLAYS.agc",
    "LASTNEGY": "LANDING_ANALOG_DISPLAYS.agc",
    "LASTPOSY": "LANDING_ANALOG_DISPLAYS.agc",
    "TGOFFNOW": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "NEGFIRE": "SPS_BACK-UP_RCS_CONTROL.agc",
    "CTRCHECK": "SPS_BACK-UP_RCS_CONTROL.agc",
    "NEGCHECK": "SPS_BACK-UP_RCS_CONTROL.agc",
    # sw-32 real-logic batch 3 (branch sw-32-logic3, sweep34_differential.rs):
    # EIGHT self-contained roots (picker size tier 4..8) WIDENED beyond bank
    # 0o21: TJET_LAW b17 (CHKMINTJ EXT BZMF legs land COASTTJ 0o3455 raw /
    # RETURNTJ 0o3521; MAXJETS CAF pool/ADS/CAF straight-line lands TJCALC
    # 0o3402), P20-P25 b25 (RADLITES ccs-A four bands, -0 raw-PC 0o3620
    # never executed, zero band vector-unreachable under ragc ad wrap;
    # VLIGHT RAW-A TS-first with BOTH clamp arms live, TS L scans the
    # clamped value), SERVICER b33 (USEVF ONE-SHOT INDEX + 12-bit CA fold,
    # TCF lands WSTOR 0o3432), AOTMARK b7 (VERIFYMK: ragc mask s15-port
    # caps A at 0o37777 -> ccs neg/-0 bands structurally DEAD), superbank
    # b43 (ENDSUMS EXT BZF via the disasm extb path: same word decodes TCF
    # without EXTEND; taken 0o3363 SELFCHK / fall TC parks 0o3156 lands
    # 0o3547), and SPS_BACK-UP b21 (TJZERO pool CA + raw TCF operand
    # 0o3657, POSTHRST+1 NDX word never executed; the `+7` words at 0o3771
    # belong to the next section). KEEP-CULLED honored: +XMIN (sw-30
    # TCF-computed-leg note) and POSTHRST (sw-31 chain-leg cull) ported
    # green in the scratch run but were SWAPPED OUT, not admitted.
    # COMANCHE-ABSENT except ENDSUMS (EXTENDED_VERBS SHARED-VERBATIM).
    "CHKMINTJ": "TJET_LAW.agc",
    "MAXJETS": "TJET_LAW.agc",
    "RADLITES": "P20-P25.agc",
    "VLIGHT": "P20-P25.agc",
    "USEVF": "SERVICER.agc",
    "VERIFYMK": "AOTMARK.agc",
    "ENDSUMS": "EXTENDED_VERBS.agc",
    "TJZERO": "SPS_BACK-UP_RCS_CONTROL.agc",
    # sw-33 real-logic batch 4 (branch sw-33-logic4, sweep35_differential.rs):
    # EIGHT self-contained roots (picker size tier 4..8): TJET_LAW b17
    # (RUFLAW1 EXT BZMF raw-A take via -0/overflow lands SMALRATE 0o3707,
    # fall TC parks 0o3670 lands RUFSETUP 0o3745; SMALRATE/RUFLAW2 ride the
    # ragc TWO-STEP `tc Q` cell-2 hop, Q := 3 at landing, ccs4 ROTSENSE
    # legs 13/12/12/11 steps with CAF NEGONE cell 0o7752 LIVE, land
    # RUFLAW12 0o3671; RUFLAW2 `ts A` self-store leaves raw A, +1 clamp arm
    # live via EDOT 0o37776 -> FULLTIME 0o3520, -2 band structurally dead),
    # P20-P25 b25 (LITIT qxch Q<->wr15-cell swap, TC park 0o3637 lands the
    # TRKFLON+1 NDX word 0o4602 0o61035 never executed; ONLITES ONE-SHOT
    # INDEX fold onto pool 0o4753+idx, mask s15 se() caps A so the TS
    # clamp is structurally DEAD, lands in-batch LITIT 0o3634), AOTMARK b7
    # (GETMKS pool CAF ZERO + LOW9 0o5004 + MASK/TS MARKSTAT + CAF MKVB54*,
    # ENDMARKS INHINT + TC WAITLIST park 0o2322 landing the 0o5203 INHINT
    # word never executed, SURFEND mask-capped TS clamp DEAD across 7 probe
    # seeds). COMANCHE-ABSENT all eight (AOTMARK ENDMARKS exists only as
    # the SXTMARK.agc CAF-ONE/2CADR variant -> COMANCHE-DIFFERS).
    "RUFLAW1": "TJET_LAW.agc",
    "SMALRATE": "TJET_LAW.agc",
    "RUFLAW2": "TJET_LAW.agc",
    "LITIT": "P20-P25.agc",
    "ONLITES": "P20-P25.agc",
    "GETMKS": "AOTMARK.agc",
    "ENDMARKS": "AOTMARK.agc",
    "SURFEND": "AOTMARK.agc",
    # sw-34 real-logic batch 5 (sweep36): +/-AZ & -EL b11 sign/bit scanners
    # (+EL siblings: single-bit MASK feeds CCS A, zero/positive arms only);
    # SETMAXDB b20 (qxch Q<->RUPTREG1 swap, DB via CAF WIDEDB live);
    # TSNEXTS b17 (raw-A TS clamp arms LIVE, CS operand fixed-bank 0o5764);
    # SKIPPAXS b16 (MASK BIT12 into ADS read-modify-write sum);
    # DATAOUT b21 (ragc special-cell 0o60 TS store invisible; raw-A clamp
    # skips CAF BIT3; accumulate-style EXT WOR); XMKRUPT b7 (pool ZERO/BIT10
    # live, TCF +4). COMANCHE-ABSENT: seven of eight; SETMAXDB exists in
    # Comanche055 P40-P47.agc as a DIFFERENT routine (`CA MAXDB / TS ADB /
    # CS DAPDATR1 / MASK BIT4 / ADS DAPDATR1 / TC Q`) -> COMANCHE-DIFFERS.
    # JETSOFF b16 culled: entry `TC WRITEP-1` + ragc TC-Q quirk = dead
    # mid-call tail, not self-contained.
    "+AZ": "LUNAR_LANDING_GUIDANCE_EQUATIONS.agc",
    "-AZ": "LUNAR_LANDING_GUIDANCE_EQUATIONS.agc",
    "-EL": "LUNAR_LANDING_GUIDANCE_EQUATIONS.agc",
    "SETMAXDB": "DAP_INTERFACE_SUBROUTINES.agc",
    "TSNEXTS": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "SKIPPAXS": "P-AXIS_RCS_AUTOPILOT.agc",
    "DATAOUT": "LANDING_ANALOG_DISPLAYS.agc",
    "XMKRUPT": "AOTMARK.agc",
    # sw-34 real-logic batch 6 (sweep37): TJET_LAW b17 sign/scaling roots
    # SETSENSE (TS ROTSENSE + MP BIT5 into CCS three-TCF fan-out, -0 direct
    # land), SCALEE (double-MP rescale, raw-A BZF zero/-0 arms), ZONE4,4
    # (double ONE-SHOT INDEX fold into BZMF), FORMULA1 (11-bit CS field hits
    # the LIVE window word; DXCH pair (0o1746,0o1747) + fresh-divisor DV
    # readback); P-AXIS b16 TURNOFFR (raw-A clamp skips 2nd TS, EXTEND WAND
    # accumulate), TSNEXTP (ragc CHAN31 read hardwired 0o77777 -> MANMODE
    # dead arm; CCS A fan-out), RUTH (two MASK/EXT/BZF bit tests, fall-
    # through block); DAP b20 ZATTEROR (CAF EBANK6/XCH EB write+readback
    # quirk, TS L, CDU trio via ragc SPECIAL reg reads 0).
    # sw-36 real-logic batch 7 (sweep38): Q,R-AXES DAP b17 + TRIM-GTS b21.
    # MINQR (TS TJV raw-A clamp skip-CA / CA windowed MINADR / CAF ONE pool);
    # MINRTN (leading TS AXISCTR makes the INDEX-cell seed DEAD — both folds
    # ride wr15(A-in); CCS-on-cell bands on the sign_extend image incl the
    # raw-0o77777 -0 skip3 arm; BZF MIMRET); TOPSEUDO (CS QRBIT/MASK
    # RCSFLAGS bit-11 clear / CA windowed HANDADR); MIMRET (CCS A two-leg
    # fan, invisible decrement under CAF ONE); FEEDBACK (CS fixed-cell 0o6250
    # THREE / raw-A BZMF k-extended encoding 0o63106 / TWO-through-TCF vs
    # ONE leg / INDEX fold of live AXISCTR through the 11-bit RAM mask);
    # POSDRIVE (TS L / INDEX-folded XCH via get_kaddr_ram 11 bits / EXT MP L
    # / CCS-on-L sign_extend-image four-TCF fan-out; L-positive leg
    # structurally dead for this operand pair); NEGATE (DCS raw complements
    # into A/L then DXCH swaps pair (0o1741,0o1742) — cells keep the
    # complements); GOODARG (CAF TWELVE reads the UNBANKED-FIXED cell 0o5741
    # through the full 12-bit data field). CULLS honored: JETSOFF/FIREP,
    # NOROTAT (TC WRITEP-1 shape), MOREIDLE/CHECKUP/PFLITEDB (TC dead tails),
    # CALLACCS (live NOVAC); PRODUCT b21 culled (cls-2 EXT-encoded ADS words
    # with no EXTEND consumer — #19/#20-class re-decode); MANMODE b16 not
    # SELFCHECK-OK. COMANCHE-ABSENT: all eight (Q,R-AXES_RCS_AUTOPILOT and
    # TRIM_GIMBAL_CONTROL_SYSTEM are LM-DAP modules with no Comanche055
    # counterpart and no cross-module label collisions).
    "MINQR": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "MINRTN": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "TOPSEUDO": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "MIMRET": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "FEEDBACK": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "POSDRIVE": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "NEGATE": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "GOODARG": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    # sw-40 real-logic batch 9 (sweep40): KALCMANU b22 + AOSTASK b20 +
    # IMU b37 (plain FBANK window: 0o37 > 0o33 reads straight, superbank
    # remap only shifts fbanks 0o30..0o33) + ALARM_AND_ABORT /
    # SERVICE_ROUTINES fixed bank 2. ENDROLL (CA CPHI / TS CDUXD through
    # the 11-bit RAM mask 0o1634 / CAF ZERO / TS OMEGAPD+DELDCDU+DELPEROR,
    # fall 0o3234); MANUSTOP (CAF ZERO / TS x6 rate cells / CA CPSI,CTHETA
    # / TS CDUZD,CDUYD, fall into ENDROLL 0o3226); SKIPDB2 (CA ABSAOS / AD
    # 1JACCU x2 / TS ANET: raw-A double AD CAN arm the TS clamp — ragc ts
    # clamps +1/-2 RAW, stores oc(A) band-masked, skips the word, landing
    # 0o3467); GUESS1 (CAF POSMAX / TS TORQNDX,+1 / CA CDUX — cell 0o32 is
    # ragc's SPECIAL-reg window (0o32..0o60), writes there are invisible:
    # feed live reads only / TS LOSVEC / TC ESTIMS raw land, Q parks
    # own+1); ABORT2 (TS ALMCADR raw-A clamp arms SKIP the INDEX Q fold:
    # armed leg CAFs cell 0 = A itself, store rides oc(raw seed); not
    # armed: CAF operand q&0o7777, live cell se-read; TC BORTENT raw land
    # 0o5574, Q := 0o5650); BOTHABRT (same fold/clamp split, TS L through
    # the oc port, TCF CHKFAIL1 0o5603 raw, no park); WHIMPER (CA TWO / AD
    # Z adds the LIVE PC 0o5636 -> BRUPT always 0o5640, clamp dead /
    # RESUME lands C(0o15=REG_PC_SHADOW)-1 masked 0o7777; TC POSTJUMP +
    # CADR ENEMA dead tail pinned); COMFLAG (INDEX ITEMP1 one-shot folds
    # TS FLAGWRD0 to (0o74+idx)&0o1777 / LXCH ITEMP3 moves L not A /
    # RELINT / TC L: Q parks 0o5516, Z RAW-lands cell 0o1 itself).
    # COMANCHE: GUESS1 + COMFLAG SHARED-VERBATIM; WHIMPER instruction-
    # identical (Comanche section carries trailing SETLOC/BANK pseudo-op
    # lines -> section not byte-equal); ENDROLL/MANUSTOP/ABORT2 DIFFER
    # (Comanche ends sections early: TC STOPRATE / bare TC BORTENT);
    # SKIPDB2, BOTHABRT ABSENT. CULLS: INTLZE (b21, EXT WOR + plain cls-2
    # ADS IMODES33 read-modify-write re-decode corner, issue #19/#20
    # family — KEEP-CULLED); MANUOFF (BZMF raw-lands 2NDRETRN, an unported
    # target cell — not self-contained).
    "ENDROLL": "KALCMANU_STEERING.agc",
    "MANUSTOP": "KALCMANU_STEERING.agc",
    "SKIPDB2": "AOSTASK_AND_AOSJOB.agc",
    "GUESS1": "IMU_PERFORMANCE_TESTS_2.agc",
    "ABORT2": "ALARM_AND_ABORT.agc",
    "BOTHABRT": "ALARM_AND_ABORT.agc",
    "WHIMPER": "ALARM_AND_ABORT.agc",
    "COMFLAG": "SERVICE_ROUTINES.agc",
    # sw-41 real-logic batch 10 (sweep41): IMU_MODE_SWITCHING b7 x2 +
    # LANDING_ANALOG_DISPLAYS b21 + AOSTASK b20 + EXECUTIVE fixed2 +
    # IMU_COMPENSATION b6 + POWERED_FLIGHT b23. COARSERR (AD COARSTOL
    # 0o3107 live window word 0o77511 -> se / EXT BZMF raw-A fan: fall ->
    # TC ALARM Q parks 0o3105, branch -> 0o3076 no park); LATVPOS (INDEX
    # ITEMP5 one-shot folds CS word k: rope 0o41700 &0o7777 = 0o1700, the
    # symtab 0o3700 is NOT the k field, word truth wins / CS complements
    # sign -> BZMF branches on cell >= 0 incl +/-0, negative falls to TCF
    # +5 = 0o2771); DBONE (two INDEX folds (0o54143+C(0o163))&0o1777 and
    # (0o54146+C(0o164))&0o1777, -0 fold = ones-complement identity; raw-A
    # TS clamp skips CA DBVAL2, second store repeats clamp image; seeds
    # kept < 0o455 to stay out of the #20 class-fold re-decode); CHANG2
    # (CS LOC / TS L oc port / CAF EXECBANK live 0o5163=0o2602 / TS BBANK
    # PORT: FB cell4 := store&0x7C00, EB cell3 := (store&7)<<8, TCF lands
    # 0o2706 through the NEW bank-1 window 0o30165); 1/PIPA (CAF LGCOMP
    # window ROM live / XCH EBANK swaps CAF value INTO the bank port, old
    # EBANK 0 -> A / TS MODE / CCS GCOMPSW at 0o1477 sits INSIDE the EBANK
    # window the XCH just moved -> harness pre-seeds all 8 slots, port
    # eats the live cell: zero skip1 A:=0, -0 (se 0xFFFF) PC+3 straight to
    # 0o3300 in 4 steps, positive A--, negative A:=(^A)-1 skip2 -> TCF
    # IRIG1 0o3361; both relative TCFs decode data 0o3300); CDUTRIGS (CA
    # CDUX/Y/Z 0o32..0o34 SPECIAL-reg window: seeds invisible, live reads
    # only / TS x3 CDUSPOT+0,2,4, fall 0o3557); AUG2 (INDEX ITEMP1 folds
    # TS word 0o55400 to EBANK-window cell 0o1410 VISIBLE / raw-A clamp
    # skips CAF BIT14 / ADS GYROCMD 0o47 = SPECIAL window: store invisible,
    # A sum lives / TCF AUG3 0o3541 no park). COMANCHE: COARSERR, CHANG2,
    # CDUTRIGS, AUG2 SHARED-VERBATIM; 1/PIPA DIFFERS (Comanche appends
    # INHINT); LATVPOS, DBONE COMANCHE-ABSENT. CULLS: AUG3/LASTSEG (EXT MP
    # double-precision chains), PIPUSE1 (first-word TC jumps away, tail
    # dead), ONEBASE/EXBRAK (TC INTPRET live chains), DGOODCHK (EXT RAND
    # CHAN33 = ragc hardwired 0o77777, single live leg), EIGHTEEN (SERVICER
    # pseudo-op section artifact), NEGTHRST (2 live ops, rest belongs to
    # the +7 label section).
    "COARSERR": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "AUG2": "IMU_MODE_SWITCHING_ROUTINES.agc",
    # sw-42 real-logic batch 11 (sweep42): PINBALL b40-superbank +
    # KALMAN b16 x2 + P-AXIS b16 + IMU_COMPENSATION b6 x2.
    "360-CDU": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "ROTORQUE": "KALMAN_FILTER.agc",
    "SMALLTJU": "KALMAN_FILTER.agc",
    "CALCPERR": "P-AXIS_RCS_AUTOPILOT.agc",
    "NBD2": "IMU_COMPENSATION_PACKAGE.agc",
    "DRFTSUB2": "IMU_COMPENSATION_PACKAGE.agc",
    # sw-41 real-logic batch 12 (sweep43): KALCMANU b22 + IMU_PERF b37 +
    # P20-P25 b25/b33 + Q,R-AXES b17 + AOSTASK b20 landing-pin roots.
    "TIMECHK": "KALCMANU_STEERING.agc",
    "SLEEPIE": "IMU_PERFORMANCE_TESTS_4.agc",
    "REPOSRPT": "P20-P25.agc",
    "NOMORE": "P20-P25.agc",
    "LRSCK": "P20-P25.agc",
    "R297": "SERVICER.agc",
    "-XTRANS": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "NOTMUCH": "AOSTASK_AND_AOSJOB.agc",
    "LATVPOS": "LANDING_ANALOG_DISPLAYS.agc",
    "DBONE": "AOSTASK_AND_AOSJOB.agc",
    "CHANG2": "EXECUTIVE.agc",
    "1/PIPA": "IMU_COMPENSATION_PACKAGE.agc",
    "CDUTRIGS": "POWERED_FLIGHT_SUBROUTINES.agc",
    # sw-43 real-logic batch 13 (sweep44): Q,R-AXES b17 + IMU_COMPENSATION
    # b6 + THROTTLE b31 + PHASE_TABLE b2 + DAPIDLER b20 landing-pin roots.
    # COMANCHE: CON1/ONEORTWO SHARED-VERBATIM (PHASE_TABLE_MAINTENANCE);
    # NEEDLER/NEEDLER2/NEEDLES3 DIFFER (C055 RCS-CSM_DIGITAL_AUTOPILOT
    # rewrote the dispatch: CAF BIT4/RAND/BZF/ADS/TC Q vs SIX/BZF/WAND and
    # TCF RETNMORE tails); TRYGTS/GCOMPZER/LOWFCOLD COMANCHE-ABSENT.
    # Quirks: TRYGTS -0 CCS ALLOWGTS skip lands on the EXTEND-less READ
    # word, ragc decodes 0o000005 as TC (Z:=5, Q parks 0o2634); GCOMPZER
    # XCH EBANK ebank=(v&0x700)>>8 with EB/BB cell re-encode (0o1471 ->
    # EB 0o1400, BB 0o14003); ONEORTWO LXCH BBANK store drives
    # ebank=v&7/fbank=(v>>10)&0o37 (EB=(v&7)<<8, FB=fbank<<10, BB=merged);
    # CON1 CA Q raw passthrough (-0 stays 0xFFFF -> TS stores 0o77777, no
    # skip), ROR SUPERBNK se(oc(A)&0x7FFF | io&0x7FFF); MASK engine-faithful
    # form is A & rd15(cell) (NEEDLER2 rcs=-0 leg proves it, mask_mem's
    # oc-trim would drop bits 14/15).
    "TRYGTS": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "GCOMPZER": "IMU_COMPENSATION_PACKAGE.agc",
    "LOWFCOLD": "THROTTLE_CONTROL_ROUTINES.agc",
    "CON1": "PHASE_TABLE_MAINTENANCE.agc",
    "ONEORTWO": "PHASE_TABLE_MAINTENANCE.agc",
    "NEEDLER": "DAPIDLER_PROGRAM.agc",
    "NEEDLER2": "DAPIDLER_PROGRAM.agc",
    "NEEDLES3": "DAPIDLER_PROGRAM.agc",
    # sw-43 real-logic batch 14 (sweep45): FRESH_START b5 + RCS_FAILURE_
    # MONITOR b6 + T4RUPT b6 + AOSTASK b20 + SERVICE_ROUTINES b0 +
    # IMU_PERF b37 + DAPIDLER b20. SKIPSIM (12-word zero/flag chain, TS
    # clamp modeled, unarmed on engine legs); VOPENED (INDEX L folds the
    # CS 5FAILTAB/6FAILTAB 12-bit read cells, MASK pool legs, CS Q raw
    # complement); DSPOUTSB (TS -0 clamp leg skips CS ZERO: A := +1,
    # steps 5); 1/ACCONT (EXT MP pair + AD A + AD L, DB/DBVAL1 alias the
    # same cell 0o1343); OK2DELAY (live FBANK cell, CAF WAKECAD plain-CA,
    # TCF raw-12-bit land on ported DLY2-1 @0o5211); TORQUE (word truth:
    # INDEX 0o1416/TS 0o5420 vs symtab era-flag 0o2416/0o2421 — sw-41
    # rule, store cell = fold & 0o1777; TC parks raw PC cell 0o2126);
    # DISPRATE (symtab era-flag vs word k again: reads 0o1421..23, AK
    # stores 0o1760..62; XCH fetches old AK raw-15 as final A).
    # COMANCHE: SKIPSIM/DSPOUTSB/OK2DELAY/TORQUE SHARED-VERBATIM;
    # VOPENED/1-ACCONT/DISPRATE COMANCHE-ABSENT (full-section diff).
    # CULLS: LOOPRATE (b16: INDEX DAPTEMP6 folds the EXT MP word ->
    # EXT-MP re-decode #19/#20 corner); ISWCALL/SWCALL (INDEX-folded TC
    # word landing dispatch, same subsumed family); STMIN- (triple
    # INDEX folds + cross-root FAIL- leg). KEEP-CULLED honored.
    # sw-44 real-logic batch 15 (sweep46): AOSTASK b20/b21 + block-two
    # self-check b43 superbank + IMU_PERF b37. GOODEPS1 (EXT MP pair chain,
    # word-truth COEFFR/Q cells 0o1627/0o1626 — the 2nd MP re-reads the
    # just-stored erasable cell, not the symtab-era 0o32xx; TCF raw land
    # 0o2647 JACCUV); GOODEPS2 (`CA -EPSILON` word = plain cell 0o155;
    # NEGMAX pool word = +1 ones-complement guard; fall 0o2647); SOMEAOS
    # (INDEX-folded TS stores: s15_add(0o054146/0o054145, live C(0o164/
    # 0o163)) & 0o1777 — a -0 fold end-arounds back onto 0o145, a +2 seed
    # moves DBB4 to 0o147; TCF raw land SKIPDB2 0o3462 ported); 1/ACCSET
    # (CAF ZERO live pool read, word-truth stores 0o1536/0o1540/0o1424/
    # 0o1425, fall TC BANKCALL); COMMFX (-0 seed arms TS clamp, A := +1,
    # CA S+ZERO skipped — clamp eats its skip slot inside its own step,
    # 5 steps, same 0o3560 landing); FXFX (BZF word 0o013576: operand
    # carries exb nibble 1 — with EXTEND latched it is the extended
    # zero-test raw-land 0o3576; clamp-eaten-EXTEND plain-decodes to TCF
    # and jumps UNCONDITIONALLY, 9 steps; nonzero leg TC parks Q=0o3576,
    # 11 steps; all legs land 0o3604); NOEBANK (windowed b43 CA cells
    # 0o3257/0o3260 = 0o61/0o1373, fall INHINT ERASLOOP); IMUBACK
    # (word-truth stores 0o1414/0o1440/0o1441/0o1576, fall NBPOSPL).
    # COMANCHE: COMMFX/FXFX/NOEBANK SHARED-VERBATIM; IMUBACK DIFFERS (CM
    # lacks TS OVFLOWCK); GOODEPS1/2/SOMEAOS/1-ACCSET COMANCHE-ABSENT
    # (full-section diff). CULLS: USPRCADR (INTPRET micro-return: INDEX Q
    # fold + TCF Q+10000 computed Q-return dispatch — INTPRET machinery).
    # KEEP-CULLED honored (LOOPRATE/ISWCALL/SWCALL/STMIN- stay culled).
    "GOODEPS1": "AOSTASK_AND_AOSJOB.agc",
    "GOODEPS2": "AOSTASK_AND_AOSJOB.agc",
    "SOMEAOS": "AOSTASK_AND_AOSJOB.agc",
    "1/ACCSET": "AOSTASK_AND_AOSJOB.agc",
    "COMMFX": "AGC_BLOCK_TWO_SELF-CHECK.agc",
    "FXFX": "AGC_BLOCK_TWO_SELF-CHECK.agc",
    "NOEBANK": "AGC_BLOCK_TWO_SELF-CHECK.agc",
    "IMUBACK": "IMU_PERFORMANCE_TESTS_2.agc",
    # sw-45 real-logic batch 16 (sweep47): P51-P53 b15 + AOTMARK b7 +
    # P-AXIS b16 + THROTTLE b31 + PINBALL b41 + block-two b43 superbank.
    # R59E (CAF SEVEN/MASK engine-form/EXT MP pair/CS HIGH9 fixed-window/
    # MASK AOTCODE/AD L/TS, XCH-free, clamp dead, fall 0o2455); REMARK
    # (CAF PRIO3 fixed 0o5015 via 12-bit k, MP BIT6 detent index, TS
    # 0o1552 word-truth store, fall 0o2603); DODAT (three-leg detent
    # dispatch: EXT BZMF A-raw 0 -> GETDAT 0o2063; AD NEG7 + EXT BZF
    # 10-step leg raw-0 arms at aotcode 0o000700 -> CODE7 0o2107; TCF
    # CODE1TO6 0o2123; XYMARK 0o1551); TURNOFFQ (turnoffr twin: raw-A
    # clamp skips QACCDOT TS, EXT WAND CHAN12 accumulate, TCF 0o012672
    # exb-nibble plain-decode raw-lands 0o2672); WHATOUT (clamp skips CS
    # ZERO, EXT QXCH RTNHOLD 11-bit k 0o1607, TCF 0o2251); UPDATVB (XCH
    # Q reads Q RAW, ragc xch stores oc(A) raw-16 into Q — 0x4000 seeds
    # collapse to 0; armed clamp eats the CAF slot: 4 vs 5 steps, Z =
    # 0o2347 landing address, TC POSTJUMP word NEVER fetched); 0EBANK
    # (TS EBANK port re-encode read-back 0, TC Q park 0o3375, ERASLOOP
    # 0o3414 shared with NOEBANK). COMANCHE: UPDATVB/0EBANK
    # SHARED-VERBATIM; R59E/REMARK/DODAT/TURNOFFQ/WHATOUT
    # COMANCHE-ABSENT (full-section diff). CULLS: SOPTION (TC LEFT5
    # exits at word 3/10, tail is another caller's entry — dead tail);
    # DSPCOM3 (TC DSPOCTWD at word 7/9, XCH/TC tail dead); NVCOM (TC
    # 2BLANK at word 2/9); SENDID (TC at word 5/8); DO1/NET+ (TC at
    # word 5/7). KEEP-CULLED honored (USPRCADR/LOOPRATE/ISWCALL/SWCALL/
    # STMIN-/FAIL- cross-root legs stay culled).
    "R59E": "P51-P53.agc",
    "REMARK": "AOTMARK.agc",
    "DODAT": "AOTMARK.agc",
    "TURNOFFQ": "P-AXIS_RCS_AUTOPILOT.agc",
    "WHATOUT": "THROTTLE_CONTROL_ROUTINES.agc",
    "UPDATVB": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "0EBANK": "AGC_BLOCK_TWO_SELF-CHECK.agc",
    "SKIPSIM": "FRESH_START_AND_RESTART.agc",
    "VOPENED": "RCS_FAILURE_MONITOR.agc",
    "DSPOUTSB": "T4RUPT_PROGRAM.agc",
    "1/ACCONT": "AOSTASK_AND_AOSJOB.agc",
    "OK2DELAY": "SERVICE_ROUTINES.agc",
    "TORQUE": "IMU_PERFORMANCE_TESTS_2.agc",
    "DISPRATE": "DAPIDLER_PROGRAM.agc",
    # sw-46 real-logic batch 17 (sweep48): RADAR_LEADIN b25 + SERVICER b33
    # + AOTMARK b7 + P20-P25 b25 + PINBALL b40 superbank + IMU-PERF b37 +
    # EXECUTIVE b1. R77IN (exb-nibble BZF +3 raw-lands own TS word, 6/8
    # step legs, armed CA+TWO leg skips the final TCF, landing 0o2060);
    # R12 (two MASK/BZF scanner legs, CS-fed MASK keeps raw-0 reachable);
    # DVMON (CS+AD feeds bzmf raw band, ADS store); SURFSTOR (CAF-fed TS
    # unarmable, ADS); HLIGHT (TS-first raw-A clamp arms skip CA, TS L
    # oc-port, HLITE == LRALTBIT same pool cell 0o4747); PROCKEY1
    # (superbank b40, TC parks Q 0o3521); VALMIS (word-truth DRIFTO
    # 0o1502 vs symtab 0o2502); JOBWAKE2 (armed TS skips CAF ZERO: LOCCTR
    # stores clamped A, 3 vs 4 steps). COMANCHE: JOBWAKE2
    # SHARED-VERBATIM; R77IN/R12/DVMON/SURFSTOR/HLIGHT/PROCKEY1/VALMIS
    # COMANCHE-ABSENT (full-section diff; CM SERVICER207 is a different
    # program). CULLS: DSP2DEC/READLO/SGNCOM/ENDIDLE/PUTADD/SFRUTNOR/
    # GOODRAD/P32-P72A/SHOWSUM/ABCLOAD/DSPALARM/SETPOS1/EXTLOGIC/DSPAB/
    # DSPABC/R21LEM/WOZERO/+ON (mid-body unconditional TC = dead tail,
    # another caller's entry); CGOTO/INDEX2/CALL/GOTOGE/XCHX/TIX/EXIT/
    # INTERPRETX (live INTPRET/NOVAC class). KEEP-CULLED honored
    # (USPRCADR/LOOPRATE/ISWCALL/SWCALL/STMIN/SOPTION/DSPCOM3/NVCOM/
    # SENDID/DO1-NET+ stay out).
    "R77IN": "RADAR_LEADIN_ROUTINES.agc",
    "R12": "SERVICER.agc",
    "DVMON": "SERVICER.agc",
    "SURFSTOR": "AOTMARK.agc",
    "HLIGHT": "P20-P25.agc",
    "PROCKEY1": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "VALMIS": "IMU_PERFORMANCE_TESTS_2.agc",
    "JOBWAKE2": "EXECUTIVE.agc",
    # sw-47 real-logic batch 18 (sweep49): PINBALL b40/b41 superbank + b2
    # fixed + IMU_MODE b7 + P20-P25 b24/b2 + EXECUTIVE b2 + ALARM b2.
    # ENTPAS0 (CS VD1 feeds final TS, unarmable); 11DSPIN (TS-first raw-A
    # arms skip CAF, armed TS2 fed RAW Q (XCH Q) skips the TC: land cell
    # 0o3446, XCH's oc(A) Q park survives instead of 0o3446); PIPUSE (TS
    # stores land in ragc SPECIAL-reg window 0o32..0o60 = INVISIBLE, port
    # models live A/Z only); R24LEM1 (ts get_kaddr_ram 11-bit mask moves
    # 0o3733-5 stores to the visible 0o1733-5 era slots, 0o37xx window
    # cells read through to bank ROM); JOBSLEEP (armed TS skips only the
    # CAF, TS FBANK cell re-encodes w & 0x7C00, TCF raw-lands 0o2777);
    # PROGLARM (LXCH L-side via se/oc ports, L NOT raw-exempt like A/Q;
    # DSPTAB+11D = 0o1035 decimal-truth word); NVSBCOM (AD Q RAW operand,
    # armed TS skips the LXCH: MONSAVE2 untouched, 3 steps); RRTRKF
    # (EXTEND is its own step, EXT BZF arms on step 6, 6-step legs both
    # ways; MASK engine form; 13,7,2 = live ROM cell 0o4615 word 0o10102).
    # COMANCHE: ENTPAS0/11DSPIN/PIPUSE/JOBSLEEP/NVSBCOM SHARED-VERBATIM;
    # PROGLARM DIFFERS (CM omits the LXCH word); R24LEM1/RRTRKF
    # COMANCHE-ABSENT (full-section diff). CULLS: LODNNTAB/SFRUTMIX/
    # FAIL-/CHKVISFZ/ENDNMTST/LONGGYRO/NEWLIST (multi-INDEX-fold #19/#20
    # class), DSPFMEM/PFAILOK/ABLOAD/NVSUBSY1/XCHSLEEP/P32-P72A/DOWNFLAG/
    # DECDSP/DSPA (mid-body unconditional TC = dead tail), 1-NETMIN (EXT
    # MP fold), INTERPRETX/RVQ/EXIT/RIGHT-/GENSCL/POWRSERS/ACOSSHR (live
    # INTPRET pool). KEEP-CULLED honored (+XMIN/2EBANK/E134567B
    # self-check DEFER chain; USPRCADR/LOOPRATE/ISWCALL/SWCALL/STMIN/
    # SOPTION/DSPCOM3/NVCOM/SENDID/DO1-NET+/DSP2DEC/SGNCOM/ABCLOAD/
    # CGOTO/TIX stay out; NEWLIST/NOUN land on culled SENDID/NVCOM).
    "ENTPAS0": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "11DSPIN": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "NVSBCOM": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "PIPUSE": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "R24LEM1": "P20-P25.agc",
    "RRTRKF": "P20-P25.agc",
    "JOBSLEEP": "EXECUTIVE.agc",
    "PROGLARM": "ALARM_AND_ABORT.agc",
    # sw-48 real-logic batch 19 (sweep50): SERVICE_ROUTINES b2 + FRESH_
    # START b4 + SERVICER b33 + P40-P47 b36 + P20-P25 b2 + DISPLAY_
    # INTERFACE b10 x2 + INTER-BANK_COMMUNICATION b2. B5OFF (CS pool then
    # MASK era keeps bit15==bit14: TS arms UNARMABLE, single leg; TC
    # parks own+1 0o5567); STATQUO (CS/MASK/ADS same-cell re-read, TCF
    # raw-lands 0o2224 NO park — Q asserted untouched); NODVMON2 (twin
    # shape, TCF 0o2375); ENGINOF1 (terminal TC parks 0o3565, Z raw
    # 0o2657); TRKFLON (MASK L k=1 is the read_s15 corner
    # se((oc(A)&rawL)&0x7FFF), NOT memory mask15; EXTEND own step: 5
    # steps both legs, BZF raw-land 0o6745 no park); HIPRIO (MASK
    # constant is a FIXED-ROM cell 0o5632 fed live; fall SETMARK 0o2527);
    # ASKIFNRM (MASK constant windowed cell 0o3541; fall 0o2535 stub);
    # SWRETURN (XCH FBANK cell 4 MOVES the window mid-root: FB=w&0x7C00,
    # BB=FB|(live eb&7), EBANK cell UNTOUCHED (only BBANK stores drive
    # ebank); fixed-bank-2 fetches unaffected; final A
    # = se(wr15(A0)) oc round-trip; TC BUF2 raw-lands era cell 0o133
    # seeded word 0o2, NEVER executed).
    # COMANCHE: B5OFF/HIPRIO/ASKIFNRM/SWRETURN SHARED-VERBATIM; STATQUO
    # DIFFERS (CM inserts EXTEND/DCA NEG0/DXCH -PHASE4 before TCF GOMOD);
    # NODVMON2/ENGINOF1/TRKFLON COMANCHE-ABSENT (full-section diff).
    # CULLS honored verbatim from sw-47 brief (+FAIL- multi-INDEX,
    # 1-NETMIN EXT-MP fold, INTPRETX/EXIT/RIGHT- live INTPRET, GOPROG2A/
    # DSPB/DSPC/DSPDC2NR/DSPDECWD/DSPDECNR/SAVELOCR/STILLRCS/ALTROUT/
    # LASTLRDT/UNZ2/IMUZERO2/ISSWON/TURNON/VBPROC/27TO30/MODESLP/TCGETCAD/
    # COARS/SENDPULS mid-body TC dead-tail or TC-head, CHANBITS chained,
    # STMIN- multi-INDEX).
    # sw-52 real-logic batch 21 (sweep52): SERVICER b33 + R31 b37 +
    # P70-P71 b21 + IMU_PERFORMANCE_TESTS_2 b37 + IMU_MODE_SWITCHING b7.
    # COMANCHE: GYROEXIT/STRTGYRO SHARED-VERBATIM; PON2/PON4 DIFFERS
    # (Comanche ERCOMP1 + swapped tails); HITEST/MUNG?/10,11
    # COMANCHE-ABSENT. ragc `ads` reads AND stores the SINGLE cell at
    # data & 0o1777 (bit 11 stripped only): ERCOMP+2 word 0o2565 drives
    # era cell 0o1565, the 0o2xxx slot is never touched.
    # Culls this batch: STMIN-/DO1/NET+/+XMIN/P32-P72A/1-NETMIN/FAIL-
    # (carried), DPMODE + AFTRGUID/NEWPHASE/PREGUIDE/WHATDISP/WHATGUID/
    # OKTOCOPY (mid-body unconditional TC/TCF dead tail = another
    # caller's entry), R61C+L1 (BIT7+9PV pooled operand unresolved),
    # V/SC1 (live INTPRET machinery).
    "HITEST": "SERVICER.agc",
    "MUNG?": "R31.agc",
    "10,11": "P70-P71.agc",
    "PON2": "IMU_PERFORMANCE_TESTS_2.agc",
    "PON4": "IMU_PERFORMANCE_TESTS_2.agc",
    "GYROEXIT": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "STRTGYRO": "IMU_MODE_SWITCHING_ROUTINES.agc",
    # sw-53 real-logic batch 22 (sweep53): AOTMARK b7 + P20-P25 b24 +
    # P70-P71 b21 + IMU_MODE_SWITCHING b7 + DOWN-TELEMETRY b5 + SERVICER
    # b33 + DISPLAY_INTERFACE b10. COMANCHE: CAGETSTJ/DNPHASE1/GOGOMARK
    # SHARED-VERBATIM; DNDUMP DIFFERS (CM MASK DUMPCNT/PRIO34 + swapped
    # TCF tails); REJECT/R21LEM5/LEGAL?/UPDATCHK COMANCHE-ABSENT.
    # Culls this batch: STMIN-/DO1/NET+/+XMIN/P32-P72A/1-NETMIN/FAIL-/
    # DPMODE/AFTRGUID/NEWPHASE/PREGUIDE/WHATDISP/WHATGUID/OKTOCOPY/R61C+L1/
    # V-SC1 (carried); P2CHK/POSGN/P32-P72A/P62-P72A (mid-body unconditional
    # TC/TCF dead tail), IFLEGAL/SIGNTEST/UPEND72/V37RET/TSTAB/SOPTION
    # (same dead-tail shape), DSPDCGET (self-loop + INDEX A fold),
    # GOTOERS/GENSHFT2/DDV-BDDV/NOVAC-blacklist (live INTPRET/DCA).
    # Pool -0 CCS arms (LETABBIT/BIT13/BIT6/NOLRRBIT window words fixed
    # nonzero bits) structurally dead — documented per port, not asserted.
    # sw-54 real-logic batch 23 (sweep54): SPS_BACK-UP b21 + T4RUPT b6 x2 +
    # DISPLAY_INTERFACE b10 + PINBALL b40 + EXECUTIVE b1 + P20-P25 b25 +
    # IMU_PERF_TESTS2 b37. Culls this batch: R04X / R04L / ENDNUM (CAF
    # SIX/THREE k=0o624x -> 0o6000+ BANK_IDX_REF suspect path, #19 class);
    # QUIKDSP / MAKEPRIO / NVMONOPT / DSPCOM2 / P32/P72A / ENTPASHI /
    # SCALDONE / ALLDC/OC / SOPT / OKTOPLAY / PUTNORM / LANDISP (opaque
    # timer TIME1 read) / STORTORK / BITSOFF / SIGN / SQRT / DDV/BDDV /
    # T4RUPT / VMEASCHK / MKREJ / SIDLOOP / LEFTNCOM / NOUNTEST (dead-tail
    # or interpreter machinery).
    "PLUSFIRE": "SPS_BACK-UP_RCS_CONTROL.agc",
    "SETGLOCK": "T4RUPT_PROGRAM.agc",
    "TNONTEST": "T4RUPT_PROGRAM.agc",
    "CHKPRIO": "DISPLAY_INTERFACE_ROUTINES.agc",
    "VBRELDSP": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "JOBWAKE3": "EXECUTIVE.agc",
    "BEGDES": "P20-P25.agc",
    "VERTDRFT": "IMU_PERFORMANCE_TESTS_2.agc",
    "REJECT": "AOTMARK.agc",
    "R21LEM5": "P20-P25.agc",
    "LEGAL?": "P70-P71.agc",
    "CAGETSTJ": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "DNPHASE1": "DOWN-TELEMETRY_PROGRAM.agc",
    "DNDUMP": "DOWN-TELEMETRY_PROGRAM.agc",
    "UPDATCHK": "SERVICER.agc",
    "GOGOMARK": "DISPLAY_INTERFACE_ROUTINES.agc",
    "B5OFF": "SERVICE_ROUTINES.agc",
    "STATQUO": "FRESH_START_AND_RESTART.agc",
    "NODVMON2": "SERVICER.agc",
    "ENGINOF1": "P40-P47.agc",
    "TRKFLON": "P20-P25.agc",
    "HIPRIO": "DISPLAY_INTERFACE_ROUTINES.agc",
    "ASKIFNRM": "DISPLAY_INTERFACE_ROUTINES.agc",
    "SWRETURN": "INTER-BANK_COMMUNICATION.agc",
    "NORBACK": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "FLASHV?": "P70-P71.agc",
    "VACDSP": "DISPLAY_INTERFACE_ROUTINES.agc",
    # sw-55 real-logic batch 24 (sweep55): IMU_MODE_SWITCHING b7 x2 +
    # LANDING_ANALOG b21 + PINBALL b41 + P70-P71 b32 + T4RUPT b6 +
    # BLOCK_TWO_SELF-CHECK b43. COMANCHE: REQEX1/ENDIMU/CNTRLOOP
    # SHARED-VERBATIM; RNDREFDR ALIAS-ONLY (CM names the pool bits
    # BIT5/BIT15/BIT13 vs LM TRACKBIT/DRFTBIT/REFSMBIT); ITURNON2 DIFFERS
    # (CM drops CAF RRINIT/TS RADMODES); ABORTON/THROTUP COMANCHE-ABSENT.
    # ragc `ccs` cell-operand quirk (cf.rs): the ACCUMULATOR is overwritten
    # from the CELL test value (positive arm A := C(k)-1), not decremented
    # from A — CNTRLOOP mirrors it verbatim. ragc `ad` reads through
    # get_kaddr (12-bit k: AD SBIT4 reads the 0o4750 pool cell directly,
    # NOT the 11-bit era alias — ADS alone uses kaddr_ram). ragc EXT READ:
    # A := se(io_raw) raw-16 (read_instr). CCS zero-arm land = own+2 = the
    # NEXT-section head (ENDIMU 0o3627), NOT the TCF target.
    # Culls this batch: R04X/R04L/ENDNUM/QUIKDSP/MAKEPRIO/NVMONOPT/DSPCOM2/
    # ENTPASHI/SCALDONE/ALLDC-OC/OKTOPLAY/PUTNORM/SOPT/MKREJ/SIDLOOP/
    # LEFTNCOM/NOUNTEST/T4RUPT/DDV-BDDV/SQRT/LANDISP/STORTORK/BITSOFF/
    # VMEASCHK (carried from sw-54 brief) + GOQTRIMG (2x INDEX fold +
    # EXT-MP re-decode, #20 class) + dead-tail mid-body unconditional
    # TC/TCF: MIXNN2, DSPMMJB, MAKEMARK, ENTER, RECAL1, DCTSTCYC, LEGALTST,
    # PRSHRTMP, LASTOK, CONTINU, R02BOTH, IRIGX, IRIGY, IRIGZ, IMUPULSE,
    # 5BLANK1, MOVEACSM, FLASHSUB, RELDSP1, VBRQEXEC, V1STO2S, 2V1STO2S,
    # DSPDECVN + CHANDSP (EXT+INDEX folded READ operand re-decode) +
    # +DECSGN/RROUT2/VARADAR (INDEX-re-decode class, KEEP-CULLED) +
    # INTERPRETER.agc roots TSSR/DANZIG/GSHIFT/DSQ/BPL/-UP/BUF/MPAC (live
    # INTPRET machinery).
    "RNDREFDR": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "ABORTON": "LANDING_ANALOG_DISPLAYS.agc",
    "REQEX1": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "THROTUP": "P70-P71.agc",
    "ITURNON2": "T4RUPT_PROGRAM.agc",
    "ENDIMU": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "CNTRLOOP": "AGC_BLOCK_TWO_SELF-CHECK.agc",
    # sw-56 batch 25 (sweep56): eight self-contained real-logic roots.
    # Comanche055 section diff: MR.KLEAN / LONGCLCL / MAJ+ / DNDUMP2 are
    # VERBATIM (shared); GET22/32, V59GP63, DESRETRN, GTSQAXIS are
    # Comanche-absent. Culled this sweep (dead-tail / INDEX-re-decode /
    # pseudo-op / EXT-encoded, same rule families as sw-54/55):
    # LODMIXNN (INDEX CAF re-decode folds CAe operands), FETCH2WD (TCF
    # mid-root into INTPRET-ish DUMPCR chain), TJETLAW (CAE pseudo-op +
    # BZMF landing into banked TCF chain), BLOAD / CLOAD / MASSMON
    # (2CADR pseudo-op stream, EXT DCA lands on OCT pool), EJ1,
    # PRERRORS (CADR pseudo-op tail), HIGATCHK (mid-body unconditional
    # TC dead-tail), PUTXY, R29DODES (ADRES pool re-decode).
    "GET22/32": "LANDING_ANALOG_DISPLAYS.agc",
    "V59GP63": "P20-P25.agc",
    "DESRETRN": "P20-P25.agc",
    "MR.KLEAN": "FRESH_START_AND_RESTART.agc",
    "LONGCLCL": "RESTARTS_ROUTINE.agc",
    "MAJ+": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "GTSQAXIS": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "DNDUMP2": "DOWN-TELEMETRY_PROGRAM.agc",
    "CAGESUB": "T4RUPT_PROGRAM.agc",
    "TESTVB": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "RESET22": "FRESH_START_AND_RESTART.agc",
    "R61C+L02": "P20-P25.agc",
    "LRHEIGHT": "P20-P25.agc",
    "ISWRETRN": "INTER-BANK_COMMUNICATION.agc",
    # sw-49 real-logic batch 20 (sweep51): INTER-BANK b2 + P20-P25 b25/
    # b23 + FRESH_START b4 + PINBALL b41 + T4RUPT b6 + DISPLAY_INTERFACE
    # b10 + P70-P71 b21 + PINBALL b40. ISWRETRN (SWRETURN twin: XCH
    # RUPTREG4/XCH FBANK live re-encode/XCH/TC onto RUPTREG3 reg cell —
    # Q parks own+1 0o4713, Z raw 0o72 seeded TC-Q word, NEVER run);
    # LRHEIGHT (CAF pool LIVE words, se-fed TS unarmable, TC parks
    # 0o3277, raw-lands SCALECHK-1 0o3321); R61C+L02 (MASK engine form,
    # EXT BZF raw-lands 0o2314, fall 0o2156 INTPRET-head word pinned,
    # its INTPRET leg NOT executed); RESET22 (LIVE ARMED TS clamp leg:
    # MASK drops the cs()-fed bit14 only via the cell -> band 0x4000
    # arms, skip eats the TC inside the TS step, Z = own+2 = 0o2260,
    # 3 steps; unarmed leg TC parks 0o2260 raw-lands 0o6011); TESTVB
    # (ragc BZMF branches unless raw 0 < A < 0x8000 per cf.rs — taken on
    # 0, negative AND >= 0x8000; AD of the LIVE window ROM word; fall
    # own+1 = 0o2046); CAGESUB (WAND/WOR io_mem accumulate form uses the
    # FULL 0x7FFF mask per ragc io.rs, NOT the DSKY wor15 0o7777 form —
    # WOR re-reads the WAND write; fall 0o2743); VACDSP (io ch7 SUPERBNK
    # writeback NOT visible through read_io — opaque, unasserted, sw-40
    # lesson; TS L oc-store; TC parks 0o2666, lands 0o5116); FLASHV?
    # (branch+join root: BZF 10,11 internal raw-land 0o2037 4 steps vs
    # fall CA VLITE/TS L/TC FLIP 7 steps Q parks 0o2037); NORBACK (CS A
    # complements RAW A — register operand skips correction; BZF +2
    # raw-lands the ENDSCAL1 head 0o3112, fall TC parks own+1 = 0o3112,
    # lands 360-CDU 0o2625).
    # COMANCHE: ISWRETRN/TESTVB/VACDSP SHARED-VERBATIM; CAGESUB
    # ALIAS-ONLY (CM spells the operand BIT15+6 vs BITS6&15, same value/
    # words); LRHEIGHT/R61C+L02/RESET22/FLASHV?/NORBACK COMANCHE-ABSENT
    # (full-section diff). CULLS honored verbatim from sw-48 brief
    # (+RR1AXIS armed-TS-skip plain-decodes the QXCH word as AD = #20
    # re-decode class; CHECKP CHAN31 hardwired 0o77777 + TC-head dead
    # shape; TEMPOK/DOT6RUPT mid-body unconditional TC = dead tail;
    # EXIT/RIGHT-/ENDTSLC/ZEROANS live INTPRET).
    # sw-39 real-logic batch 8 (sweep39): TJET_LAW b17 + Q,R-AXES b17 tail +
    # P-AXIS b16. ZONE2,3 (CS ZONE3LIM / AD TTOAXIS / EXT BZMF ZONE3,3 land /
    # CAE TTOAXIS / TCF RETURNTJ); Z123COMP (TS ROTSENSE through the 11-bit
    # RAM mask makes the INDEX-cell seed DEAD — fold rides wr15(A-in); EXT
    # INDEX ADRSDIF2 MP 1/ANET1 / AD -TJMAX / raw-BZMF / TCF FULLTIME);
    # FORMULA2 (CS/MASK BIT2 bit-filter / INDEX-folded DV / TS NUMBERT /
    # CAE CH6 pool / DV CH5); JTLST (CS TIME6FURTHA / AD TIME6 / BZMF
    # MIDORLST / LXCH-DXCH-DXCH-TS-LXCH four-cell rotation over
    # (0o1465..0o1471), fall-through into 0o3154); QRTIME (EXT BZMF Q park
    # 0o2553 vs CS/MASK QRBIT(pool 0o4741 LIVE)/ADS/TC raw 0o2556); SELCTSUB
    # (TS NUMBERT / TC SELCTSUB self-fold / CCS POLYTEMP three-TCF fan incl
    # TC Q parks REG_LR(0o2) with raw Z operand 2 / INDEX-folded MASK through
    # erasable 0o1560 via ones-complement idx 0o76274); RHCMOVED (CS QRBIT /
    # MASK RCSFLAGS / TS RCSFLAGS / CA windowed HANDADR / TS RETJADR / CAF
    # ONE pool BIT4); ALTERYZ (CAF BIT1 pool / LXCH RCSFLAGS feeds RXOR —
    # ragc RXOR operand 1 is I/O CHANNEL_L = the LIVE L reg, so the RXOR
    # XORs the just-swapped L, not the channel read — / TS RCSFLAGS / MASK
    # BIT1 / ADS ROTINDEX / TCF TRYUORV); AFTERTJ (three CAF/MASK/EXT/BZF
    # pool bit-tests SNUFF/APSFL/DRIFTBIT, raw landings 0o2772/0o3112,
    # fall-through into the DOROTAT word 0o2772). COMANCHE-ABSENT: all nine
    # (TJET_LAW, Q,R-AXES_RCS_AUTOPILOT, P-AXIS_RCS_AUTOPILOT are LM-DAP
    # modules with no Comanche055 counterpart and no cross-module label
    # collisions — zero col-1 defs of these labels in Comanche055/*.agc).
    "ZONE2,3": "TJET_LAW.agc",
    "Z123COMP": "TJET_LAW.agc",
    "FORMULA2": "TJET_LAW.agc",
    "JTLST": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "QRTIME": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "SELCTSUB": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "AFTERTJ": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "RHCMOVED": "P-AXIS_RCS_AUTOPILOT.agc",
    "ALTERYZ": "P-AXIS_RCS_AUTOPILOT.agc",
    "SETSENSE": "TJET_LAW.agc",
    "SCALEE": "TJET_LAW.agc",
    "ZONE4,4": "TJET_LAW.agc",
    "FORMULA1": "TJET_LAW.agc",
    "TURNOFFR": "P-AXIS_RCS_AUTOPILOT.agc",
    "TSNEXTP": "P-AXIS_RCS_AUTOPILOT.agc",
    "RUTH": "P-AXIS_RCS_AUTOPILOT.agc",
    "ZATTEROR": "DAP_INTERFACE_SUBROUTINES.agc",
    # sw-57 real-logic batch 26 (sweep57).
    "LVMINLM": "LANDING_ANALOG_DISPLAYS.agc",
    "NOTALLOW": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "TIMQGMBL": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "REVERSAL": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "NEGEDOT": "TJET_LAW.agc",
    "GLINVERT": "T4RUPT_PROGRAM.agc",
    "NXTBNK": "AGC_BLOCK_TWO_SELF-CHECK.agc",
    # sw-58 real-logic batch 27 (sweep58).  GETCOMP/CHKLIST/ZEROPLUS/
    # GOODNEG revisited from older cull notes: GETCOMP's #19-class leg is
    # only live when C(A) is negative (fold crosses the opcode nibble) —
    # vectors stay class-stable (a1 < 0o10000), the negative arm stays
    # unported; CHKLIST's EXTEND re-decode is the sw-57-pinned BZMF form;
    # ZEROPLUS->GOODNEG was DEFERed "with their chain" — both ports land
    # in this batch so the chain is closed.  SCALLOOP's MULBUSH fall-in
    # stays culled (landing-pin only).
    "TJCALC": "TJET_LAW.agc",
    "RUFSETUP": "TJET_LAW.agc",
    "SCALLOOP": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "GETCOMP": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "GOODNEG": "AOSTASK_AND_AOSJOB.agc",
    "ZEROPLUS": "AOSTASK_AND_AOSJOB.agc",
    "CHKLIST": "DOWN-TELEMETRY_PROGRAM.agc",
    "SETCTR": "SPS_BACK-UP_RCS_CONTROL.agc",
    # sw-59 real-logic batch 28 (sweep59).
    "GCOMP1": "IMU_COMPENSATION_PACKAGE.agc",
    "INDERASE": "INTERPRETER.agc",
    "DISPRSET": "LANDING_ANALOG_DISPLAYS.agc",
    "R77CHECK": "P20-P25.agc",
    "R29LOKON": "P20-P25.agc",
    "R10,R11": "P70-P71.agc",
    "P70NOW?": "P70-P71.agc",
    # sw-60 real-logic batch 29 (sweep60). Comanche055 full-section diff:
    # PRIOCH2 (EXECUTIVE) + NVSUBCOM (PINBALL) strip-identical (shared);
    # SOMEERRR DIFFERS (CM head is bare TC ALARM); END29DOD / CONTDES2 /
    # DVOVSUB Comanche-absent. Engine facts this batch: word 0o40000 decodes
    # as COM (A := ^A raw) and EXECUTES inside PRIOCH2 (9 steps); cell 0o740
    # (LOSCMBIT) is pool-ROM-backed — harness writes invisible (END29DOD CS
    # seed DEAD); NVSUBCOM EXT WOR ch7 SUPERBNK read-back 0o100 (superbank
    # re-encode, opaque, asserted engine-verbatim); class-0 TC parks Q even
    # when Z raw-lands cell 0o2000 (NVSUBCOM); DVOVSUB second INDEX-A fold
    # rides rd15(div1) into cell (0o30000+A)&0o7777. Culled this sweep:
    # ITSLIKEB (RESTARTS: body falls through ITSAJOB into CHKNOVAC — chained
    # section, not self-contained), TIMEDIDL (UPDATE_PROGRAM: DXCH TIME2
    # loads A from the opaque timer register + COM/ZL dead-tail words),
    # CHKCORS (IMU_MODE_SWITCHING: EXT INDEX MSU re-decode folds the MSU
    # operand, sw-56 LODMIXNN family), RADIN (P20-P25: CAE/DOUBLE pseudo-op
    # stream, sw-56 EJ1 family).
    "PRIOCH2": "EXECUTIVE.agc",
    "END29DOD": "P20-P25.agc",
    "CONTDES2": "P20-P25.agc",
    "SOMEERRR": "IMU_PERFORMANCE_TESTS_4.agc",
    "NVSUBCOM": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "DVOVSUB": "AOSTASK_AND_AOSJOB.agc",
    # sw-61 real-logic batch 30 (sweep61). Comanche055 full-section diff:
    # /NORM2 + BUFNORM (INTERPRETER) + CHECKMM (PHASE_TABLE) + EJ2
    # (EXECUTIVE, whitespace-only drift) + GTSFOUT (PINBALL) + GOSLEEPS
    # (DISPLAY_INTERFACE) + ITSLGCL1 (RESTARTS, trailing COUNT pseudo-op
    # only) strip-identical (shared); LRVEL Comanche-absent. Engine facts
    # this batch: INDEX folds idx into the whole instruction word via 15-bit
    # s15_add and CF-class TC/TCF land on inst & 0o7777 (12-bit data), so
    # LRVEL Z = 0o3104 + C(0o1104) and the TS store doubles as the fold;
    # armed TS (neg or pos clamp) EATS the following EXTEND word, so EJ2's
    # 0o22130 re-decodes as plain LXCH (L<->BUF) instead of QXCH (4 steps vs
    # 5); a negative TS clamp storing 0o4xxx re-decodes a following TCF as
    # MASK 0o7xxx (LRVEL negative arm banned by assert, #19 family); folded
    # CS landing on REG_A/REG_Q executes the register arm (~raw) inside
    # CHECKMM; DXCH's swapped A becomes GTSFOUT's INDEX offset onto live
    # windowed ROM pair cells; LXCH into BB (cell 6) drives ebank/fbank and
    # MOVES the FBANK window mid-run (ITSLGCL1 landing pinned PRE-run).
    # Deferred this sweep (open in pool): SHORTT/SHORTV (INTERPRETER shift
    # heads fall through into the shared TSSL/TSSR/VSSL/VSHRRND shift tails
    # — chained sections, not self-contained roots), SETUP70 (TS Q/EXTEND
    # DCA/AD Q/DTCB then falls into DEC70 data — dead-tail, no root TC),
    # ENDJASK (DAP interrupt-swap block, lands TCF NOQRSM — batch-31 pool).
    "/NORM2": "INTERPRETER.agc",
    "BUFNORM": "INTERPRETER.agc",
    "CHECKMM": "PHASE_TABLE_MAINTENANCE.agc",
    "EJ2": "EXECUTIVE.agc",
    "GTSFOUT": "PINBALL_NOUN_TABLES.agc",
    "GOSLEEPS": "DISPLAY_INTERFACE_ROUTINES.agc",
    "LRVEL": "P20-P25.agc",
    "ITSLGCL1": "RESTARTS_ROUTINE.agc",
    # sw-62 real-logic batch 31 (sweep62). Comanche055 full-section diff:
    # TRACE1S verbatim; R61TEST alias-only (MASK PDSPFBIT vs CM MASK BIT12);
    # ISSERVON differs (CM appends INHINT/CS/MASK/TS FLAGWRD1 tail); DELLOOP
    # differs (CM lacks DXCH BUF2 and lands TC BAILOUT, LUM TC BAILOUT1);
    # ENDJASK, R22LEM3, NOLITE, RESTART? Comanche-absent. Engine facts this
    # batch: LXCH Q swaps Q with the L cell — Q := se(L-view), L cell :=
    # wr15(Q_old) — ENDJASK DAPZRUPT stores prove Q_old not Q_new; CCS on a
    # CELL tests se(C(k)) with NO writeback (the sw-61 apparent cell
    # decrement was loop re-entry executing TS again); RAM CCS -0 arms on
    # cell raw 0o77777 (skip 3) and the true negative band needs bit 14
    # (cell >= 0o40000; 0o20000-range cells stay +arm); ADRES pseudo-ops
    # decode class-0 as plain TCs landing their raw 12-bit field (NOLITE
    # VXINH 0o250, RESTART? 0o2457/0o3721 word truth); "CAF PRIO26" in
    # R22LEM3 compiles to AUG microcode 0o37717 (ragc multi-cycle aug + the
    # GOTO 0o77650 re-decoding as MASK) — third leg culled by assert;
    # armed-TS store is plain wr15 so band-0x4000 A = 0o41234 stores
    # 0o001234 into COUNT (oc truncates A & 0o3FFF) — TRACE1S proof;
    # EXT BZF lands raw 12-bit data, no Q park, and costs its own step.
    # Deferred this sweep (open in pool): SHORTT/SHORTV (still chained
    # shift-tail sections), SETUP70 (still dead-tail into DEC70 data),
    # WAKEPLAY (verbatim but lands into DSP queue live-state — next batch).
    "ENDJASK": "Q,R-AXES_RCS_AUTOPILOT.agc",
    "R61TEST": "R60,R62.agc",
    "R22LEM3": "P20-P25.agc",
    "ISSERVON": "FRESH_START_AND_RESTART.agc",
    "NOLITE": "SERVICER.agc",
    "RESTART?": "LUNAR_LANDING_GUIDANCE_EQUATIONS.agc",
    "TRACE1S": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "DELLOOP": "SERVICE_ROUTINES.agc",
    # sw-63 real-logic batch 32 (sweep63). Comanche055 full-section diff:
    # WAKEPLAY verbatim (deferred-in-sw-62 re-proved self-contained this
    # batch: TS TEMPOR2 + INDEX fold of the just-stored word, CA/AD of live
    # pool/ROM operands, TC DOWNENT2 pinned — no DSP live state in the root);
    # NOUVEAU alias-only (CM head is CAF RNDVZBIT, LUM CAF OCT500); HFAIL,
    # VFAIL, ENDRADAR, R29RRR?, RRDESDUN, B2F8, STORE1S Comanche-absent.
    # Engine facts this batch: MASK cell operand read raw&0x7FFF means the
    # mask15e output is ALWAYS in the se-image ({<0x4000} u {>=0x8000}) —
    # CCS-A negative arms and TS clamp bands (0x4000/0x8000) after MASK are
    # structurally unarmable for small-bit pool masks (asserted in five
    # roots); HFAIL/VFAIL word-k for LRRCTR/LRLCTR is 0o16xx (CS 11-bit k
    # strips the era 0o36xx high bit — word truth, seed 0o1671 not 0o3671);
    # NEG3 pool 0o77775 -> AND <= 0o77775 -> second EXT/BZF takes only on
    # zero, never 0xFFFF; armed-BZF fall through to a live TC keeps the TC
    # as its own step (park own+1). Culled this sweep: 2BLANK
    # (DISPLAY_INTERFACE shape: TS/INDEX through SR = cell 0o21, the opaque
    # edit/halving register — sw-55 never-assert rule, fold sink unreadable).
    # Still deferred: SHORTT/SHORTV (chained shift tails), SETUP70 (dead-tail
    # into DEC70 data).
    "HFAIL": "SERVICER.agc",
    "VFAIL": "SERVICER.agc",
    "ENDRADAR": "P20-P25.agc",
    "R29RRR?": "P20-P25.agc",
    "RRDESDUN": "P20-P25.agc",
    "B2F8": "P51-P53.agc",
    "NOUVEAU": "FRESH_START_AND_RESTART.agc",
    "STORE1S": "P20-P25.agc",
    "WAKEPLAY": "DISPLAY_INTERFACE_ROUTINES.agc",
    # sw-64 real-logic batch 33 (sweep64). Comanche055 full-section diff:
    # JOBWAKE4, DSPSCAN, V/SC1 VERBATIM (shared); ATTACHED DIFFERS (CM body
    # is the bare CAF PRIO10/TC FINDVAC tail — LUM adds the mask-test head);
    # P20LEMB3, P52V, HBAD, P71NOW? Comanche-absent. Engine facts this
    # batch: TC park = own+1 through OCTAL adjacency (P20LEMB3 TC own 0o2200
    # parks 0o2201, not 0o2176 — decimal-add slip caught by pin assert);
    # DSPSCAN DSPCNT negative arm self-culls (dspcnt is the INDEX offset and
    # >= 0o40000 re-decodes the folded CCS word, class cull); JOBWAKE4 and
    # DSPSCAN zero/negative CCS arms land on next-section data words that
    # decode class-0 as broken TCs (word 0o000014 -> Z 0o14 parks 0o3035;
    # ragc verbatim, sw-43 family); P71NOW? AD 1DEC71 word-k 0o2104 reads
    # the windowed ROM data 0o107 LIVE; COM = ^A raw (sw-60); V/SC1 TS FBANK
    # zeroes the window mid-run (cell 4 -> 0, BB -> ebank&7, sw-12/sw-47)
    # and the V/SC2 landing is pinned PRE-move. Culled this sweep: N45PROC,
    # TSNUMBRT, MONREPOS (ADS word 0o26110 class-2 re-decode risk, sw-62
    # AUG family), DECEND (INDEX A / TC +0 jump-table walks data), LOADLV
    # (CS-fed TS clamp unarmable makes mid-body TC dead -> dead tail),
    # P3XORP7X, LRPOSOUT (CHAN33 hardwired 0o77777, sw-35 dead arm),
    # AGSINIT (TC ALARM lands on OCT data word as broken TC chain).
    # Still deferred: SHORTT/SHORTV (chained shift tails), SETUP70
    # (dead-tail into DEC70 data). GTSFIN / SETISSW / 1-NETMIN survived
    # triage (MP/DCA modeling) — next-batch pool.
    "P20LEMB3": "P20-P25.agc",
    "P52V": "P51-P53.agc",
    "ATTACHED": "EXTENDED_VERBS.agc",
    "HBAD": "SERVICER.agc",
    "JOBWAKE4": "EXECUTIVE.agc",
    "DSPSCAN": "T4RUPT_PROGRAM.agc",
    "P71NOW?": "P70-P71.agc",
    "V/SC1": "INTERPRETER.agc",
    # sw-65 real-logic tier batch 34 (sweep65). Comanche055 full-section diff:
    # GTSFIN, SETISSW, /BUF+ VERBATIM (shared); COMPTGO, MKVACFND DIFFERS;
    # 1/NETMIN, DYNMDISP, R59RET Comanche-absent. Engine facts this batch:
    # ragc read_io(1) is CHANNEL_L — ROR LCHAN ORs the LIVE L register, the
    # harness write_io(1, v) lands in io_mem and is DEAD for the engine;
    # QXCH/LXCH get_kaddr_ram strips bit 11 of the full 12-bit k field (QXCH
    # RTRN word 0o023465 lands on era 0o1465, visible store); INDEX cell-arm
    # offset is the RAW memory read (no se); MP root-final is observable via
    # write_dp(REG_A): A := se(upper15), L := lower (POLLEY mp_pair template).
    # Culled this sweep: GRP2OFF (symtab win 0o2141 head word contradicts the
    # PAL EXTEND head — wrong-anchor risk, prefer-unported rule), NOVAC3
    # (NOVAC-machinery name class), NOTPLAN/N99LOOP (INDEX-fold/ADS re-decode
    # chains, sw-62 family), +DOWN/NUDIRECT (chained EXT legs / WOR bank
    # state), ACCEPTWD (mid-body unconditional TC = dead tail, sw-45).
    # Still deferred: SHORTT/SHORTV (chained shift tails), SETUP70
    # (dead-tail into DEC70 data).
    # sw-66 real-logic tier batch 35 (sweep66). Widened all-module scan
    # (2146 unported labels, 495 size-4-14 SELFCHECK-OK): the originally
    # scanned modules' remainders confirmed dead-tail/re-decode; widened
    # picks from RESTARTS/T4RUPT/P20-P25/PINBALL. Comanche055 full-section
    # diff: ITSEVEN, ITSWTLST, JAMPROC, JAMTERM VERBATIM (shared); OPONLY
    # ALIAS-ONLY (IMUSEFLG/STATE vs IMUSEBIT/FLAGWRD0, shared); NORRGMON,
    # LUNSFCHK Comanche-absent. Engine facts this batch: PAL `CHAN12` is io
    # channel OCTAL 0o12 (write_io(12) is the WRONG cell; harness must seed
    # write_io(0o12)); ext-RAND = mask15e form with NO io writeback while
    # ext-WOR writes se(oc(A)|io) back through io_mem (visible); PAL NOOP
    # word 0o013132 is TCF own+1, its own step; TS clamp store = wr15
    # (pre-clamp RAW A) through the oc bit-14 port (0x9073 -> 0o50163) and
    # clamped A = -2; TC Q final leg parks Q := own+1 over the incremented
    # value (seeded Q DEAD). Culled this sweep: DNDUMPI (TC SENDID at
    # entry+2 mid-body = dead tail, sw-45), NEXTINSL/NEXTINCL (INDEX folds
    # the zero word = self-modifying CA jump-table data walk, DECEND
    # family), REDESMON/CHEKBITS (CHAN31 hardwired 0o77777 forces the head
    # legs, sw-35), SETRRECR (RAND leaves BIT2 set -> CCS always positive
    # -> mid-body TC Q dead tail), ERCOM (RELINT word 0o000003 executes as
    # broken class-0 TC into register-cell re-decode, #19 family).
    # Still deferred: SHORTT/SHORTV, SETUP70.
    # sw-67 NEW TIER (size 15-30, sweep67): widened scan 303 candidates,
    # triage v2 left 48 OK; 6 picks seeded+ROM-side-probed, 5 ported.
    # Engine facts this batch: class-4 CS reads the cell RAW&0o77777 (NOT
    # the se image: cell 0o37400 -> A = 0o140377; cs_cell fixed globally,
    # bit-14-clear cells are identical under either); ext-WAND writes the
    # AND back through io_mem AND the CS BIT10 between the two WANDs feeds
    # the second one (ch14 AND comes off cs(BIT10), not off the ch12 WAND);
    # edit-register cell 0o21 TS store re-encodes as (oc(A)&0o77777)>>1;
    # armed-TS skip eats the NEXT word's step (TCF victim) and can revive
    # "dead" skip-trio words (SPARCSIN clamp leg out of scope); CCS-zero CAF
    # skip is FREE (no step); NEEDLE11-style mask15e chains keep bands
    # 00/11 -> TS clamp structurally unreachable; word-k vs symtab label
    # split recurred (DRFDB 0o1600 word vs 0o3200 symtab).
    # sw-69 deferred-root closure (sweep69, dedicated probes): all three
    # closed. Engine facts: plain (non-EXTEND) class 3 CA reads data_bits
    # cell via read_s16 (se image) and folded CA can target a word INSIDE
    # its own section (INDEX word cell read-back = ROM const, alias write
    # invisible); plain class 4 = CS (A := !se(cell), L untouched) -- the
    # EXTEND bit is inst_data bit15, ABOVE the 15-bit field, so folded
    # 0o44721 decodes CS not DCS; DAS L operand = live L from the preceding
    # DCA/ADS store chain (l12 not l8).
    "DRFDB": "AOSTASK_AND_AOSJOB.agc",
    # sw-68 size 15-30 tier batch 37 (sweep68).
    # sw-69 deferred-root closure batch 38 part A (sweep69).
    # sw-69 batch 38 part B (sweep69).
    "TDISPSET": "LUNAR_LANDING_GUIDANCE_EQUATIONS.agc",
    # sw-70 size 15-30 tier batch 39 (sweep70).
    "SNAPLOOP": "DOWN-TELEMETRY_PROGRAM.agc",  # b0o5 @0o3634; Comanche body verbatim
    "R04Z": "EXTENDED_VERBS.agc",  # b0o43 @0o2461; Comanche-absent
    "FAILOOP": "Q,R-AXES_RCS_AUTOPILOT.agc",  # b0o17 @0o3237; module Comanche-absent
    "ENGINOF3": "P40-P47.agc",  # b0o36 @0o3570; Comanche SERVICER207 variant
    # sw-71 size 15-30 tier batch 40 (sweep71).
    "CHEKSTIK": "Q,R-AXES_RCS_AUTOPILOT.agc",  # b0o17 @0o2354; module Comanche-absent
    "FIREQR": "Q,R-AXES_RCS_AUTOPILOT.agc",  # b0o17 @0o2257; module Comanche-absent
    "ENDTNON": "T4RUPT_PROGRAM.agc",  # b0o6 @0o2266; Comanche body differs (STATE/IMUSEFLG names)
    "RENDNOO": "FRESH_START_AND_RESTART.agc",  # b0o4 @0o2266; Comanche body differs
    "V37": "FRESH_START_AND_RESTART.agc",  # b0o4 @0o2040; Comanche body differs
    # sw-72 size 15-30 tier batch 41 (sweep72). Engine facts: EXT READ
    # ch 0o31 is a hardwired 0o77777 read (A := se = 0xFFFF constant);
    # EXT RXOR ch 0o1 = CHANNEL_L returns the LIVE L register (mod.rs
    # read_io route), so an RXOR-fed-by-own-TS-L root is L-self-contained;
    # MASK/RAND/RXOR store write_s15 = se-form (rd15 tail, mask15e holds);
    # ragc has NO CAF mnem (f-bit class 3 decodes plain CA load); TS/XCH
    # 6-digit rope fields mask via get_kaddr_ram: CH31TEMP word TS 0o5443
    # lands 0o1443, NEXTU/V 0o5473/5474 land 0o1473/474, AK+1/+2/AK
    # 0o5761/5762/5760 land 0o1761/62/60 (EBANK window, 1:1 at EBANK 0).
    # CULL sw-72: INTWAKE (b0o13 @0o3421): unconditional TC PHASCHNG at
    # word 7/15 = dead-tail (live-landing rule); ROT-TOUV/SHORTT/SHORTV/
    # SETUP70 stay culled (sw-70/sw-71 blocks).
    "RENDVOO": "FRESH_START_AND_RESTART.agc",  # b0o4 @0o2232; Comanche055 body is the older PROG-20 test (already ported as RENDNOO) -> DIFFERS, not shared
    "DAPDAT2": "EXTENDED_VERBS.agc",  # b0o1 @0o2253; Comanche-absent (label)
    "ALTDSPLY": "DAPIDLER_PROGRAM.agc",  # b0o20 @0o2227; module Comanche-absent
    "DETENTCK": "P-AXIS_RCS_AUTOPILOT.agc",  # b0o16 @0o3071; module Comanche-absent
    "SENSEGET": "Q,R-AXES_RCS_AUTOPILOT.agc",  # b0o17 @0o2146; module Comanche-absent
    # sw-73 size 15-30 tier batch 42 (sweep73). Engine facts: TS/XCH
    # 11-bit get_kaddr_ram keeps bit 10 (TS 0o55606 lands 0o1606, windowed);
    # TS EBANK latch = C(3) := A & 0o3400 and the latch shifts the
    # banked-RAM window (windowed reads/writes after it hit the new bank);
    # DXCH loads L with the RAW 15-bit cell value (no rd15); TCF jumps on
    # plus-A (0o013023 lands 0o3023); EXTEND is consumed by the following
    # jump word, so a plain CA after EXTEND+BZF stays CA (SURFAGAN);
    # armed-TS clamp arms on raw A & 0xC000 == 0x4000 (0o77777 and 0o40000
    # both clamp A := 1, eat next slot, store wr15(A) raw).
    # RRCDUCHK (T4RUPT b0o6 @0o3037, n=25) stays unmined this batch.
    # CULL carry-forward: INTWAKE (sw-72), ROT-TOUV (sw-70),
    # SHORTT/SHORTV/SETUP70 deferred (sw-70/71 blocks).
    "WHERETO": "THROTTLE_CONTROL_ROUTINES.agc",  # b0o31 @0o2203; Comanche-absent
    "NEGLMLV": "LANDING_ANALOG_DISPLAYS.agc",  # b0o21 @0o2774; Comanche-absent
    "SURFAGAN": "AOTMARK.agc",  # b0o7 @0o2644; Comanche-absent
    "GOMANUR": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3741; Comanche DIFFERS -> not shared
    "WDAGAIN": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",  # b0o41 @0o3416; Comanche VERBATIM -> shared
    # sw-74 size 15-30 tier batch 43 (sweep74). Engine facts: CHAN30 ext
    # read = 0o37775 | DECEND-bit2 (ascend default 0o37775, NOT all-ones --
    # sw-64's 0o77777 note applies to the read_s15 input mask path); CHAN33
    # hardwired 0o77777 -> an RXOR-CHAN33 head complements C(k) so any
    # later MASK re-testing the same bit is CONSTANT: RRAUTCHK MASK BIT2 is
    # always 2 (CA OCT10001/ADS/CAF/TC tail + CCS zero arm structurally
    # dead), RRCDUCHK MASK 13,7,2 always keeps the flipped 0o100 (CS
    # FLAGWRD0/MASK RNDVZBIT/TC ALARM tail dead) -- assert-restricted legs;
    # CCS-zero skips its TCF for FREE (RRGIMON cumulative legs 4/7+CAF/10/
    # 13/13); the RRGIMON +5 TCF lands ON the CAF OCT32002 cell (landing
    # word executes in the leg: A := 0o32002, Z = own-of-CAF+1); PAL CAE
    # word 0o30101 is a PLAIN CA (word truth); MASK pool const 13,7,2 =
    # cell 0o4615 = 0o10102; ext WAND A-input is oc(A)&0x7FFF (read_s15
    # REG_A arm) with visible ch12 writeback; MONREPOS TC WAITLIST pin Q =
    # 0o3124 Z = 0o5203; LXCH live-L swap feeds ext RXOR ch1.
    # CULL carry-forward: INTWAKE (sw-72), ROT-TOUV (sw-70),
    # SHORTT/SHORTV/SETUP70 deferred (sw-70/71 blocks).
    "RRAUTCHK": "T4RUPT_PROGRAM.agc",  # b0o6 @0o3006; Comanche-absent
    "RRCDUCHK": "T4RUPT_PROGRAM.agc",  # b0o6 @0o3037; Comanche-absent
    "RRGIMON": "T4RUPT_PROGRAM.agc",  # b0o6 @0o3071; Comanche-absent
    "MONREPOS": "T4RUPT_PROGRAM.agc",  # b0o6 @0o3115; Comanche-absent
    # sw-75 size 15-30 tier batch 44 (sweep75). Engine facts: NOOP
    # assembles as an ext-BZF whose data lands own+1 (word 0o012031, the
    # "prevent a TC trap" filler: always a no-op; plain word 0 would run
    # as TC 0); ragc TCF is UNCONDITIONAL in tcf() (update_pc always, no
    # Q park) -- the sw-73 "plus-A" note applies only to the NEGLMLV
    # rope-word case, engine tcf() never tests A; ext READ = A :=
    # se(read_io(k&0x1FF)) (C13STAL1 ch4 = LOSCALAR-4 seedable io cell);
    # QXCH swaps C(k) with cell 2 (REG_LR/Q display), not A; DAS word k
    # stores pair (k-1,k) with end-around carry and leaves A = overflow
    # token, L := 0; DCA k=0o1454 (banked-era strip: TTOGO symtab 0o3453
    # assembles k 0o1454 -- engine reads direct era 0o1453/0o1454, NOT
    # the symtab cell: word truth); RAND/ROR io 15-bit path A :=
    # se(oc(A)&0x7FFF op io&0x7FFF) -> TS clamp structurally unarmable
    # after io-AND of a small pool const (0o7<=0o3FFF band).
    # CULL carry-forward: INTWAKE (sw-72), ROT-TOUV (sw-70),
    # SHORTT/SHORTV/SETUP70 deferred (sw-70/71 blocks); batch-43
    # triage-outs stay out: CHKBIT10 (IBNKCALL-class), NOTMIN (dead-tail),
    # FINDKEY (weak-leg), PAXFILT (opaque-timers).
    # CULL sw-75 triage: ALGORTHM (LXCH 7 = DP-register cell, sw-59
    # internal-register class); ZONE1 (SQUARE/DDOUBL pseudo-words run as
    # mid-body broken TCs = dead-tail; CORRECTED sw-95: DDOUBL = DAS k=1 on
    # the (A,L) pair, root is self-contained — PORTED batch 64);
    # ERROR (mid-body TC C13STALL);
    # RATEBIAS (DOUBLE pseudo mid-body + CA TIME1 opaque timer); COARS1
    # (DOUBLE pseudo mid-body); RADSTART (non-EXT READ decodes class-0
    # TC mid-body, sw-43); FINETIME (LOSCALAR/HISCALAR downlink-timer
    # reads, PAXFILT-class); IMUMON (INDEX-folded TC = jump-table
    # re-decode into unported IFAILJMP + mid-body re-entry label);
    # 1/PIPA1 (7 interleaved pseudo/data words run as mid-body TCs).
    "C13STAL1": "P20-P25.agc",  # b0o17 @0o2022; Comanche-absent
    "WAKETEST": "EXECUTIVE.agc",  # b0o1 @0o3045; Comanche VERBATIM -> shared
    "DOSHIFT": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",  # b0o21 @0o3536; Comanche-absent
    "RADAREAD": "P20-P25.agc",  # b0o25 @0o3157; Comanche-absent
    # sw-76 size 15-30 tier batch 45 (sweep76). Engine facts: DXCH/DCA
    # pair loads A := se(C(k-1)) but L := RAW C(k) (REG_L write path
    # oc(se(x)) & ~0x8000 round-trips 15-bit cells to raw); era cell
    # store = reg & 0o77777 with NO overflow_correction (TS clamp only
    # rewrites A: cell gets the pre-clamp raw image, se(-0) = 0o177777
    # stores 0o77777); MASK pool constants read RAW (OCT14000 =
    # 0o14000 = bit12|bit11, OCT60000 = 0o60000 = bit14|bit13).
    # CULL carry-forward: ALGORTHM/ZONE1/ERROR/RATEBIAS/COARS1/
    # FINETIME/IMUMON/1-PIPA1 stay out (batch-44 verdicts stand).
    "SERVIDLE": "SERVICER.agc",  # b0o27 @0o3322; Comanche-absent
    "ABTKLEAN": "FRESH_START_AND_RESTART.agc",  # b0o5 @0o2653; Comanche-absent
    "PHSCHNG2": "PHASE_TABLE_MAINTENANCE.agc",  # b0o10 @0o2224; Comanche VERBATIM -> shared
    "MARKCHEX": "AOTMARK.agc",  # b0o7 @0o2216; Comanche-absent
    # sw-77 batch 46 (sweep77). Engine facts: the engine's INDEX latch
    # folds into EVERY next-operand, CCS included (CCS tests
    # C(0o1676 + idx5) when w0 is INDEX ITEMP5); get_kaddr_ram = data &
    # 0o1777 then read_s16 (single read, EB window); ext RAND has NO
    # io write-back (io.rs rand()), ext WAND ch13 write-back IS masked
    # 0o47CF on the cell but the read-back mask hides operand poisons --
    # pick observable poisons; AD-ext (0o62xxx) = 12-bit k through the
    # FB window; DAS stores pair (k-1,k) adjusted + A := overflow token
    # (1/0o177776/else 0), L := 0; TC parks own+1; CCS skips
    # zero+1/-0+3/neg+2/pos-none.
    # Cull carry-forward: COARS1/IMUMON verdicts stand; DERCLOOP/USECOS
    # dead-tail culls added (mid-body unconditional TC chains).
    "STARTSB1": "FRESH_START_AND_RESTART.agc",  # b0o5 @0o3114; Comanche-absent
    "DGCHECK": "P20-P25.agc",  # b0o25 @0o3425; Comanche-absent
    "CHKLASTY": "LANDING_ANALOG_DISPLAYS.agc",  # b0o21 @0o2642; Comanche-absent
    "GLOCKCHK": "T4RUPT_PROGRAM.agc",  # b0o6 @0o2441; Comanche VERBATIM -> shared
    # sw-78 batch 47 (sweep78). Size 15-16 named pool; all six ported.
    # Engine facts: ragc TCF is UNCONDITIONAL (cf.rs tcf() always
    # update_pc) -- mid-root `TCF +2` skip-targets never run on
    # unclamped legs (GETROOT ADS FUNCTION); RELINT is a real mnemonic
    # (gint := true, PC untouched) so DUMMYJOB's tail is LIVE; an armed
    # TS clamp eats an EXTEND slot and the same EXT/QXCH word then
    # decodes PLAIN cls2-exb1 = LXCH (swaps L not Q, one fewer step --
    # data-visible, asserted); REG_LR = Q (TC park + QXCH swap with
    # C(k), ldst.rs); MP-fed A is se-image so TS clamps after MP are
    # structurally unarmable (arms dropped). Dead-tail notes (NOT culls:
    # live prefixes ported): UPRPT1 words past `TC UPTEST` (sw-45 tail,
    # block-2 entry); 8192AUG block behind the `TC CAGETEST` trampoline.
    # Cull carry-forward: DERCLOOP/USECOS/COARS1/IMUMON stay out.
    "GETROOT": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",  # b0o21 @0o3302; Comanche-absent
    "GMERGE": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3471; Comanche VERBATIM -> shared
    "8192AUG": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3550; Comanche VERBATIM -> shared
    "AX*SR*T": "POWERED_FLIGHT_SUBROUTINES.agc",  # b0o23 @0o3677; Comanche VERBATIM -> shared
    "UPRPT1": "KEYRUPT,_UPRUPT.agc",  # b0o4 @0o3310; Comanche VERBATIM -> shared
    "DUMMYJOB": "EXECUTIVE.agc",  # b0o1 @0o3207; Comanche VERBATIM -> shared
    # sw-79 batch 48 (sweep79). Named pool; NEGATE/GYROEXIT culled as
    # already shipped (sweep38/sweep52); RSTOFGTS 1-word TC GTSQRT trampoline
    # ported on its Z/Q/step-count sinks (not a no-op: TC parks Q=own+1 and
    # stops BEFORE executing the landing word). Engine facts: pool BIT14
    # 0o20000 is bit13 (bit14 CLEAR) so CAF BIT14 loads POSITIVE 0x2000 --
    # LONGGYRO's TS clamp arms only when ITEMP2 raw15 lands the AD sum in the
    # 0x4000 mirror (0o20000..0o37777): clamp eats the EXTEND and the MP word
    # re-decodes PLAIN cls7 = MASK (8 steps); every other ITEMP2 takes the
    # latched MP leg (9 steps, L = write_dp lower = (res & 0o37777) |
    # (upper & 0o40000)). DAS reads L via se(cell), not the raw DCA store,
    # and its carry arms fire ONLY on true-overflow mirrors (bit15 != bit14):
    # the se-image 0xC000 band takes NO arm (a6 trace). NEGUSUM's second CCS
    # block is LOW-order (cell 0o1737), entered by the high-order ZERO arm
    # via TCF 0o3571. Cull carry-forward: DERCLOOP/USECOS/COARS1/IMUMON.
    "NEGUSUM": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",  # b0o21 @0o3565; Comanche-absent
    "ADDITIN": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",  # b0o21 @0o3562; Comanche-absent
    "RSTOFGTS": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",  # b0o21 @0o3523; Comanche-absent
    "LONGGYRO": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3534; Comanche VERBATIM -> shared
    "AUG3": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3541; Comanche VERBATIM -> shared
    # sw-81 batch 50 (sw81_differential.rs): IMU_MODE_SWITCHING b0o7 family,
    # ALL SIX Comanche VERBATIM -> shared. Pool culls: GOODARG/ZEROHIGH/
    # ZEROOT/SCALLOOP/GMERGE/ZEROICDU already shipped in earlier sweeps
    # (ledger duplicates — test-name collision); TWELVE is `EQUALS OCT14`
    # (data, not code). COARS2 delivered (batch-49 deferral): COARS2+3
    # walk root, COMPOS/COMNEG/COMZERO/NEXTCDU inlined; COM complement leg
    # structurally DEAD (BZMF from the CCS-neg arm always takes); TS
    # CDUXCMD cells 0o50+i = ragc special window 0o32..0o60 (store
    # INVISIBLE; a_pinned mid-chain assert feeds -COMMAX-/NEG0 sinks).
    "MODEEXIT": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o2746; RELINT/TCF raw-land 0o4631
    "IMUCOARS": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o2771; prefix 2 words; rest = callee return-cont
    "IMUZEROA": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o2716..0o2727; continuation prefix after TC CAGETSTJ
    "IMUZERO2": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o2752..0o2756; continuation prefix after 2 TC bounces
    "IMUZERO3": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o2760..0o2766; continuation prefix after TC CAGETEST
    "COARS2": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3034..0o3061 + 0o3110..0o3123; bounded walk root
    # sw-82 batch 51 (sw82_differential.rs): IMU_MODE_SWITCHING b0o7 named
    # pool + TRIM_GIMBAL b0o21/b0o16 quotient tails. SENDPULS/COARS+1/
    # CORSCHK2 Comanche VERBATIM -> shared; HUGEQUOT/HAVEQUOT/ACDT+C12
    # Comanche-absent. Pool culls: COARSERR/VARDELAY already PORTED (ledger
    # dedup; VARDELAY kept only as SENDPULS landing pin); CHNL12 is
    # `EQUALS ITEMP6` and NEG1/NEG3 pool words are DATA labels, not code;
    # CORSCHK2 includes the COARSERR AD/BZMF words only as its negative-arm
    # continuation (COARSERR entry ported separately, no root duplicate).
    # COARS+1 and SENDPULS are live PREFIX roots (COARS1 body stays culled
    # carry-forward; SENDPULS tail after TCF lands the VARDELAY trampoline).
    "SENDPULS": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3124..0o3130; 5 words; TCF raw-lands 0o3030
    "COARS+1": "IMU_MODE_SWITCHING_ROUTINES.agc",   # b0o7 @0o3002..0o3006; continuation prefix, land COARS1 head 0o3007
    "CORSCHK2": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3076..0o3104; CCS ITEMP1 4-leg arm table
    "HUGEQUOT": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",   # b0o21 @0o3177..0o3232; CA POSMAX/TS L/DXCH into quotient walk
    "HAVEQUOT": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",   # b0o21 @0o3202..0o3232; MP/DCA/DXCH/BZMF arm walk to TS DEL
    "ACDT+C12": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",   # b0o16 @0o3742..0o3775; 28 words; ch12 write seq, TC Q return
    # sw-83 batch 52 (sw83_differential.rs): IMU_MODE_SWITCHING b0o7 +
    # TRIM_GIMBAL b0o21 named pool. GWAKE/STRTGYR2/MODEGOOD SHARED-VERBATIM
    # in Comanche055; MODABORT DIFFERS (TC BAILOUT1 target); DONEYET/
    # ZEROLOUP/POSALPH COMANCHE-ABSENT (no TRIM file). MODEGOOD ports the
    # MG2 0o3717..0o3721 tail as its zero/neg arm continuation; ZEROLOUP is
    # a live 3-word PREFIX landing the PORTED LOUPE head 0o3620. GWAKE is a
    # RESTRICTED port: pos/zero CCS arms only (neg/-0 skip onto the EXTEND
    # word re-decodes TS MPAC+2 as extended-INDEX whose fold rides
    # C(MPAC+2)-seed -- no ROM-reachable vector, LGYRO is a 0..3 counter).
    # Engine fact: CCS on REG-A (k=0) uses the SAME arm table as cells:
    # positive A := A-1, pc own+1 (cf.rs). CULLS this batch: MULBUSH
    # (CA NEG2 operand k=0o7751 -> BANK_IDX_REF path, issue #19 class);
    # GWAKE2 (TC-head 1-word root, mid-body TC dead-tail); IMUPULSE,
    # MODESLP keep carry-forward hard culls (re-verified TC-head/mid-body
    # shapes); CHKCORS KEEP-CULLED: its MSU word 0o20321 runs UNLATCHED as
    # plain DAS 0o321+idx (sw-56 note said MSU-fold; worse) and the CCS A
    # -0 arm loops CORSCHK2->CHKCORS forever; DONEYET tail CADR word is a
    # data constant; STRTGYR2 legs +2/+6 land OCT table words 00202/00302
    # running as broken class-0 TC lands (asserted verbatim).
    "GWAKE": "IMU_MODE_SWITCHING_ROUTINES.agc",   # b0o7 @0o3365..0o3374; 8 words; restricted pos/zero arms
    "STRTGYR2": "IMU_MODE_SWITCHING_ROUTINES.agc", # b0o7 @0o3402..0o3406; 5 words; MP+INDEX fold jump table
    "MODEGOOD": "IMU_MODE_SWITCHING_ROUTINES.agc", # b0o7 @0o3722..0o3725 +MG2 tail 0o3717..0o3721; CCS A 4 arms
    "MODABORT": "IMU_MODE_SWITCHING_ROUTINES.agc", # b0o7 @0o3732..0o3733; DXCH BUF2 + TC BAILOUT1 park 0o3734
    "DONEYET": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",   # b0o21 @0o3426..0o3432; CCS QRNDXER 4 arms, DXCH pairs
    "ZEROLOUP": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",  # b0o21 @0o3615..0o3617; prefix, land LOUPE head 0o3620
    "POSALPH": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",   # b0o21 @0o3370..0o3401; 10 words; MP/AD, BZMF 2 legs
    # sw-84 batch 53 (sw84_differential.rs): named pool GYROBUSY/REGSLEEP/
    # GYROAGRE (IMU_MODE_SWITCHING b0o7, DOUBLE pseudo-op resolved: PAL
    # emits it as AD A machine word 0o60000) + fresh tier mining over the
    # 1090 SELFCHECK-OK unported labels (87 in-family size 8-40). CULLS
    # this batch: FINDVAC2 (label-only map line, dump-unsafe), NORMT4
    # (pseudo-op word tail runs as live junk), NOEND (section-extract
    # 1-word, chained tail), SOMEKEY (ch16 RAND hardwired 0 => single weak
    # leg, deferred to weak-leg tier). GYROAGRE ported as live 9-word
    # prefix ending TC TPAGREE (TPAGREE ported; 0o3350 mid-body return leg
    # stays open). NEXTCORE -0 arm: TC at 0o2703 runs INSIDE the leg
    # (CCS skip-3 lands on it): 4 steps, Q parked. Engine INDEX fold =
    # s15_add(ir, raw cell) end-around (utils.rs calculate_instr_data):
    # seed 0o77776 -> ir-1, -0 0o77777 -> ir+0 (CORFOUND/T4JUMP folds).
    "GYROBUSY": "IMU_MODE_SWITCHING_ROUTINES.agc", # b0o7 @0o3360..0o3364; 5 words; Comanche VERBATIM
    "REGSLEEP": "IMU_MODE_SWITCHING_ROUTINES.agc", # b0o7 @0o3363..0o3364; 2 words; Comanche VERBATIM
    "GYROAGRE": "IMU_MODE_SWITCHING_ROUTINES.agc", # b0o7 @0o3337..0o3347 prefix; TC TPAGREE; Comanche VERBATIM
    "MAGSUB": "P20-P25.agc",                      # b0o2 @0o4512..0o4522; 9 words; Comanche-absent
    "NEXTCORE": "EXECUTIVE.agc",                   # b0o1 @0o2675..0o2703; Comanche DIFFERS (TCF NOVAC3 tail)
    "CORFOUND": "EXECUTIVE.agc",                   # b0o1 @0o2637..0o2651; Comanche VERBATIM
    "T4JUMP": "T4RUPT_PROGRAM.agc",                # b0o6 @0o2116..0o2117; INDEX+TCF fold table; Comanche DIFFERS
    # sw-85 batch 54 (sw85_differential.rs): named pool MODE2CHK/CHANGEVB/
    # GOCLOSE/R24LEM4 (+ RRLIMOK mined from the MODE2CHK section end).
    # CULLS: ISSZERO (TC IBNKCALL/NOATTOFF + TC WAITLIST multi-bank
    # executive chain, not self-contained), R24END (word-0 TC KILLTASK
    # head, TC CLRADMOD/TCF P20LEM1 dead tail), R24LEM2 (TC-head + OCT
    # data word, same shape). MARKTYPE/SURFSTOR/HUGEQUOT/TGOFFNOW/ZEROOT/
    # POSFNCT1/NEGFNCT1/NEGUSUM/POSDRIVE/DONEYET already PORTED
    # (ledger-dedup catches). Engine facts this batch: TC Q re-arms IR
    # from read(REG_Q) BEFORE clobbering Q, so the cell-2 fetch executes
    # the return-address word IMAGE as a class-0 TC landing at its own
    # value (CHANGEVB surface bounce parks Q=3 at the bounce step); INDEX
    # FOLDS the next kaddr but the next word RUNS (CHANGEVB CAF executes
    # with folded k); folded-nibble re-decode caps RRLIMOK legs at raw
    # L <= 0o07776 (0o177776 folds the TC word into MASK 0o7777,
    # engine-proved).
    "MODE2CHK": "P20-P25.agc",                     # fixed b2 @0o4550..0o4557 (3-word live prefix, MAGSUB tail); Comanche-absent
    "RRLIMOK": "P20-P25.agc",                      # fixed b2 @0o4560..0o4561; INDEX L fold trampoline; Comanche-absent
    "CHANGEVB": "AOTMARK.agc",                     # b0o7 @0o2610..0o2614; TC Q bounce legs via MARKTYPE; Comanche-absent
    "GOCLOSE": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",   # b0o21 @0o3624..0o3626; EXTEND/DCA/DTCB bank-move; Comanche-absent
    "R24LEM4": "P20-P25.agc",                      # b0o24 @0o3252..0o3254; CAF ZERO/TS RADCADR/TC; Comanche-absent
    # sw-86 batch 55 (sw86_differential.rs): named pool. Batch-54's
    # "ENMODE" typo resolves to ENDMODE (symtab-absent as written). NEXTCDU
    # ported standalone (it previously existed only inlined inside COARS2,
    # no standalone test). CHKTEMX is b0o37 = plain FBANK window (banks
    # >0o33 read straight through; no superbank row remap). NEW ENGINE
    # FACT: ragc CCS NEG arm lands own+3 (PC cell +2), so CHKTEMX's
    # `TCF -2` is LIVE on the neg leg (raw-lands back onto CS TEMX, 10
    # steps) and NEXTCDU's neg arm skips CCS ITEMP1 onto TCF SENDPULS.
    # GOODEND's armed-clamp leg is EXCLUDED: an armed raw-A TS leaves
    # RUPTREG2 in the 0o40000..0o77777 band whose INDEX folds re-decode the
    # folded CCS/XCH words out of class (#19-class, rule 5b cull).
    "ENDMODE": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3677..0o3702; folded-TS MODECADR walk + TCF TASKOVER; Comanche DIFFERS (continuation-label style)
    "GOODEND": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3656..0o3672; CCS MODECADR arms, -0 leg = unlatched BZF-as-TCF; Comanche DIFFERS (TCF +2, no EXTEND/BZF)
    "MAJ-": "IMU_MODE_SWITCHING_ROUTINES.agc",     # b0o7 @0o3600..0o3616; EXT DCS GYROFRAC / DAS pair / WOR CH14 / MASK+COM+XCH; Comanche VERBATIM
    "CHKTEMX": "SERVICER.agc",                     # b0o37 @0o3636..0o3652; CCS TEMX arms + DXCH PIPAX special window; Comanche VERBATIM
    "NEXTCDU": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3051..0o3061; TS CDUXCMD invisible (special window), INCR/A-pinned sinks; Comanche VERBATIM
    "MIN-": "IMU_MODE_SWITCHING_ROUTINES.agc",      # b0o7 @0o3575..0o3577; AD -GYROMIN + EXT BZMF STRTGYR2, fall = window-edge land 0o3600; Comanche VERBATIM
    # sw-88 batch 57 (sw88_differential.rs): cold-family IMU/T6/THROTTLE.
    "GOCH56": "T6-RUPT_PROGRAMS.agc",   # b0o17 @0o2115..0o2116; INDEX L fold -> TCF WRITEP-1 slab, naive TC-2 Z pin, TC-Q park 0o5747; Comanche ABSENT
    "PIPACHK": "IMU_PERFORMANCE_TESTS_2.agc",  # b0o37 @0o2126..0o2142; INDEX NDXCTR table, DEC17 pool/DEC58 window-ROM CA, TS PIPAX invisible; Comanche DIFFERS
    "PIPJOBB": "IMU_PERFORMANCE_TESTS_2.agc",  # b0o37 @0o2166..0o2207; NDXCTR table + CCS DATAPL+1 arm table + DCS/DAS pairs; Comanche DIFFERS
    "CHECKG": "IMU_PERFORMANCE_TESTS_2.agc",   # b0o37 @0o2332..0o2352 (scan tail to 0o2356); QXCH prologue, folded-pool pulse scan (CS -0 keeps -0), TC CHANG1 pin; Comanche VERBATIM
    "ALLOOP": "IMU_PERFORMANCE_TESTS_4.agc",   # b0o37 @0o2536..0o2566; OVFLOWCK gate, CCS ALTIM rewrite, BZMF DELVX/DELVY chain; Comanche DIFFERS
    # sw-87 batch 56 (sw87_differential.rs): slab-entry + multi-section pivot.
    # GOODENDTAIL has NO symtab label: resolved by rom PATS at 0o3673..0o3676
    # with the GOODEND wake-chain `TC JOBWAKE` park Q=0o3673 as entry proof
    # (JOBWAKE TC Q return-dispatch raw-lands on the slab). GSELECT word
    # truths: w10 `MASK ITEMP1` word 0o070064 tests cell 0o064 (the w2 TS
    # store); the second `CCS RUPTREG2` word 0o010071 reads cell 0o071
    # AGAIN, so s2 == s1 always and both arms converge on STRTGYR2 (0o3402)
    # - MIN+/MIN- table pins UNREACHABLE from this root (engine-proved).
    # TS EBANK clamp legs ate one MASK dispatch each (steps -1 per arm).
    # CULLS this batch: DRIVEON (b21 0o3424: TC IBNKCALL inter-bank exit);
    # IFAILOK/IMUFINE (head TC external + TAXI/WAITLIST data-entry chains);
    # POSTCOM/SCALPREP/POSTAND/PRESTAND (b37: TIME2/TIME1 opaque timer
    # cells + BANKCALL/TC chains); b21 ROOTCYCL tail 0o3645+ = 2CADR/data
    # block, not code; NEGFNCT2/ALPHATRY were already culled (ledger
    # comments), GTS/GOQTRIMG/ALGORTHM/TIMEGMBL/MULBUSH/SCALDONE/PRODUCT
    # carry-forward culled - TRIM_GIMBAL b21 band now fully mined.
    "GOODENDTAIL": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3673..0o3676 slab, symtab-absent, TC JOBWAKE park entry; CS RUPTREG3 / INDEX LOCCTR / ADS LOC / TCF TASKOVER; Comanche VERBATIM (word-identical tail)
    "GSELECT": "IMU_MODE_SWITCHING_ROUTINES.agc",      # b0o7 @0o3424..0o3454; INDEX Q reg-load folds, TS EBANK, DCA pair fold, DXCH RUPTREG1, double CCS arm table; Comanche SHARED VERBATIM (25 words, zero diff)
    # sw-80 batch 49 (sw80_differential.rs): named pool; ROOTCYCL's ZL word
    # 0o22007 decodes LXCH onto ragc REG_ZERO (cell 7 hardwired 0): L := 0,
    # DV lower half forced 0; AD SR re-arms the edit SR via check_editing
    # (double (v>>1)|(v&0o40000)). LOUPE's DTCB word 0o52006 has NO ragc
    # DTCB: decodes DXCH 6 (L<->BB cell 6, A<->Z/PC cell 5, IR re-armed
    # from Z; landing = oc(DCA upper) = 0o3270). CULLS: ROOTHALF (OCTAL
    # data constant 0o26501, not a routine); COARS2 (bounded loop inlining
    # the ported COMPOS/COMNEG/NEXTCDU sub-roots + 3 external exits —
    # deferred batch 50). DERCLOOP/USECOS/COARS1/IMUMON carry-forward.
    "LASTSEG": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o3521; Comanche VERBATIM -> shared
    "IMUZERO": "IMU_MODE_SWITCHING_ROUTINES.agc",  # b0o7 @0o2705; prefix words 0o2705..0o2714; Comanche VERBATIM -> shared
    "FUNCT2": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",  # b0o21 @0o3246; Comanche-absent
    "ROOTCYCL": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",  # b0o21 @0o3635; Comanche-absent
    "GTSQRT": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",  # b0o21 @0o3440; head prefix 0o3440..0o3452; Comanche-absent
    "LOUPE": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",  # b0o21 @0o3620; Comanche-absent
    # differs (CS ENGONBIT/MASK USEQRJTS tail) -> NOT shared.
    # CULL sw-70: ROT-TOUV (b0o17 @0o3200): TS 7 (DP register-class operand,
    # sw-59 class) on the hot leg + TS-clamp arms re-fold INDEX words into
    # class-nibble re-decode (#19/#20 territory): no honest straight port.
    "OLDDATA": "LANDING_ANALOG_DISPLAYS.agc",
    "FUNCT3": "TRIM_GIMBAL_CONTROL_SYSTEM.agc",
    "DEBIT": "SERVICE_ROUTINES.agc",
    "LATFWDV": "LANDING_ANALOG_DISPLAYS.agc",
    "DOIT": "THROTTLE_CONTROL_ROUTINES.agc",
    "JUSTOUT": "P-AXIS_RCS_AUTOPILOT.agc",
    "STIKLOAD": "EXTENDED_VERBS.agc",
    "PACKOPTN": "P51-P53.agc",
    "SPARCSIN": "FINDCDUW_-_GUIDAP_INTERFACE.agc",
    "NEEDLE11": "DAPIDLER_PROGRAM.agc",
    "SETCOARS": "IMU_MODE_SWITCHING_ROUTINES.agc",
    "GTSFIN": "PINBALL_NOUN_TABLES.agc",
    "SETISSW": "T4RUPT_PROGRAM.agc",
    "1/NETMIN": "AOSTASK_AND_AOSJOB.agc",
    "COMPTGO": "P32-P35,_P72-P75.agc",
    "/BUF+": "INTERPRETER.agc",
    "MKVACFND": "AOTMARK.agc",
    "DYNMDISP": "P40-P47.agc",
    "R59RET": "P51-P53.agc",
    "ITSEVEN": "RESTARTS_ROUTINE.agc",
    "ITSWTLST": "RESTARTS_ROUTINE.agc",
    "OPONLY": "T4RUPT_PROGRAM.agc",
    "NORRGMON": "T4RUPT_PROGRAM.agc",
    "LUNSFCHK": "P20-P25.agc",
    "JAMPROC": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
    "JAMTERM": "PINBALL_GAME__BUTTONS_AND_LIGHTS.agc",
}

# Port fn / differential-test names that don't follow the label verbatim
# (digit-prefixed label, or several labels sharing one #[test]).
FN_OVERRIDES = {
    "FASTCHNG": "dopif",  # shim modeled inside dopif (sw-89)
    "MAJ-": "majneg",
    "MIN-": "minneg",
    "COARS+1": "coarsp1",
    "ACDT+C12": "acdtpc12",
    "AX*SR*T": "axsrst",
    "8192AUG": "aug8192",
    "RESTART?": "restartq",
    "R29RRR?": "r29rrrq",
    "DVOVSUB": "dvoovsub",
    "MUNG?": "mung",
    "R10,R11": "r10r11",
    "P70NOW?": "p70now",
    "P71NOW?": "p71nowq",
    "V/SC1": "vsc1",
    "1/NETMIN": "onenetmin",
    "/BUF+": "bufplus",
    "10,11": "ten11",
    "LEGAL?": "legalq",
    "11DSPIN": "dspin11",
    "1/PIPA": "onepipa",
    "1/ACCONT": "onepccont",
    "1/ACCSET": "oneaccset",
    "0EBANK": "zeroebank",
    "-XTRANS": "negxtrans",
    "360-CDU": "c360cdu",
    "R61C+L02": "r61c_l02",
    "GET22/32": "get2232",
    "MR.KLEAN": "mr_klean",
    "MAJ+": "majp",
    "FLASHV?": "flashv",
    "ROUNDSUB": "rounds",
    "1STOR2ND": "stor2nd",
    "NETZERO": "interp_netzero",
    "IERASTST": "interp_ierastst",
    "GEADDR": "interp_geaddr",
    "DLOAD": "interp_dload",
    "ADDRESS": "interp_address",
    "DIRADRES": "interp_diradres",
    "PUSHUP": "interp_pushup",
    "DOSTORE": "interp_dostore",
    "STORE": "interp_store",
    "2ROUND": "twround",
    "OP/INERT": "op_inert",
    "ALM/END": "almend",
    "G+N,AUTO": "gnauto",
    "ENDDPUSH": "endpush",
    # sw-29 sweep-12:
    "CL1/NET+": "cl1_net_plus",
    # sw-30 real-logic:
    "+EL": "plus_el",
    # sw-34 real-logic batch 5:
    "+AZ": "plus_az",
    "-AZ": "minus_az",
    "-EL": "minus_el",
    # sw-34 real-logic batch 6:
    "ZONE4,4": "zone44",
    # sw-19 sweep-8:
    "TSL&TCQ": "tsl_tcq",
    "CA+ECE": "ca_ece",
    "ALTSYST": "alt_syst",
    "CLRADMOD": "clr_admod",
    # sw-20 sweep-9:
    "2RNDEND": "two_rndend",
    "R61C+L2": "r61c_l2",
    # sw-21 sweep-4:
    "+RMIN": "plus_rmin",
    "-XMIN": "minus_xmin",
    # sw-22 sweep-5:
    "360-CDUE": "c360_cdue",
    "GTSGO+ON": "gtsgo_on",
}
LABEL_TEST = {
    # sw-99 batch 68 (>30-band re-mine).
    "R29DPAS2": "sw99_r29dpas2_diff",
    "BOTHAXES": "sw99_bothaxes_diff",
    "ACCTHERE": "sw99_accthere_diff",
    "REMODE": "sw99_remode_diff",
    "ZONE5": "sw99_zone5_diff",
    "SGNTST1": "sw99_sgntst1_diff",
    "STORV": "sw102_storv_diff",
    "STARTDAP": "sw104_startdap_diff",
    "ABRTJASK": "sw104_abrtjask_diff",
    "NETNEG": "sw105_netneg_diff",
    "DOFSTRT1": "sw105_dofstrt1_diff",
    "MXMYMZ": "sw105_mxmymz_diff",
    "CHECKCTR": "sw105_checkctr_diff",
    "READCDUK": "sw105_readcduk_diff",
    "AVESTAR": "sw106_avestar_diff",
    "RCSMON": "sw103_rcsmon_diff",
    "JACCUV": "sw103_jacuv_diff",
    "P-RATE": "sw103_prate_diff",
    "DSPLYTOT": "sw102_dsplytot_diff",
    "GOTOGTS": "sw101_gotogts_diff",
    "R29DPAS1": "sw101_r29dpas1_diff",
    "C33TEST": "sw101_c33test_diff",
    "IMUOP2": "sw100_imuop2_diff",
    "CDUTRIGS": "sw100_cdutrigs_diff",
    "CD*TR*GS": "sw100_cdtrgs_diff",
    "SKIPDB1": "sw100_skipdb1_diff",
    "UPEND70": "sw100_upend70_diff",
    "RRZEROSB": "sw100_rizerosb_diff",
    "TSTLTS3": "sw100_tstlts3_diff",
    "RESTARTS": "sw100_restarts_diff",
    # sw-98 batch 67 (tier-pivot, >30-band).
    "QUADGUID": "sw98_quadguid_diff",
    "BACKP": "sw98_backp_diff",
    "ZEROING1": "sw98_zeroing1_diff",
    "ENDBALL": "sw98_endball_diff",
    # sw-97 batch 66 (tier-pivot, b16 RCS autopilot family).
    "PAXIS": "sw97_paxis_four_arms",
    "PJETSLEC": "sw97_pjetslec_four_arms",
    "DAMPING": "sw97_damping_five_arms",
    "RATERROR": "sw97_raterror_islands",
    # sw-96 batch 65 (tier-pivot).
    "DELGMBLP": "sw96_delgmblp_legs",
    "FLTRSUB": "sw96_fltrsub_legs",
    # sw-89 batch 58.
    "DRIFTSUB": "driftsub_diff",
    "DVBYCOSM": "dvbycosm_diff",
    "LOOPRATE": "looprate_diff",
    "FINETIME": "finetime_diff",
    "FWCOMP": "fwcomp_diff",
    "DOPIF": "dopif_diff",
    "FASTCHNG": "dopif_diff",
    # sw-52 real-logic batch 21: one #[test] per root, `<fn>_diff` naming.
    "HITEST": "hitest_diff",
    "MUNG?": "mung_diff",
    "10,11": "ten11_diff",
    "PON2": "pon2_diff",
    "PON4": "pon4_diff",
    "GYROEXIT": "gyroexit_diff",
    "STRTGYRO": "strtgyro_diff",
    # sw-53 real-logic batch 22: one #[test] per root, `<fn>_diff` naming.
    "PLUSFIRE": "plusfire_diff",
    "SETGLOCK": "setglock_diff",
    "TNONTEST": "tnontest_diff",
    "CHKPRIO": "chkprio_diff",
    "VBRELDSP": "vbreldsp_diff",
    "JOBWAKE3": "jobwake3_diff",
    "BEGDES": "begdes_diff",
    "VERTDRFT": "vertdrft_diff",
    # sw-55 real-logic batch 24: one #[test] per root, `<fn>_diff` naming.
    "RNDREFDR": "rndrefdr_diff",
    "ABORTON": "aborton_diff",
    "REQEX1": "reqex1_diff",
    "THROTUP": "throtup_diff",
    "ITURNON2": "iturnon2_diff",
    "ENDIMU": "endimu_diff",
    "CNTRLOOP": "cntrloop_diff",
    "GET22/32": "get2232_diff",
    "V59GP63": "v59gp63_diff",
    "DESRETRN": "desretrn_diff",
    "MR.KLEAN": "mr_klean_diff",
    "LONGCLCL": "longclcl_diff",
    "MAJ+": "majp_diff",
    "GTSQAXIS": "gtsqaxis_diff",
    "DNDUMP2": "dndump2_diff",
    "REJECT": "reject_diff",
    "R21LEM5": "r21lem5_diff",
    "LEGAL?": "legalq_diff",
    "CAGETSTJ": "cagetstj_diff",
    "DNPHASE1": "dnphase1_diff",
    "DNDUMP": "dndump_diff",
    # sw-57 real-logic batch 26 (sweep57): one #[test] per root.
    "LVMINLM": "lvminlm_diff",
    "NOTALLOW": "notallow_diff",
    "TIMQGMBL": "timqgmbl_diff",
    "REVERSAL": "reversal_diff",
    "NEGEDOT": "negedot_diff",
    "GLINVERT": "glinvert_diff",
    "NXTBNK": "nxtbnk_diff",
    # sw-58 real-logic batch 27 (sweep58): one #[test] per root.
    "TJCALC": "tjcalc_diff",
    "SCALLOOP": "scalloop_diff",
    "RUFSETUP": "rufsetup_diff",
    "GETCOMP": "getcomp_diff",
    "GOODNEG": "goodneg_diff",
    "ZEROPLUS": "zeroplus_diff",
    "CHKLIST": "chklist_diff",
    "SETCTR": "setctr_diff",
    "UPDATCHK": "updatchk_diff",
    "GOGOMARK": "gogomark_diff",
    # sw-60 real-logic batch 29 (sweep60): one #[test] per root.
    "PRIOCH2": "prioch2_diff",
    "END29DOD": "end29dod_diff",
    "CONTDES2": "contdes2_diff",
    "SOMEERRR": "someerrr_diff",
    "NVSUBCOM": "nvsubcom_diff",
    "DVOVSUB": "dvoovsub_diff",
    # sw-61 real-logic batch 30 (sweep61): one #[test] per root.
    "/NORM2": "norm2_diff",
    "BUFNORM": "bufnorm_diff",
    "CHECKMM": "checkmm_diff",
    "EJ2": "ej2_diff",
    "GTSFOUT": "gtsfout_diff",
    "GOSLEEPS": "gosleeps_diff",
    "LRVEL": "lrvel_diff",
    "ITSLGCL1": "itslgcl1_diff",
    # sw-62 real-logic batch 31: one #[test] per root, `<fn>_diff` naming.
    "ENDJASK": "endjask_diff",
    "R61TEST": "r61test_diff",
    "R22LEM3": "r22lem3_diff",
    "ISSERVON": "isservon_diff",
    "NOLITE": "nolite_diff",
    "RESTART?": "restartq_diff",
    "TRACE1S": "trace1s_diff",
    "DELLOOP": "delloop_diff",
    # sw-64 real-logic batch 33 (sweep64): one #[test] per root.
    "P20LEMB3": "p20lemb3_diff",
    "P52V": "p52v_diff",
    "ATTACHED": "attached_diff",
    "HBAD": "hbad_diff",
    "JOBWAKE4": "jobwake4_diff",
    "DSPSCAN": "dspscan_diff",
    "P71NOW?": "p71nowq_diff",
    "V/SC1": "vsc1_diff",
    # sw-67 size-15-30 tier batch 36 (sweep67): one #[test] per root.
    "DRFDB": "drfdb_diff",
    "TDISPSET": "tdispset_diff",
    "SNAPLOOP": "snaploop_diff",
    "R04Z": "r04z_diff",
    "FAILOOP": "failoop_diff",
    "ENGINOF3": "enginof3_diff",
    # sw-71 size 15-30 tier batch 40 (sweep71): one #[test] per root.
    "CHEKSTIK": "chekstik_diff",
    "FIREQR": "fireqr_diff",
    "ENDTNON": "endtnon_diff",
    "RENDNOO": "rendnoo_diff",
    "V37": "v37_diff",
    # sw-72 size 15-30 tier batch 41 (sweep72): one #[test] per root.
    "RENDVOO": "rendvoo_diff",
    "DAPDAT2": "dapdat2_diff",
    "ALTDSPLY": "altdsply_diff",
    "DETENTCK": "detentck_diff",
    "SENSEGET": "senseget_diff",
    # sw-73 size 15-30 tier batch 42 (sweep73): one #[test] per root.
    "WHERETO": "whereto_diff",
    # sw-74 size 15-30 tier batch 43 (sweep74): one #[test] per root.
    "RRAUTCHK": "rrautchk_diff",
    "RRCDUCHK": "rrcduchk_diff",
    "RRGIMON": "rrgimon_diff",
    "MONREPOS": "monrepos_diff",
    # sw-75 size 15-30 tier batch 44 (sweep75): one #[test] per root.
    "C13STAL1": "c13stal1_diff",
    "WAKETEST": "waketest_diff",
    "DOSHIFT": "doshift_diff",
    "RADAREAD": "radaread_diff",
    "SERVIDLE": "servidle_diff",
    "ABTKLEAN": "abtklean_diff",
    "PHSCHNG2": "phschng2_diff",
    "MARKCHEX": "markchex_diff",
    "STARTSB1": "startsb1_diff",
    "DGCHECK": "dgcheck_diff",
    "CHKLASTY": "chklasty_diff",
    "GLOCKCHK": "glockchk_diff",
    "GETROOT": "getroot_diff",
    "GMERGE": "gmerge_diff",
    "8192AUG": "aug8192_diff",
    "AX*SR*T": "axsrst_diff",
    "UPRPT1": "uprpt1_diff",
    "DUMMYJOB": "dummyjob_diff",
    "NEGUSUM": "negusum_diff",
    "ADDITIN": "additin_diff",
    "RSTOFGTS": "rstofgts_diff",
    "LONGGYRO": "longgyro_diff",
    "AUG3": "aug3_diff",
    "LASTSEG": "lastseg_diff",
    "IMUZERO": "imuzero_diff",
    "MODEEXIT": "modeexit_diff",
    "IMUCOARS": "imucoars_diff",
    "IMUZEROA": "imuzeroa_diff",
    "IMUZERO2": "imuzero2_diff",
    "IMUZERO3": "imuzero3_diff",
    "COARS2": "coars2_diff",
    "SENDPULS": "sendpuls_diff",
    "COARS+1": "coarsp1_diff",
    "CORSCHK2": "corschk2_diff",
    "HUGEQUOT": "hugequot_diff",
    "HAVEQUOT": "havequot_diff",
    "PEGI": "pegi_diff",
    "ALGORTHM": "algorthm_diff",
    "CDUWXFR": "cduwxfr_diff",
    "SUPDACAL": "supdacal_diff",
    "LAST": "last_diff",
    "SETINFL": "setinfl_diff",
    "ZONE1": "zone1_diff",
    "DEGCOM": "degcom_diff",
    "COMADRS": "comadrs_diff",
    "NXTSUPR": "nxtsupr_diff",
    "ACDT+C12": "acdtpc12_diff",
    "GWAKE": "gwake_diff",
    "STRTGYR2": "strtgyr2_diff",
    "MODEGOOD": "modegood_diff",
    "MODABORT": "modabort_diff",
    "DONEYET": "doneyet_diff",
    "ZEROLOUP": "zeroloup_diff",
    "POSALPH": "posalph_diff",
    "GYROBUSY": "gyrobusy_diff",
    "REGSLEEP": "regsleep_diff",
    "GYROAGRE": "gyroagre_diff",
    "MAGSUB": "magsub_diff",
    "NEXTCORE": "nextcore_diff",
    "CORFOUND": "corfound_diff",
    "T4JUMP": "t4jump_diff",
    "MODE2CHK": "mode2chk_diff",
    "RRLIMOK": "rrlimok_diff",
    "CHANGEVB": "changevb_diff",
    "GOCLOSE": "goclose_diff",
    "R24LEM4": "r24lem4_diff",
    "ENDMODE": "endmode_diff",
    "GOODEND": "goodend_diff",
    "MAJ-": "majneg_diff",
    "CHKTEMX": "chktemx_diff",
    "GOCH56": "goch56_diff",
    "PIPACHK": "pipachk_diff",
    "PIPJOBB": "pipjobb_diff",
    "CHECKG": "checkg_diff",
    "ALLOOP": "alloop_diff",
    "NEXTCDU": "nextcdu_diff",
    "MIN-": "minneg_diff",
    "GOODENDTAIL": "goodendtail_diff",
    "GSELECT": "gselect_diff",
    "FUNCT2": "funct2_diff",
    "ROOTCYCL": "rootcycl_diff",
    "GTSQRT": "gtsqrt_diff",
    "LOUPE": "loupe_diff",
    "NEGLMLV": "neglmlv_diff",
    "SURFAGAN": "surfagan_diff",
    "GOMANUR": "gomanur_diff",
    "WDAGAIN": "wdagain_diff",
    "OLDDATA": "olddata_diff",
    "FUNCT3": "funct3_diff",
    "DEBIT": "debit_diff",
    "LATFWDV": "latfwdv_diff",
    "DOIT": "doit_diff",
    "JUSTOUT": "justout_diff",
    "STIKLOAD": "stikload_diff",
    "PACKOPTN": "packoptn_diff",
    "SPARCSIN": "sparcsin_diff",
    "NEEDLE11": "needle11_diff",
    "SETCOARS": "setcoars_diff",
    # sw-66 real-logic batch 35 (sweep66): one #[test] per root.
    "ITSEVEN": "itseven_diff",
    "ITSWTLST": "itswtlst_diff",
    "OPONLY": "oponly_diff",
    "NORRGMON": "norrgmon_diff",
    "LUNSFCHK": "lunsfchk_diff",
    "JAMPROC": "jamproc_diff",
    "JAMTERM": "jamterm_diff",
    # sw-65 real-logic batch 34 (sweep65): one #[test] per root.
    "GTSFIN": "gtsfin_diff",
    "SETISSW": "setissw_diff",
    "1/NETMIN": "onenetmin_diff",
    "COMPTGO": "comptgo_diff",
    "/BUF+": "bufplus_diff",
    "MKVACFND": "mkvacfnd_diff",
    "DYNMDISP": "dynmdisp_diff",
    "R59RET": "r59ret_diff",
    # sw-59 real-logic batch 28 (sweep59): one #[test] per root.
    "GCOMP1": "gcomp1_diff",
    "INDERASE": "inderase_diff",
    "DISPRSET": "disprset_diff",
    "R77CHECK": "r77check_diff",
    "R29LOKON": "r29lokon_diff",
    "R10,R11": "r10r11_diff",
    "P70NOW?": "p70now_diff",
    # sw-32 real-logic batch 3: one #[test] per root, `<fn>_diff` naming.
    "CHKMINTJ": "chkmintj_diff",
    "MAXJETS": "maxjets_diff",
    "RADLITES": "radlites_diff",
    "VLIGHT": "vlight_diff",
    "USEVF": "usevf_diff",
    "VERIFYMK": "verifymk_diff",
    "ENDSUMS": "endsums_diff",
    "TJZERO": "tjzero_diff",
    # sw-33 real-logic batch 4: one #[test] per root, `<fn>_diff` naming.
    "RUFLAW1": "ruflaw1_diff",
    "SMALRATE": "smalrate_diff",
    "RUFLAW2": "ruflaw2_diff",
    "LITIT": "litit_diff",
    "ONLITES": "onlites_diff",
    "GETMKS": "getmks_diff",
    "ENDMARKS": "endmarks_diff",
    "SURFEND": "surfend_diff",
    # sw-34 real-logic batch 5: one #[test] per root, `<fn>_diff` naming.
    "+AZ": "plus_az_diff",
    "-AZ": "minus_az_diff",
    "-EL": "minus_el_diff",
    "SETMAXDB": "setmaxdb_diff",
    "TSNEXTS": "tsnexts_diff",
    "SKIPPAXS": "skippaxs_diff",
    "DATAOUT": "dataout_diff",
    "XMKRUPT": "xmkrupt_diff",
    # sw-34 real-logic batch 6: one #[test] per root, `<fn>_diff` naming.
    "SETSENSE": "setsense_diff",
    "SCALEE": "scalee_diff",
    "ZONE4,4": "zone44_diff",
    "FORMULA1": "formula1_diff",
    "TURNOFFR": "turnoffr_diff",
    "TSNEXTP": "tsnextp_diff",
    "RUTH": "ruth_diff",
    "ZATTEROR": "zatteror_diff",
    # sw-36 real-logic batch 7: one #[test] per root, `<fn>_diff` naming.
    "MINQR": "minqr_diff",
    "MINRTN": "minrtn_diff",
    "TOPSEUDO": "topseudo_diff",
    "MIMRET": "mimret_diff",
    "FEEDBACK": "feedback_diff",
    "POSDRIVE": "posdrive_diff",
    "NEGATE": "negate_diff",
    "GOODARG": "goodarg_diff",
    # sw-40 real-logic batch 9: one #[test] per root, `<fn>_diff` naming.
    "ENDROLL": "endroll_diff",
    "MANUSTOP": "manustop_diff",
    "SKIPDB2": "skipdb2_diff",
    "GUESS1": "guess1_diff",
    "ABORT2": "abort2_diff",
    "BOTHABRT": "bothabrt_diff",
    "WHIMPER": "whimper_diff",
    "COMFLAG": "comflag_diff",
    # sw-41 real-logic batch 10: one #[test] per root, `<fn>_diff` naming.
    "COARSERR": "coarserr_diff",
    "LATVPOS": "latvpos_diff",
    "DBONE": "dbone_diff",
    "CHANG2": "chang2_diff",
    "1/PIPA": "onepipa_diff",
    "CDUTRIGS": "cdutrigs_diff",
    "AUG2": "aug2_diff",
    # sw-42 real-logic batch 11: one #[test] per root, `<fn>_diff` naming.
    "360-CDU": "c360cdu_diff",
    "ROTORQUE": "rotorque_diff",
    "SMALLTJU": "smalltju_diff",
    "CALCPERR": "calcperr_diff",
    "NBD2": "nbd2_diff",
    "DRFTSUB2": "drftsub2_diff",
    # sw-41 real-logic batch 12: one #[test] per root, `<fn>_diff` naming.
    "TIMECHK": "timechk_diff",
    "SLEEPIE": "sleepie_diff",
    "REPOSRPT": "reposrpt_diff",
    "NOMORE": "nomore_diff",
    "LRSCK": "lrsck_diff",
    "R297": "r297_diff",
    "-XTRANS": "negxtrans_diff",
    "NOTMUCH": "notmuch_diff",
    # sw-43 real-logic batch 13: one #[test] per root, `<fn>_diff` naming.
    "TRYGTS": "trygts_diff",
    "GCOMPZER": "gcompzer_diff",
    "LOWFCOLD": "lowfcold_diff",
    "CON1": "con1_diff",
    "ONEORTWO": "oneortwo_diff",
    "NEEDLER": "needler_diff",
    "NEEDLER2": "needler2_diff",
    "NEEDLES3": "needles3_diff",
    # sw-43 real-logic batch 14: one #[test] per root, `<fn>_diff` naming.
    "SKIPSIM": "skipsim_diff",
    "VOPENED": "vopened_diff",
    "DSPOUTSB": "dspoutsb_diff",
    "1/ACCONT": "onepccont_diff",
    "OK2DELAY": "ok2delay_diff",
    "TORQUE": "torque_diff",
    "DISPRATE": "disprate_diff",
    # sw-44 real-logic batch 15: one #[test] per root, `<fn>_diff` naming.
    "GOODEPS1": "goodeps1_diff",
    "GOODEPS2": "goodeps2_diff",
    "SOMEAOS": "someaos_diff",
    "1/ACCSET": "oneaccset_diff",
    "COMMFX": "commfx_diff",
    "FXFX": "fxfx_diff",
    "NOEBANK": "noebank_diff",
    "IMUBACK": "imuback_diff",
    # sw-46 real-logic batch 17: one #[test] per root, `<fn>_diff` naming.
    "R77IN": "r77in_diff",
    "R12": "r12_diff",
    "DVMON": "dvmon_diff",
    "SURFSTOR": "surfstor_diff",
    "HLIGHT": "hlight_diff",
    "PROCKEY1": "prockey1_diff",
    "VALMIS": "valmis_diff",
    "JOBWAKE2": "jobwake2_diff",
    "R59E": "r59e_diff",
    "REMARK": "remark_diff",
    "DODAT": "dodat_diff",
    "TURNOFFQ": "turnoffq_diff",
    "WHATOUT": "whatout_diff",
    "UPDATVB": "updatvb_diff",
    "0EBANK": "zeroebank_diff",
    # sw-47 real-logic batch 18: one #[test] per root, `<fn>_diff` naming.
    "ENTPAS0": "entpas0_diff",
    "11DSPIN": "dspin11_diff",
    "NVSBCOM": "nvsbcom_diff",
    "PIPUSE": "pipuse_diff",
    "R24LEM1": "r24lem1_diff",
    "RRTRKF": "rrtrkf_diff",
    "JOBSLEEP": "jobsleep_diff",
    "PROGLARM": "progalarm_diff",
    # sw-48 real-logic batch 19: one #[test] per root, `<fn>_diff` naming.
    "B5OFF": "b5off_diff",
    "STATQUO": "statquo_diff",
    "NODVMON2": "nodvmon2_diff",
    "ENGINOF1": "enginof1_diff",
    "TRKFLON": "trkflon_diff",
    "HIPRIO": "hiprio_diff",
    "ASKIFNRM": "askifnrm_diff",
    "SWRETURN": "swreturn_diff",
    # sw-49 real-logic batch 20: one #[test] per root, `<fn>_diff` naming.
    "ISWRETRN": "iswretrn_diff",
    "LRHEIGHT": "lrheight_diff",
    "R61C+L02": "r61c_l02_diff",
    "RESET22": "reset22_diff",
    "TESTVB": "testvb_diff",
    "CAGESUB": "cagesub_diff",
    "VACDSP": "vacdsp_diff",
    "FLASHV?": "flashv_diff",
    "NORBACK": "norback_diff",
    # sw-39 real-logic batch 8: one #[test] per root, `<fn>_diff` naming.
    "ZONE2,3": "zone23_diff",
    "Z123COMP": "z123comp_diff",
    "FORMULA2": "formula2_diff",
    "JTLST": "jtlst_diff",
    "QRTIME": "qrtime_diff",
    "SELCTSUB": "selctsub_diff",
    "AFTERTJ": "aftertj_diff",
    "RHCMOVED": "rhcmoved_diff",
    "ALTERYZ": "alteryz_diff",
    # sw-31 real-logic batch 2: one #[test] per root, `<fn>_diff` naming.
    "POSVMAXY": "posvmaxy_diff",
    "LASTNEGY": "lastnegy_diff",
    "LASTPOSY": "lastposy_diff",
    "TGOFFNOW": "tgoffnow_diff",
    "NEGFIRE": "negfire_diff",
    "CTRCHECK": "ctrcheck_diff",
    "NEGCHECK": "negcheck_diff",
    # sw-25 sweep-6 batch: one #[test] per root, `<fn>_diff` naming.
    "KEEPPRIO": "keepprio_diff",
    "MARKCOP": "markcop_diff",
    "SETPRIO": "setprio_diff",
    "MARKFORM": "markform_diff",
    "PRIOPLAY": "prioplay_diff",
    "NEGDRIVE": "negdrive_diff",
    "POS1CHK": "pos1chk_diff",
    "GUIDSUB": "guidsub_diff",
    "JOBSLP2": "jobslp2_diff",
    "NOSHIFT": "noshift_diff",
    "NORMUNX1": "normunx1_diff",
    "SETMINDB": "setmindb_diff",
    # sw-26 sweep-7 batch: one #[test] per root, `<fn>_diff` naming.
    "GTSGO+ON": "gtsgo_on_diff",
    "LRPOSCAN": "lrposcan_diff",
    "POSFNCT1": "posfnct1_diff",
    "SCALSTRT": "scalstrt_diff",
    "SETMARK": "setmark_diff",
    "SETNORM": "setnorm_diff",
    "TPMODE": "tpmode_diff",
    "TRANS4": "trans4_diff",
    "TSENSE": "tsense_diff",
    "V70UPDAT": "v70updat_diff",
    "V71UPDAT": "v71updat_diff",
    "V72UPDAT": "v72updat_diff",
    # sw-27 symtab sweep-8 batch.
    "GOMARK3": "gomark3_diff",
    "GOMARK4": "gomark4_diff",
    "GOMARKF": "gomarkf_diff",
    "GOMARK3R": "gomark3r_diff",
    "GOMARKFR": "gomarkfr_diff",
    "GOMARKR": "gomarkr_diff",
    "GOPERF2": "goperf2_diff",
    "GOPERFS": "goperfs_diff",
    "REFLASH": "reflash_diff",
    "REFLASHR": "reflashr_diff",
    "REGODSP": "regodsp_diff",
    "REGODSPR": "regodspr_diff",
    # sw-28 symtab sweep-9 batch.
    "CLOCPLAY": "clocplay_diff",
    "EXDSPRET": "exdspret_diff",
    "GODSPRET": "godspret_diff",
    "PRIODSPR": "priodspr_diff",
    "GOPERF2R": "goperf2r_diff",
    "GOPERFRS": "goperfrs_diff",
    "GODSPR2": "godspr2_diff",
    "RRTONLY": "rrtonly_diff",
    "NORDSTAL": "nordstal_diff",
    "RATEDAMP": "ratedamp_diff",
    "NORLITE": "norlite_diff",
    "POOFIZZ": "poofizz_diff",
    # sw-29 symtab sweep-10 batch.
    "ENDLRH": "endlrh_diff",
    "ENDPASTE": "endpaste_diff",
    "UPDTMEND": "updtmend_diff",
    "THDUMP": "thdump_diff",
    "ULLAGOFF": "ullagoff_diff",
    "P72": "p72_diff",
    "P73": "p73_diff",
    "MIXAD": "mixad_diff",
    "TCWAIT": "tcwait_diff",
    "SELFCHK": "selfchk_diff",
    "GEOIMUTT": "geoimutt_diff",
    "GOALMCYC": "goalmcyc_diff",
    # sw-28 symtab sweep-11 batch.
    "+QMIN": "plus_qmin_diff",
    "-QMIN": "minus_qmin_diff",
    # sw-29 symtab sweep-12 batch.
    "CL1/NET+": "cl1_net_plus_diff",
    "DKALT": "dkalt_diff",
    "DP1OUTSF": "dp1outsf_diff",
    "END2DEC": "end2dec_diff",
    "ENDCHKG": "endchkg_diff",
    "GOPROG2": "goprog2_diff",
    "LOADLV1": "loadlv1_diff",
    "LRALT": "lralt_diff",
    "NVSUBB": "nvsubb_diff",
    "P70": "p70_diff",
    "P71": "p71_diff",
    "P74": "p74_diff",
    # sw-30 real-logic:
    "COMZERO": "comzero_diff",
    "COMNEG": "comneg_diff",
    "LATVNEG": "latvneg_diff",
    "NEGVMAXY": "negvmaxy_diff",
    "SETNEGU": "setnegu_diff",
    "ZEROHIGH": "zerohigh_diff",
    "NEGFNCT1": "negfnct1_diff",
    "+EL": "plus_el_diff",
    # sw-22 sweep-5 batch: one #[test] per root, `<fn>_diff` naming.
    "360-CDUE": "c360_cdue_diff",
    "ACCHERE": "acchere_diff",
    "ADR77770": "adr77770_diff",
    "DISPNOT": "dispnot_diff",
    "ENTERDAT": "enterdat_diff",
    "IMUGOOD": "imugood_diff",
    "SNAPEND": "snapend_diff",
    "STARTSW": "startsw_diff",
    "TCTSKOVR": "tctskovr_diff",
    "IMUBAD": "imubad_diff",
    "GOMARS": "gomars_diff",
    "P70A": "p70a_diff",
    # sw-21 sweep-4 batch: one #[test] per root, `<fn>_diff` naming.
    "ABRTJADR": "abrtjadr_diff",
    "ASCTERM3": "ascterm3_diff",
    "PRIO12": "prio12_diff",
    "TCFINDVC": "tcfindvc_diff",
    "+RMIN": "plus_rmin_diff",
    "-XMIN": "minus_xmin_diff",
    "COMFAIL3": "comfail3_diff",
    "GODSP2": "godsp2_diff",
    "DECQTIMR": "decqtimr_diff",
    "DECRTIMR": "decrtimr_diff",
    "NEGSHAFT": "negshaft_diff",
    "BRSPOT1": "brspot1_diff",
    # sw-20 sweep-9 batch: one #[test] per root, `<fn>_diff` naming.
    "2RNDEND": "two_rndend_diff",
    "ENGOFTSK": "engoftsk_diff",
    "P20LEMD2": "p20lemd2_diff",
    "P25LEM2": "p25lem2_diff",
    "R61C+L2": "r61c_l2_diff",
    "STARTPIP": "startpip_diff",
    "SURFJOB": "surfjob_diff",
    "TSTLTS2": "tstlts2_diff",
    "UPDTCALL": "updtcall_diff",
    "FLIP": "flip_diff",
    "TICKTEST": "ticktest_diff",
    "ROLLOVER": "rollover_diff",
    # sw-19 sweep-8 batch: one #[test] per root, `<fn>_diff` naming.
    "ZEROOT": "zeroot_diff",
    "CONTABRT": "contabrt_diff",
    "TSL&TCQ": "tsl_tcq_diff",
    "SUPERSW": "supersw_diff",
    "CA+ECE": "ca_ece_diff",
    "RMODINV": "rmodinv_diff",
    "ALTSYST": "altsyst_diff",
    "CLRADMOD": "clradmod_diff",
    "GOODMANU": "goodmanu_diff",
    "MIDORLST": "midorlst_diff",
    "GOESTIMS": "goestims_diff",
    "AVEGOUT": "avegout_diff",
    # sw-18 sweep-7 batch: one #[test] per root, `<fn>_diff` naming.
    "TPUSH": "tpush_diff",
    "ENDTPUSH": "endtpush_diff",
    "SIZETST": "sizetst_diff",
    "SUBTR": "subtr_diff",
    "BLANKCHK": "blankchk_diff",
    # sw-17 sweep-6 batch: one #[test] per root, `<fn>_diff` naming.
    "DCOMP": "dcomp_diff",
    "ENDDPUSH": "endpush_diff",
    "DPAGREE": "dpagree_diff",
    "TPAGREE": "tpagree_diff",
    # sw-16 sweep-5 batch: one #[test] per root, `<fn>_diff` naming.
    "SETTRKF": "settrkf_diff",
    "UPACTOFF": "upactoff_diff",
    "NOATTOFF": "noattoff_diff",
    "CAGETEST": "cagetest_diff",
    "CAGETSTQ": "cagetstq_diff",
    "LAMPTEST": "lamptest_diff",
    "G+N,AUTO": "gnauto_diff",
    "TAGSUB": "tagsub_diff",
    "CAGESUB2": "cagesub2_diff",
    "ISSWOFF": "isswoff_diff",
    "ADSUM": "adsum_diff",
    "FLAGS": "flags_diff",
    "UPPOS": "uppos_diff",
    "UPNEG": "upneg_diff",
    "TSTORE": "tstore_diff",
    "VSTORE": "vstore_diff",
    "MPACVBUF": "mpacvbuf_diff",
    "GETINREL": "getinrel_diff",
    "SETAUG": "setaug_diff",
    "RRSPTODP": "rrsptodp_diff",
    "RIGHT5": "right5_diff",
    "LEFT5": "left5_diff",
    "2ROUND": "twround_diff",
    "OKTOENT": "oktoent_termate_proceed_ports_match_rom",
    "TERMATE": "oktoent_termate_proceed_ports_match_rom",
    "PROCEED": "oktoent_termate_proceed_ports_match_rom",
    "MARSLEEP": "marsleep_isitprio_rest_ports_match_rom",
    "ISITPRIO": "marsleep_isitprio_rest_ports_match_rom",
    "REST": "marsleep_isitprio_rest_ports_match_rom",
    "PERFCHEK": "perfchek_goanidle_ports_match_rom",
    "GOANIDLE": "perfchek_goanidle_ports_match_rom",
    "NVDSP1": "nvdsp_family_ports_match_rom",
    "NV50DSP": "nvdsp_family_ports_match_rom",
    "V50PASTE": "nvdsp_family_ports_match_rom",
    "UNSETR1": "unsetr1_immedret_ports_match_rom",
    "IMMEDRET": "unsetr1_immedret_ports_match_rom",
    "1STOR2ND": "stor2nd_port_matches_rom",
    # SERVICER batch: one #[test] per root, `t_<fn>` naming.
    "READACCS": "t_readaccs",
    "PIPASR": "t_pipasr_plain",
    "BIBIBIAS": "t_bibibias",
    "REPIP1": "t_repip1",
    "REPIP3": "t_repip3",
    "REPIP4": "t_repip4_plain",
    "DODELVZ": "t_dodelvz",
    "GNUTFAZ5": "t_gnutfaz5",
    "GNUFAZE5": "t_gnufaze5",
    "TMPTOSPT": "t_tmptospt",
    "GNURVST": "t_gnurvst",
    "QUIKFAZ5": "t_quikfaz5",
    "R29NODES": "t_r29nodes",
    # executive batch: `t_<fn>` naming except the shared TASKOVER/RESUME test.
    "TASKOVER": "taskover_resume_ports_match_rom",
    "RESUME": "taskover_resume_ports_match_rom",
    # executive second wave: shared #[test]s.
    "ENDOFJOB": "endofjob_endfind_ports_match_rom",
    "ENDFIND": "endofjob_endfind_ports_match_rom",
    "LONGPOOH": "longpooh_waitpooh_ports_match_rom",
    "WAITPOOH": "longpooh_waitpooh_ports_match_rom",
    # INTERPRETER batch: `<root>_diff` naming.
    "NETZERO": "netzero_diff",
    "IERASTST": "ierastst_diff",
    "GEADDR": "geaddr_diff",
    "DLOAD": "dload_diff",
    "ADDRESS": "address_diff",
    "DIRADRES": "diradres_diff",
    "PUSHUP": "pushup_diff",
    "DOSTORE": "dostore_diff",
    "STORE": "store_leg_diff",
    # WAITLIST third wave: shared #[test]s (rest follow default naming).
    "WTLST4": "wtlst4_port_matches_rom",
    "WTLST5": "wtlst5_port_matches_rom",
    "WTABORT": "wtabort_filled_ports_match_rom",
    "FILLED": "wtabort_filled_ports_match_rom",
    "LASTTIME": "lasttime_muchtime_longrtrn_ports_match_rom",
    "MUCHTIME": "lasttime_muchtime_longrtrn_ports_match_rom",
    "LONGRTRN": "lasttime_muchtime_longrtrn_ports_match_rom",
    # EXTENDED_VERBS batch: shared #[test]s.
    "SETXTACT": "testxact_port_matches_rom",
    "CHKPOOH": "chkpooh_ckmodcad_match_rom",
    "CKMODCAD": "chkpooh_ckmodcad_match_rom",
    "OP/INERT": "op_inert_matches_rom",
    "RDRUSECK": "rdruseck_matches_rom",
    "CHECKRR": "checkrr_matches_rom",
    "ALM/END": "almend_gopin_match_rom",
    "GOPIN": "almend_gopin_match_rom",
    # sw-12 batch: verbs/servicer non-default test names.
    "FORCEONE": "forceone_matches_rom",
    "PIPSDONE": "t_pipsdone",
        "MAKEACCS": "t_makeaccs",
    # sw-13 sweep-2: `_diff` naming for all twelve.
    "SETOVF2": "setovf2_diff",
    "ARGZERO2": "argzero2_diff",
    "FIXROOT": "fixroot_diff",
    "TCQBNK00": "tcqbnk00_diff",
    "SVCT3": "svct3_diff",
    "RELINTQ": "relintq_diff",
    "SETNADD": "setnadd_diff",
    "FALTON": "falton_diff",
    "FALTOF": "faltof_diff",
    "RELDSPON": "reldspon_diff",
    "FLASHON": "flashon_diff",
    "FLASHOFF": "flashoff_diff",
    "GOQ": "goq_diff",
    "MONBUSY": "monbusy_diff",
    "ENDALL": "endall_diff",
    "CLR5": "clr5_diff",
    "REQDATX": "reqdatx_diff",
    "GOPERF4": "goperf4_diff",
    "MARKEND": "markend_diff",
    "ROUNDSUB": "roundsub_diff",
    "VROUND": "vround_diff",
    "GOREADAX": "goreadax_diff",
    "NORMLIZ2": "normliz2_diff",
    "LRON": "lron_diff",
}
# REPIP4 additionally has t_repip4_clampchain (skip-threaded TS chain).

# Differential-test file hosting each label's `<fn>_port_matches_rom`.
DIFF_FILE_BY_MODULE = {
    "KEYRUPT,_UPRUPT.agc": "keyrupt_differential.rs",
    "DISPLAY_INTERFACE_ROUTINES.agc": "keyrupt_differential.rs",  # first wave
    "SINGLE_PRECISION_SUBROUTINES.agc": "singles_differential.rs",
    "SERVICER.agc": "servicer_differential.rs",
    "WAITLIST.agc": "executive_differential.rs",
    "EXECUTIVE.agc": "executive_differential.rs",
    "INTERPRETER.agc": "interpreter_differential.rs",
    "EXTENDED_VERBS.agc": "verbs_differential.rs",
}
SWEEP13_LABELS = {
    "SETOVF2", "ARGZERO2", "FIXROOT", "TCQBNK00", "SVCT3", "RELINTQ",
    "SETNADD", "FALTON", "FALTOF", "RELDSPON", "FLASHON", "FLASHOFF",
}
SWEEP14_LABELS = {
    "GOQ", "MONBUSY", "ENDALL", "CLR5", "REQDATX", "GOPERF4", "MARKEND",
    "ROUNDSUB", "VROUND", "GOREADAX", "NORMLIZ2", "LRON",
}
SWEEP15_LABELS = {
    "UPPOS", "UPNEG", "TSTORE", "VSTORE", "MPACVBUF", "GETINREL", "SETAUG",
    "RRSPTODP", "RIGHT5", "LEFT5", "2ROUND",
}
SWEEP17_LABELS = {"DCOMP", "ENDDPUSH", "DPAGREE", "TPAGREE"}
SWEEP18_LABELS = {"TPUSH", "ENDTPUSH", "SIZETST", "BLANKCHK", "SUBTR"}
SWEEP19_LABELS = {
    "ZEROOT", "CONTABRT", "TSL&TCQ", "SUPERSW", "CA+ECE", "RMODINV",
    "ALTSYST", "CLRADMOD", "GOODMANU", "MIDORLST", "GOESTIMS", "AVEGOUT",
}
SWEEP20_LABELS = {
    "2RNDEND", "ENGOFTSK", "P20LEMD2", "P25LEM2", "R61C+L2", "STARTPIP",
    "SURFJOB", "TSTLTS2", "UPDTCALL", "FLIP", "TICKTEST", "ROLLOVER",
}
SWEEP26_LABELS = {
    "GTSGO+ON", "LRPOSCAN", "POSFNCT1", "SCALSTRT", "SETMARK", "SETNORM",
    "TPMODE", "TRANS4", "TSENSE", "V70UPDAT", "V71UPDAT", "V72UPDAT",
}
SWEEP27_LABELS = {
    "GOMARK3", "GOMARK4", "GOMARKF", "GOMARK3R", "GOMARKFR", "GOMARKR",
    "GOPERF2", "GOPERFS", "REFLASH", "REFLASHR", "REGODSP", "REGODSPR",
}
SWEEP28_LABELS = {
    "CLOCPLAY", "EXDSPRET", "GODSPRET", "PRIODSPR", "GOPERF2R", "GOPERFRS",
    "GODSPR2", "RRTONLY", "NORDSTAL", "RATEDAMP", "NORLITE", "POOFIZZ",
}
SWEEP29_LABELS = {
    "ENDLRH", "ENDPASTE", "UPDTMEND", "THDUMP", "ULLAGOFF", "P72", "P73",
    "MIXAD", "TCWAIT", "SELFCHK", "GEOIMUTT", "GOALMCYC",
}
SWEEP30_LABELS = {
    "BADEND", "DEFUNCT", "FCOMPSET", "IGNITE1", "POS2CHK", "ZERODATA",
    "+QMIN", "-QMIN", "DOWNGTS", "CHECKIN", "NODVMON1", "USEGTS",
}
SWEEP31_LABELS = {
    "CL1/NET+", "DKALT", "DP1OUTSF", "END2DEC", "ENDCHKG", "GOPROG2",
    "LOADLV1", "LRALT", "NVSUBB", "P70", "P71", "P74",
}
SWEEP32_LABELS = {
    "COMZERO", "COMNEG", "LATVNEG", "NEGVMAXY", "SETNEGU", "ZEROHIGH",
    "NEGFNCT1", "+EL",
}
SWEEP33_LABELS = {
    "POSVMAXY", "LASTNEGY", "LASTPOSY", "TGOFFNOW", "NEGFIRE", "CTRCHECK",
    "NEGCHECK",
}
SWEEP34_LABELS = {
    "CHKMINTJ", "MAXJETS", "RADLITES", "VLIGHT", "USEVF", "VERIFYMK",
    "ENDSUMS", "TJZERO",
}
SWEEP36_LABELS = {
    "+AZ", "-AZ", "-EL", "SETMAXDB", "TSNEXTS", "SKIPPAXS", "DATAOUT",
    "XMKRUPT",
}
SWEEP42_LABELS = {
    "360-CDU", "ROTORQUE", "SMALLTJU", "CALCPERR", "NBD2", "DRFTSUB2",
}
SWEEP49_LABELS = {
    "ENTPAS0", "11DSPIN", "NVSBCOM", "PIPUSE", "R24LEM1", "RRTRKF",
    "JOBSLEEP", "PROGLARM",
}
SWEEP57_LABELS = {
    "LVMINLM", "NOTALLOW", "TIMQGMBL", "REVERSAL", "NEGEDOT", "GLINVERT",
    "NXTBNK",
}
SWEEP59_LABELS = {
    "GCOMP1",
    "INDERASE",
    "DISPRSET",
    "R77CHECK",
    "R29LOKON",
    "R10,R11",
    "P70NOW?",
}
SWEEP61_LABELS = {
    "/NORM2",
    "BUFNORM",
    "CHECKMM",
    "EJ2",
    "GTSFOUT",
    "GOSLEEPS",
    "LRVEL",
    "ITSLGCL1",
}
# sw-62 real-logic batch 31 (sweep62): one #[test] per root.
SWEEP62_LABELS = {
    "ENDJASK",
    "R61TEST",
    "R22LEM3",
    "ISSERVON",
    "NOLITE",
    "RESTART?",
    "TRACE1S",
    "DELLOOP",
}
# sw-63 real-logic batch 32 (sweep63): one #[test] per root.
SWEEP63_LABELS = {
    "HFAIL",
    "VFAIL",
    "ENDRADAR",
    "R29RRR?",
    "RRDESDUN",
    "B2F8",
    "NOUVEAU",
    "STORE1S",
    "WAKEPLAY",
}
# sw-64 real-logic batch 33 (sweep64): one #[test] per root.
SWEEP64_LABELS = {
    "P20LEMB3",
    "P52V",
    "ATTACHED",
    "HBAD",
    "JOBWAKE4",
    "DSPSCAN",
    "P71NOW?",
    "V/SC1",
}
SWEEP67_LABELS = {"DRFDB", "PACKOPTN", "SPARCSIN", "NEEDLE11", "SETCOARS"}
SWEEP68_LABELS = {"LATFWDV", "DOIT", "JUSTOUT", "STIKLOAD"}
SWEEP69_LABELS = {"OLDDATA", "FUNCT3", "DEBIT", "TDISPSET"}
SWEEP70_LABELS = {"SNAPLOOP", "R04Z", "FAILOOP", "ENGINOF3"}
# sw-71 batch 40 (sweep71): size 15-30 tier, per-root tests in one file.
# Cull carry-forward checked: none of these appear in prior cull blocks.
SWEEP71_LABELS = {"CHEKSTIK", "FIREQR", "ENDTNON", "RENDNOO", "V37"}
# sw-72 batch 41 (sweep72): size 15-30 tier, per-root tests in one file.
# Cull carry-forward checked: none of these appear in prior cull blocks.
SWEEP72_LABELS = {"RENDVOO", "DAPDAT2", "ALTDSPLY", "DETENTCK", "SENSEGET"}
# sw-73 batch 42 (sweep73): size 15-30 tier, per-root tests in one file.
# Cull carry-forward checked: none of these appear in prior cull blocks.
SWEEP73_LABELS = {"WHERETO", "NEGLMLV", "SURFAGAN", "GOMANUR", "WDAGAIN"}
# sw-74 batch 43 (sweep74): size 15-30 tier (MONREPOS size-7 fallback),
# T4RUPT bank 0o6 cluster. Cull carry-forward checked: none listed.
SWEEP74_LABELS = {"RRAUTCHK", "RRCDUCHK", "RRGIMON", "MONREPOS"}
# sw-75 batch 44 (sweep75): size 15-30 tier, per-root tests in one file.
# Cull carry-forward checked: none of these appear in prior cull blocks.
SWEEP75_LABELS = {"C13STAL1", "WAKETEST", "DOSHIFT", "RADAREAD"}
# sw-76 batch 45 (sweep76): size 15-30 tier, per-root tests in one file.
# Cull carry-forward checked: none of these appear in prior cull blocks.
SWEEP76_LABELS = {"SERVIDLE", "ABTKLEAN", "PHSCHNG2", "MARKCHEX"}
# sw-77 batch 46 (sweep77): size 15-35 tier, per-root tests in one file.
# Cull carry-forward checked: none of these appear in prior cull blocks.
SWEEP77_LABELS = {"STARTSB1", "DGCHECK", "CHKLASTY", "GLOCKCHK"}
# sw-78 batch 47 (sweep78): size 15-16 named pool, per-root tests in one file.
# Cull carry-forward checked: none of these appear in prior cull blocks.
SWEEP78_LABELS = {"GETROOT", "GMERGE", "8192AUG", "AX*SR*T", "UPRPT1",
                  "DUMMYJOB"}
# sw-79 batch 48 (sweep79): named pool, per-root tests in one file.
# Cull carry-forward checked: none of these appear in prior cull blocks.
SWEEP79_LABELS = {"NEGUSUM", "ADDITIN", "RSTOFGTS", "LONGGYRO", "AUG3"}
# sw-80 batch 49 (sw80): named pool; GTSQRT/IMUZERO port as bounded live
# prefixes (batch 47/48 precedent), ROOTHALF culled (OCTAL data constant),
# COARS2 deferred (inlines ported COMPOS/COMNEG/NEXTCDU sub-roots, 3 exits).
SWEEP80_LABELS = {"LASTSEG", "IMUZERO", "FUNCT2", "ROOTCYCL", "GTSQRT",
                  "LOUPE"}
SWEEP81_LABELS = {"MODEEXIT", "IMUCOARS", "IMUZEROA", "IMUZERO2",
                  "IMUZERO3", "COARS2"}
SWEEP82_LABELS = {"SENDPULS", "COARS+1", "CORSCHK2",
                  "HUGEQUOT", "HAVEQUOT", "ACDT+C12"}
SWEEP83_LABELS = {"GWAKE", "STRTGYR2", "MODEGOOD", "MODABORT",
                  "DONEYET", "ZEROLOUP", "POSALPH"}
SWEEP84_LABELS = {"GYROBUSY", "REGSLEEP", "GYROAGRE", "MAGSUB",
                  "NEXTCORE", "CORFOUND", "T4JUMP"}
SWEEP85_LABELS = {"MODE2CHK", "RRLIMOK", "CHANGEVB", "GOCLOSE",
                  "R24LEM4"}
# sw-86 batch 55: IMU_MODE b0o7 pool + SERVICER b0o37 CHKTEMX.
SWEEP86_LABELS = {"ENDMODE", "GOODEND", "MAJ-", "CHKTEMX",
                  "NEXTCDU", "MIN-"}
SWEEP87_LABELS = {"GOODENDTAIL", "GSELECT"}
# sw-88 batch 57: cold-family GOCH56 + IMU_PERF_TESTS_2/4 roots.
SWEEP88_LABELS = {"GOCH56", "PIPACHK", "PIPJOBB", "CHECKG", "ALLOOP"}
# sw-89 batch 58: IMU_PERF_TESTS_2 FINETIME + THROTTLE FWCOMP / DOPIF shim.
SWEEP89_LABELS = {"FINETIME", "FWCOMP", "DOPIF", "FASTCHNG"}
SWEEP66_LABELS = {
    "ITSEVEN",
    "ITSWTLST",
    "OPONLY",
    "NORRGMON",
    "LUNSFCHK",
    "JAMPROC",
    "JAMTERM",
}
SWEEP65_LABELS = {
    "GTSFIN",
    "SETISSW",
    "1/NETMIN",
    "COMPTGO",
    "/BUF+",
    "MKVACFND",
    "DYNMDISP",
    "R59RET",
}

SWEEP60_LABELS = {
    "PRIOCH2",
    "END29DOD",
    "CONTDES2",
    "SOMEERRR",
    "NVSUBCOM",
    "DVOVSUB",
}

SWEEP58_LABELS = {
    "TJCALC", "SCALLOOP", "RUFSETUP", "GETCOMP", "GOODNEG", "ZEROPLUS",
    "CHKLIST", "SETCTR",
}
SWEEP56_LABELS = {
    "GET22/32", "V59GP63", "DESRETRN", "MR.KLEAN", "LONGCLCL", "MAJ+",
    "GTSQAXIS", "DNDUMP2",
}
SWEEP55_LABELS = {
    "RNDREFDR", "ABORTON", "REQEX1", "THROTUP", "ITURNON2", "ENDIMU",
    "CNTRLOOP",
}
SWEEP54_LABELS = {
    "PLUSFIRE", "SETGLOCK", "TNONTEST", "CHKPRIO", "VBRELDSP", "JOBWAKE3",
    "BEGDES", "VERTDRFT",
}
SWEEP53_LABELS = {
    "REJECT", "R21LEM5", "LEGAL?", "CAGETSTJ", "DNPHASE1", "DNDUMP",
    "UPDATCHK", "GOGOMARK",
}
SWEEP52_LABELS = {
    "HITEST", "MUNG?", "10,11", "PON2", "PON4", "GYROEXIT", "STRTGYRO",
}
SWEEP51_LABELS = {
    "ISWRETRN", "LRHEIGHT", "R61C+L02", "RESET22", "TESTVB", "CAGESUB",
    "VACDSP", "FLASHV?", "NORBACK",
}
SWEEP50_LABELS = {
    "B5OFF", "STATQUO", "NODVMON2", "ENGINOF1", "TRKFLON", "HIPRIO",
    "ASKIFNRM", "SWRETURN",
}
SWEEP48_LABELS = {
    "R77IN", "R12", "DVMON", "SURFSTOR", "HLIGHT", "PROCKEY1", "VALMIS",
    "JOBWAKE2",
}
SWEEP47_LABELS = {
    "R59E", "REMARK", "DODAT", "TURNOFFQ", "WHATOUT", "UPDATVB", "0EBANK",
}
SWEEP46_LABELS = {
    "GOODEPS1", "GOODEPS2", "SOMEAOS", "1/ACCSET", "COMMFX", "FXFX",
    "NOEBANK", "IMUBACK",
}
SWEEP45_LABELS = {
    "SKIPSIM", "VOPENED", "DSPOUTSB", "1/ACCONT", "OK2DELAY", "TORQUE",
    "DISPRATE",
}
SWEEP44_LABELS = {
    "TRYGTS", "GCOMPZER", "LOWFCOLD", "CON1", "ONEORTWO", "NEEDLER",
    "NEEDLER2", "NEEDLES3",
}
SWEEP43_LABELS = {
    "TIMECHK", "SLEEPIE", "REPOSRPT", "NOMORE", "LRSCK", "R297", "-XTRANS",
    "NOTMUCH",
}
SWEEP41_LABELS = {
    "COARSERR", "LATVPOS", "DBONE", "CHANG2", "1/PIPA", "CDUTRIGS", "AUG2",
}
SWEEP40_LABELS = {
    "ENDROLL", "MANUSTOP", "SKIPDB2", "GUESS1", "ABORT2", "BOTHABRT",
    "WHIMPER", "COMFLAG",
}
SWEEP39_LABELS = {
    "ZONE2,3", "Z123COMP", "FORMULA2", "JTLST", "QRTIME", "SELCTSUB",
    "AFTERTJ", "RHCMOVED", "ALTERYZ",
}
SWEEP38_LABELS = {
    "MINQR", "MINRTN", "TOPSEUDO", "MIMRET", "FEEDBACK", "POSDRIVE",
    "NEGATE", "GOODARG",
}
SWEEP37_LABELS = {
    "SETSENSE", "SCALEE", "ZONE4,4", "FORMULA1", "TURNOFFR", "TSNEXTP",
    "RUTH", "ZATTEROR",
}
SWEEP35_LABELS = {
    "RUFLAW1", "SMALRATE", "RUFLAW2", "LITIT", "ONLITES", "GETMKS",
    "ENDMARKS", "SURFEND",
}
SWEEP25_LABELS = {
    "KEEPPRIO", "MARKCOP", "SETPRIO", "MARKFORM", "PRIOPLAY", "NEGDRIVE",
    "POS1CHK", "GUIDSUB", "JOBSLP2", "NOSHIFT", "NORMUNX1", "SETMINDB",
}
SWEEP22_LABELS = {
    "360-CDUE", "ACCHERE", "ADR77770", "DISPNOT", "ENTERDAT", "IMUGOOD",
    "SNAPEND", "STARTSW", "TCTSKOVR", "IMUBAD", "GOMARS", "P70A",
}
SWEEP21_LABELS = {
    "ABRTJADR", "ASCTERM3", "PRIO12", "TCFINDVC", "+RMIN", "-XMIN",
    "COMFAIL3", "GODSP2", "DECQTIMR", "DECRTIMR", "NEGSHAFT", "BRSPOT1",
}
SWEEP16_LABELS = {
    "SETTRKF", "UPACTOFF", "NOATTOFF", "CAGETEST", "CAGETSTQ", "LAMPTEST",
    "G+N,AUTO", "TAGSUB", "CAGESUB2", "ISSWOFF", "ADSUM", "FLAGS",
}
DEFAULT_DIFF_FILE = "small_roots_differential.rs"

# Comanche 055 cross-check of the PAL section (whitespace/comment-stripped):
# verbatim-identical sections, vs sections differing only in symbolic alias
# names (same pool cells), vs genuinely different code (COPYPACS: Comanche
# uses `CA EBANKSAV` where Luminary uses `CAF`).
SHARED_VERBATIM = {
    # sw-60 batch 29: full-section Comanche055 diff (sweep60_c055.py) —
    # PRIOCH2 (EXECUTIVE) and NVSUBCOM (PINBALL) strip-identical; SOMEERRR
    # DIFFERS (CM section head differs, CM omits CA/TS prologue); END29DOD,
    # CONTDES2, DVOVSUB Comanche-absent.
    "PRIOCH2", "NVSUBCOM",
    # sw-59 batch 28: full-section Comanche055 diff (sweep59_c055.py) —
    # GCOMP1 (IMU_COMPENSATION) and INDERASE (INTERPRETER) strip-identical;
    # DISPRSET, R77CHECK, R29LOKON, R10,R11, P70NOW? Comanche-absent.
    # Culled this sweep: NVSBWAIT (PINBALL, LXCH 7 — ragc get_kaddr_ram
    # passes the full 12-bit data field so k lands on cell 0o7 = the DP
    # register, an internal-register touch like the sw-57 cell-0o21 GTS
    # cull: read/write side effects on bank state make the root not
    # self-contained), ALL3DEC (dead tail: unconditional TC mid-body,
    # sw-56 rule family), DFRNT / DVCNTSET / V82GOFLP / R29LOKON-adjacent
    # DVCNTSET: DVCNTSET (RAND CHAN12 + BZF re-decode leg onto a data
    # word, #19-adjacent), DFRNT (live NOVAC landing leg), V82GOFLP
    # (INTPRET land, hard per sw-58 rule).
    "GCOMP1", "INDERASE",
    # sw-57 batch 26: full-section Comanche055 diff (sweep57_c055.py) —
    # GLINVERT (T4RUPT) and NXTBNK (SELF-CHECK) strip-identical; LVMINLM,
    # TIMQGMBL, NOTALLOW, REVERSAL, NEGEDOT (and TIMEGMBL/SPSRCS/GTS,
    # not ported) are Comanche-absent. Culled this sweep: GTS (CA SR reads
    # the ragc special halving counter at cell 0o21 — seed values mutate
    # under reads, root not self-contained), TIMEGMBL (TCF +2 pseudo-op
    # re-decode, sw-56 rule family), SPSRCS (INDEX CCS re-decode folds
    # CCS operand, sw-56 LODMIXNN family), LVMINLM/NOTALLOW INDEX folds
    # kept ONLY because both fold targets are RAM/ROM-read cells here.
    "GLINVERT", "NXTBNK",
    # sw-58 batch 27: full-section Comanche055 diff (sweep58_c055.py) —
    # GETCOMP (PINBALL) and CHKLIST (DOWN-TELEMETRY) strip-identical;
    # TJCALC, RUFSETUP, SCALLOOP, GOODNEG, ZEROPLUS, SETCTR are
    # Comanche-absent.  Culled this sweep: COMPTST1 (INDEX CCS re-decode
    # folds CCS operand, sw-56 LODMIXNN family), GETCOMP mixbr=0/-0 arms
    # (#19 class, negative-a1 fold crosses opcode nibble).
    "GETCOMP", "CHKLIST",
    # sw-56 batch 25: full-section Comanche055 diff (sweep56_c055.py) —
    # bodies strip-identical; GET22/32, V59GP63, DESRETRN, GTSQAXIS are
    # Comanche-absent and stay unmarked.
    "MR.KLEAN", "LONGCLCL", "MAJ+", "DNDUMP2",
    "KEYRUPT1", "UPRUPT", "CLUPLOCK", "UPTEST", "BLANKET", "COPYTOGO",
    "PURRS4", "SKIPADD", "WITCHONE", "XCHTOEND", "XCHNYLOC",
    # singles batch: whole module byte-identical apart from the COUNT header
    "SPCOS", "SPSIN", "SPT", "POLLEY", "ARG90",
    # sw-41 batch 12 (sweep43 c055 diff): KALCMANU TIMECHK verbatim; the
    # other seven batch-12 roots are Comanche-absent (SLEEPIE DIFFERS).
    "TIMECHK",
    # sw-43 batch 13 (sweep44 c055 diff): PHASE_TABLE CON1/ONEORTWO
    # verbatim; DAPIDLER NEEDLER/NEEDLER2/NEEDLES3 DIFFER; TRYGTS/
    # GCOMPZER/LOWFCOLD Comanche-absent.
    "CON1", "ONEORTWO",
    # display second wave: all 22 sections verbatim (c055_diff_display.py)
    "ENDOUT", "OKTOENT", "TERMATE", "PROCEED", "TIMECHEK", "MARKRET",
    "MARKOVER", "NORMRET", "MARSLEEP", "ISITPRIO", "REST", "ISITN00",
    "PERFCHEK", "GOANIDLE", "1STOR2ND", "LINUSCHR", "LOADITIS", "NVDSP1",
    "NV50DSP", "V50PASTE", "UNSETR1", "IMMEDRET",
    # SERVICER batch: Luminary131/SERVICER.agc vs Comanche055/SERVICER207.agc
    # (a *different* program: LM vs CM servicing) — only these two sections
    # are byte-identical; READACCS/PIPASR/DODELVZ differ, the rest have no
    # Comanche counterpart.
    "REPIP1", "REPIP3",
    # sw-17 sweep-6 (INTERPRETER.agc both programs): all four sections
    # verbatim (DCOMP's only diff is the trailing COUNT* pseudo-op line).
    "DCOMP", "ENDDPUSH", "DPAGREE", "TPAGREE",
    # sw-18 sweep-7 (sw-18-symtab batch): TPUSH/ENDTPUSH
    # (INTERPRETER.agc), SIZETST (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc),
    # BLANKCHK (DISPLAY_INTERFACE_ROUTINES.agc) — all four byte-identical
    # modulo comments/whitespace across the two programs.
    "TPUSH", "ENDTPUSH", "SIZETST", "BLANKCHK", "SUBTR",
    # sw-19 sweep-8: SUPERSW (INTER-BANK_COMMUNICATION.agc) and CA+ECE
    # (IMU_MODE_SWITCHING_ROUTINES.agc) byte-identical vs Comanche055
    # (comment/whitespace-stripped).  ZEROOT/CONTABRT/TSL&TCQ/ALTSYST/
    # MIDORLST/GOESTIMS: no Comanche055 counterpart module (LM-only or
    # differently split); RMODINV/CLRADMOD/GOODMANU: no such label in the
    # C055 module; AVEGOUT: differs (C055 SERVICER207 tails TCF MAKESERV,
    # no CA FOUR/TC leg).
    "SUPERSW", "CA+ECE",
    # executive batch (WAITLIST.agc vs Comanche055/WAITLIST.agc): all seven
    # sections byte-identical (comment/whitespace-stripped, label-sandwiched;
    # WAITLIST itself is NOT in this batch — Comanche adds an `EXTEND /
    # BZMF WATLST0-` guard Luminary131 lacks).
    "KILLMON", "MONREQ", "TASKOVER", "RESUME", "DLY2", "FIXDELAY", "VARDELAY",
    # WAITLIST third wave: byte-identical sections (child c055 cross-check).
    "T3RUPT", "LASTTIME", "MUCHTIME", "LVWTLIST",
    # executive second wave: TWIDDLE/GETCADR (WAITLIST.agc) and
    # SETLOC/ENDOFJOB/ENDFIND/SUPDXCHZ (EXECUTIVE.agc vs Comanche055
    # EXECUTIVE.agc) byte-identical; SVCT3X differs (Comanche lacks the
    # Luminary131 `EXTEND / BZMF` guard leg); LONGPOOH/WAITPOOH have no
    # Comanche counterpart.
    "TWIDDLE", "GETCADR", "SETLOC", "ENDOFJOB", "ENDFIND", "SUPDXCHZ",
    # INTERPRETER batch: Luminary131/INTERPRETER.agc vs
    # Comanche055/INTERPRETER.agc — all nine ported sections byte-identical
    # (comment/whitespace-stripped).
    "NETZERO", "IERASTST", "GEADDR", "DLOAD", "ADDRESS",
    "DIRADRES", "PUSHUP", "DOSTORE", "STORE",
    # sw-70 batch 39: SNAPLOOP DOWN-TELEMETRY_PROGRAM full-section diff,
    # comment/whitespace-stripped, byte-identical (ENGINOF3 Comanche body
    # differs: CS ENGONBIT head variant, USEQRJTS/MASK tail).
    "SNAPLOOP",
}
SHARED_ALIAS_ONLY = {"KEYCOM", "UPOK", "TMFAIL2", "CLEARMRK"}

# sw-121 (batch 94): Comanche055-unique ports (first C055 port queue).
# Census: 2396 C055 code-label total -> 961 C055-unique after removing
# 1435 dedup hits (L131 label set / PORTED / SHARED / master cull comments,
# EXACT names) -> scripted triage (word-0 hazard + external-target +
# no-exit-path + RESUME-landing culls) -> 53 survivors (5.5% survival),
# 6 ported this batch.  CARRIED CULLS (exact names, this batch — hard
# culls per rule 5b, stay culled):
#   CORANGOV ANGOVCOR LOADSTDT P37PROC (INDEX A/MPAC re-decode, #19/#20
#   class);  E7SETTER E6SETTER (TS EBANK bank-state mutation);  REPLACER
#   REPLACEP REPLACEY ULAGEOFF FLUSHJET SENDOCMD SETBIT INITZOPT ZEROPCDU
#   ZOPFINI CKLFTBTS (EXT WRITE/RAND channel IO in the asserted path);
#   ENABT6 EXRSTRT TSTINIT EXDAPOFF TVCZAP RCSDAPON (TC RESUME/landings
#   into unported islands mid-body);  MRCLEAN ZEROJET ADOTLOOP GETAKS
#   LOADCOEF 2CASFLTR 3CASFLTR BACK T6PROG STICKCHK (multi-island / loop
#   with external T5LOC/TIME5 waitlist arms / >30w tier).
# NEXT POOL (needs fixed-bank RESUME landing pin first — resolve RESUME
# entry in C055 symtab, reuse KILLMON/TASKOVER landing pattern):
#   KRESUME2 SETDESMD RCSSWIT ENDJETS ENABL0-family.  T6PROG (DCA/DXCH
#   T5LOC + RESUME landing) is the template root there.
# sw-122 (batch 95): RESUME/TASKOVER-landing wave. Prereq resolved: fixed-
# bank landing pins C055 RESUME 0o5333 / TASKOVER 0o5324 (symtab + SELFCHECK
# vs rope). Landing marker: engine PC lives in cell 0o5; the terminal jump
# retires with cell 0o5 parked on the landing cell (fixed >= 0o4000, cannot
# false-match the window-root sweep), TC additionally parks Q := jump-cell+1
# (TCF/0o15xxx leave Q untouched). Class-1 exb!=0 words (0o15xxx) decode as
# unconditional jumps in ragc (stock-co-run-verified): KRESUME2/ENDJETS/
# STBYDUMP fall-through tails are DEAD in the rope. TS clamp bands
# (a&0xC000 in {0x8000,0x4000}) are unreachable from these bodies: CS/MASK/
# CA results always land in the 00/11 bands. Double-operand words carry the
# PAIR BASE: engine uses cells (base-1, base) -- DCA T5IDLER2 base 0o3745 =
# cells 0o3744/0o3745 (window ROM). NEW CULLS this batch (exact names):
#   CONTDRVE 33OPTMON (relative TC/TCF +N operands resolve PAST the body
#   into the next section -- exit external, the in-body TC/TCF RESUME words
#   are dead tails);  T6START (T6PROG island, carried cull family).
# DEFERRED (needs INDEX-quirk probe): REJECT3 (12w, SXTMARK.agc
# b0o7:0o2326, INDEX ITEMP1 indirect + ADS fold). CM/END `TS SR` lands on
# cell 0o21 = ragc interval-timer-intercepted cell: SR store not harness-
# observable, ported around it (excluded from the compared set).
# sw-123 (batch 96): strict-tier closeout. Named pool verdicts: ENABL1
# (b0o16:0o3163) and ENABL2 (b0o16:0o3174) PORTED -- no waitlist TC arm in
# either body (the WAITLIST call is implicit via T5LOC/TIME5 cells written
# by plain TS -- not intercepted), WOR CHAN12 is harness-observable via
# read_io (engine n = OC(A)15 | io15, ch12 := n15, A := sext n), LXCH swaps
# the cell with REG L (NOT A, instr/ldst.rs:129), and ENABL2's terminal
# `TCF NOQRSM` parks PC on fixed-bank NOQRSM 0o5335 -- the landing-pred
# generalizes to ANY fixed >= 0o4000 target cell. REJECT3 PORTED restricted
# arm: only the CCS-A positive arm (ragc cf.rs: 1..=0o77777 -> A-1, no
# skip) retires inside the body; the a==0 arm skips `TC RESUME` onto CAF
# PRIO32/TC NOVAC (re-decode exit, #19/#20 class) and the negative arm
# (0o100000..=0o177776: PC+2 -> same NOVAC word) -- both documented-cull
# arms, seeds hold MASK PRIO34 nonzero (MARKSTAT raw needs bits 13-11;
# cpu.write masks bit15, cells are 15-bit). MASK resolves its operand via
# get_kaddr (12-bit pool cell 0o7671 = bits 13/12/11), NOT kaddr_ram.
# TRIAGE-V3 full census (scripts/sw123_triage3.py, full rel-operand
# resolution + <=30w band + IO bucket): 5320 symtab code labels -> 2440
# C055-unique -> 1645 non-data-heading -> 3 survivors (all 1-2w
# TASKOVER-landing; names via the script, see #21) = 0.1-0.2% survival. The 4-14w
# self-contained tier and the 15-30w bounded-loop tier are DEAD: no new
# pool emerged; waitlist-adjacent family NOT condemned (ENABL pair ported).
# C055 strict-tier fate: mined out. NEXT: pivot programs -- Luminary116
# symtab rebuild + triage-v3 port (rope already 0-diff, harness transfer
# = one batch per skill 7).
# sw-124 batch 97: Luminary116 port queue opened. Census (triage-v3,
# scripts/sw124_triage_l116.py landing-aware extension): 5138 symtab code
# labels -> 398 L116-unique (exact-name dedup vs L131+L099 source labels
# and PORTED/C055_PORTED/SHARED/cull blocks) -> 192 non-data-heading ->
# 11 landing-exit survivors (fixed >=0o4000 terminal-TC predicate) -> 4
# self-contained ports below; 7 culled as NOVAC/INTPRET/BANKCALL/
# interpreter-machinery exits (hard culls, exact names): 1/ACCFIX (TC
# NOVAC), 526ALARM (TC BANKCALL), 79DISP (TC BANKCALL), DOVLOAD* (TCF
# DODLOAD*), EARTHR* (TC INTPRET), STORE,1 (TCF PRESTORE), 1/ACCS (TC
# MAKECADR). FLASHH? shipped restricted: zero-MASK arm leaves to FLASHV?.
# L116 RESUME=0o5270, TASKOVER=0o5261 (not C055 cells). NEXT: L116 strict
# tier thin (0/398 strict RESUME/TASKOVER, 11/398 landing-aware) — see #21.
L116_PORTED = {
    "TR*GL**P": ("POWERED_FLIGHT_SUBROUTINES.agc", "b0o23:0o3562", "trglp"),
    "FLASHH?":  ("P70-P71.agc", "b0o21:0o2022", "flashh"),
    "1STAR":    ("P51-P53.agc", "b0o15:0o3032", "one_star"),
    "2.7SPT":   ("FRESH_START_AND_RESTART.agc", "b0o4:0o2130", "spt27"),
}

# sw-125 batch 98: Luminary099 port queue opened (last unpinned-symtab rope).
# Symtab rebuild sha-gated: yaYUL --unpound-page MAIN.agc on the pinned
# Luminary099 PAL emitted MAIN.agc.bin sha 1f5326e0... == LUMINARY099.ROM
# byte-identical first try. L099 RESUME=0o5270 / TASKOVER=0o5261.
# Census (scripts/sw125_triage_l099.py, triage-v3 + landing-aware + TC Q):
# 5140 symtab code labels -> 162 L099-unique (exact-name dedup vs
# Luminary131+Luminary116+Comanche055 heading set AND PORTED/C055_PORTED/
# L116_PORTED/SHARED/cull blocks; 204 if dedup only vs the two LM ropes,
# letting C055-shared names through) -> 90 non-data-heading (202 widened) ->
# strict RESUME/TASKOVER survivors 0 -> landing-aware survivors 3 (6 widened)
# -> 3 ports below. Survival 3/162 = 1.9% of unique, 3/90 = 3.3% of
# selfcheck-OK. Hard culls (exact names): XORCHK (TC BANKCALL), P39/P79A
# (TC BANKCALL), ALTCHK (TC BRANCH resolves to era 0o2723, NOT fixed >=0o4000
# - FIXED4K symtab-flag misprediction corrected by rom_locate), 1/ACCFIX +
# 526ALARM + 79DISP + DOVLOAD* + EARTHR* + STORE,1 + 1/ACCS (batch-97 culls,
# same names exist in L131/L116 sources), EXSPOT1 (BZMF relative target
# outside body); unknown-mnem culls: RAND x3 (DGOOD? STABL? WOTEST - IO
# channel reads, deferred to an IO-observable tier), NOVAC/INTPRET macros
# (INCR DIM DOUBLE RXOR ABTCOF LODP1/4 ITERCTR SCAXIS ABTRDOT RTRN).
# Engine facts batch 98: word 0o22377 at FAILREG+2 is the DXCH family
# (0o22xxx pair): visible L-side swap, A-side + (base-1) cell hit the
# zero-init era view (kaddr >= 0o6000-region... empirical: 0o376 unchanged,
# A := 0). ragc CCS skips ONLY on zero/-0/negative (cf.rs) - the plus arm
# does NOT skip. ragc TC Q (word 0o72) retires Z := 0o72 (no Q-indirect),
# Q := word-cell+1. MULTEXIT INDEX A + TC L folds PC := OC(SE(itemp1)+1).
# L099 strict tier now thin (3 of 162); L099 uniqueness is low (162/5140)
# because L131/L116/C055 share most code. NEXT: L099 IO bucket (RAND) or
# close per-program phase - see #21 batch-98 comment.
L099_PORTED = {
    "FAIL3":    ("ALARM_AND_ABORT.agc", "b0o2 fixed 0o5613", "fail3"),
    "MULTFAIL": ("ALARM_AND_ABORT.agc", "b0o2 fixed 0o5630", "multfail"),
    "R12LITES": ("P20-P25.agc", "b0o25:0o3607", "r12lites"),
}

C055_PORTED = {
    "TSK":      ("MYSUBS.agc", "b0o21:0o2072", "tsk"),
    "KRESUME2": ("RCS-CSM_DIGITAL_AUTOPILOT.agc", "b0o21:0o3155", "kresume2"),
    "SETDESMD": ("T4RUPT_PROGRAM.agc", "b0o6:0o3154", "setdesmd"),
    "RCSSWIT":  ("RCS-CSM_DIGITAL_AUTOPILOT.agc", "b0o21:0o2617", "rcsswit"),
    "ENDJETS":  ("JET_SELECTION_LOGIC.agc", "b0o17:0o3567", "endjets"),
    "REINIT":   ("RCS-CSM_DIGITAL_AUTOPILOT.agc", "b0o21:0o2534", "reinit"),
    "CM/END":   ("CM_ENTRY_DIGITAL_AUTOPILOT.agc", "b0o15:0o3736", "cmend"),
    "STBYDUMP": ("CM_ENTRY_DIGITAL_AUTOPILOT.agc", "b0o15:0o2654", "stbydump"),
    "REJECT3":  ("SXTMARK.agc", "b0o7:0o2326", "reject3"),
    "ENABL1":   ("TVCRESTARTS.agc", "b0o16:0o3163", "enabl1"),
    "ENABL2":   ("TVCRESTARTS.agc", "b0o16:0o3174", "enabl2"),
    "DZNOCOM":  ("CM_ENTRY_DIGITAL_AUTOPILOT.agc", "b0o15:0o3034", "dznomcom"),
    "LOADYZ":   ("KALCMANU_STEERING.agc", "b0o22:0o3144", "loadyz"),
    "ZEROEROR": ("KALCMANU_STEERING.agc", "b0o20:0o2155", "zeroeror"),
    "STOPYZ":   ("KALCMANU_STEERING.agc", "b0o2 fixed 0o4537", "stopyz"),
    "RESCALES": ("P11.agc", "b0o34:0o2623", "rescales"),
}
# sw-83 batch 52: IMU_MODE_SWITCHING full-section diff vs Comanche055.
SHARED_VERBATIM.update({"GWAKE", "STRTGYR2", "MODEGOOD"})

# sw-65 batch 34: full-section Comanche055 diff strip-identical.
SHARED_VERBATIM.update({"GTSFIN", "SETISSW", "/BUF+"})

# sw-77 batch 46: GLOCKCHK verbatim vs Comanche055 T4RUPT_PROGRAM.agc
# (comment/whitespace-stripped 14-word section identical).
SHARED_VERBATIM.update({"GLOCKCHK"})
# sw-79 batch 48: LONGGYRO..8192AUG section identical L131 vs Comanche055.
SHARED_VERBATIM.update({"LONGGYRO", "AUG3"})
SHARED_VERBATIM.update({"LASTSEG", "IMUZERO"})
SHARED_VERBATIM.update({"MAJ-", "CHKTEMX", "NEXTCDU", "MIN-"})  # sw-86 batch 55
SHARED_VERBATIM.update({"CHECKG"})  # sw-88 batch 57 (IMU_PERF_TESTS_2 == Comanche055 verbatim)
SHARED_VERBATIM.update({"SUPDACAL"})  # sw-95 batch 64 (INTER-BANK_COMMUNICATION word-verbatim)
# sw-61 batch 30: full-section Comanche055 diff strip-identical (LRVEL absent).
SHARED_VERBATIM.update({
    "/NORM2", "BUFNORM", "CHECKMM", "EJ2", "GTSFOUT", "GOSLEEPS", "ITSLGCL1",
})
# EXTENDED_VERBS batch: CKMODCAD verbatim; OP/INERT restructured vs Comanche
# (INCR Q / AD OPIMDIFF shape); TESTXACT CAF OCT25 vs OCT24; RDRUSECK and
# CHECKRR are Luminary-only (no Comanche section).
SHARED_VERBATIM.update({"CKMODCAD", "GOPIN"})
# sw-12 batch: WAITLIST DELAYEX/NOQRSM/NOQBRSM vs Comanche055/WAITLIST.agc
# and EXECUTIVE SPVAC/SPVACIN/CHANG1 vs Comanche055/EXECUTIVE.agc — six
# sections byte-identical (comment/whitespace-stripped). FORCEONE and
# MAKEACCS have no Comanche counterpart; PIPSDONE differs (SERVICER207 is
# the LM program: its PIPSDONE is `CAF FIVE / TS L / COM / DXCH -PHASE5`).
SHARED_VERBATIM.update({
    "DELAYEX", "NOQRSM", "NOQBRSM", "SPVAC", "SPVACIN", "CHANG1",
})
# sw-13 sweep-2 batch: INTERPRETER SETOVF2/ARGZERO2/FIXROOT/TCQBNK00,
# WAITLIST SVCT3 (its 4-word label section; Comanche merely drops the
# CKIMUSE label that follows), DISPLAY RELINTQ, PINBALL SETNADD/FALTON/
# FALTOF/RELDSPON/FLASHON/FLASHOFF — all twelve sections byte-identical to
# Comanche055 (comment/whitespace-stripped).
SHARED_VERBATIM.update({
    "SETOVF2", "ARGZERO2", "FIXROOT", "TCQBNK00", "SVCT3", "RELINTQ",
    "SETNADD", "FALTON", "FALTOF", "RELDSPON", "FLASHON", "FLASHOFF",
})
# sw-15 sweep-4 batch: all INTERPRETER leaves (UPPOS/UPNEG/TSTORE/VSTORE/
# MPACVBUF) and PINBALL GETINREL/SETAUG/RIGHT5/LEFT5/2ROUND are
# byte-identical to Comanche055 (comment/whitespace-stripped); RRSPTODP is
# Luminary-only (no Comanche section).
SHARED_VERBATIM.update({
    "UPPOS", "UPNEG", "TSTORE", "VSTORE", "MPACVBUF", "GETINREL", "SETAUG",
    "RIGHT5", "LEFT5", "2ROUND",
})
# sw-16 sweep-5 batch: eight sections byte-identical to Comanche055
# (comment/whitespace-stripped). SETTRKF, G+N,AUTO and FLAGS are
# Luminary-only; LAMPTEST genuinely differs (Comanche: TCF ZOPFIN3 tail).
SHARED_VERBATIM.update({
    "NOATTOFF", "CAGETEST", "CAGETSTQ", "UPACTOFF", "ISSWOFF", "CAGESUB2",
    "TAGSUB", "ADSUM",
})
# sw-20 sweep-9 batch: 2RNDEND/TSTLTS2 verbatim vs Comanche
# PINBALL_GAME__BUTTONS_AND_LIGHTS.agc, TICKTEST verbatim vs Comanche
# R30.agc, STARTPIP verbatim vs Comanche IMU_CALIBRATION_AND_ALIGNMENT.agc
# (full label-to-next-label sections, comment/whitespace-stripped).
# UPDTCALL genuinely differs (Comanche: EBANK= BCDU, Luminary: EBANK= TTEMP);
# ENGOFTSK/FLIP/P20LEMD2/P25LEM2/R61C+L2/SURFJOB/ROLLOVER have no Comanche
# counterpart label.
SHARED_VERBATIM.update({"2RNDEND", "TSTLTS2", "TICKTEST", "STARTPIP"})
# sw-32 batch 3: ENDSUMS verbatim vs Comanche055 EXTENDED_VERBS (full
# label-to-next-label section, comment/whitespace-stripped); CHKMINTJ/
# MAXJETS/RADLITES/VLIGHT/USEVF/VERIFYMK/TJZERO COMANCHE-ABSENT.
SHARED_VERBATIM.update({"ENDSUMS"})
# sw-21 sweep-4 batch: PRIO12/TCFINDVC/GODSP2 verbatim vs Comanche
# INTER-BANK_COMMUNICATION/PINBALL_GAME__BUTTONS_AND_LIGHTS/
# DISPLAY_INTERFACE_ROUTINES (full sections, comment/whitespace-stripped);
# ABRTJADR/ASCTERM3/+RMIN/-XMIN/COMFAIL3/DECQTIMR/DECRTIMR/NEGSHAFT/BRSPOT1
# have no Comanche counterpart label.
SHARED_VERBATIM.update({"PRIO12", "TCFINDVC", "GODSP2"})
# sw-22 sweep-5 batch: IMUGOOD/IMUBAD vs Comanche IMU_MODE_SWITCHING_ROUTINES,
# SNAPEND vs DOWN-TELEMETRY_PROGRAM, STARTSW vs FRESH_START_AND_RESTART,
# TCTSKOVR vs PINBALL_GAME__BUTTONS_AND_LIGHTS, GOMARS vs
# DISPLAY_INTERFACE_ROUTINES — full label-to-next-label sections, comment/
# whitespace-stripped.  ACCHERE/ADR77770/DISPNOT/ENTERDAT/360-CDUE/P70A have
# no Comanche counterpart label (module absent or label missing).
SHARED_VERBATIM.update({
    "IMUGOOD", "IMUBAD", "SNAPEND", "STARTSW", "TCTSKOVR", "GOMARS",
})
# sw-25 sweep-6 batch: KEEPPRIO/MARKCOP/SETPRIO/MARKFORM/PRIOPLAY vs
# Comanche DISPLAY_INTERFACE_ROUTINES, JOBSLP2 vs EXECUTIVE, NOSHIFT/
# NORMUNX1 vs RTB_OP_CODES — full label-to-next-label sections, comment/
# whitespace-stripped.  NEGDRIVE/POS1CHK/GUIDSUB have no Comanche
# counterpart label; SETMINDB's Comanche label heads a different DAP
# routine (DIFFERS, name collision only).
SHARED_VERBATIM.update({
    "KEEPPRIO", "MARKCOP", "SETPRIO", "MARKFORM", "PRIOPLAY", "JOBSLP2",
    "NOSHIFT", "NORMUNX1",
})
# sw-26 sweep-7 batch: SETMARK/SETNORM vs Comanche DISPLAY_INTERFACE_
# ROUTINES, TPMODE vs RTB_OP_CODES, V70/V71/V72UPDAT vs UPDATE_PROGRAM —
# full label-to-next-label sections, comment/whitespace-stripped.
# GTSGO+ON/LRPOSCAN/POSFNCT1/SCALSTRT/TRANS4/TSENSE have no Comanche
# counterpart label.
SHARED_VERBATIM.update({
    "SETMARK", "SETNORM", "TPMODE", "V70UPDAT", "V71UPDAT", "V72UPDAT",
})
# sw-27 symtab sweep-8 batch: all 12 roots vs Comanche DISPLAY_INTERFACE_
# ROUTINES full sections — 11 VERBATIM; REFLASHR has no Comanche label.
SHARED_VERBATIM.update({
    "GOMARK3", "GOMARK4", "GOMARKF", "GOMARK3R", "GOMARKFR", "GOMARKR",
    "GOPERF2", "GOPERFS", "REFLASH", "REGODSP", "REGODSPR",
})
# sw-28 symtab sweep-9 batch: the seven DISPLAY_INTERFACE roots are
# VERBATIM vs Comanche DISPLAY_INTERFACE_ROUTINES (full sections,
# comment/whitespace-stripped).  RRTONLY/NORDSTAL (P20-P25), RATEDAMP
# (P-AXIS_RCS_AUTOPILOT) and NORLITE (SERVICER) have no Comanche
# counterpart label; POOFIZZ DIFFERS (Comanche: CAF RNDVZBIT / MASK
# FLAGWRD0 / CCS A / TCF REV37 — different routine, name collision).
SHARED_VERBATIM.update({
    "CLOCPLAY", "EXDSPRET", "GODSPRET", "PRIODSPR", "GOPERF2R", "GOPERFRS",
    "GODSPR2",
})
# sw-29 symtab sweep-10 batch: 8 of 12 size-1 TC roots VERBATIM vs their
# Comanche055 counterparts (full sections, comment/whitespace-stripped).
# ENDLRH (SERVICER), THDUMP (THROTTLE_CONTROL_ROUTINES) and ULLAGOFF
# (BURN BABY BURN) have no Comanche counterpart label; GEOIMUTT DIFFERS
# (Comanche: TC BANKCALL / CADR IMUZERO / TC IMUSTLLG — different
# section, name collision).
SHARED_VERBATIM.update({
    "ENDPASTE", "UPDTMEND", "P72", "P73", "MIXAD", "TCWAIT", "SELFCHK",
    "GOALMCYC",
})
# sw-28 symtab sweep-11 batch: only BADEND has a Comanche055 counterpart
# (IMU_MODE_SWITCHING_ROUTINES, full section byte-identical after
# comment/whitespace-strip). The other eleven labels are absent from the
# Comanche055 corpus entirely (full-corpus section scan).
SHARED_VERBATIM.update({"BADEND"})
# sw-29 symtab sweep-12 batch: 6 of 12 size-1 TC roots VERBATIM vs the
# Comanche055 corpus (full sections, comment/whitespace-stripped): the
# four PINBALL bounces (DP1OUTSF, LOADLV1, NVSUBB, END2DEC), ENDCHKG vs
# IMU_CALIBRATION_AND_ALIGNMENT, P74 vs P34-P35_P74-P75. CL1/NET+,
# DKALT, LRALT, P70, P71 have no Comanche counterpart label; GOPROG2
# DIFFERS (Comanche: EQUALS ENEMA — name collision only).
SHARED_VERBATIM.update({
    "DP1OUTSF", "END2DEC", "ENDCHKG", "LOADLV1", "NVSUBB", "P74",
})
# sw-30 real-logic batch: COMZERO + COMNEG VERBATIM vs the Comanche055
# IMU_MODE_SWITCHING_ROUTINES sections (full sections, comment/whitespace-
# stripped, indented continuation lines kept). LATVNEG, NEGVMAXY (LM
# LANDING_ANALOG_DISPLAYS), SETNEGU, ZEROHIGH, NEGFNCT1 (LM
# TRIM_GIMBAL_CONTROL_SYSTEM) and +EL (LM LLGE DAP singles) have no
# Comanche counterpart label (full-corpus section scan).
SHARED_VERBATIM.update({"COMZERO", "COMNEG"})

# sw-40 batch 9: full-section word diff (comments/whitespace stripped,
# indented continuation lines kept) vs Comanche055. WHIMPER's four
# instruction words are identical but its Comanche section appends
# SETLOC FFTAG7/BANK pseudo-ops -> section-level DIFFERS, kept out here.
SHARED_VERBATIM.update({"GUESS1", "COMFLAG"})
# sw-41 batch 10: full-section word diff (comments/whitespace stripped,
# indented continuation lines kept) vs Comanche055: COARSERR/CHANG2/
# CDUTRIGS/AUG2 byte-identical; 1/PIPA DIFFERS (Comanche appends INHINT);
# LATVPOS/DBONE COMANCHE-ABSENT.
SHARED_VERBATIM.update({"COARSERR", "CHANG2", "CDUTRIGS", "AUG2"})
# sw-42 batch 11: full-section word diff vs Comanche055: ROTORQUE/
# SMALLTJU/CALCPERR COMANCHE-ABSENT (no KALMAN_FILTER / P-AXIS_RCS_
# AUTOPILOT / PINBALL section in Comanche055... PINBALL label absent);
# NBD2 DIFFERS (Comanche NBD2 is the CCS A elapsed-time routine);
# DRFTSUB2 alias-names-only (MASK COMPCHK vs MASK NEGONE).
SHARED_ALIAS_ONLY.update({"DRFTSUB2"})
SHARED_ALIAS_ONLY.update({"CAGESUB"})
SHARED_VERBATIM.update({"ISWRETRN", "TESTVB", "VACDSP"})
# sw-43 batch 14: full-section word diff (comments/whitespace stripped,
# indented continuation lines kept) vs Comanche055: SKIPSIM (FRESH_START),
# DSPOUTSB (T4RUPT), OK2DELAY (SERVICE_ROUTINES), TORQUE
# (IMU_CALIBRATION_AND_ALIGNMENT vs Luminary IMU_PERFORMANCE_TESTS_2)
# byte-identical; VOPENED/1-ACCONT/DISPRATE COMANCHE-ABSENT.
SHARED_VERBATIM.update({"SKIPSIM", "DSPOUTSB", "OK2DELAY", "TORQUE"})
SHARED_VERBATIM.update({"COMMFX", "FXFX", "NOEBANK"})
SHARED_VERBATIM.update({"UPDATVB", "0EBANK"})
# sw-54 sweep-13 batch (sweep54 c055 diff): SETGLOCK/TNONTEST (T4RUPT),
# VBRELDSP (PINBALL) and JOBWAKE3 (EXECUTIVE) sections byte-identical to
# Comanche055; CHKPRIO alias-only (CM MASKs BIT3 where LM names MKOVBIT);
# PLUSFIRE/BEGDES Comanche-absent; VERTDRFT genuinely differs (CM tail is
# CA XSM+4 / EXTEND / BZF PON2).
SHARED_VERBATIM.update({"SETGLOCK", "TNONTEST", "VBRELDSP", "JOBWAKE3"})
SHARED_ALIAS_ONLY.update({"CHKPRIO"})
# sw-55 sweep-14 batch (sweep55 c055 diff): REQEX1 (PINBALL), ENDIMU
# (IMU_MODE_SWITCHING) and CNTRLOOP (BLOCK_TWO_SELF-CHECK) sections
# byte-identical to Comanche055; RNDREFDR alias-only (pool-bit names);
# ITURNON2 DIFFERS (CM 4-word tail); ABORTON/THROTUP COMANCHE-ABSENT.
SHARED_VERBATIM.update({"REQEX1", "ENDIMU", "CNTRLOOP"})
SHARED_ALIAS_ONLY.update({"RNDREFDR"})
SHARED_VERBATIM.update({"JOBWAKE2"})
SHARED_VERBATIM.update({"ENTPAS0", "11DSPIN", "PIPUSE", "JOBSLEEP", "NVSBCOM"})
# sw-48 sweep-19 batch: B5OFF/HIPRIO/ASKIFNRM/SWRETURN vs Comanche
# SERVICE_ROUTINES / DISPLAY_INTERFACE_ROUTINES / INTER-BANK_COMMUNICATION
# — full label-to-next-label sections, comment/whitespace-stripped.
# STATQUO DIFFERS (CM EXTEND/DCA NEG0/DXCH -PHASE4 insert); NODVMON2/
# ENGINOF1/TRKFLON have no Comanche counterpart label.
SHARED_VERBATIM.update({"B5OFF", "HIPRIO", "ASKIFNRM", "SWRETURN"})
# sw-62 sweep-45 batch 31: TRACE1S verbatim vs PINBALL_GAME__BUTTONS_AND_
# LIGHTS; R61TEST alias-only (MASK PDSPFBIT vs CM MASK BIT12, same cell
# 0o4740). ISSERVON/DELLOOP differ; ENDJASK/R22LEM3/NOLITE/RESTART? absent.
SHARED_VERBATIM.update({"TRACE1S"})
SHARED_ALIAS_ONLY.update({"R61TEST"})
# sw-49 sweep-20 batch: ISWRETRN/TESTVB/VACDSP vs Comanche — full
# label-to-next-label sections, comment/whitespace-stripped. CAGESUB is
# ALIAS-ONLY (CM spells the first operand BIT15+6, Luminary BITS6&15:
# identical assembled word 0o043003, so the shared-mark lands in the
# alias bucket, not SHARED_VERBATIM).
# sw-75 batch 44: WAKETEST verbatim vs Comanche055 EXECUTIVE.agc (full
# label-to-next-label section, comment/whitespace-stripped).
SHARED_VERBATIM.update({"WAKETEST"})
# sw-76 batch 45: PHSCHNG2 verbatim vs Comanche055
# PHASE_TABLE_MAINTENANCE.agc (comment/whitespace-stripped sections
# identical; page-marker comments differ).
SHARED_VERBATIM.update({"PHSCHNG2"})

DETAIL_MODULES = [
    "SERVICER.agc",
    "SINGLE_PRECISION_SUBROUTINES.agc",
    "KEYRUPT,_UPRUPT.agc",
    "DISPLAY_INTERFACE_ROUTINES.agc",
]


def routine_labels(path):
    """Return sorted set of col-1 labels defining code in an .agc file."""
    out = set()
    lines = open(path, errors="replace").read().split("\n")
    for i, line in enumerate(lines):
        if not line or line[0] in " *#\t":
            continue  # col 1 empty, or comment/continuation
        cols = line.split(None, 2)
        label = cols[0]
        if len(cols) < 2:
            # label-only line: next non-blank/non-comment line's col-2?
            for nxt in lines[i + 1 : i + 3]:
                if not nxt or nxt[0] in " *#":
                    continue
                n = nxt.split(None, 2)
                if len(n) >= 2 and n[1].upper() in OPS:
                    out.add(label)
                break
            continue
        if cols[1].upper() in PSEUDO or cols[1].upper().startswith("#"):
            continue
        if cols[1].upper() in OPS:
            out.add(label)
    return out


def module_counts(prog):
    d = os.path.join(PAL, prog)
    res = []
    for f in sorted(os.listdir(d)):
        if not f.endswith(".agc"):
            continue
        res.append((f, len(routine_labels(os.path.join(d, f)))))
    return res


def main():
    total = {}
    for prog in PROGS:
        total[prog] = sum(c for _, c in module_counts(prog))

    print("# Porting ledger — Luminary 131 / Comanche 055 → ragc")
    print()
    print("Machine-generated by `scripts/porting_ledger.py` (rerun to")
    print("regenerate). A **routine entry** is a PAL label in column 1 whose")
    print("line (or, for label-only lines, the next code line) carries a PAL")
    print("opcode in column 2 — pseudo-ops (EQU/CONSTANT/OCT/…) and comments")
    print("excluded. Counts are label counts, computed by walking every")
    print("`.agc` file; no manual estimates.")
    print()
    print("Status legend: `unported` (inventory only) · `ported+ROM-diffed`")
    print("(Rust port in `agc-sw-support` + differential test vs the real")
    print("LUMINARY131 rope in `luminary099-rs/tests/`, per-label test file in")
    print("the table) · `vectors-only` (port + unit vectors, no ROM harness).")
    print("`shared` notes whether the PAL section is byte-equivalent to the")
    print("Comanche 055 section after comment/whitespace stripping.")
    print()
    print("## Verified ports on this branch")
    print()
    print("| Label | Module | Port fn | Differential test | Status |")
    print("|---|---|---|---|---|")
    for label in sorted(PORTED):
        fn = FN_OVERRIDES.get(label, label.lower())
        mod = PORTED[label]
        diff = DIFF_FILE_BY_MODULE.get(mod, DEFAULT_DIFF_FILE)
        if mod == "DISPLAY_INTERFACE_ROUTINES.agc" and label in LABEL_TEST:
            diff = "display_differential.rs"
        if label in ("CDUWXFR", "COMADRS", "NXTSUPR", "DEGCOM"):
            diff = "sw94_differential.rs"
        if label in ("SUPDACAL", "LAST", "SETINFL", "ZONE1"):
            diff = "sw95_differential.rs"
        if label in ("DELGMBLP", "FLTRSUB"):
            diff = "sw96_differential.rs"
        if label in ("PAXIS", "PJETSLEC", "DAMPING", "RATERROR"):
            diff = "sw97_differential.rs"
        if label in ("QUADGUID", "BACKP", "ZEROING1", "ENDBALL"):
            diff = "sw98_differential.rs"
        if label in ("R29DPAS2", "BOTHAXES", "ACCTHERE", "REMODE", "ZONE5",
                     "SGNTST1"):
            diff = "sw99_differential.rs"
        if label in ("IMUOP2", "CDUTRIGS", "CD*TR*GS", "SKIPDB1", "UPEND70",
                     "RRZEROSB", "TSTLTS3", "RESTARTS"):
            diff = "sw100_differential.rs"
        if label in ("GOTOGTS", "C33TEST", "R29DPAS1"):
            diff = "sw101_differential.rs"
        if label in ("STORV", "DSPLYTOT"):
            diff = "sw102_differential.rs"
        if label in ("KILLMON", "MONREQ"):
            diff = "executive_differential.rs"
        if label in ("WAIT2", "WTLST2", "WTLST4", "WTLST5", "WTABORT",
                     "FILLED", "T3RUPT", "T3RUPT2", "LNGCALL2", "LASTTIME",
                     "MUCHTIME", "LONGRTRN", "LVWTLIST"):
            diff = "waitlist3_differential.rs"
        if label in SWEEP13_LABELS:
            diff = "sweep13_differential.rs"
        if label in SWEEP14_LABELS:
            diff = "sweep14_differential.rs"
        if label in SWEEP15_LABELS:
            diff = "sweep15_differential.rs"
        if label in SWEEP16_LABELS:
            diff = "sweep16_differential.rs"
        if label in SWEEP17_LABELS:
            diff = "sweep17_differential.rs"
        if label in SWEEP18_LABELS:
            diff = "sweep18_differential.rs"
        if label in SWEEP19_LABELS:
            diff = "sweep19_differential.rs"
        if label in SWEEP26_LABELS:
            diff = "sweep26_differential.rs"
        if label in SWEEP27_LABELS:
            diff = "sweep27_differential.rs"
        if label in SWEEP28_LABELS:
            diff = "sweep28_differential.rs"
        if label in SWEEP29_LABELS:
            diff = "sweep29_differential.rs"
        if label in SWEEP30_LABELS:
            diff = "sweep30_differential.rs"
        if label in SWEEP31_LABELS:
            diff = "sweep31_differential.rs"
        if label in SWEEP32_LABELS:
            diff = "sweep32_differential.rs"
        if label in SWEEP33_LABELS:
            diff = "sweep33_differential.rs"
        if label in SWEEP34_LABELS:
            diff = "sweep34_differential.rs"
        if label in SWEEP36_LABELS:
            diff = "sweep36_differential.rs"
        if label in SWEEP37_LABELS:
            diff = "sweep37_differential.rs"
        if label in SWEEP38_LABELS:
            diff = "sweep38_differential.rs"
        if label in SWEEP39_LABELS:
            diff = "sweep39_differential.rs"
        if label in SWEEP40_LABELS:
            diff = "sweep40_differential.rs"
        if label in SWEEP41_LABELS:
            diff = "sweep41_differential.rs"
        if label in SWEEP42_LABELS:
            diff = "sweep42_differential.rs"
        if label in SWEEP43_LABELS:
            diff = "sweep43_differential.rs"
        if label in SWEEP44_LABELS:
            diff = "sweep44_differential.rs"
        if label in SWEEP45_LABELS:
            diff = "sweep45_differential.rs"
        if label in SWEEP46_LABELS:
            diff = "sweep46_differential.rs"
        if label in SWEEP49_LABELS:
            diff = "sweep49_differential.rs"
        if label in SWEEP50_LABELS:
            diff = "sweep50_differential.rs"
        if label in SWEEP51_LABELS:
            diff = "sweep51_differential.rs"
        if label in SWEEP52_LABELS:
            diff = "sweep52_differential.rs"
        if label in SWEEP55_LABELS:
            diff = "sweep55_differential.rs"
        if label in SWEEP56_LABELS:
            diff = "sweep56_differential.rs"
        if label in SWEEP57_LABELS:
            diff = "sweep57_differential.rs"
        if label in SWEEP59_LABELS:
            diff = "sweep59_differential.rs"
        if label in SWEEP60_LABELS:
            diff = "sweep60_differential.rs"
        if label in SWEEP61_LABELS:
            diff = "sweep61_differential.rs"
        if label in SWEEP62_LABELS:
            diff = "sweep62_differential.rs"
        if label in SWEEP63_LABELS:
            diff = "sweep63_differential.rs"
        if label in SWEEP64_LABELS:
            diff = "sweep64_differential.rs"
        if label in SWEEP67_LABELS:
            diff = "sweep67_differential.rs"
        if label in SWEEP68_LABELS:
            diff = "sweep68_differential.rs"
        if label in SWEEP69_LABELS:
            diff = "sweep69_differential.rs"
        if label in SWEEP70_LABELS:
            diff = "sweep70_differential.rs"
        if label in SWEEP71_LABELS:
            diff = "sw71_differential.rs"
        if label in SWEEP72_LABELS:
            diff = "sw72_differential.rs"
        if label in SWEEP73_LABELS:
            diff = "sw73_differential.rs"
        if label in SWEEP74_LABELS:
            diff = "sw74_differential.rs"
        if label in SWEEP76_LABELS:
            diff = "sw76_differential.rs"
        if label in SWEEP77_LABELS:
            diff = "sw77_differential.rs"
        if label in SWEEP78_LABELS:
            diff = "sw78_differential.rs"
        if label in SWEEP79_LABELS:
            diff = "sw79_differential.rs"
        if label in SWEEP80_LABELS:
            diff = "sw80_differential.rs"
        if label in SWEEP81_LABELS:
            diff = "sw81_differential.rs"
        if label in SWEEP82_LABELS:
            diff = "sw82_differential.rs"
        if label in SWEEP84_LABELS:
            diff = "sw84_differential.rs"
        if label in SWEEP89_LABELS:
            diff = "sw89_differential.rs"
        if label in SWEEP88_LABELS:
            diff = "sw88_differential.rs"
        if label in SWEEP87_LABELS:
            diff = "sw87_differential.rs"
        if label in SWEEP86_LABELS:
            diff = "sw86_differential.rs"
        if label in SWEEP85_LABELS:
            diff = "sw85_differential.rs"
        if label in SWEEP83_LABELS:
            diff = "sw83_differential.rs"
        if label in SWEEP75_LABELS:
            diff = "sw75_differential.rs"
        if label in SWEEP66_LABELS:
            diff = "sweep66_differential.rs"
        if label in SWEEP65_LABELS:
            diff = "sweep65_differential.rs"
        if label in SWEEP58_LABELS:
            diff = "sweep58_differential.rs"
        if label in SWEEP54_LABELS:
            diff = "sweep54_differential.rs"
        if label in SWEEP53_LABELS:
            diff = "sweep53_differential.rs"
        if label in SWEEP48_LABELS:
            diff = "sweep48_differential.rs"
        if label in SWEEP47_LABELS:
            diff = "sweep47_differential.rs"
        if label in SWEEP35_LABELS:
            diff = "sweep35_differential.rs"
        if label in SWEEP25_LABELS:
            diff = "sweep25_differential.rs"
        if label in SWEEP22_LABELS:
            diff = "sweep22_differential.rs"
        if label in SWEEP21_LABELS:
            diff = "sweep21_differential.rs"
        if label in SWEEP20_LABELS:
            diff = "sweep20_differential.rs"
        test = LABEL_TEST.get(label, f"{fn}_port_matches_rom")
        st = "ported+ROM-diffed"
        if label in SHARED_VERBATIM:
            st += " · shared (verbatim w/ Comanche055)"
        elif label in SHARED_ALIAS_ONLY:
            st += " · shared (symbolic alias names only)"
        print(
            f"| `{label}` | {mod} | `agc-sw-support::{fn}` "
            f"| `{test}` ({diff}) | {st} |"
        )
    print()
    print("None of the ports needed a vectors-only downgrade. Ragc-quirk")
    print("coverage gaps (documented in the test module headers): ragc `ts`")
    print("overflow arms vectorized for SETNCADR/SETEBANK but excluded from")
    print("LASTCHG's matrix (an overflow there skips the routine's own")
    print("`TC Q`);")
    print("MARKTYPE's CCS -0 branch is structurally unreachable; ragc's")
    print("`tc(Q)` writes the return PC over Q (window addresses), asserted")
    print("as such — KEYRUPT1's `TC LODSAMPT` leg and UPRUPT's parked legs")
    print("exercise it. From the KEYRUPT/UPRUPT batch: ragc `rand` on MNKEYIN")
    print("reads the DSKY peripheral, not io_mem (harness seeds via a KeyPad")
    print("peripheral); ragc adds the INDEX offset into inst_data *before*")
    print("decode, so `TS` words with index > 0o3613 re-decode in nibble 6 as")
    print("`AD` — XCHTOEND/XCHNYLOC mirror that arm as reference. Found while")
    print("wiring the harnesses: ragc `get_kaddr_ram`")
    print("masks stores to 11 bits and `tc` jumps to the *operand* —")
    print("candidate ragc-core issues, ports mirror ragc as reference. From")
    print("the EXTENDED_VERBS batch: `TS` E-variant words (55043) still")
    print("store through the 11-bit RAM mask, landing `TS EXTVBACT` on cell")
    print("0o1043; `BZF` target is the raw data12, so `BZF ALM/END` (12116)")
    print("jumps to the ALM/END *cell* 0o2116 while the same opcode-1 word")
    print("without a preceding EXTEND decodes as TCF; `BZF` also jumps on")
    print("-0; `TC Q` (word 00002) refetches its instruction from cell 0o2")
    print("== REG_Q, so ir momentarily holds the *old* Q; ragc `ccs` counts")
    print("sign-magnitude (0o100000.. never a ones-complement negative).")
    print()
    print("From the SINGLE_PRECISION_SUBROUTINES batch: ragc's `ts`")
    print("overflow clamp+skip arms (real AGC `TS` neither clamps nor")
    print("skips — candidate ragc-core issue) drive every leg of the")
    print("SPCOS/SPSIN/SPT chain, and the SPT tail's `AD LIMITS` re-decodes")
    print("through the same INDEX-offset-into-inst_data quirk; re-decodes")
    print("landing outside the CS/AD/MASK nibbles are flagged")
    print("`SptOut::unmodeled` rather than guessed. Pool cells C5/2 (0o5005),")
    print("C3/2 (0o7742) and C1/2 (0o7722) hold the identical word in the")
    print("LUMINARY131 rope, so POLLEY pool-constant mutations are not")
    print("test-distinguishable by design; the SQ leg catches POLLEY.")
    print()
    print("From the DISPLAY_INTERFACE second wave: ragc operand masks differ")
    print("per opcode — `ca`/`cs`/`mask`/`ad` take the 12-bit field while")
    print("`ccs`/`ts`/`ads`/`lxch` mask 11 bits (`get_kaddr_ram`), so")
    print("`CCS A` (word 10000) reads the zero register and every `1STOR2ND`")
    print("vector takes the +0 arm, `ZL` (LXCH 2007) targets cell 7 and just")
    print("zeroes L, and the indexed `ADS` cell is `(0o1067 + COPINDEX) &")
    print("0o1777`. ragc `ccs` additionally writes `A := C(A) - 1` on the")
    print("positive arm (mirrored in `ccs4`); ragc `bzmf` tests the *raw* 16-")
    print("bit A, so BIT13-overflowed ADS sums and -0 jump to MARKPERF.")
    print("`tc` writes the executing PC+1 into Q for *every* target (LINUSCHR")
    print("DSPLOCK legs assert it), ragc takes the source's `TCF Q+1` as")
    print("`TCF 0o6742` verbatim, the CCS -0 arm over-skips into the")
    print("adjacent `PROCEED` body @0o3413, and V50PASTE's PAL `CAF V50N00`")
    print("assembles to `CA 0o3501` in the rope. All quirks are mirrored,")
    print("never patched in ragc-core.")
    print()
    print("From the SERVICER batch (SERVICER.agc): `XCH`/`LXCH` mask the E-field")
    print("via `get_kaddr_ram`, so `XCH/LXCH EBANK` (0o6003/0o22003) hit the real")
    print("EB cell 0o3 and never fixed-ROM 0o6003; `LXCH` swaps the L reg, not A.")
    print("`XCH` with E >= 0o6000 additionally fires ragc's bank-index/editing")
    print("side effects (bank-index cell 0o6 updated, EDREG-ish cells clobbered,")
    print("a later `LXCH` restoring some of them from editing state that depends")
    print("on seed values), which makes QUIKFAZ5's `TS PHSNAME5` store transient")
    print("— the harness asserts only cells stable under that mechanism.")
    print("ragc `AgcRam` ignores the bank index for erasable writes, so offsets")
    print("alias mod 0o2000 (0o1502 == 0o102); harness vectors avoid alias")
    print("collisions. ragc packs TIME1/TIME2 into one 28-bit register (a TIME1 write")
    print("sets both halves), takes `TCF` as unconditional (GNUTFAZ5's `TCF +4`")
    print("ignores A), and `tc(Q)` overwrites Q with the return PC — QUIKFAZ5's")
    print("parked `TC 0` -> `TC 0o102` chain ends with the Q cell := 0o1,")
    print("asserted as ragc leaves it. The TIME6/WAITLIST handler itself is")
    print("DEFERRED: it requires a live waitlist loop with several timers firing,")
    print("beyond single-entry differential seeding.")
    print()
    print("From the executive batch (WAITLIST.agc): the SUPERBANK register is set")
    print("*only* via `write_io(0o7, 0o000100)` with the bit UNSHIFTED (a `<<10`")
    print("write silently no-ops — sw-7's first attempt traced phantom banks that")
    print("way); FBANK window fetch for banks >= 0o30 adds 0o10 to the fbank")
    print("index. `CAF <pool>` decodes as a plain `CA` of the operand word in ragc")
    print("(KILLMON's `CAF ZERO` reads pool word 0o4755 live — the 0o0755 write")
    print("slot is a *different* AgcRam cell); `BBANK` (cell 0o6) stores and reads")
    print("go through the bank-register port masking bits 3..5; `ROR SUPERBNK`")
    print("ORs the live channel-7 view into A (`n = s15(A) | (io & 0o77777)`),")
    print("not an overwrite; ragc `resume` lands Z := C(0o15) - 1. The CCS")
    print("arms of TASKOVER (+/+/0/-) jump into T3RUPT2 bank-2 window 0o3415,")
    print("and every delay root stops at the `TCF WAIT2`/`TCF DLY2` boundary —")
    print("the full")
    print("TIME6 -> JOBSTART dispatch chain stays DEFERRED (multi-timer live")
    print("loop, same note as the SERVICER batch).")
    print()
    print("From the INTERPRETER batch (fixed bank 3, interpreter_differential.rs):")
    print("ragc `bzmf` stays on-sequence only for raw 0 < A < 0x8000 (IERASTST");
    print("jumps on 177777); ragc `ccs` perturbs A on EVERY arm (+ -> A-1, +0/- ->");
    print("^A-1, -0 -> 0); `ts` clamps A (177776/000001) AND skips the next word");
    print("while still storing the 15-bit value; TS onto cells 0o3/0o4 lands on");
    print("the bank ports (EBANK view `& 0o3400`, FBANK `& 0o76000`); CYR (cell");
    print("0o20) rotates right on every write; instruction writes go through");
    print("`write_s16` = `overflow_correction(v) & 0o77777` (so ADS of 140400");
    print("leaves ADDRWD 040400) while harness `cpu.write` only masks bit 15;");
    print("`tcf` never parks Q (only `tc` does). Boundaries stop before every");
    print("INDEX-folded re-decode the harness reaches: PUSHUP at 0o6243 (the");
    print("076276+CYR word dispatches as MASK for CYR = 077777, XCH for");
    print("040000 — ragc decode, subsumed), DOSTORE at the EXTEND-ed MP word");
    print("0o6372, and STORE +/−0 arms at the 052001+INDEX word 0o6442, which");
    print("for ADDRWD >= 040000 re-decodes as a jump into the fixed-bank pool");
    print("(machine: pc -> 0o2402). All quirks mirrored, never patched.")
    print()
    print()
    print("From the sw-12 batch (branch sw-12-sweep): yaYUL emits `DXCH X` "
          "with operand X+1 (ragc `dxch` then uses pair (k-1, k) — NOQBRSM "
          "lands as word 0o52011 for ARUPT 0o10, NEWLOC\'s DXCH as 0o52066 "
          "for the 0o65/0o66 pair); ragc `overflow_correction` treats bit 14 "
          "as the sign, and `write_s16`/`read_s16` skip all correction for "
          "the A/Q register cells only — L and every RAM cell still pass "
          "through oc & 0o77777, while register stores take the raw 16-bit "
          "value (SPVAC/CHANG1 assert 0xFFFE-style Q cells); an `XCH`/store "
          "onto FBANK cell 0o4 re-encodes as `w & 0x7C00` and moves the "
          "window (BB cell 0o6 then reads `(w & 0x7C00) | (ebank & 7)`, EB "
          "cell 0o3 as `(w & 7) << 8`); `CAF <const>` at 0o35xxx/0o34xxx is "
          "the plain live read of the fixed word (EXECBANK 0o5163 = 0o2602, "
          "NEG2 0o7751, pool FOUR 0o4751 / FIVE 0o4756 / BIT13 0o4737); "
          "ragc `tc` parks Q at the executing pc+1 (PIPSDONE 0o3451) while "
          "`tcf` never parks; ragc `tcf` takes the raw 12-bit data, so the "
          "windowed targets 0o2602/0o2707/0o2021 are asserted as boundary Z "
          "only (FINDVAC2/CHANJOB/MSKDATR1 bodies DEFER). All quirks "
          "mirrored, ragc-core never patched.")
    print("## Detail: SUBROUTINES-family modules (Luminary 131)")
    for mod in DETAIL_MODULES:
        path = os.path.join(PAL, "Luminary131", mod)
        labels = sorted(routine_labels(path))
        print()
        print(f"### {mod} — {len(labels)} routine labels")
        print()
        for k in range(0, len(labels), 8):
            row = labels[k : k + 8]
            print("| " + " | ".join(f"`{l}`" + (" ✓" if l in PORTED else "") for l in row) + " |")
    print()
    print("## Per-module rollup — Luminary 131")
    print()
    print("| Module | Routine entries | Status |")
    print("|---|---|---|")
    ported_per = {}
    for lbl, mod in PORTED.items():
        ported_per[mod] = ported_per.get(mod, 0) + 1
    for f, c in module_counts("Luminary131"):
        st = "unported"
        if f in ported_per:
            st = f"partial ({ported_per[f]} verified)"
        print(f"| {f} | {c} | {st} |")
    print(f"| **total** | **{total['Luminary131']}** | |")
    print()
    print("## Comanche 055 unique ports (C055 port queue)")
    print()
    print("Labels present only in Comanche055 (no Luminary131 counterpart).")
    print("Entries resolved through the yaYUL symtab rebuilt from the pinned")
    print("Comanche055 PAL (assembled `.bin` byte-identical to")
    print("`ragc-ropes/res/COMANCHE055.ROM`, sha 2ba31de9...); every entry")
    print("SELFCHECKed against its `.agc` head words. Differential harness:")
    print("`comanche055-rs/tests/c055_differential.rs`.")
    print()
    print("| Label | Module | Entry | Port fn | Test | Status |")
    print("|---|---|---|---|---|---|")
    for lbl in sorted(C055_PORTED):
        mod, entry, fn = C055_PORTED[lbl]
        print(f"| `{lbl}` | {mod} | {entry} | `agc-sw-support::{fn}` | "
              f"`{fn}_diff` (c055_differential.rs) | ported+ROM-diffed (COMANCHE055 rope) |")
    print()
    print("## Per-module rollup — Comanche 055")
    print()
    print("| Module | Routine entries | Status |")
    print("|---|---|---|")
    for f, c in module_counts("Comanche055"):
        print(f"| {f} | {c} | unported |")
    print(f"| **total** | **{total['Comanche055']}** | |")
    print()
    print("## Luminary 116 unique ports (L116 port queue)")
    print()
    print("Labels present only in Luminary116 (exact-name dedup against the")
    print("Luminary131/Luminary099 sources and every ported/shared block).")
    print("Entries resolved through the yaYUL symtab rebuilt from the pinned")
    print("Luminary116 PAL (assembled `MAIN.agc.bin` byte-identical to")
    print("`ragc-ropes/res/LUMINARY116.ROM`, sha 97e38893...); every entry")
    print("SELFCHECKed against its ROM words. Landings are fixed-bank")
    print("terminal-TC parks (L116 RESUME 0o5270 / TASKOVER 0o5261).")
    print("Differential harness: `luminary116-rs/tests/l116_differential.rs`.")
    print()
    print("| Label | Module | Entry | Port fn | Test | Status |")
    print("|---|---|---|---|---|---|")
    for lbl in sorted(L116_PORTED):
        mod, entry, fn = L116_PORTED[lbl]
        print(f"| `{lbl}` | {mod} | {entry} | `agc-sw-support::{fn}` | "
              f"`{fn}_diff` (l116_differential.rs) | ported+ROM-diffed (LUMINARY116 rope) |")
    print()
    print("## Luminary 099 unique ports (L099 port queue)")
    print()
    print("Labels present only in Luminary099 (exact-name dedup against the")
    print("Luminary131/Luminary116/Comanche055 sources and every ported/")
    print("shared block). Entries resolved through the yaYUL symtab rebuilt")
    print("from the pinned Luminary099 PAL (assembled `MAIN.agc.bin`")
    print("byte-identical to `ragc-ropes/res/LUMINARY099.ROM`, sha")
    print("1f5326e0...); every entry SELFCHECKed against its ROM words.")
    print("FAIL3/MULTFAIL retire through the MULTEXIT INDEX-fold tail;")
    print("R12LITES through ISWRETRN's TC Q (Z := 0o72, Q := 0o4713).")
    print("Differential harness: `luminary099-rs/tests/l099_differential.rs`.")
    print()
    print("| Label | Module | Entry | Port fn | Test | Status |")
    print("|---|---|---|---|---|---|")
    for lbl in sorted(L099_PORTED):
        mod, entry, fn = L099_PORTED[lbl]
        print(f"| `{lbl}` | {mod} | {entry} | `agc-sw-support::{fn}` | "
              f"`{fn}_diff` (l099_differential.rs) | ported+ROM-diffed (LUMINARY099 rope) |")


# sw-82 batch 51: SENDPULS/COARS+1/CORSCHK2 sections (label -> next col-1
# label, comments/whitespace stripped) diff-clean vs Comanche055
# IMU_MODE_SWITCHING_ROUTINES.agc; TRIM_GIMBAL quotient tails/ACDT+C12 have
# no Comanche counterpart.
SHARED_VERBATIM.update({"SENDPULS", "COARS+1", "CORSCHK2"})
# sw-84 batch 53: IMU_MODE_SWITCHING trio + EXECUTIVE CORFOUND word-for-
# word identical in Comanche055 EXECUTIVE.agc (SPECTEST head follows
# FIXLOC there too). NEXTCORE/T4JUMP differ; MAGSUB absent.
SHARED_VERBATIM.update({"GYROBUSY", "REGSLEEP", "GYROAGRE", "CORFOUND"})


if __name__ == "__main__":
    main()


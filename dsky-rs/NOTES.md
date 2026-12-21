# dsky-rs — notes

Rust port of `yaDSKY` (VirtualAGC pinned tree, batch sw-129, tracker #47).

## Stock-build feasibility verdict: NOT FEASIBLE on this box

`yaDSKY/configure.in` requires `gtk+-2.0 >= 1.3.13` (glade-era GTK1/2 app,
`yadsky.glade`, 6 C files). No `gtk+-2.0`/`gtk+-3.0` pkg-config exists here.
Stock yaDSKY also has no headless mode — a built binary could not be
byte-compared anyway. Per mission fallback, the differential tier is:
1. **source-faithful port** of the protocol/display logic (this crate), and
2. **protocol-level golden twin**: dsky-rs keystrokes -> wire bytes ->
   ragc-core input channels, compared against the EXISTING stock-yaAGC
   golden `ragc-core/tests/golden/sw116_l131_scripted_yaagc_200k.txt`
   (tests/golden_twin.rs, first 60k retires = DSKY Phase-A window).

## Protocol map (stock sources, line cites)

Wire codec — `yaAGC/agc_utilities.c`:
- `FormIoPacket(ch<=0o777, val<=0o77777)`: `[ch>>3, 0x40|((ch<<3)&0x38)|(val>>12), 0x80|(val>>6)&0x3F, 0xC0|val&0x3F]`. Op = channel bits 8..6 (`0o432` = mask-op on ch `0o32`). NOTE: workspace `yaagc-protocol::generate_yaagc_packet` masks byte0 with `0x1F` and truncates the op bit on mask packets; dsky-rs keeps stock (tested divergence).
- `ParseIoPacket`: signature `00/01/10/11`, channel = 5 bits<<3 | 3 bits, uBit = byte0 bit5.

Keycodes (`OutputKeycode`, callbacks.c:695; ch 0o15 write):
VERB=0o21(17) NOUN=0o37(31) ENTR=0o34(28) PLUS=0o32(26) MINUS=0o33(27)
KEY REL=0o31(25) CLR/COMP=0o36(30) RESET=0o22(18) 0=0o20(16) 1..9=1..9.
--test-uplink mode: ch 0o173, `K | (K<<10) | ((K^0o37)<<5)`.
PRO (`OutputPro`, callbacks.c:725): press = `[0o432:020000][0o32:0]`,
release = `[0o432:020000][0o32:020000]` (8 bytes). Key releases otherwise
send nothing.

Display (`ActOnIncomingIO`, callbacks.c:320):
- ch 0o10 = `AAAA B CCCCC DDDDDD` digit-pair writes. AAAA rows: 11=OPCODE,
  10=VERB, 9=NOUN, 8=R1D1(right field), 7/6=R1 sign-bit2/bit1 + D2D3/D4D5,
  5/4=R2, 3=R2D5+R3D1, 2/1=R3. Sign latches 2-bit, '+' priority.
- digit code table = `SevenSegmentFilenames`; invalid code -> IoError,
  left-invalid skips right too (stock `goto Error` order).
  Glyphs: 0=blank 3=1 15=4 19=7 21=0 25=2 27=3 28=6 29=8 30=5 31=9,
  26 = minus (in stock table; pixmap absent from pinned tree).
- ch 0o11: bit 02 = COMP ACTY; lamps UPLINK ACTY 04, TEMP 010.
- ch 0o163: STBY 0400 KEY REL 020 OPER ERR 0100 RESTART 0200,
  VN-flash 040 (blanks VERB/NOUN digits, values retained).
- 14 latched/row-filtered lamps per `Inds[14]` (row mask 0o74000 row
  0o60000 for the ch-010 ones).

## C file -> Rust module

| stock C | dsky-rs |
|---|---|
| agc_utilities.c FormIoPacket/ParseIoPacket | `wire` |
| callbacks.c button handlers + OutputKeycode/OutputPro | `keys` |
| callbacks.c Inds[] + ActOnIncomingIO | `display` |
| (new, no C equivalent) | `render` ASCII face dump |
| main.c Pulse()/socket loop | `bin/dsky-cli.rs` |
| callbacks.c ParseCfg (IND/CHAN/LMSIM/CMSIM/PROKEY) | `cfg` (increment 2) |
| callbacks.c DecodeDigitalDownlink / --test-downlink | `downlink` (increment 2, stock state machines linked-oracle-tested) |
| yaAGC DecodeDigitalDownlink.c dddConfigure/TSV specs + PrintField | NOT ported (see scope note) |
| main.c --debug-counter mode, --half-size, pixmaps | NOT ported (GUI-only) |

## Downlink scope note (increment 2)

Stock yaDSKY never calls `dddConfigure`, so `numDownlists` stays 0 and
the live `--test-downlink` behavior is exactly: protocol state machines +
"Unknown list type" / abort / erasable-dump output. That is the ported
tier, differentially byte-tested against the REAL stock decoder
(`oracle/ddd_oracle.c` links `yaAGC/DecodeDigitalDownlink.c` + an
`AGC_ENGINE_C` defs TU; goldens `tests/golden_dlg/`). The TSV-driven
field-spec layer (`dddConfigure`, `PrintField`, `ddd-*.tsv`, FMT_SP/DP)
is only reachable via yaAGC/yaTelemetry configuration and is out of
dsky-rs scope; `Early1`'s zero-spec print path stays a documented no-op.
Late1 mark-backfill slots (buf[48..]) are unreadable by any stock
message without specs, so they are pinned via `Downlink::word` unit
diffs against the C source semantics.

## Status

- [x] headless core: wire + keys + display + ASCII renderer
- [x] dsky-cli terminal frontend (std TCP, stty raw, --dump-stdin headless mode)
- [x] wire byte-exactness vs stock formulas (tests/wire_keys.rs, 6 tests)
- [x] display semantics tests (tests/display_face.rs, 6 tests)
- [x] golden twin vs sw116 campaign (tests/golden_twin.rs)
- [x] increment 2: .ini cfg parsing (CM/LM/LM0/LM1.ini, lamp remaps, error
      texts — 9 tests byte-exact vs oracle/cfg_oracle.c stock-code build)
- [x] increment 2: digital downlink decode (4 protocol state machines +
      erasable-dump/abort/unknown output — 10 tests byte-exact vs
      oracle/ddd_oracle.c linked-stock build, wire-level hook included)
- [ ] PRO-key interrupt co-run golden (no existing campaign covers PRO)
- [ ] (out of scope here) TSV field-spec tier — belongs to a future
      yaTelemetry-side crate if ever needed

## sw-143 / tracker #48 row 4 — yaDSKY2 port (batch 116)

Verdict: yaDSKY2's deterministic core lands **in this crate** as
`src/dsky2.rs`, not a new crate. Evidence: its uplink wire layer is the
same stock `FormIoPacket`/`ParseIoPacket` from `yaAGC/agc_utilities.c`
this crate already ports (`wire`), and its channel-0o15 keycodes,
`--test-uplink` 0o173 repeat encoding, and PRO channel-0o32 mask-op pair
are byte-identical to `keys::{press_frames,pro_frames}` — both goldens
below assert exactly that. Only the display layer differs from the
yaDSKY (`callbacks.c`) core in `display`: yaDSKY2 (wxWidgets,
`yaDSKY2.cpp`) keeps per-widget bitmap *filenames* (`ImageSet`),
`CurrentVD1..CurrentND2` V/N-flash restore state, a `Last11` bit-2 edge
for COMP ACTY, and a digit filename table whose valid-code set is
*smaller* than `display::glyph` (no code 26). `dsky2::Dsky2` is a
tag-level literal port of `TimerClass::ActOnIncomingIO` + `Notify` byte
framing (00-prefix resync) + the PRO `ProceedPressed` latch.

Golden tier (stock has no headless mode; fake wx shim per sw-140 scar,
extended in `oracle/include/wx/` (variant `_shim.h`; shared one-line
stubs now live in repo-top `oracle-include/`) — same family as
dskyb1-rs/oracle):
- `oracle/build_dsky2.sh` links stock `yaDSKY2.cpp` **VERBATIM** +
  stock `yaAGC/agc_utilities.c` + `rfopen.c`; `-Dsend/-Drecv/-Dclose/
  -DCallSocket` rename only the yaDSKY2 TU. `CmOrLm/Portnum/DebugMode`
  (agc_engine.c globals, TU excluded because it carries the engine's
  `main()`) are probe stubs. `__DATE__/__TIME__` frozen.
- `oracle/dsky2_probe.cpp`: script ops t/i/k/d/u driving the stock
  `TimerClass::Notify`, `on_*Button` handlers and widget tag bookkeeping.
- Goldens: `golden_dsky2_run{1,2}.out` (normal, 183 lines) and
  `golden_dsky2_ul.out` (`--test-uplink`), reproducible;
  `tests/golden_dsky2.rs` diffs `drive::run_script` 0-diff against both.
  Coverage: lamps (unlatched + 0o74000/0o60000 latched rows), COMP ACTY
  edge, all 11 ch10 AAAA rows incl. sign precedence '+'>-'>blank, invalid
  left-skip-right, V/N flash vs `CurrentVD*` restore, uBit packets,
  bad-signature resync, all 18 keys, PRO press/release, uplink frames.

Block I half of row 4 (`yaDSKYb1`) lives in the `dskyb1-rs` crate
(commit 12d0837, own stock-verbatim oracle + engine twin vs yaagcb1-rs).

Mutation kills (`sw143_poison.log`, all `rc=101 (test)` + FAILED against
`tests/golden_dsky2.rs`): 12/12 KILLED — P1 row-latch invert, P2 lamp
bitmask invert, P3 sign '+'-priority invert, P4 sign latch bit, P5
sevenseg valid-set widen (code 1), P6 left-digit field, P7 COMP ACTY
edge invert, P8 V/N flash mask, P9 framing 00-prefix resync, P10
uplink complement `(k^0o37)<<5`, P11 PRO release value swap, P12 ENTR
keycode.  Unarmable (documented, not counted): `Ind::polarity` is 0 in
every default entry and `Dsky2` has no cfg hook (P2 already covers the
bitmask term); uBit packets gate only the stock recording file (no
visual effect at the tag layer); the OnInit banner strings are pure
constant text.  First golden revision never fired the sign block
(script generator wrote octal `0o400` where stock needs `0x400`) and
P3/P4/P7 survived it — goldens regenerated with a real +/-/blank
precedence walk per row, matrix re-run 12/12.

Block-I half poison (`dskyb1-rs`, same log, run after the initial
commit which predated any matrix): 12 armable mutations, 12 KILLED —
B1 ENTR keycode, B2 press frame mask, B3 release frame value, B4 OUT1
lamp polarity, B5 OUT1 edge-compare invert, B6 glyph selector swap,
B7 UPTEL toggle no-op, B8 sign both-bits quirk ('+'-like priority),
B9 wire channel-bit shift, B10 relay-word dedupe invert.  Round-1
B5/B7/B10 variants were semantic no-ops on the pinned script and B9's
sed string missed (`0o37`/`as u16` formatting) — replaced with the
armed versions above, not counted twice; the equivalence of
`!= last` vs `if true` for the dedupe/edge blocks is exactly why the
invert is the armable form.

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

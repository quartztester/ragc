# yayul-rs — Rust port of yaYUL (VirtualAGC PAL assembler)

Tracker: https://github.com/quartztester/ragc/issues/47 (yaYUL increment).
Oracle: stock `yaYUL` C binary + pinned ROMs
(`ragc-ropes/res/{COMANCHE055,LUMINARY116,LUMINARY099}.ROM`).

## Status (batch 99, branch sw-126-yayul)

**All three pinned ropes assemble byte-identical** (`word_diff=0/36864` for
L116, C055, L099) against the stock-produced ROMs, with 0 fatals and the
same warning counts. This exceeded the batch bar (two bank spans); the full
identity is the regression gate now.

Tests (`yayul-rs/tests/differential.rs`, run `cargo test -p yayul-rs`):

| test | gate |
|---|---|
| `rope_l116_full` / `rope_c055_full` / `rope_l099_full` | full 36864-word byte-identity vs ROM |
| `l116_named_spans_byte_exact` | fixed bank 03 words 0..0o200 (bytes 0xC00..0xE00) + switchable bank 0o15 words 0..0o100 (bytes 0x6800..0x6900) byte-exact, extended-op-rich |
| `l116_bank3_disassembles_in_ragc` | every traced bank-3 instruction word disassembles in `ragc_core::disasm` into the source mnemonic's encoding family (crosswalk `word_decodes_to`) |
| `mini_matches_stock_binary` | hand-picked bank-3 golden words captured from the stock binary (extended ops, CAE/CAF, OCT, tags, bugger word) |
| `mini_words_disassemble_in_ragc` | same crosswalk on the mini words |

Mutation evidence (batch 99): flipping one EKA bit (`P::ParseCA` base
opcode `0o30000` → `0o30001`, `src/pasm.rs:364`) FAILED 5 differential tests
(all three rope diffs, both span/cross-check tests); reverted, suite green.

## Module map (yaYUL .c → Rust)

yaYUL C sources: `~/workspace/agc-tools-virtualagc/yaYUL/*.c` (read-only).

| C file | Rust home | status |
|---|---|---|
| Pass.c (driver, line loop, output, bank state) | `src/pasm.rs` | done |
| Pass.c interpretive engine (INTPRET opcode/operand accumulation) | `src/pasm.rs` (`exec_interp_*`, `parse_interpretive_operand`) | done |
| Block1.c / Block2.c / Block1Pt2.c (EKA tables) | generated into `src/tables.rs` by `scripts/gen_yayul_tables.py` | done |
| ParseGeneral.c | `src/pasm.rs` `parse_general` | done |
| ParseST.c, ParseOCT.c, ParseDEC.c, ParseVN.c, ParseADR.c, ParseEVEN.c, ParseFC.c, ParseFLAG.c, ParseEBANK.c, ParseBANK.c, ParseVOCAB*.c, ParseINT.c, ParseRESERVED.c, ParseRTB.c, ParseTC.c, ParseINDEX.c, ParseXCH.c, ParseADRES.c, ParseECADR.c, ParseCADR.c, ParseVN.c, ParseDEL.c | `src/pasm.rs` `parse_*` | done for everything the 3 ropes use; `ParseDEL`/delexer paths ported only as far as used |
| Symbol.c | `src/pasm.rs` symbol table + `fetch_symbol_plus_offset` | done |
| PreParser.c (#include / page skipping) | `src/pasm.rs` `preparse` | done |
| yaYUL.c (CLI) | `src/main.rs` — full flag/exit-code parity, banner, usage, diagnostics, summary table, bugger-word loop | done |
| listing files (.lst) | stock yaYUL writes no .lst (only .bin/.symtab; "listing" is stdout + optional --html). Stdout listing ported; `--html`/`--format`/`--syntax` stubbed rc 0, documented out of scope | closed |

## Porting pitfalls learned (all now encoded in tests)

1. Column rules: fields at column 16 are the noOperator test for Block 1;
   operand-only lines with `NIO > 0` clear the operator and reuse Fields[0]
   as the operand (the C `goto NotOffset` with `i` not advanced).
2. `ParseInterpretiveOperand` (C lines 156/201): `OpcodeOffset` is reset
   every operand; when the offset gets folded into a constant-address
   symbol it is zeroed before the retry path — miss that and `ZI +4`
   double-adds.
3. EQUALS labels <02000 are `constant=TRUE` symbols → the K.Constant
   interpretive path (with `(nnn&3)` masking), not the erasable path.
4. `Words[0] += OpcodeOffset` is plain int; only the swinc `++` is masked
   `& 037777` (clears bit 14).
5. ragc `disasm` labels encoding shapes, not PAL mnemonics (BZF=TCF 6000,
   MP=MASK shape, WAND/RAND/ROR/RXOR=TC shape, READ→INHINT/RELINT for the
   channel words). The crosswalk in the test is exhaustive for L116 bank 3
   (regenerate: `cargo run -p yayul-rs --example mismap`).
6. Bugger/tag words: each bank gets `TAG 0000`-style tags at the section
   end plus the bugger word; bank 3 layout has tags at words 0o32-0o33 and
   bugger at 0o34 for a short section.

## Reproducing

```sh
export PATH=$HOME/.cargo/bin:$PATH
cargo test -p yayul-rs                    # 7 differential tests
cargo run -p yayul-rs --example diffprobe -- ~/workspace/agc-tools-virtualagc L116
cargo run -p yayul-rs --example mismap    # ragc-decode crosswalk census
# per-operator diff histogram (batch 99 workflow):
#   edit diffprobe to dump (bank,off,want,got) rows + operator histogram
#   via a.debug_words() / wtrace while chasing a diff cluster
```

Env `VIRTUALAGC=<root>` overrides the PAL tree location; tests SKIP
(print + return) if `Luminary116/MAIN.agc` is absent so CI without the tree
stays green on everything except rope tests — CI does have the tree? If the
runner lacks it, rope tests self-skip and the suite still passes.

## Next increments

1. ~~CLI parity~~ done (batch 100): `src/main.rs` + `tests/cli_differential.rs`
   (flag/exit matrix on fixtures, 3-rope × {default,--parity,--hardware,
   --no-checksums} vs stock oracle: stdout + .bin bytes + exit code).
   Gotchas found: Pass.c:1619 prints `(End of include-file X, resuming Y)`
   on the write pass (now `RawLine::Echo` → ordered `stdout_events`);
   yaYUL.c:526 skips the bank 0..3 flip-flop under `--hardware`, which
   reorders bugger-word printing (now `EmitOpts.hardware`).
2. Listing files (.lst): CLOSED as out of scope — stock writes no .lst; the
   stdout listing is byte-identical via cli_differential; --html stays a
   documented rc-0 stub.
3. Other VirtualAGC inputs: yaAGS LVDA/AGC-style sources and the
   `--luminous-bank`-style options in `yaYUL.c` (audit which are real).
4. Replace the wtrace/debug scaffolding with a small stable public debug
   API, then delete `examples/diffprobe.rs`.
5. Error-message parity for fatal paths (currently counts + first-50
   messages match structurally, wording not compared).

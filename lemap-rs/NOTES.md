# lemap-rs — porting NOTES

Rust port of `yaLEMAP/` (AGS AEA cross-assembler + binLEMAP binsource
dumper), tracker #48 row 5 (`yaPanel + yaLEMAP`).
Stock tree (READ-ONLY oracle source): `/home/erik/workspace/agc-tools-virtualagc/yaLEMAP/`
(`yaLEMAP.c` 1590 LoC + `binLEMAP.c` 268 LoC, linked against
`yaYUL/SymbolTable.c`, `strcmpEBCDIC.c`; plain `gcc -O2`, no config).

## Stock .c -> Rust module map

| stock C | Rust | status |
|---|---|---|
| `yaLEMAP.c` `main` (CLI, switches, pass loop, checksums, compare) | `src/lib.rs` (`run_lemap`) | DONE |
| `yaLEMAP.c` `PassLemap` (3-tier passes −1/0/1, inHeader, END break) | `src/lib.rs` (`Asm::pass`) | DONE |
| `yaLEMAP.c` `EvaluateExpression`/`EvaluateOctal`/`EvaluateDecimal`/`b_d_e`/`e_d_b` | `src/lib.rs` (`evaluate_*`) + `src/cscanf.rs` | DONE (incl. glibc `sscanf` edge semantics: `%o` greedy `[0-7]`, `2080` -> `%o`="20"+`%d`="80", EOF-vs-matching-failure return values) |
| `yaLEMAP.c` listing emitters (`fprintf` formats) | `src/lib.rs` (`final_line`, `sing`, `print_vars_comments`) | DONE byte-identical |
| `SymbolTable.c` `SortSymbols`/`PrintSymbolsToFileL`/`UnresolvedSymbols` | `src/lib.rs` (`Symtab`) | DONE |
| `SymbolTable.c` `SortLines`/`AddLine` (SORT_LEMAP mode) | `src/lib.rs` (`line_table` + dedup) | DONE |
| `SymbolTable.c` `WriteSymbolsToFile` | `src/lib.rs` (`Symtab::write_file`) | DONE byte-identical (verified `offsetof` against stock `yaYUL.h` with a C probe: `Symbol_t` 288 B = Namespace(1)+Name[11]+Address{bits,val,syll}(12)+Type(4)+FileName[257]+pad(3)+LineNumber(4); `SymbolLine_t` 272 B) |
| `SymbolTable.c` `HtmlCheck` (HtmlOut==NULL subset: directive/`##`/`<HTML>` consumption + Lines/Dummy accounting) | `src/lib.rs` (pass inline) | DONE for the non-`--html` surface; actual HTML artifact emission = documented exclusion (no `--html` goldens; `--html` flag accepted as no-op) |
| `binLEMAP.c` (ORG/CKSM/TOTAL parse, mem fill, checksum/total check, 4-byte LE bin) | `src/binlemap.rs` (`run_binlemap`) | DONE |
| `sscanf`/`fgets` libc surface | `src/cscanf.rs`, `fgets_split` (999-byte chunking incl. embedded-NUL split quirks) | DONE |

## Golden oracle

Goldens captured with gcc-13 `-O2` builds of the pinned stock sources on
this box (`~/.hermes/cache/scratch/lemap-build/{yaLEMAP,binLEMAP}`,
capture automation `capture_goldens.sh`).  Per case: stdout, stderr,
exit code, `yaLEMAP.lst`, `yaLEMAP.binsource`, `yaLEMAP.bin`,
`yaLEMAP.symtab` (body byte-exact; the 1024-byte SourcePath header field
is asserted to be the live test cwd since it embeds the capture machine
path).

Cases (17 differential tests, `tests/lemap_diff.rs`):
`sample` (SampleCodeAGS.aea + `--compare=binLEMAP.bin`), full FP8 and FP6
Flight Program `.aea` sources plain and `--unpound-page`, `t_err`
(error surface: unknown ops, EQU/DEFINE unresolved, DEC/OCT, index/
address range errors, duplicate symbol), `t_html` (`##` insert,
`### STYLE/ANCHOR/FILE`, `<HTML>`/`<HTML50>` blocks, `## Page`),
`bin_sample`/`bin_err` (13 stock errors)/`bin_feat` (multi-CKSM + TOTAL)
/`bin_usage`, CLI `--help` (exit 1), missing file (exit 1, `"(null)"`
path for fopen(NULL) glibc EFAULT), no-file, unknown switch.

## Stock quirks replicated (selection)

* `--help` returns 1; switch errors return before source open.
* Checksum-mismatch listing lines never increment the compare-mode
  `RetVal` (stock bug) — `--compare` exit code is 0 whenever the compare
  file opens, regardless of mismatch count.
* `## Page N` while NOT in header and without `--unpound-page` is consumed
  by `HtmlCheck` as a `##`-insert of exactly itself + retry in place;
  lines consumed inside `HtmlCheck` count toward `Lines`, the retry does
  not, and the Premature-EOF message prints the caller's `Dummy` counter,
  not `Lines`.
* `EQU`/`DEFINE`/`SYN` unresolved branch prints operator padded with NO
  newline, then Variables/Comment (`PrintVariablesAndComments`).
* binLEMAP `TOTAL`: 36-bit sum with `>>18 | (low)<<18` rotation;
  `%llo` printed octal.
* `fgetc` past EOF = −1 feeds the compare word arithmetic.
* `Address_t` first-u32 bitfield word written verbatim to symtab.

## Poison matrix (`~/.hermes/cache/scratch/logs/sw144_poison.log`)

8 mutations, each sed-proven (diff captured) + targeted test, ALL KILLED
rc=101: CKSM_NEGATE(bin), TOTAL_ROT(bin), OCT_DIGITS(cscanf %o base),
INSTR_SHIFT(op|tag<<12 store), HTML_LINES(##/<HTML> Lines accounting),
CKSM_NEGATE_LIB(assembler checksum), SYMTAB_NAMEW(Symbol_t Name width),
BIN_ORG(binLEMAP ORG location). No survivors; no round-2 needed.

## yaPanel verdict (same tracker row) — recon + deferred, NOT skipped-as-noise

`yaPanel/` = ONE hand-coded wxWidgets TU (`yaPanel.cpp`, ~1792 LoC) +
PNG/SVG art; Gemini OBC peripheral panel (MDR/MDK/IVI/PCDP/TRS), talks to
the yaOBC CPU emulator over ENet. The deterministic surface is NOT
<50 LoC: `wxImagePanel::TimerEvent` embeds the ENet packet decoder
(`R %lf` / `S %lu` / `P%02o %d %lu` -> ~400 LoC of channel->widget-state
logic incl. MDIU key latches, MDR select/magnitude digit routing) and
`SendD`/`SendP`/`SendPacket` encoders, plus the `yaPanel.coordinates`
parser (with its stock i1>i3 swap bug: `i=i1; i1=i3; i3=i1;` leaves
i3==i1). Port-vs-skip lands on PORT, deferred because:

1. the panel's counterpart CPU emulator `yaOBC` is itself unported
   (outside #48 row 5), so only a scripted-packet oracle — not an
   end-to-end run — can drive it today;
2. remaining budget on this batch was spent finishing assembler parity +
   poison.

Recon groundwork landed HERE: the fake-wx shim
(`oracle-include/` + `ragc-periph/oracle/include/wx/`) is extended so pinned `yaPanel.cpp`
now compiles VERBATIM (`g++ -fsyntax-only` 0 errors) with the real
`enet/include` headers — wxDC/DC-subclasses, mouse/timer/size/paint
events, no-op event-table macros, `wxLongLong`, PNG bitmap type, image
scale/rotate stubs. Follow-up recipe: probe = verbatim `yaPanel.o` +
loopback ENet driver asserting `Verbosity` stderr logs + `SendD/SendP`
packet capture (file-scope globals like `MdrPower` are extern-reachable);
Rust side ports the packet decoder onto enet-rs transport.

## Exclusions (documented, grep-verified)

* `--html` artifact emission (`HtmlCreate`/`HtmlOut`/`NormalizeString*`
  paths, ~400 LoC of HTML emission): no golden drives it (stock behavior
  with `--html` creates .html artifacts; none of the four pinned `.aea`
  goldens use the flag; directive CONSUMPTION semantics are ported so
  listings under plain/`--unpound-page` runs are exact).
* yaLEMAP `DebugCruft`-style dead code paths with no stock caller.
* wx GUI/drawing tier of yaPanel (paint compositing, mouse hit-testing)
  — not a deterministic surface (yaDEDA/MessageBox precedent).

# yashuttle-halucp — yaGPC2 `halucp.c` + `gpcops.c` → Rust (ragc #48 row 13, batch sw-149)

## Recon verdict

`yaShuttle/yaGPC2/src/halucp.c` (2354 LoC) is the HAL/S User Control
Program layer: it intercepts the OUT/IN/CTRL trap addresses (0x0111 /
0x0112 / 0x0140 in practice) and a subset of SVC codes, formats WRITE
fields (IOUT/HOUT/EOUT/DOUT/COUT/BOUT), consumes READ fields with
SKIP/COLUMN/TAB positioning, and owns halt/EOF/ON-ERROR bookkeeping.
`gpcops.c` (262 LoC) is a thin `GpcEngine` ops vtable whose only
deterministic content is `yagpc2_engine()`'s post-step status priority
over `HalUCP` flags plus default I/O callbacks — ported alongside.

Headless-testable: YES, with the same mini-CPU + stub tier the fleet
used for other yaShuttle ports. The scheduler-owned SVC family
(SCHEDULE/WAIT/CANCEL/TERMINATE/RESERVE/RELEASE), CLOCKTIME/DATE
(wall-clock) and PRIO are deliberately out of tier — they need
`Scheduler`/timer/symbol-table instances this crate cannot instantiate;
the port returns "passed" for them exactly as stock does when
`svcEnabled` gates them out, and goldens pin the pass-through.

## Differential tier

`oracle/build.sh` compiles the **stock** `halucp.c` (verbatim copy in
`oracle/stock/`, sha256-pinned below) plus the real stock support tier
(`mcm.c regmem.c util.c floatIBM.c ebcdic.c schedule.c` from the
READ-ONLY source tree) and links `oracle/probe.c` + `oracle/stubs.c`.
`gpcops.c` is additionally compile-checked verbatim (its statics are
uncallable from outside; the probe's `STATUS` command mirrors the
documented 3-step priority, and the port is pinned by that mirror plus
the `gpcops.rs` unit test).

`oracle/probe.c` is a line-oriented UCP command driver (SET/MEM/CTRL/
OUT/IN/INPUT/INPUT_EOF/SVC/FLUSH*/CHMODE/CHSTAT/DUMP/STATE/STATUS/…).
`src/stream.rs` is the byte-exact Rust twin of that driver over the
ported core, so a golden is a pure stdout byte-diff.

    stock halucp.c  5297c87dd695a736c0b38157d42c64665211ad7de4be238af04d493044d94156
    stock halucp.h  dc4e516e0f13e7c0c9ec3171f580e50643aa606ab42eb5c4a5b607baefe7feb8
    stock gpcops.c  f58c806bca7404a15868d229a718faf78d72e1282c6e48346e0539a0d82316db
    stock yaGpcIntegration.h  444ba03d6e81b97fc5834024be672faf4b836d1c3b19b2fc59ba4dccc52a6821

Stub justifications (`oracle/stubs.c`): `cpu_r`/`cpu_f`/`cpu_g_expand`
are the stock one-liners/decode copied verbatim; `cpu_dump_nia_ring` is
a no-op because the stock body early-returns unless `niaRingFilled >= 2`
and the probe never executes instructions; `symtable_get_symtype` → NULL
because `halucp_init_from_symbols` (symbol tier) is never called.

### Goldens (7, hard 0-diff; regenerate with `oracle/gen_goldens.sh`)

| fixture | pins |
|---|---|
| write_basic | first-WRITE deferral, 5-blank separators, IOUT 11-col pad (neg/INT_MAX/0), HOUT negative, EOUT 2.0/0/-80, DOUT 0.0625 + zero short form, unknown-iocode text, COLUMN abs (fwd/back), TAB rel (+/-clamp), SKIP(2)/SKIP(3) deferred vs positioned, unpaged COUT 'A''B' quoting, BOUT spaced-bits paged vs quoted unpaged, NOTIFY line-merge |
| write_paging | page turn `lineNumber > linesPerPage` → form feed, PAGE(n) immediate vs deferred, LINE wrap-around delta, LW-override 8-col char wrap, unpaged LINE-upward clamp |
| read_delim | IIN/HIN/EIN/BIN/CIN extraction, doubled-apostrophe quoted CIN, maxLen clamp, null field leaves iobuf, `;` terminator kills rest of statement + fresh IOINIT clears it, READALL raw column slice, BIT illegal-char zero+error, trailing-separator consumption |
| read_positioning | SKIP(0)+COLUMN(n) re-read idiom, TAB on READ, COLUMN beyond not-yet-buffered (retry on provide_input), rewind-COLUMN continues, EOF-no-handler: buffered-line flush + wait-state + svcTrapped, INPUT/INPUT_EOF no-op when not waiting |
| svc_errors | SEND ERROR group-4 table (5/68), user-defined group 6:6 NOT borrowing group-4 text, one-shot STATUS 1005→0, ERRGRP/ERRNUM→R5 packing, SIGNAL/SET/RESET event bit, RUNTIME→FP0 IBM DP, trap_svc_error/svcEnabled gates, unknown-SVC pass, SVC-0x0015 HALT idempotence |
| onerror_dispatch | EOF (10:5) never dispatches regardless of FIXV (tagField/grpField overlap + scan offsets), catch-all FIXV likewise inert, group-0/group-15 frames untouched, SCAL-unwind scanner arms byte-identical |
| modes_validation | CHMODE defaults + paged/unpaged words + first-IN unpaged default, iocode_type_name table, validate_input all branches (BIN charset, IIN 32-bit range, HIN 16-bit, float strtod-prefix, CIN always-OK, unknown iocode), ascii-iobuf mode ('"'↔0x00, '_'↔0x16, out-of-range→'.') |

## Port map

| stock | port |
|---|---|
| halucp.c state (`HalUCP` struct, 256-slot per-channel arrays) | `halucp.rs::HalUcp` (fixed arrays, event Vec instead of callbacks) |
| `hal_output/hal_control/hal_input` trap handlers | `check_trap/is_trap_addr` + `handle_output/handle_control/handle_input` |
| field format chain (`format_num`, `format_scalar`, `detect_format`, `write_char_string`, BOUT bits) | `halucp.rs` private fns, byte-for-byte |
| READ side (`read_char_string`, `write_input_value`, `apply_read_positioning`, deferred positions) | `halucp.rs` `provide_input`/`apply_read_positioning` |
| `halucp_handle_svc` handled subset | `handle_svc` (0x02/0x03/0x04/0x05/0x0b/0x0c/0x0d/0x0e/0x14/0x15/0x16/0x17/0x19/0x1c/0x25/0x26/0x27/0x29/0x31 + ERRGRP/ERRNUM); scheduler family → `false` (see Recon) |
| mcm/regmem/util/floatIBM/ebcdic support tier | `cpu.rs::Mem`, `cpu.rs::Psw` (DESC1/DESC2 masks computed exactly as `make_field_desc`), `floatibm.rs`, `ebcdic.rs` (tables generated + spot-asserted) |
| gpcops.c `yagpc2_engine` status priority + `GPC_ENGINE_*` codes | `gpcops.rs::engine_status` + `GpcEngineStatus` wire codes |
| `halucp_validate_input`, `halucp_iocode_type_name`, `svc_error_group_name/message` | same names, `halucp.rs` |

## Stock quirks pinned (each is asserted by a golden or unit test)

1. **PSW wait bit is bit 17 of PSW2** (`shift = 32 - lastIndexOf('w') - 1`),
   *not* the obvious bit — a probe that skips `psw_init` silently turns
   every PSW field op into a no-op (mask 0), which is how the fleet's
   first smoke run "lost" the halt state. Descriptor semantics ported
   verbatim (`make_field_desc` loop with u32 wrap).
2. **group-4 error table is group 4 only** (USA003090 App. C). Groups
   ≠ 4 print `GROUP n` / `USER-DEFINED ERROR` — applying the table
   broadly misreports `AIBGPCLO.hal:630`'s `SEND ERROR$(6:6)` as the
   EXP-overflow text. Pinned by `onerror`/`svc_errors` goldens +
   `error_tables_stock`.
3. **Error 4:8's message embeds raw bytes `0xCE 0xA0`** = uppercase Π
   (a lowercase-π intent), carried as raw UTF-8 through both C strings
   and the Rust literal.
4. **ON ERROR direct dispatch is unreachable for EOF** — `match_error`
   tests `fixv & 0x3F` as group while `tagField = fixv & 0xF` overlaps
   its low nibble, so tag 0/0xF only ever coexist with group 0/15; EOF
   (10:5) and ordinary RUNTIME groups never dispatch. Whatever stock's
   FIXV comment intends, the ported scanner is byte-identical on all
   four arms (direct, catch-all, ignore-event, SCAL unwind).
5. **`mcm_set16` does NOT mask addresses** (get masks `0x7FFFF`), OOB
   writes are silently dropped, and `psw_get_nia`'s expanded form is
   `(bsr << 15) | (nia16 & 0x7FFF)`.
6. **`fibm_ssign` treats zero as negative** (`x <= 0` sets the sign
   byte) — kept.
7. **EBCDIC `'` is 0x7D**, and the ASCII→EBCDIC table's duplicate `.`
   row resolves to 0x4B (last-wins) while `|` is 0x6A.
8. **First WRITE per statement is deferred** (`deferred` position,
   `hasWrittenBefore` forced new line), TAB is *relative* (pre-advance
   column when leading) while COLUMN is *absolute* (USA003087 §12.4
   rules 2/3), SKIP(0) means "stay" (no reset) on READ re-reads.
9. **Semicolon terminates a READ statement** — remaining arguments are
   skipped until the next IOINIT clears `readTerminated`.
10. **EOF-without-handler flushes every channel's buffered line before
    reporting**, sets wait-state + `svcTrapped` + `haltedOnUnhandledEof`
    — the sole discriminator between `HALTED_UNHANDLED_EOF` (-2) and
    `HALTED_NORMAL` (-1) in gpcops status.
11. **gpcops priority**: fresh `sendErrorPending` wins over wait-state
    (one-shot, consumed) → `1000+errNum`; wait-state → halt; svcTrapped
    without wait → `ERROR_UNHANDLED_TRAP` (-5). Probe STATUS mirrors it.
12. `svcEnabled=false` by default for PASS-loaded images (FPMSET/FPMRESET/
    FPMSDERR code collision, TPSASOP 0x58) — gate pinned.

## Poison matrix (`scripts/poison.py`, 17 mutants) — 17/17 killed

Every mutation of sep-width / iout-width / EOUT exponent pad / page-break
comparison / COLUMN off-by-one / READ TAB delta / SKIP(0) / LINE-wrap
delta / semicolon gate / group-4 table gate / fibm ssign / fibm exp %4 /
mem16 mask / PSW wait bit / EBCDIC row swap / status one-shot consume /
status precedence must exit `rc=101`. Results appended to
`~/.hermes/cache/scratch/logs/sw149_poison.log`. Run 2026-12-14:
**kills 17/17, no survivors** (two early survivors — `fibm-exp-mod`
and `read-tab-rel` — were coverage gaps, fixed by adding the EIN 0.25
`%4` arm and an applied SKIP(0)+TAB(3) read block to the fixtures;
`iout-width` and `fibm-ssign` were re-anchored after proving the
original single-line mutations semantically equivalent).

## Verify

    source ~/.cargo/env
    cd yashuttle-halucp && oracle/build.sh          # stock probe
    cargo test                                       # 7 goldens + 3 unit pins
    python3 scripts/poison.py                        # 17/17 rc=101

# DECK-PLAN — cpu-instr-exec seam registration + fixture replayability map

ragc #48 row 13, batch sw-150. Analysis-only brief for the in-flight
`yashuttle-cpucore` (branch `sw-150-cpucore`) so its seam plugs into this
harness with no reshaping on either side. All numbers below were parsed
from the stock tree and the committed fixtures, not recalled.

## 1. Deck/golden contract — what each golden pins, and what the exec seam must produce to match

The harness (`src/lib.rs`) is shape-agnostic: `replay(name, fixtures_dir)`
returns `Vec<String>`; `diff_lines` byte-compares against the committed
golden (trailing newline dropped); `run_all` prints one fixed-format line
per deck. An exec deck "lights up" only if it satisfies the same contract:

1. **One deterministic line per fixture unit**, deck order = fixture
   order, no timestamps/paths — same as every deck below.
2. **Positive content**: golden lines carry the *produced* values (the
   ea goldens print `EA <i> <ea> R M P <psw1> <psw2>` per fixture; an
   all-OK/silent format is vacuous and would pass mutant-free).
3. **Golden = stock C oracle stdout**, harvested by `oracle/build.sh`
   from a verbatim-stock probe; the Rust side never writes goldens.
4. Line counts and PASS text are pinned twice more: `report.golden`
   (harness stdout, including the stub line) and poison.py mutants that
   break the pass/stub counters. Both change the day the stub goes away —
   see §4 checklist.

| deck | seam (held crate) | golden grammar | lines |
|---|---|---|---|
| decode | `yashuttle_decode::decode_line(hw1, hw2)` | `Mnemo fields…` / `UNDEFINED` per `hw1 hw2` pair | 4620 |
| ea | `yashuttle_cpuea::trace::trace_ea` | `EA <i> <ea> <R M P diffs> <psw1> <psw2>` | 4000 |
| ea16 | `trace_ea16` | same grammar, 16-bit path | 4000 |
| expand | `trace_expand` | expansion result per `(ea, bsr/dsr)` | 500 |
| expanddse | `trace_expanddse` | result per `(ea, bsr/dsr, dseVal)` | 500 |
| shift | `trace_shift` | `shiftCnt(hw1)` result | 500 |
| ccarith | `trace_ccarith` | `cc(v1, v2)` per value pair | 2140 |
| cclogical | `trace_cclogical` | cc + result, 5 cases = whole stock section | 5 |
| **cpu-instr-exec** | **cpucore seam (stub today)** | **one state line per fixture: the post-exec diffs + psw the Rust machine produced** | cpucore's pick, §4 |

What the stub must therefore produce per fixture: the resulting register
diffs, memory diffs, and post psw1/psw2 — exactly the fields stock
compares — rendered on one stable line. Anything that digests
`(hw1, hw2, EXEC_BASELINE) -> produced state` fits.

## 2. `test/cpu_instr_exec_fixtures.h` inventory (stock tree, read-only)

* **135 `ExecFixtureSet`s** (`EXEC_FIXTURE_SETS[135]`, one array per
  wired mnemonic, names `"A".."ZRB"`), **39,700 `ExecFixture` cases**
  (267–300 per set; 39,698 distinct `(hw1,hw2)`), **111,441 checks**
  (per fixture: `regDiffCount + memDiffCount + 2` psw words — parsed and
  summed here, matches the driver's "All 111441 checks pass").
  22,676 fixtures carry ≥1 reg/mem diff; the rest assert PSW-only or
  genuine no-ops.
* **Input shape: single instruction, one fixed machine state — not a
  stream.** Each case is encoded words `(hw1, hw2)` run against the same
  `EXEC_BASELINE`: `regs[3][9] u32` (GPR+FPR banks), `dse[3][4]`,
  `mem[4096] u16` tracked window (everything past it zeroed by
  `load_baseline`), `psw1`, `psw2`. Stock driver reloads the baseline
  **per fixture** (`test_cpu_instr_exec.c:213`), calls
  `instr_decode(hw1,hw2)->desc->e(&cpu,&v)` directly — no fetch, NIA, or
  interrupt path.
* Expected output: sparse diffs `regDiff[≤12] {bank,idx,val}`,
  `memDiff[≤24] {addr,val}`, plus full post `psw1After/psw2After`.
* 10 directed cases live in the driver, not the header: 8 MVS orderings
  + 2 multiply-overflow (mask 0/1). The CVFX set carries a hand-patched
  `psw1After` correction (69 entries) that regeneration silently
  reverts — the golden generator must re-apply it or re-verify against
  yaGPC2's fixed `exec_CVFX` (header comment, 2026-08-01/09-22).
* `EXEC_BASELINE` ≠ `CPU_BASELINE` in `cpu_ea_fixtures.h` (all banks,
  DSEs, mem, PSW differ) — the two fixture families share no state and
  cannot cross-replay.

## 3. Replayability table — decks vs `cpu_instr_exec_fixtures.h`

| deck | input the deck actually needs | present in exec header? | verdict |
|---|---|---|---|
| decode | 4620 `(hw1,hw2)` pairs incl. UNDEFINED encodings | pairs exist but corpus overlap is **2/4620**; exec header holds only the 135 wired mnemonics, no invalid encodings, no decode expectations | **NOT replayable** — stays on `cpu_instr_decode_fixtures.h` (owner: `yashuttle-decode`) |
| ea / ea16 | `VOpts` operand tuples (X2/B2/D2/I1-2, ia/ii) + `CPU_BASELINE` + EA-result echo | no — ExecFixture carries only encoded words; wrong baseline; EA value never exposed | **blocked** — own header already; owner `yashuttle-cpuea` |
| expand / expanddse | `(ea, bsr/dsr[, dseVal])` + baseline mem/DSV | no | **blocked** — `yashuttle-cpuea` |
| shift | `hw1` + `shiftCnt` expectation | `hw1` present, expectation absent | **blocked** — `yashuttle-cpuea` |
| ccarith / cclogical | raw value pairs `(v1,v2)`, pure-function expectations | no — values are register contents, not instruction words | **blocked** — `yashuttle-cpuea` |
| **cpu-instr-exec** | `(hw1,hw2)` + `EXEC_BASELINE` full machine seed + diff/psw expectations | **exactly its contents** | **replayable — this is the stub's deck** |

Direction of the state problem: the exec deck *has* the full-machine
state the exec path needs (banked regs, DSE, mem window, PSW — which
cpucore's `chk=` load path already models), while the eight sub-unit
decks are blocked **not** for lack of state but because their inputs are
decoded-operand tuples and pure-function values the exec header simply
doesn't carry. cpucore must NOT re-drive the 8 green decks; they stay on
their held seams. Net: **1 of 9 decks replayable from this header;
0 of 8 existing decks move.**

## 4. Seam registration API — cpucore's existing shape already fits

cpucore's public seam is `pub fn run_fixture(lines: &[String]) ->
Vec<String>` (`yashuttle-cpucore::trace`): probe-transcript lines in,
golden lines out, `tests/golden_cpucore.rs` diffs the `T `-prefixed
state lines. That is already the harness shape (`Vec<String>` in,
`Vec<String>` out) — register it verbatim, zero new types:

```rust
// Cargo.toml (cputest):
yashuttle-cpucore = { path = "../yashuttle-cpucore" }

// src/lib.rs — DECKS entry replacing the stub:
Deck { name: "cpu-instr-exec",
       input:  "instr_stream.txt",        // cpucore scenario transcript
       golden: "instr_stream.golden",     // stock probe stdout
       stub: None },

// replay() arm (direct fit — no split(), no parse):
"cpu-instr-exec" => Ok(yashuttle_cpucore::trace::run_fixture(&lines)
    .into_iter().filter(|l| l.starts_with("T ")).collect()),
```

Data layout of the two files (cpucore's formats, verbatim — cputest adds
no schema):

* `tests/fixtures/instr_stream.txt` — cpucore probe transcript: `#D`
  directives (`MEM`/`PSW`/`NIA`/`STEP`…), and per the 135 sets a
  `#D HARVEST <MNEM> base n skip` block whose echoed `MEM` lines plant
  the real fixture `(hw1,hw2)` halfwords into store (same mechanism as
  the existing `instr_stream` fixture), each block followed by `#D STEP`
  + its `E step` payload. One STEP per fixture = one fetch/decode/exec
  cycle; the generator re-emits the `EXEC_BASELINE` `MEM`/`PSW`
  directives between steps to keep the per-fixture reload isolation
  stock has. Deck granularity (all 39,700 vs a bounded per-set sample +
  the 10 directed cases) is cpucore's call — the harness is line-count
  agnostic. Per step the wire already carries everything §1 asks for:
  the `E step` line (`dfail incr len dur nia psw hw pend ic chk vecs
  sig` + `R/S/M` diff pairs) and the `T` line (full post-step machine
  state — the line `golden_cpucore.rs` byte-diffs).
* `tests/golden/instr_stream.golden` — the stock probe's stdout for the
  same transcript (golden = stock output by construction, house
  pattern); harvest writes it pre-filtered to `T ` lines so both sides
  of `diff_lines` match the arm's filter.

Reference layout for a narrower per-fixture variant
`fn exec_fixture(b: &ExecBaseline, hw1: u32, hw2: u32) -> ExecOutcome`
with `ExecBaseline { regs: [[u32;9];3], dse: [[u32;4];3], mem:
[u16;4096], psw1: u32, psw2: u32 }`, `ExecOutcome { reg_diffs:
Vec<(u8,u8,u32)>, mem_diffs: Vec<(u32,u16)>, psw1: u32, psw2: u32 }`
(field-for-field mirror of the C structs): **not recommended** — it
duplicates state seeding cpucore's directive engine already owns.

Registration checklist the day cpucore lands:

1. \*cpucore: scenario generator + stock probe run for the exec deck
   (135 HARVEST blocks; re-apply the CVFX `psw1After` correction; add
   MVS/overflow directed cases as directives); commit deck + golden here.
2. Cargo.toml + lib.rs edits above (delete the stub `Some(msg)`).
3. Re-harvest `tests/golden/report.golden`: the STUB line becomes
   `cpu-instr-exec PASS  <n> lines byte-identical`, summary becomes
   `decks: 9/9 replayed byte-identical, 0 stub, 0 failed`.
4. `scripts/poison.py`: the stub-counter mutants require a stub deck to
   exist — re-anchor them (e.g. inject a synthetic stub `Deck` in the
   mutant, or retarget to pass-counter arithmetic) and rerun the sweep;
   report the new mutant count in NOTES.
5. NOTES.md deck table + verdict updated; `[workspace]` stanza merge
   note extended to the third sibling crate path.

Scope flag for the parent: this crate's stub text says "awaits the
cpucore port of cpu_instr.c", while cpucore's NOTES assigns the decode
table + 135 exec bodies to `yashuttle-decode`'s private exec seam (the
port replays *observable effects* through the oracle). Nothing here
cares which crate exports the seam — cputest needs exactly one
`run_fixture`-shaped public fn from whichever crate owns the exec path;
confirm the exporter at merge time and rename the Cargo dep only.

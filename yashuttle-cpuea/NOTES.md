# yashuttle-cpuea — yaGPC2 CPU effective-address tier recon + port notes (ragc #48 row 13, sw-149)

## Recon verdict: PORT (EA path is headless-co-runnable in C; exec-opcode bodies are NOT this tier)

`yaGPC2/src/cpu.c` (1989 LoC) splits cleanly: the addressing tier
(`cpu_g_ea`, `cpu_g_ea_16`, `cpu_g_expand`, `cpu_g_expand_dse`,
`cpu_g_shift_cnt`, `computeCC*`, the `g/s_eaf/eah` operand accessors) needs
only `regmem/mcm/membus/util/envcache` + link stubs for `instr_decode`,
`instr_time_*` and the five `iop_*` entry points — exactly the stub set the
stock harness `test/test_cpu_ea.c` already uses. The oracle therefore links
VERBATIM stock sources; only the driver + stubs are ours (precedent:
pultorak-rs / universe-rs, sw-148).

Fixture corpus: stock `test/cpu_ea_fixtures.h` (generated from the CoffeeScript
reference by `gen_cpu_ea_fixtures.cjs`; node is present in this env but was
NOT needed — we consume the committed .h directly). 11,645 fixture entries:
EA_FIXTURES 4000 + EA16_FIXTURES 4000 + EXPAND 500 + EXPAND_DSE 500 +
SHIFTCNT 500 + CCARITH 2140 + CCLOGICAL 5.

**Scope cut (per assignment):** the 65536-entry decode table and the
`cpu_instr.c` exec bodies stay with the decode-table agent — this crate's
decode input is the fixture `VOpts` bag (niaIncr/opType/addrWidth/indexWidth/
I/d/b/idx/ia/ii) fed straight into the ported `cpu_g_ea`/`cpu_g_ea_16`, i.e.
"instruction exec on already-decoded operands". The committed
`test/cpu_instr_exec_fixtures.h` hw1/hw2 traces exercise `instr_decode` +
`exec_*` and are consumed by that tier, not here; our operand-exec surface is
the addressing half: g_eaf/g_eah/s_eaf/s_eah (fullword/halfword operand
access incl. store-protect refusal → program check 0007 latch) and
add/sub_fixed (carry + fixed-overflow 0004 latch).

## Port

`yashuttle-cpuea` — `#![forbid(unsafe_code)]`, std-only, no deps:

* `pb.rs` — util.c PackedBits subset: per-field mask/shift build, get/set.
* `regmem.rs` — Register (u32 cell), RegisterFile (9 slots, dse[8]), PSW1/2
  field accessors over the verbatim DESC1/DESC2 descriptors.
* `mem.rs` — MCM/MemoryBus: 0x80000-halfword BE storage, 19-bit mcm mask,
  bus addrMask, silent-drop of out-of-range writes, store-protect gating,
  plus a `touched` ledger so register/memory diffs can be taken without
  rescanning 1 MB per fixture.
* `cpu.rs` — the EA tier port itself (g_ea, g_ea_16, expand, expand_dse,
  shift_cnt, computeCC*, add/sub_fixed, g/s_eaf/eah, store_hw/fw).
* `trace.rs` + `tests/golden_cpu_ea.rs` — fixture-driven byte-goldens.

## Goldens (tests/golden/, generated now by oracle/probe.c)

`probe emit` dumps the fixture INPUTS (`tests/fixtures/*.in`, committed) so
the Rust side consumes plain numbers instead of parsing C initializers;
`probe trace <section>` prints the trace over verbatim stock code — that
output, committed under `tests/golden/`, IS the expectation (the gpc-derived
expectations inside the fixture .h itself are partly superseded; see quirks
below, so we deliberately do not assert against them).

| golden | section | lines |
|---|---|---|
| `ea.golden` | `cpu_g_ea` over EA_FIXTURES (+reg/mem diffs +PSW) | 4000 |
| `ea16.golden` | `cpu_g_ea_16` (+reg/mem diffs) | 4000 |
| `expand.golden` | `cpu_g_expand` | 500 |
| `expanddse.golden` | `cpu_g_expand_dse` | 500 |
| `shift.golden` | `cpu_g_shift_cnt` | 500 |
| `ccarith.golden` | `computeCCarith` | 2140 |
| `cclogical.golden` | `computeCClogical` | 5 |

8 tests = 7 byte-goldens + 1 self-pinned quirk test
(`auto_index_writeback_onto_register_not_ea`). All 8 pass; 11,645 golden
trace lines compared byte-for-byte.

Regenerate: `sh oracle/build.sh && (cd oracle && env -i ./probe emit
../tests/fixtures && for s in ea ea16 expand expanddse shift ccarith
cclogical; do env -i ./probe trace $s > ../tests/golden/$s.golden; done)`
(`env -i` matters: the stock code reads YAGPC_* env switches).

## Stock quirks pinned (all proven by the goldens)

* **AP-101S fullword bit-15 rule.** SRS fullword EAs do NOT mask bit 15
  (cpu.c:1028 block comment: the AP-101 C/M "even boundary" rule was
  explicitly superseded). 266 of the gpc-derived fixture expectations
  encode the OLD C/M rule and are wrong against stock cpu.c — another
  reason the golden is stock's own output, not the .h expectations.
* **Sector-0 pointer defect is FIXED in stock, not in the fixtures.**
  Fullword-indirect with index: the pointer's own bit 15 decides whether
  any sector is applied at all (Sec 2.9, cpu.c:899 block); gpc-derived
  fixtures shift the sector on unconditionally (~62 entries).
* **RS B2=11 direct EA is STILL expanded** (cpu.c:982 "SUPERSEDED"
  block): the displacement is the 16-bit address, Figure 2-18 expands it
  via DSR like any other.
* **Auto-index write-back hits the index register's OWN MS-16 address
  field** with the raw (un-aligned) bits — not the EA, no `pea` folded in
  (cpu.c:808). Pinned by a dedicated test on top of the goldens.
* **Auto storage-modification ordering:** the access uses the pointer as
  it stands; `(addr+modifier, modifier)` replaces the pointer only after
  the EA is formed (Figure 2-15 step 6).
* **Double-indirect CB/CD side effects:** only when the pointer's C=1 do
  cd/cb write DSR/BSR — visible in the EA golden's `P psw1 psw2` columns.
* **Figure 2-15 16-bit addition keeps bit 15:** `(address16 + regx) &
  0xffff` carries INTO the expand decision (masking to 15 bits first was
  a stock bug fixed upstream; we pin the fixed shape).
* **`RegisterFile` allocates num+1 registers** (CoffeeScript inclusive-range
  quirk; 9 general regs visible, R8 slot real).
* **DSE indexing is `baseReg & 7` on the CURRENT reg-set bank** (8 slots —
  stock header comment about a 4-slot bug describes the already-fixed
  version; we port current behavior and pin it in NOTES because the
  comment invites re-introducing the bug).
* **PSW_DESC2 is 32 chars** (16 i's): the historical 34-char gpc descriptor
  shifted every field from 'r' by two bits (reg-set reads PSW2 bit 44 —
  stock is right, gpc was wrong).
* **C unsigned wrap:** `ic16 - pea` underflows; the Rust port wraps
  explicitly (`wrapping_sub`) — a debug-build panic on the very first
  fixture run pinned this against the oracle.

## Poison recipe (per scripts/sw142_poison.py precedent)

Mutations into `src/` (python str.replace, first occurrence), each MUST turn
a golden red; restore via `git checkout -- src/`. Run 2026-12-14 in this
worktree, results in the commit log / `logs/sw149_poison.log` hereafter:

| # | mutation | expected killer |
|---|---|---|
| P01 `ic16.wrapping_sub(pea)` → `wrapping_add` | ea |
| P02 drop expand on RS B2=11 direct EA (`g_expand(pea,..)` → `pea`) | ea |
| P03 `has_dse = .. && b != 3` → `has_dse = false` | ea |
| P04 XC polarity flip in double-indirect `ea16` sum | ea |
| P05 `eff_dsr = if c == 0 {ptr_dsr} else {psw.dsr}` → `psw.dsr()` | ea |
| P06 index alignment `index_width - 1` → `addr_width - 1` | ea, ea16 |
| P07 auto-index write-back from `ea16` (the old gpc bug) | ea, ea16 |
| P08 CC arith `s1 < s2` → `s1 > s2` (retargeted: `<`→`<=` is an EQUIVALENT mutant — unreachable, `==` caught first) | ccarith |
| P09 `g_expand` DSR/BSR arms swapped | expand, expanddse, ea |
| P10 drop `& 0xffff` on the g_ea_16 indexed-indirect sum (retargeted: the SRS-tail mask is DEAD vs this corpus — max base+disp = 65405 over all 4000 ea16 fixtures — dropping it legitimately survives) | ea16 |
| P11 `compute_cc_logical` arms swapped | cclogical |
| P12 `ins_bits > 55` → `> 54` | shift |
| P13 pb field shift from first-match instead of rightmost match | expand, expanddse, ea |
| P14 `get32` mask `0x7fffe` → `0x7ffff` | ea (auto-mod pointer reads) |

Run `bash oracle/poison.sh` from the crate root → **14/14 KILLED**
(`logs/sw149_poison.log`, 2026-12-14).

## 2026-12-15 harness P0 rebuild (#48, fix/harness-p0)

- `oracle/poison.sh` replaced by `oracle/poison.py` (same 14 mutants,
  models-io2 house template). The shell: /tmp/poison_backup.$$ restore only
  on the happy path, no timeout, fixed shared default log. Python:
  scratch-copy isolation (zero live-checkout writes), timeout 600 s +
  killpg (hang = KILLED), baseline gate, name filter + zero-selection
  guard (exit 2), unique per-run log `logs/sw155_poison_cpuea.<pid>.log`
  (POISON_LOG= override kept). P06 keeps replace-first semantics (anchor
  legitimately matches 8 sites; pre-flight pins presence, first = g_ea).
- Proof: full sweep 14/14 KILLED rc=0 (logs/sw155_poison_cpuea.2960966.log);
  tracked-file dirty probe: zero checkout changes during+after.

## 2026-12-15 harness v4 alignment (#48 hygiene, fix/poison-harness-sh2py)

- Anchor pre-flight tightened to EXACTLY-ONCE (==1, was >=1). P06/P07
  bare anchors matched 8/2 sites (replace-first hit g_ea); both now carry
  pinned two-line anchors onto the same g_ea sites — mutant semantics
  unchanged, wrong-site mutation now impossible.
- Summary line is the v4 house format
  `N/M killed (+K proven-equivalent expected survivors)`, log terminated
  by DONE.
- Proof: full sweep 14/14 KILLED rc=0
  (logs/sw155_poison_cpuea.3888978.log); live checkout untouched during+after.

## Cargo note

Root `Cargo.toml` untouched (fleet rule): the crate carries a temporary
standalone `[workspace]` stanza so `cargo test` runs pre-merge — DELETE it
when the parent adds `"yashuttle-cpuea"` to root members.

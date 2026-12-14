# yashuttle-bus — yaGPC2 shared-memory backbone tier recon + port notes (ragc #48 row 13, sw-150)

## Recon verdict: PORT (mcm is link-mandatory for every tier; this crate is that backbone)

Recon (yashuttle-RECON/NOTES.md) flags `mcm` 122 + `membus` 152 LoC as
"not in ledger but link-mandatory" — `IOP_TEST_DEPS` in the stock Makefile
proves every tier from timing up links them. This crate ports the whole
shared-memory surface:

| stock file | LoC | Rust | what |
|---|---|---|---|
| src/mcm.c/h | 77+45 | `src/mcm.rs` | EPCM core memory: BE halfword storage, store-protect array |
| src/membus.c/h | 108+44 | `src/membus.rs` | MemoryBus: addrMask view + PSA must-not-protect rules |
| src/regmem.c/h | 234+107 | `src/regmem.rs` | Register / RegisterFile / ProgramStatusWord |
| src/util.c/h | 157+67 | `src/pb.rs` | PackedBits descriptor DSL (full port, incl. decode-tier half) |
| src/envcache.c/h | — | (oracle link only) | memoised getenv; Rust needs no equivalent |

Scope calls per assignment:
* **cpuea (sw-149) overlap**: cpuea privately vendored the same stock
  sources into its own `oracle/stock/` and ported *subsets* in-crate
  (`mem.rs` masks on `set16`, which stock does NOT — see quirks; no PSA
  rules, no load16). Those ports are `pub(crate)`-private to cpuea's
  co-run harness; nothing here depends on them and nothing here re-ports
  the EA path (`cpu.c` addressing stays cpuea's). This crate is the
  canonical, contract-complete port of the four files above.
* **run.c dispatch glue: SKIPPED.** Grepped every `membus_*/mcm_*` call
  site in run.c: they are scattered through the batch-runner's own
  internals (watchpoint snapshots, sync-window pacing, debugger peeks),
  not a separable dispatch layer; recon already EVIDENCE-SKIPs run.c
  ("co-run drives the stock binary itself"). Nothing small to lift.
* **util.c FULL port here** (not just "leftovers"): cpuea's `pb.rs` is a
  PSW-field subset, and the fixture deck `test/packedbits_fixtures.h`
  (216 descriptors covering cpu/BCE/MSC instruction sets) demands the
  whole descriptor half anyway. The decode tier may later depend on this
  crate instead of its own copy.

## Oracle (stock C is truth; two-level chain per RECON headline)

`oracle/stock/` holds VERBATIM copies of the five module pairs plus the
three stock fixture decks from `yaGPC2/test/` (mcm_membus_fixtures.h
458+11+25, regmem_fixtures.h 15+128+32+308+132, packedbits_fixtures.h
216) — those decks were themselves harvested from the CoffeeScript `gpc`
reference by the stock `gen_*.cjs` scripts, so pinning the stock C output
keeps the JS chain one hop away. `oracle/probe.c` links them with driver
logic mirrored 1:1 from the stock harnesses `test/test_mcm_membus.c`,
`test/test_regmem.c`, `test/test_packedbits.c` (same baselines: 4096-word
test MCM, 0x40000-word bus MCM, RegisterFile(8)).

Build: `sh oracle/build.sh` (gcc -O2 -w, links stock mcm/membus/regmem/
util/envcache). Run **under `env -i`** (stock reads YAGPC_* switches; the
PROTSET trace in membus_set_store_protect prints pointer deltas to stderr
— never enabled in the goldens).

Regenerate everything:
```
sh oracle/build.sh && (cd oracle && env -i ./probe emit ../tests/fixtures &&
  for s in mcm prot load bus busprot busload reg psw pb edge; do
    env -i ./probe trace $s > ../tests/golden/$s.golden; done)
```

## Goldens (tests/golden/, committed; replayed by tests/golden_bus.rs)

| golden | section | lines | stock-vs-fixture EXP |
|---|---|---|---|
| mcm.golden | MCM_FIXTURES | 459 | 458/458 |
| prot.golden | PROTECT_FIXTURES | 12 | 11/11 |
| load.golden | mcm_load16 | 26 | 25/25 |
| bus.golden | BUS_FIXTURES | 329 | 328/328 |
| busprot.golden | BUS_PROT_FIXTURES | 4 | **1/3** |
| busload.golden | membus_load16 | 15 | 14/14 |
| reg.golden | Register/bit/DSE | 432 | 431/431 |
| psw.golden | PSW getters+setters | 441 | 440/440 |
| pb.golden | PB_FIXTURES | 217 | 216/216 |
| edge.golden | our op list | 144 | — (no stock expectations) |

10 tests, 2078 golden lines, byte-compared in `tests/golden_bus.rs`
(10/10 pass). **busprot 1/3** is the one place stock C deliberately
disagrees with the gpc-derived fixture expectations: the three
BUS_PROT addrs are PSA locations (0..7 family), and stock membus.c
*refuses* to protect them (the PoO 2.5.2 hardware rule added after the
HANDOFF-OPS9 incident) while the hand-generated deck still expects
prot=ok=false+prot=1 semantics from the pre-PSA model. The golden is
what stock prints (cpuea precedent: gpc-derived expectations are
advisory, the C is truth); the EXP line pins the disagreement itself.

## Stock quirks pinned (each with its kill or fixture)

1. **get-masks / set-do-NOT-mask.** `mcm_get16` masks `& 0x7ffff` and
   `mcm_get32` masks `& 0x7fffe` (odd addr rounds DOWN); `mcm_set16`/
   `mcm_set32` do NOT mask at all — past-the-end writes are silently
   DROPPED and still return `true` (mcm.c:47-61, JS TypedArray contract).
   edge.golden pins all four behaviours incl. `set16(0x80000)->true,
   get16(0x80000)->hw0`. cpuea's private mem.rs masks on set; this crate
   is the faithful one.
2. **set32 is all-or-nothing on store-protect**: both halfword bits are
   tested BEFORE either half is written (prot.golden `b` branch).
3. **Bus addrMask = totalHWCount-1 is a size mask, not a power-of-2
   wrap.** The real 0x40000-word MCM makes it all-ones, but a 3-word MCM
   gets mask 5 and `addr 2 -> 2 & 5 = 0` (edge.golden `bus 3` dump).
4. **PSA must-not-protect** (membus.c:62-77): hw<=7, 0xA4-0xA5,
   0xB0-0xB1, 0xC0-0x102, 0x104-0x13F, and eleven 4-hw old-PSW blocks;
   applied AFTER the bus mask, only when v=true. Full boundary sweep
   (±1 every range edge, every old-PSW block at +0/+3/+4) in edge.golden.
5. **Protect-array bound**: `mcm_set_store_protect` is a guarded no-op
   at/past `wordCount*2` (edge `pset 6 1` on a 3-word MCM).
6. **load16**: bypasses protect; odd byteLen floors (`5 -> 2` halfwords,
   edge).
7. **RegisterFile `[0..num]` inclusive** -> num+1 slots (R8 real; edge
   `rf 8` + `rfset 8`), and the historical dse bug is FIXED in stock:
   `dse[baseReg & 7]` (8 slots), value truncated to 4 bits — reg.golden
   D fixtures cover bases 4-7 which the old `& 3` code aliased.
8. **setbit32/setbit16 OR `v` UNMASKED** (v=3 sets two bits — edge),
   and `set16` writes only the HIGH halfword of the 4-byte cell,
   preserving the low half (edge `rset32 5` chain ends at 2147418118).
9. **PSW DESC2 is the corrected 32-char layout** (`mmmmmmmmeeeercwp
   iiiiiiiiiiiiii`, regmem.c:109) — not gpc's 34-char defect;
   `wait_state` is the raw bit (stock reverted gpc's inversion,
   regmem.c:209 comment; pinned by edge pgetwait + all-ones fixture).
   `set_nia` sector rule fires at `v >= 0x8000` (exactly 0x8000 pins the
   boundary), `get_nia` expands only on bit 15 (edge pins bit-14-set
   non-expansion), `ic16` returns the RAW field, `ea_high` = PSW2 bits
   40-43 (SVC extension).
10. **js parseInt(str,2) prefix parse**: mask/maskedVal build as strings
    then parse the leading 0/1 run, truncating at the first non-binary
    char — observable for descriptors with non-field, non-binary chars
    (edge `"01 10dd"` -> mask 3, not 15). Field chars are [a-zA-Z_]
    (upper case included: `I`/`X` markers, edge).
11. **Type rules**: no-slash -> SRS if any `d` else RR; `/I` -> SI if `d`
    else RI; `/X` -> RS; else NONE. `origLen == len` as built.

## Dead code / omissions (reachability arguments, no fake kills)

* mcm.h/membus.h header comments: GUI access-tracking (lastRead/
  lastWritten/CSS colors) omitted upstream for `gpc run` already — grep
  proof quoted in stock headers (AGEHarness#_syncStep never called in
  batch mode); nothing left to port or kill.
* membus.c YAGPC_PROTSET stderr debug trace (static init + fprintf with
  `__builtin_return_address` pointer delta) omitted: stderr-only, env
  gated, off in every stock golden run, zero stdout/memory effect. Its
  removal cannot change any byte this crate contracts.
* Register `bits` ctor arg: no effect per regmem.h header comment
  (always 2 halfwords for bits in [18,32]); not ported.
* No unreachable match arms in the Rust port (edge interpreter panics on
  unknown ops instead — reachable by construction, tests never hit it).

## Poison (scripts/poison.py, logs/sw150_poison.log)

40 mutants over the four Rust modules — masks/bounds/BE order in mcm,
all nine PSA range boundaries + mask-before-PSA in membus, unmasked-v
and inclusive-count and wait-inversion quirks in regmem, shift/mask/
type/prefix-parse rules in pb. v2 mechanics: strictly sequential, each
mutant its own `tempfile.mkdtemp` scratch, own `CARGO_TARGET_DIR`,
`cargo test -j2` + `RUST_TEST_THREADS=1`, `start_new_session=True` with
`killpg` on 180 s timeout (timeout counts as KILLED), scratch-only
`[workspace]` stanza (never committed, rule d). Run:
`python3 scripts/poison.py`. Result matrix in logs/sw150_poison.log:
**40/40 KILLED** (see log tail; survivor gate closed — no UNOBSERVABILITY
waivers were needed; the two candidate equivalent mutants — dropping the
`v &&` guard and dropping the mask in `set_store_protect`/
`get_store_protect` — were excluded from the matrix with the analysis
written above under quirks 3/4: protect reads always re-mask, so the
masked-vs-raw protection-bit slot is unobservable through the bus API).

## Build caps

Host cgroup 12 cores/32 GiB: all cargo invocations here use `-j2` and
`RUST_TEST_THREADS=1`. Pre-merge note: the crate is NOT a root-workspace
member (rule d) — `cargo test` inside a checkout of this branch fails
until the merge owner adds it to root members or uses a scratch copy with
an injected `[workspace]` stanza (what poison.py does).

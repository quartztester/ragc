# H3 wave ownership map vs H3a WIP tip — wave-lead call (#48 row 15, batch sw-151)

Resolves the open flag in `halmat2-recon/H3-PLAN.md` (sw-151-h3plan): "H3a WIP
already seeds some class-5/6/7 arms — ownership against the h3a tip needs the
wave lead's call."

**Evidence base:** live WIP tree `fleet/ragc-sw151-h3a` at commit `2415c06`
**plus its uncommitted in-flight diff** (interp.rs +3/-1 dirty at call time —
so line numbers drift; **re-grep arms by `OP_*` name before claiming, never by
line**). File:line = `yashuttle-halmat-loader/src/` in that tree. Class→op
lists from the 179-row `opcode.rs` table (H3-PLAN §1 classes confirmed against
it, counts match 13/6/11/10/14/10/28/13).

**Ruling.** (1) Any arm *implemented or fail-loud-stubbed* in the WIP is
OWNED-BY-H3A — H3b/H3c extend it in place after rebase, never fork it
(H3-PLAN §3 "consume verbatim, extend only in place" applied to arms too).
(2) Everything else keeps the H3-PLAN class assignment: classes 1–6 + I/O +
procedures → H3b; classes 7–8 + scheduler → H3c. (3) The PLAN's "a few
class-5/6/7 seeds" undercounts the WIP: it also seeds class-8 init arms, the
full class-7 C/S/I/B compare families (21 of 28), and the WRITE-bracket
opcode group (XXST/XXAR/WRIT/XXND/CLOS) that the class-0 H3b carve names.
None of it is contested *by a wave* — it lands with H3a.

## Ownership table

OWNED ops = arms already in WIP (implemented, or explicitly fail-loud stubs
H3a keeps). FREE ops = no `OP_*` constant even exists in `interp.rs`; they die
in the catch-all `fail("H3a: opcode 0x… not ported")` at interp.rs:1692–1693.

| group | verdict | OWNED-BY-H3A (file:line evidence, WIP live tree) | FREE ops → wave |
|---|---|---|---|
| class 1 BIT (13) | **FREE-FOR-H3B** | none — zero `OP_BASN/BAND/BOR/BNOT/BCAT/BTOB/BTOQ/CTOB/CTOQ/STOB/STOQ/ITOB/ITOQ` in WIP | 13 → H3b |
| class 2 CHARACTER (6) | **FREE-FOR-H3B** | none — zero `CASN CCAT BTOC CTOC STOC ITOC` | 6 → H3b |
| class 3 MATRIX (11) | **FREE-FOR-H3B** | none — zero `MASN MTRA MTOM MNEG MADD MSUB MMPR VVPR MSPR MSDV MINV` | 11 → H3b |
| class 4 VECTOR (10) | **FREE-FOR-H3B** | none — zero `VASN VTOV VNEG MVPR VMPR VADD VSUB VCRS VSPR VSDV` | 10 → H3b |
| class 5 SCALAR (14) | **SPLIT** | 4: `SASN` 1482; `SADD\|SSUB` 1393; `ITOS` 1404; WRITE-format engine `Scalar::format` scalar.rs:308 + `flush_write` interp.rs:849 | 10 (`BTOS CTOS SIEX SPEX VDOT STOS SSPR SSDV SEXP SNEG`) → H3b |
| class 6 INTEGER (10) | **SPLIT** | 5: `IASN` 1482 (`OP_IASN\|OP_SASN` arm); `IADD\|ISUB` 1370; `IIPR` 1381; `INEG` 1388 | 5 (`BTOI CTOI STOI ITOI IPEX`) → H3b |
| class 7 compare/branch (28) | **SPLIT** | 21: C-family `CNEQ CEQU CNGT CGT CNLT CLT` 1277; S-family 1301; I-family 1320; `BTRU` 1336; `BEQU\|BNEQ` 1351 | 7 (`MNEQ MEQU VNEQ VEQU CAND COR CNOT`) → H3c |
| class 8 init/bit-substring (13) | **SPLIT** | 4: `IINT` 1414; `SINT` 1426 (OFFSET/array-INITIAL form stub-fails 1429); `CINT` 1454 (stub 1457); `EINT` no-op 962 | 9 (`STRI SLRI ELRI ETRI BINT MINT VINT NINT TINT`) → H3c |
| class-0 H3b carve (I/O + procedures, 19 ops) | **SPLIT** | 5 (WRITE-bracket engine, PLAN missed this): `XXST` 1536 (procedure/SYT form stub-fails 1539); `XXAR` 1554 (READ args 1562, whole-structure 1574, whole-container 1582 all stub-fail); `WRIT` 1648 (device 6 only, others fail); `XXND` 1659 (ASSIGN-form call writeback *commented* H3b work, 1660–61); `CLOS` 1669 (primal close + UPDATE-marker only) | 14 (`READ RDAL FILE IDEF ICLS PCAL FCAL RTRN EXTN PDEF FDEF PMHD PMAR PMIN`) → H3b, **plus extending the 5 seeded arms** (call brackets, READ args, structure/container WRITE, non-device-6, ASSIGN writeback, real `close_current_process`) |
| class-0 H3c carve (scheduler, 6 ops) | **SPLIT** | 1: `TERM` 1686 — primal halt/exit-0 stub only; multi-task TERM must extend in place | 5 (`SCHD WAIT CANC SGNL PRIO`) → H3c |

**Verdict counts (130 mapped ops = 105 class-1–8 + 25 carved class-0):**
**OWNED-BY-H3A 40 · FREE-FOR-H3B 69 · FREE-FOR-H3C 21.** Group rows:
4 fully-free (all H3b), 6 split, 0 fully-owned. PLAN §1/§2 case-LoC budgets
(H3b 1,720 / H3c 651 case LoC) stay valid: every seeded arm is inside
fixture-reachable thin paths; each wave discounts its seeds from its own LoC
estimate at claim time.

Machinery outside exec_one (H3-PLAN §2) is untouched by the WIP except the
H3a-owned operand/value engine (`resolve_operand`/`write_destination`/
fail-family, interp.rs 497–900 region) — **H3b: do not re-port it, extend
in place**; `DeviceMech`/`IoFrame` (struct Interp fields io_pending/io_stack/
mech, interp.rs:208 block) are WRITE-bracket scaffolding H3b grows into the
dm_* mechanics; no scheduler/pacing state exists at all (`run()` interp.rs:903
is single-process, no tick accounting).

## DO-NOT-TOUCH for H3b (H3a still edits these per its NOTES + dirty diff)

Until H3a lands (`sw-151-h3a`):

- `src/interp.rs` — dirty at call time; H3a's remaining class-0 carve (BFNC/
  LFNC engines, shaping MSHP/VSHP/SSHP/ISHP/SFST/SFND/SFAR, ADLP/DLPE/DSUB/
  IDLP/TSUB, T*/N* tests, ERON/ERSE, XPT/structure resolution stubs at 596/
  672) all lands here.
- `src/scalar.rs` — marked delete-on-H2-merge (scalar.rs:1–5, NOTES.md:118–119
  reroute to `yashuttle_halmat_math::value`). **Do not add STOC/char
  conversion or any new API to it**; consume it as-is, H3b additions go in
  interp modules behind the crate API.
- `oracle/poison.py` — H3a `it_*`/`sc_*` mutant set in flight; H3b adds its
  mutants only after rebase.
- `NOTES.md`, `Cargo.toml`, `tests/interp_hal.rs`, `tests/fixtures/test_*`
  (the 7 new interp fixtures), `oracle/hal/` — H3a goldens in flight; byte
  pins are H3a's to move.

## Merge-point guidance (both waves, per PLAN §3 sharpened)

1. **`op_cost_ticks`: does not exist in WIP** (zero tick arms; `run()` has no
   pacing). Whoever lands first creates it as ONE standalone `match op` keyed
   by the `OP_*` consts (interp.rs:31–97 style), never inline `+=` inside
   case arms — then H3c's cost entries append without touching H3b's lines.
2. **`Interp` struct (interp.rs:208)**: zero task/scheduler fields today.
   H3b extends `IoFrame`/`DeviceMech` and stubs `TaskCtx` (PLAN §3 seam:
   fields CLOS creates as a plain process frame); H3c appends wake/priority
   fields as *new named fields* only. Patch order H3b → H3c (PLAN §6).
3. All claims rebase against the h3a **branch tip**, not 2415c06 and not this
   doc's line numbers (PLAN lines 9–10 policy, restated: this doc is the
   ownership call, the tip is the truth).

Not checked here: H3a's uncommitted diff semantics beyond interp.rs line
drift; the sw-151-h2 merge timing that retires scalar.rs.

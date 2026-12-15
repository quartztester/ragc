# yashuttle-timing — yaGPC2 timing+schedule tier recon + port notes (#48 row 13, batch sw-149)

## Recon verdict: PORT (pure deterministic logic; zero I/O in either file)

`~/workspace/virtualagc/yaShuttle/yaGPC2/src/timing.c/h` (741+72 LoC) and
`src/schedule.c/h` (846+817 LoC) are entirely deterministic:

* `timing` is a lookup/computation tier — two per-instruction execution-time
  models (AP-101S POO section-17 hardware table = default; HAL/S-FC PASS2
  compiler estimate behind `--timing=pass2`) over static tables plus a
  handful of parametric formulas (shift counts, MVH, NCT, SUM, ICR, ISPB,
  odd-R multiply/divide, LXA early-out).
* `schedule` is the HAL/S TASK/SCHEDULE/WAIT executive yaGPC2 substitutes
  for FCOS: a 32-slot cooperative task scheduler over a *virtual* time
  base, with REPEAT NONE/BARE/EVERY/AFTER cadence, numeric and
  event-expression WHILE/UNTIL cancellation, DEPENDENT trees, CANCEL vs
  TERMINATE semantics, EXCLUSIVE code locks and UPDATE data lock groups.

**Wall-clock seam.** Neither file ever reads a clock. All time is
`cpu->elapsedTimeUs`, which the full emulator accumulates from executed-
instruction timing (the tier's own sibling). This port and the oracle treat
it as an injected counter: probe lines `CPU elapsed=<us>` set it before an
op, and `sched_dispatch`'s fast-forward writes are part of the golden
trace. Rust: `seam::Cpu::elapsed_time_us`. Nothing else touches time.

## Port map

| stock | port | notes |
|---|---|---|
| timing.c tables | `src/tables.rs` | machine-extracted from the C source (113 PASS2 rows, 134 POO rows, TIMES() arrays); logic hand-ported |
| timing.c logic | `src/timing.rs` | `instr_time_pre_n` / `instr_time_us` / POO+PASS2 models, 1:1 |
| schedule.c | `src/schedule.rs` | all 15 `sched_handle_*` SVC handlers + dispatch, 1:1 |
| mcm.c get16/set16 | `src/seam.rs::Mcm` | minimal (no store-protect: schedule.c always passes `checkProtect=false`) |
| regmem.c Register/RegisterFile/PSW | `src/seam.rs` | PSW PackedBits get/set collapsed to fixed shift/mask pairs (descriptors verified contiguous via util.c `make_field_desc`) |
| cpu.c `cpu_r`/`cpu_g_expand`/`cpu_g_shift_cnt` | `src/seam.rs` | bodies verbatim from cpu.c (the same copies probe.c supplies) |

Sibling-module logic (mcm/regmem/PSW/expand) is ported privately in-crate
and deliberately NOT shaped as a public contract — the CPU/memory tier
crates own those APIs; this crate only needs their exact semantics.

## Oracle

`oracle/stock/` = the four tier files verbatim (build.sh `cmp`s them
against the stock tree). `oracle/probe.c` is an argv/script driver calling
the stock functions unmodified; it links the stock mcm/regmem/util objects
(build.sh copies them from `$STOCK` at build time — they belong to other
tiers) and supplies the three cpu.c helpers the tier links against.
Doubles are traced as raw IEEE-754 hex bit patterns, so goldens never
depend on float printf formatting.

Goldens (`tests/fixtures/*.txt` scripts → `tests/golden/*.out`, 11 goldens /
2512 lines, generated from the C oracle; `tests/co_run.rs` mirrors the
probe's trace format and compares byte-for-byte):

| golden | scenario |
|---|---|
| `timing_poo.out` | POO columns/NA fallback, branch BT/BNT, shift formulas, MVH (count 0/odd/even/adjacent/negative/DSR/expanded-src), NCT, SUM, LXA/LXAR early-out, ICR per-command, ISPB M1 cutoff, odd-R M/D/ME + ME short form, unknown-mnemonic floor |
| `timing_pass2.out` | PASS2 normal/index/indirect selection, seePoo split, odd-R PLAIN rows, TIMES() 84-94 formulas, POO fallthrough for untabulated mnemonics |
| `sched_repeat.out` | REPEAT EVERY phase anchor, AT one-shot, priority picks, fast-forward, primal wake, TERMS-of-primal rc=0 |
| `sched_depend.out` | DEPENDENT park/resume/cascade, WDEP, TERMINATE subtree, CANCEL (RUNNING flag, DORMANT graceful), UPRI, bank-1 (reg-set=1) context save/restore |
| `sched_events.out` | plain/NOT/AND/OR event descriptors, WAIT FOR true-no-op vs block, SCHEDULE ON, numeric UNTIL between-cycles cancel, WHILE/UNTIL event cancel pre-pass |
| `sched_locks.out` | code-lock contention/grant-on-dispatch/release, data lock-group overlap vs disjoint, self-held non-conflict, release-unknown no-op |
| `sched_tie.out` | equal-priority tie-break (lowest slot index wins), code-lock granted to a dispatch-waiter so its own later RESC takes the holder==self path |
| `sched_bank.out` | restore-context into the SAVED reg-set bank (PSW reg-set=1, R3 survives another task's overwrite), event-blocked primal never time-eligible (stale `eventDescAddr` across re-wait, pinned) |
| `sched_cascade.out` | 3-level DEPENDENT chain through two WDEP parks (resume-not-free, no skipped upward notify), TERMINATE of running parent cascading through dormant child (ACTIVE bit cleared, child never fires) |
| `sched_until.out` | numeric UNTIL deadline equal to the exact first-due instant: pre-pass cancels at `>=` (a strict `>` lets one illegal cycle dispatch) |
| `sched_drift.out` | REPEAT EVERY phase anchor from the stored wake (never "close time + interval"); primal resumes once the next phase passes its deadline |

## Stock quirks pinned (all byte-pinned by goldens)

* **Pointer-keyed PASS2 memo contract.** `timing.c find_entry()` memoises on
  `desc->nm`'s *pointer*, not its content (perf design: one static literal
  per opcode). A driver that reuses one scratch string across lookups gets
  silently aliased answers — hit during probe bring-up and pinned there
  (probe interns one stable buffer per mnemonic). The Rust port looks up by
  value, which is the memo's intended semantics.
* **MVH adjacent-address compare is `uint32 src - dest == 1`** — wraps for
  src<dest; mirrored with `wrapping_sub`.
* **`mcm_get16` masks the address to 19 bits but `mcm_set16` does not** —
  writes past the space are dropped, never mirrored; `get16` beyond bounds
  (impossible post-mask here) reads 0.
* **PSW2 historical descriptor quirk** (34-char DESC2 in gpc lineage) is
  fixed in stock (`"mmmmmmmmeeeercwpiiiiiiiiiiiiiiii"`); port hardcodes the
  corrected field positions, incl. reg-set = PSW2 bit 19.
* **ME's LHS=SRSTYPE PASS2 special-case half is unrecoverable at runtime**
  — stock checks only the R-odd half; port mirrors (stock's own header).
* **ISPB M1>=4 charged 0.125** (stock cutoff, one step earlier than gpc's
  M1>=5); **SUM charges the whole element count** even on early-out.
* **Event-descriptor operands are single 16-bit halfword reads** — a PDE
  address above 65535 would be silently truncated; fixtures keep PDEs
  below 65536 (comment in `sched_events.txt`).
* **Slot exhaustion (32 tasks) / 16 code locks silently drop** the
  SCHEDULE/grant (stock "nowhere better to report from here").
* **Re-SCHEDULE of a known PDE memsets the slot in place** (running task
  included) — `hasRun`/`ctx` reset to a fresh dispatch.
* **`sched_handle_wait_for_svc` does not clear `runningIdx` before
  dispatch** (unlike CLOSE/WDEP/RESERVE paths) — the dispatch overwrite
  makes this invisible in practice; mirrored anyway. Related: a re-issued
  WAIT on an event-blocked task keeps `eventDescAddr` set (WAIT only adds
  a wake deadline), so the event gate dominates — the task is never
  time-eligible again while the event stays false (`sched_bank.txt`).
* **RESERVE-code grant by the sentinel primal holder -1**: an un-engaged
  program can hold a lock under holderIdx=-1 and re-RESERVE grants
  immediately once engaged-as-itself… only via the holder==runningIdx
  equality path; mirrored verbatim.
* **`TERMINATE`/`CANCEL` of the primal and CLOSE-of-primal return false**
  (rc=0 traced): caller-side halt/unhandled-SVC signals, pinned.

## Poison recipe (`oracle/poison.py`, per scripts/sw142_poison.py precedent)

24 mutations, one per run against `cargo test -p yashuttle-timing`;
each must turn at least one golden red. Log:
`~/.hermes/cache/scratch/logs/sw149_poison_timing.log`. Not run fleet-wide.

Coverage: dispatch priority tie-break, EVERY phase-anchor drift, fast-
forward, NOT opcode, OR-chain polarity, dependent cascade, ACTIVE flag bit,
restore-bank selection, primal hasRun, WDEP resume-vs-free, TERMINATE
cascade, UNTIL-time >= vs >, UNTIL-time fast-forward candidacy, lock-grant
gate, timing floor constant, SRR %32, MVH adjacent test, odd-R row block,
LXA early-out polarity, PASS2 M-odd row index, ICR load-counter row, ISPB
cutoff, ME short-form test, xt_pick "--" fallback.

Results (final rerun, isolated CARGO_TARGET_DIR): **24/24 killed, 0 survivors.**
`until_time_strict_gt` kills by hang (TIMEOUT under the matrix runner: the
dispatch loop spins once the deadline task dispatches illegally — a hang is
maximally observable). The rest die with `test ... FAILED` rc=101, logged to
`~/.hermes/cache/scratch/logs/sw149_poison_timing.log` (one `[NAME] rc=N`
line per mutant, `DONE`-terminated).

Harness caveat found the hard way: `shutil.copytree` restores the backup's
original mtimes, so cargo considered a mutated build "fresh" and silently
REUSED the mutant's rlib for the next mutant's test run (a real mutant
counted as a survivor). poison.py now touches restored files and uses an
isolated `CARGO_TARGET_DIR` (also immune to sibling-agent cargo locks).

## Poison matrix classification (first run 14/24 -> fixtures extended -> rerun)

| mutant | verdict | resolution |
|---|---|---|
| pri_tie_ge | coverage gap | equal-priority eligibility pair -> `sched_tie.txt` |
| every_drifts_to_now | mutant was provably EQUIVALENT as first written (kept the phase-normalizing while-loop) + corpus gap | retargeted to AFTER-style drift; stale-anchor mid-phase close -> `sched_drift.txt` tail |
| no_parent_cascade | coverage gap (branch not traversed) | pendingClose free + upward notify chain -> `sched_cascade.txt` tail |
| restore_bank0 | coverage gap (no saved ctx with reg-set=1 existed) | bank-1 saved context across another task's register writes -> `sched_bank.txt` |
| wdep_frees_parent | coverage gap | WDEP-parked park + last-dependent close resume -> `sched_cascade.txt` |
| terminate_no_cascade | coverage gap | TERM of running parent with dormant ACTIVE child -> `sched_cascade.txt` |
| until_time_strict_gt | coverage gap (first attempt "TIMEOUT" was sibling cargo-lock, not the mutant) | deadline == exact first-due instant -> `sched_until.txt` head |
| until_time_not_ff_candidate | coverage gap (first fix attempt overshot: parked-parent scenario's elapsed had already passed `ut`, so the pre-pass cancelled before any fast-forward; fixed by keeping elapsed small) | parent must resume at the ut stop time -> `sched_until.txt` tail |
| lock_waiter_never_granted | coverage gap | waiter granted on dispatch; its own RESC then takes holder==self -> `sched_tie.txt` |
| srr_no_mod32 | fixture bug (`hw1` parses as HEX; `140` gave insBits 16, never >32) | insBits 35 via `hw1=8C` -> `timing_poo.txt` |
| icr_load_counter1_row | coverage gap (no RY with command 0x08) | RY bit patterns for 0x08/0x09/0x05/0x0d -> `timing_poo.txt` |

No survivors left standing as "real": each was fixed at the corpus, not excused.
Final rerun: see log.

## 2026-12-15 harness P0 rebuild (#48, fix/harness-p0)

- poison.py mutates a scratch COPY of the crate (mkdtemp under SCRATCH_ROOT,
  models-io2 template). The old `shutil.rmtree(SRC); copytree(backup, SRC)`
  over the LIVE src/ left the other run's mutant or a half-restored tree
  under concurrency / mid-window kill — gone, zero live-checkout writes.
- New: baseline gate (red baseline -> exit 2), name filter + zero-selection
  guard (exit 2), one warm per-run CARGO_TARGET_DIR, unique per-run log
  `logs/sw155_poison_timing.<pid>.log` (was fixed shared
  logs/sw149_poison_timing.log).
- Proof: full sweep 24/24 killed rc=0
  (logs/sw155_poison_timing.2921693.log); tracked-file dirty probe: zero
  checkout changes during+after.

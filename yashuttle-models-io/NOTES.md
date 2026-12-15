# yashuttle-models-io — the yaGPC2 I/O-model tier (RAGC #48 row 13, batch sw-150)

VERDICT: PORT, done. Six in-process device models from `yaGPC2/src`,
golden-verified byte-for-byte against the stock C: the SSME EIUs
(`eiumodel`), the Master Events Controllers (`mecmodel`), the
intercomputer-bus wire (`iccmodel`), the ground Launch Processing System
(`lpsmodel`), the MEDS display units (`deumodel`) and the propulsion
valves / vent doors (`valvemodel`). ~3.6k lines of stock C -> ~2.3k lines
of std-only Rust, `#![forbid(unsafe_code)]`.

NOT PORTED (deliberate, each named where it lives):
* `lps_open`/`lps_poll` — the UDP countdown-command socket (port base
  +108). Sockets are outside this crate; `lps_command_line`, stock's own
  test seam, is ported and is what every fixture drives.
* ICC instrumentation that feeds only the stderr report: lag
  histograms, first-full timestamps, head-age sums, trace caps,
  `ICCMSG`/`ICCSEQ` stderr previews, and the counters no logic reads.
  Everything the queues, the time gate, the expiry and the dump act on
  IS ported, including `want_seq`/`have_want` (dumped) and
  `last_tag`/`have_last` (dumped).
* `deumodel_report` and its YAGPC_DEUDUMP/YAGPC_DEUIMAGE/YAGPC_TIMEFILL
  dumps, the per-200-command report, `deu_render_word` (a stderr text
  renderer). `polls` is ported — the YAGPC_DEUKEYS batch gate compares
  against it. `lps_note_command`/`lps_write` keep only their counters,
  which are likewise report-only; the golden proves the entry points'
  shape.
* The ICC pthread mutex: the oracle builds without `-DHAVE_PTHREADS`
  (see build.sh) and this crate is single-threaded by construction.

## Port map

| stock C (verbatim in oracle/stock/) | Rust | notes |
|---|---|---|
| eiumodel.c 381 LoC | src/eiu.rs | thread-local mirrors the file statics; `reset()` == fresh process |
| mecmodel.c 138 | src/mec.rs | five pyro events, exact word table |
| iccmodel.c 814 | src/icc.rs | struct instance like the C `IccModel *` |
| lpsmodel.c 340 | src/lps.rs | socket seam dropped, everything else verbatim |
| valvemodel.c 255 | src/valve.rs | 32-valve table verbatim; output source is a Rust closure |
| deumodel.c 863 | src/deu.rs | struct instance; batch parse per-unit instead of per-process |
| busword.h | lib.rs `BUSWORD_CMD_SYNC` | |
| yaGpcIntegration.h | lib.rs `Svc`/`SvcOut` | the four service numbers; the out-union flattened |
| envcache.c | lib.rs `getenv` | stock memoizes by pointer; every knob here is read once per state lifetime, so direct reads are identical |
| compat.c strcasecmp/sscanf uses | lib.rs `str_ieq`, `scan_*` | C-prefix parse semantics (token, `%d`/`%u`/`%x`/strtod prefixes) |

## Oracle

`oracle/probe.c` scripts eight scenarios — `eiu mec icc iccdump deu
deukeys valve lps` — one process each (the models are file statics).
Every double prints as its raw IEEE-754 bits in 16 hex digits, words as
`%04x`/`%08x`, so goldens are byte-exact with no printf float formatting
(yashuttle-vehdyn convention). `tests/co_run.rs` replays the identical
script against the Rust port — same strings, same order — and compares
bytes with `tests/golden/<scenario>.out` (3,703 golden lines, 80 KB).

Goldens exercised: launch sequencing with 240/120/0 ms stagger, the 20 ms
status lag including its exact-boundary consumption (`lagEdge3`),
`YAGPC_SSME_FAIL=2@10` firing off SRB ignition, the 0.958 s tail-off,
throttle clamping (`pc65clamp67`; K60 is not a throttle word at all but
an unknown-code rejection) and `YAGPC_SSME_K104`, save/load rebasing; MEC arming, ET-sep firing
WITHOUT arm, master reset, MEC1/MEC2 independence; ICC overflow
drop-OLDEST (2548 sent -> 2048 held, first word 501), presence,
command-sync marking, the shared-clock time gate and 10 ms expiry
(including a reader clock BEHIND the sender), and a full JSON dump; DEU
poll/BITE/IPL-by-250-fill rule, mid-IPL header-only poll, TIME FILL and
MEDS xfer exemptions, abandoned transfers, listener echo of the
commander's word, `YAGPC_DEUKEYS` batching with an unknown-key batch;
the 32-valve table with spring-open and ground-held valves, the LPS
GO-FOR-AUTO handshake the valves depend on, save/load short-capture
padding; the LPS queue of 16 with drop-without-txid, armed GO-AHEAD
counts, `gmtlo` under known/unknown GMT, and the `%31s` token rule that
makes `gmtlo=99999` an unknown command, exactly like stock.

## Quirks worth knowing (all verified against the oracle)

1. A full ICC queue drops its OLDEST word — the arriving word is the
   live one (ledger #193, and a drop does NOT consume the sender's
   transaction id on the LPS analogue either way; the two models differ
   on purpose).
2. MEC: an event FIRES on fire1+fire2 in the critical slots plus its
   N/C bit, with no arm word required; the arm flag only records that
   the arm word was seen. A master reset clears slots AND arms, and a
   re-issued SHUTDOWN in phase 5/6 still counts accepted (C falls
   through the switch with ok==3).
3. DEU: a load ends on the block whose payload is exactly 250
   halfwords — the rule, not the address. FUNC_DUMP opens a transfer
   whose words then go through the FILL header rule and land in display
   memory. Key packing shifts are 11/6/1, not 10/5/0 (KYBD01 decodes
   from the top of the halfword). Keys are per-UNIT: as a file static
   the first display unit to reach a batch's moment silenced every
   other unit.
4. `YAGPC_DEUKEYS` batches parse once per process in stock, once per
   `Deu` here; identical for any run that sets the knob before creating
   a unit. The `@Ns` wall gate keeps wall-clock behavior only under
   `YAGPC_DEUKEYS_SIMTIME`, which gates on `deumodel_set_clock` — the
   Rust setter stores the current value where C held a pointer (only
   the keystroke gate reads it).
5. LPS: transaction ids are 1..2047, never 0; `INTERROGATE` answers
   `0x6000 | (first-message words - 1)`; a GO-AHEAD armed for a count
   different from the queued message reads the ARMED count (the bus is
   booked for that many) and the mismatch note is stderr-only.
6. The valve tier reaches across to the LPS tier: ground-held valves
   (the POGO recirc pumps' valves) cannot open before GO FOR AUTO
   SEQUENCE, at T-31 s in the real sequence — this is the one
   cross-module edge in the tier and the golden covers it from both
   sides (`lps_auto_before`, the `preAuto` step held against the springs,
   and `lps_auto_after`).
7. ICC dump times are written relative to `nowUs`; `sentAt` prints
   0.000 (not -now) for never-sent positions, and only present,
   non-empty-or-lastTagged queues are written.

## Poison

`oracle/poison.py` (preamble v2 rule b): 21 mutants, one anchor edit
each; the crate is copied to a unique `mkdtemp` scratch outside the ragc
workspace (it is not a workspace member until merge, so in-tree cargo
refuses), each cargo run is a `start_new_session` process group killed
wholesale on timeout, sequential, scratch rebuilt per mutant. Coverage:
every module gets 2–5 mutants hitting live golden paths (tau, ramp
phase, throttle floor, lag edge, CGPS count; fire3 bit, MRST clear;
queue size, sync bit, gate edge, dump zero-sentAt; IPL bit, 250-fill
rule, key shift, listener echo; queue bound, GMTLO hi-word; stroke,
ground-hold, spring-open, closed-indicator edge).

Last run: **21/21 killed, 0 survivors**.

Two first-pass survivors were fixture blind spots, both closed by
extending the probe and regenerating goldens (no mutant retired):

| survivor        | why the golden missed it, and the fixture that killed it |
|---|---|
| `eiu_throttle_floor`, `eiu_status_lag_edge`, `eiu_cpress_swap` (as `eiu_cpress_e2`) | the scenario's engines start at 0.24/0.12/0 s so no read ever landed ON the 20 ms lag boundary; `K60` (0x4200) is outside the throttle field 0x4700..0x7300, so it never reaches the clamp branch; a 1e-10 CGPS-count edit dies inside `lround`. Fixtures: `lagEdge3` (engine 3, bus 17 path, read at exactly lag), `pc65clamp67` (K65, inside the field, clamps to 67), and the mutant became an e1/e2 CPRESS swap (~36 counts at 100%). |
| `valve_ground_held` | the first `valve_update` only pins the clock and the second ran after GO-FOR-AUTO, so the pre-auto ground-hold force never executed on any valve. Fixture: `valve_update(0.5)` + fracs BEFORE `lps_give_auto` — inverted polarity opens PV20/21 early and forces PV19 closed in `preAuto`. |

## Reproduce

```
source ~/.cargo/env
oracle/build.sh                 # regenerate goldens from the stock C
# cargo refuses in-tree (unmerged workspace member): copy src/ tests/
# Cargo.toml to a scratch dir outside the repo, then
RUST_TEST_THREADS=1 cargo test --release --test co_run -j2
python3 oracle/poison.py        # mutation matrix (manages its own scratch)
```

## Overlap note

yashuttle-vehdyn privately mirrors eiumodel/mecmodel (only what
vehdyn's own reads need). This crate owns the FULL models per the
batch assignment; the two stay independent on purpose — the same stock
files sit verbatim in both oracles, and if a future tier wants shared
EIUs it should lift from here, not from vehdyn's copy.

CI divergence (ad727d3 runner red): scen_deu failed only on the
GitHub runner because CI runs `cargo test` with the default 4-thread
harness while every local proof used RUST_TEST_THREADS=1.  The suite
mutates process-global env (YAGPC_DEUKEYS*) and scen_deukeys' key spec
leaked into scen_deu's live getenv() polls (poll_ipled grew HDR_KYBD_MSG
0008 + ff03 + a07c = the ITEM,1,EXEC batch).  No host-clock/path/socket
factor.  Fix: suite self-serialises on ENV_LOCK via clear_env(), so the
byte-0 comparisons are unchanged and safe at any --test-threads.

# yashuttle-mdm — yaGPC2 MDM device model + discrete bus (tracker #48 row 13, batch sw-149)

Rust port of stock `yaShuttle/yaGPC2/src/mdmdev.c/.h` (2649 LoC) and
`src/discretes.c/.h` (1093 LoC). `#![forbid(unsafe_code)]`, std-only.
Byte-differentially tested against the stock C: `oracle/probe.c` drives the
stock functions verbatim (19 scenarios), `tests/co_run.rs` replays the same
call sequences against the Rust port and diffs the emitted lines byte-for-byte.

## Recon verdict

Both TUs compile verbatim with `gcc -O0 -std=gnu11` given the sibling
*headers* from the pinned tree; sibling *code* never links — the probe
supplies deterministic stubs. The tier is drivable headlessly end to end:
`mdmdev_output`/`mdmdev_reply`/`mdmdev_downlist_tap` take explicit args, and
the only ambient inputs are env vars (all read once at construction) and
`yagpc_monotonic_seconds()` (replaced by an instance clock). The socket tiers
(crew panel, NSP uplink, downlink, discretes multicast) are shimmed to an
in-process FIFO bus, so goldens are timing- and namespace-independent
(multicast loopback *does* work in CI sandboxes — verified — but the shim
keeps the goldens immune to multicast-routing flake).

Stock pin: `virtualagc@f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4`, sha256 of
the four verbatim tier files recorded in `oracle/build.sh`'s `cmp` guard
(`mdmdev.c 27f3d9a4…`, `mdmdev.h adbda673…`, `discretes.c e8e5b8e2…`,
`discretes.h 9bc563f9…`).

## Port map

| stock | rust | notes |
|---|---|---|
| `mdmdev.c` file-statics | `mdm::Mdm` fields | one instance == one process |
| command word macros `BCEEQU.asm:36-57` | `cmd_iua/mode/card/chan/words` | mode 8 write / 9 read; chan bit `0x10` = SET |
| `discrete_write` (:77) | `Mdm::discrete_write` | reset word `&= ~`, set word `\|= ` (CGBOBF.hal:1718-1722, GO2ORB.hal:373-374) |
| IMU tier `qmat…imu_read` (:180-516) | `Mdm::imu_*`, `plat_rotate`, `resolver_words` | platform P vs M50, 14-word reply, w12/w13 echo commands |
| program counter `pc_*` (:591-622) | `Mdm::pc_clock/pc_word` | sharedUs feeds pulse timing |
| NSP uplink (:782-857) | `Mdm::uplink_open/poll`, `nsp_reply` | `"UPL1"` frames at base+99, queue cap 64 |
| crew tier (:863-1119) | `Mdm::crew_open/crew_poll/crew_apply` | AID/STU/KU/APDS/BRK types, FF1-4/FA1-4 at base+100/104 |
| ff/fa hfe/mfe, discretes, NWS, aerosurf, hyd (:1160-1666) | `Mdm::ff_*`/`fa_hfe` etc. | constants pinned incl. `RCS_HE_P=24000` (=HYD_PRESS_COUNTS); NWS feed is vehdyn-tier (see NOT-ported) |
| GPS (:1667-1774) | `Mdm::gps_write/gps_words` | `0xAAAA` gate, `mode=(w[1]>>14)&3`, done-bit folds |
| `mdmdev_downlist_tap` (:2062) | `Mdm::downlist_tap` | PCMMU `addr&7==3`, op 5 write / `0xE` end-of-msg, `"DNL1"` frames |
| `mdmdev_output/reply` dispatch (:2119/2287) | `Mdm::output/reply` | stock branch order preserved incl. FC `cmd&0x40000` gate |
| `mdmdev_report` (:2620) | `Mdm::report_lines` | same `printf` formats as returned lines |
| `discretes.c` instance + bus | `discretes::Discretes` + `discretes::Bus` | sockets → `Bus` FIFO+wire tap; wall clock → `d.now`; `pthread_mutex` dropped (single-threaded) |
| `yagpc_port_base/gpc_id` atomics | `port_base_from_env(Option<&str>)` | explicit param, no laziness needed (see quirks) |
| `attend`/staleness (:829) | same math on `d.now` | attentive clock starts at 1.0 |
| SYNCHIST ring + `dump_history` (:549) | `hist` ring, `dump_history() -> Vec<String>` | kinds 0-5, `svc` line expands psw1 as FCMSFAIL's R7 |

Deliberately NOT ported (sibling tiers / never live headless):
`mdmdev_dump/mdmdev_load` (vehdyn.json capture via `json.c`, no bus surface);
the Ku-radar `RR_READ 0x24C69` arm (stock gates it on
`vehdyn_enabled() && vehdyn_target_count()>0` — inert in any headless
configuration); `lps/eiu/mec/fc_output` internals (dispatch preserved,
targets stubbed to the oracle's pinned answers: oms thrust 0.0, startrk_unit
0, landaids/adta zeros, `mec_armed` false). `iop.c`'s derived-discrete
overlay is not in this tier; the port exposes `set_canonical` so a host can.

## Stock quirks and bugs pinned by the goldens

- **The SVC-latch (`OP_VALUE`) arm of `apply()` is dead on a real GPC
  wire but live under the probe**: VALUE is the answer to the SVC 25
  request 2 / `SETCAMEX` late-joiner query, and only a GPC sends one (a
  GPC hearing one "is another computer's answer on a channel we should
  not be hearing" — its own comment). The `dsc_bus` GUARD stage feeds
  live OP_VALUE datagrams into `apply()` (self-answer to REQUEST B plus
  an explicit `VALUE A 80000000` frame), so the ignore arm is enforced
  by the `value_apply` poison mutant — increment 1's "no kill claimed"
  was wrong for the harness and is retracted.
- `poll_one` applies AT MOST ONE datagram per call and bumps `generation`
  even when the datagram is ignored — three loop-back OUT frames queued by
  `publish_out` must be burned through before a neighbour's datagram
  surfaces. Byte-exact in `dsc_hist`.
- `poll()` self-gates (every 32nd call AND ≥250 µs apart, per machine, not
  per process — gpc-causes #91); `poll_one` is NOT time-gated.
- Own multicast is excluded via `selfDriven` in `driven_mask`; neighbour
  `localWired` bits are dropped in `apply` (47efdb3f3 / 2026-09-19 bisect —
  late datagram halves rewrote a sync code after the pair write).
- OUT/FAILVOTE/CFALL datagrams arriving back are ignored (2026-09-29
  stale-OUT rewind); only canonical is updated for OUT publishes.
- Fail-vote publishes clamp to 5 bits; cfail is 1 bit; both publish SET and
  RESET of the changed mask only.
- `discretes_sync_code_out(NULL)` answers 8 — "no code", matching
  `syncOutLast`'s sentinel (pinned in `dsc_wire`).
- Staleness is measured in the *attentive* clock (starts at 1.0 so the first
  stamp is not the never-seen sentinel, sampled every 32 looks, each step
  capped at 0.05 s), not wall time; a stale bit reverts to local derivation
  rather than latching.
- `yagpc_port_base`/`gpc_id` lazy init is atomic because ThreadSanitizer
  named the race while ledger #206 closed. The Rust port takes them as
  explicit constructor arguments, so there is no lazy path to race.
- Body-flap valve inputs vote 2-of-3 (stock comment: ORing the UP/DOWN valve
  bits froze the flap at +21 deg through TAEM, 2026-10-06).
- `envcache.c`'s memoised getenv keys on the string-literal POINTER; the
  port reads env via `std::env::var` once at construction — no cache to
  stale-out.
- Jet chamber pressure / driver output follow `lround` (half away from
  zero); `sat16` is `floor(c+0.5)` clamped then reinterpreted as i16 bits.

## Oracle

`oracle/build.sh` (STOCK defaults to `~/workspace/virtualagc/yaShuttle/yaGPC2`)
`cmp`-guards `oracle/stock/` verbatim, builds `mdm_probe` in the oracle dir
(house rule: output never in /tmp), and documents the 19-scenario golden
regeneration loop. `probe.c` is argv-driven, calls the stock functions
verbatim, and supplies: unbuffered stdout (stdout/stderr interleave
chronologically in the goldens), a fake clock, the per-port datagram FIFO +
`WIRE port=… len=… <hex>` tap, and the sibling stubs above.

Goldens: `tests/golden/{hfe,imu,jets,readback,crew,crewtypes,uplink,gps,
downlink,fcrelay,dec,modes,report,dsc_wire,dsc_port,dsc_port_bad,
dsc_port_ok,dsc_bus,dsc_hist}.txt` — 19 files, stdout+stderr merged,
compared byte-for-byte by `tests/co_run.rs`.

## Poison matrix (executable: `scripts/poison.py`, fleet standard)

`python3 scripts/poison.py` — one unique `tempfile.mkdtemp` scratch with
its own `CARGO_TARGET_DIR` per invocation, mutants strictly sequential,
`cargo test -q -j2`, `RUST_TEST_THREADS=1`, scratch removed only after
the whole matrix. A mutant is killed iff `cargo test` goes red (rc=101).
Run serially, never concurrently with another cargo test. Log:
`~/.hermes/cache/scratch/logs/sw149_mdm_poison.log`. The three
proof-backed survivors below are registered in the harness `proven` set
(same gate as yashuttle-iop), so a clean matrix exits 0 with
`kills 22/25; proven survivors [...]`.

Result (this commit): **22/25 killed**; the three survivors are
provably-unobservable arms with written proofs below — no unclassified
survivors, no fake kills.

| name | file | mutation | result |
|---|---|---|---|
| `cmd_chan_mask` | mdm.rs | `cmd_chan`: `& 0x1f` → `& 0x0f` | killed |
| `write_reset_or` | mdm.rs | discrete reset `&= !bit` → `\|= bit` | killed |
| `ff_unit_off` | mdm.rs | `ff_unit` busID-19 → busID-18 | killed |
| `imu_echo_swap` | mdm.rs | `imu_read` w12/w13 echo swap | killed |
| `sat16_noclamp` | mdm.rs | drop SRB-Pc `< 0.0` clamp guard | SURVIVOR (proof) |
| `crew_dscrt_tbl` | mdm.rs | `crew_dscrt` CARD first entry 4→6 | killed |
| `aid_hfe_words` | mdm.rs | AID→HFE base word 21→22 | killed |
| `uplink_magic` | mdm.rs | `"UPL1"` → `"UPL2"` | killed |
| `dl_magic` | mdm.rs | `"DNL1"` frame magic mangled | killed |
| `dl_left_reset` | mdm.rs | end-of-message `(op&0xe)==0xe` → `op==0xf` | killed |
| `pc_pulse_edge` | mdm.rs | `PC_OFF_LAG_US 40000.0` → `39999.0` | killed |
| `gps_mode_bits` | mdm.rs | `mode=(w[1]>>14)&3` → `&7` | SURVIVOR (proof) |
| `gps_gate` | mdm.rs | write gate `w[0]==0xAAAA` → `!=` | SURVIVOR (proof) |
| `fc_bit_gate` | mdm.rs | `cmd & 0x40000` → `cmd & 0x20000` | killed |
| `hyd_counts` | mdm.rs | `RCS_HE_P 24000` → `24001` (HYD_PRESS_COUNTS) | killed |
| `driven_self` | discretes.rs | drop `& !self` in `driven_mask` | killed |
| `localwired_off` | discretes.rs | drop `mask &= !local_wired` | killed |
| `value_apply` | discretes.rs | OP_VALUE ignore-arm → apply | killed |
| `gen_on_recv` | discretes.rs | `poll_one` gen++ only when applied | killed |
| `stale_cmp` | discretes.rs | staleness `<=` → `<` | killed |
| `rotate_k` | discretes.rs | rotate base `+ (k-1)` → `+ k` | killed |
| `syncbit_AC` / `syncbit_CA` | discretes.rs | `sync_code` A/C bit weights swapped (both halves) | killed |
| `hist_svc_fmt` | discretes.rs | svc dump `pl` halves swapped | killed |
| `attentive_zero` | discretes.rs | attentive start 1.0 → 0.0 | killed |

Recipe corrections vs the increment-1 list (which was written against
pre-port names): `hyd_counts` anchors `RCS_HE_P` (= stock
`HYD_PRESS_COUNTS 24000`, visible in `hfe`); `sat16_noclamp` anchors the
SRB-Pc clamp; `nws_per_deg` was **dropped** — `push_nws` is
vehdyn-tier and not ported, no anchor exists. `value_apply` replaced the
increment-1 "dead-code, no kill claimed" entry: the arm is NOT dead
under the probe (see quirk ledger), so it runs as a real mutant and
kills. `syncbit_order` became two mutants (A→C and C→A).

Fixtures added to make three recipe rows executable (regenerated from
stock C via `oracle/build.sh`, `co_run` byte-identical, 19/19):
- `sc_uplink` now calls `mdmdev_crew_open(16900)` — increment 1 never
  bound the uplink socket, so the whole NSP payload tier (incl. the
  `UPL1` gate) was golden-invisible.
- `sc_jets` ends with a real RESET (`0x22800`, chan bit `0x10` clear —
  the pre-existing 130000 write was another SET despite its comment) and
  samples the FA HFE at off+39999.5 µs (Pc glow held: `ffe0`) and
  off+40000.0 µs (gone: `00e0`), pinning both sides of `PC_OFF_LAG_US`.
- `sc_dsc_bus` ends with the exact staleness boundary: a fresh instance
  runs 118 ticks on the +0.05 s attentive grid, stamps a bit, then 30
  ticks — the double sum `a[n+30]-a[n]` is then EXACTLY 1.5 s, so
  `<=` keeps the bit driven (`drA=80000000`) and `<` would revert it;
  one more tick reverts under both.

### Survivor proofs

- `gps_mode_bits` and `gps_gate` — every piece of state they change is
  dead headless: `gps_write`'s `have_cmd/mode/done` are read only by
  `gps_words()`, which returns `vehdyn_enabled()`, pinned false by the
  probe ⇒ `GPS_READ 0x26C5F` is never answered (golden `gps.txt` is all
  `ok=0`) and those fields have no other reader; `writes`/`reads`
  (printed by `report`) are incremented before the gate, so flipping
  `==`/`!=` or the `&3` mask cannot change any emitted byte. Provable
  unobservability, same class as the unported Ku `RR_READ` arm.
- `sat16_noclamp` — the guard is `if pc < 0.0` where
  `pc = if vehdyn_enabled() { 0.0 } else { 14.7 }` (mdm.rs, SRB Pc with
  K-constants): `pc` is never negative on either branch (probe pins
  `vehdyn_enabled()` false), so removing the clamp is semantics-
  preserving in every headless input — stock C carries the same dead
  guard.


## Ledger

- increment 1 (this commit): full headless port of both TUs, oracle probe
  (19 scenarios), 19 byte-goldens, `tests/co_run.rs` 19/19 green, lib builds
  with zero warnings. Not done: `mdmdev_dump/load`, Ku radar read arm,
  `YAGPC_IMU_OPERATE` env branch beyond default, `set_out_hook` (no
  consumer in this tier — `publish_out` callers rotate externally).
- increment 2 (this commit): executable poison harness `scripts/poison.py`
  (fleet standard: mkdtemp scratch, private CARGO_TARGET_DIR, sequential
  mutants, -j2, RUST_TEST_THREADS=1) + fixtures the recipe needed to be
  executable: `sc_uplink` binds the crew/uplink sockets, `sc_jets` gains
  the real RESET + Pc off-lag edge samples, `sc_dsc_bus` gains the exact
  staleness boundary; goldens regenerated from stock C, co_run 19/19
  byte-identical. Matrix: 22/25 killed, 3 provable survivors (proofs in
  NOTES above); uplink/NSP payload tier now golden-covered.
- tag close: tag `backup/fix-poison-logs-w1c-pre-recreate` (2f6b34a) holds `logs/sw149_mdm_poison.log` (old harness, ends bare `DONE`) whose unclassified `[sat16_noclamp] rc=0` survivor is superseded by this tree's `logs/sw155_poison_mdm.log` (harness-C, 6e442d9, in master): same rc=0 classified proven — `proven survivors ['gps_gate', 'gps_mode_bits', 'sat16_noclamp']; UNPROVEN SURVIVORS/ERRORS: none`, written proof above — tag run closed, tag safe to delete.

## 2026-12-21 sw-177 resync: the +`landaids_init()` line (proven-equivalent)

Upstream mdmdev.c 83f2031..357ffb6 adds exactly one line, `landaids_init()`
inside `mdmdev_reply`'s `if (vehdyn_enabled())` branch (load the runway table
before the vehicle's first step).  In this tier that branch is the vehdyn
tier's job (`src/mdm.rs:777`: landaids_init/vehdyn_advance/publish are driven
externally); `probe.c` stubs vehdyn off, so no mdm golden can reach the line,
and the port cannot regress it.  Its observable effect — the runway ground
registered before step one — is golden-covered in yashuttle-sensors (`GPROV`
P-line) and yashuttle-vehdyn (land/taxi).  No mutant: unreachable by
construction in this tier, cited rather than faked.

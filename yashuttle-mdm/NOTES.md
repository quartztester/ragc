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
| ff/fa hfe/mfe, discretes, NWS, aerosurf, hyd (:1160-1666) | `Mdm::ff_*`/`fa_hfe` etc. | constants pinned incl. `NWS_COUNTS_PER_DEG=2841.6`, `HYD_PRESS_COUNTS=24000` |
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

- **The SVC-latch (`OP_VALUE`) arm of `apply()` is DEAD CODE** for a GPC
  socket: VALUE is the answer to the SVC 25 request 2 / `SETCAMEX`
  late-joiner query, and only a GPC sends one — a GPC receiving one "is
  another computer's answer on a channel we should not be hearing" (its own
  comment). Ported for fidelity, exercised only in its ignore form (GUARD
  stage of `dsc_bus`); **no poison kill is claimed for it**.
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

## Poison recipe (per `scripts/sw142_poison.py` precedent — list only; fleet
runner owns execution; each mutation must turn ≥1 `co_run` test red, rc=101,
restored by `git checkout`)

| name | file | mutation | expected kill |
|---|---|---|---|
| `cmd_chan_mask` | mdm.rs | `cmd_chan`: `& 0x1f` → `& 0x0f` | readback |
| `write_reset_or` | mdm.rs | discrete reset `&= !mask` → `\|= mask` | readback |
| `ff_unit_off` | mdm.rs | `ff_unit` busID-19 → busID-18 | imu |
| `imu_echo_swap` | mdm.rs | `imu_read` w12/w13 echo swap | imu |
| `sat16_noclamp` | mdm.rs | drop `sat16` clamp | readback |
| `crew_dscrt_tbl` | mdm.rs | `crew_dscrt` card table first entry 4→6 | crew |
| `aid_hfe_words` | mdm.rs | AID→HFE base word 21→22 | crew, modes |
| `uplink_magic` | mdm.rs | `"UPL1"` → `"UPL2"` (never matches) | uplink |
| `dl_magic` | mdm.rs | `"DNL1"` frame magic mangled | downlink |
| `dl_left_reset` | mdm.rs | end-of-message op `(op&0xe)==0xe` → `op==0xf` | downlink |
| `pc_pulse_edge` | mdm.rs | jet pulse window `>=` → `>` | jets |
| `gps_mode_bits` | mdm.rs | `mode=(w[1]>>14)&3` → `&7` | gps |
| `gps_gate` | mdm.rs | write gate `w[0]==0xAAAA` → `!=` | gps |
| `fc_bit_gate` | mdm.rs | `cmd & 0x40000` → `cmd & 0x20000` | fcrelay |
| `nws_per_deg` | mdm.rs | `2841.6` → `2840.0` | dec |
| `hyd_counts` | mdm.rs | `HYD_PRESS_COUNTS 24000` → `24001` | hfe |
| `driven_self` | discretes.rs | drop `& !self` in `driven_mask` | dsc_bus |
| `localwired_off` | discretes.rs | drop `mask &= !local_wired` | dsc_bus |
| `value_apply` | discretes.rs | VALUE ignored-arm → apply | dsc_bus GUARD *(the dead-code arm; listed for completeness, NOT counted as a kill)* |
| `gen_on_recv` | discretes.rs | `poll_one` gen++ only when applied | dsc_hist |
| `stale_cmp` | discretes.rs | staleness `<=` → `<` on the stale tick | dsc_bus |
| `rotate_k` | discretes.rs | rotate base `+ (k-1)` → `+ k` | dsc_wire |
| `syncbit_order` | discretes.rs | `sync_code` A/C bits swapped | dsc_bus, dsc_hist |
| `hist_svc_fmt` | discretes.rs | svc dump `pl` halves swapped | dsc_hist |
| `attentive_zero` | discretes.rs | attentive start 1.0 → 0.0 | dsc_bus AGE |

## Ledger

- increment 1 (this commit): full headless port of both TUs, oracle probe
  (19 scenarios), 19 byte-goldens, `tests/co_run.rs` 19/19 green, lib builds
  with zero warnings. Not done: `mdmdev_dump/load`, Ku radar read arm,
  `YAGPC_IMU_OPERATE` env branch beyond default, `set_out_hook` (no
  consumer in this tier — `publish_out` callers rotate externally).

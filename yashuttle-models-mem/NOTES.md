# yashuttle-models-mem — yaGPC2 MMU + MTU memory-unit models (ragc #48 row 13, batch sw-150)

Rust ports of the two in-process *memory-unit* device models of yaGPC2:

* `src/mmu.rs`  ← `src/mmumodel.c` (1345 LoC) — the MMU-2F mass memory
  (tape unit 1 on FC bus 18, unit 2 on bus 19, IUA 11).
* `src/mtu.rs`  ← `src/mtumodel.c` (2338 LoC) — the Master Timing Unit
  (IUA 10, marks command sync on FC buses 10..23, answers time/BITE/MDM
  reads on the forward/aft MDM buses).

Verdict: **PORT**, whole, behind the stock determinism seam — the tier is
pure model logic (position, pacing, replies, taps, capture/restore); the
non-deterministic neighbours (sockets, wall clock, 7z volume archives,
device models behind the MDMs) are out of the tier and named below.

## Stock-as-oracle design

`oracle/probe.c` is a line-oriented driver over the VERBATIM stock tier
files (`oracle/stock/`, compiled with the rest of the stock support TUs
from the read-only reference tree, see `oracle/build.sh`).  `src/driver.rs`
is the byte-twin of that driver over the Rust port, so every golden is a
pure stdout byte-diff: **Rust transcript == stock-C transcript**.

* Time and doubles cross the stream as 16-hex-digit IEEE-754 bit patterns
  (`CLK 408f400000000000` = 1000.0 µs; `0` = NULL pointer / unset), so no
  float formatting ever enters the pin.  Command words are plain hex.
* The stock models report on **stderr**; the probe keeps stderr riding a
  tmpfile from `main()` and `REPORT` flushes everything printed since the
  last REPORT (live `MTUTRACE`/fault lines *and* the report itself) into
  the stdout transcript between `REPORT-BEGIN`/`REPORT-END`.  The Rust
  driver mirrors this with a pending-lines vector.  Lines belonging to the
  delegated device models (`valve:` `eiu:` `mec:` `lps:` `mdmdev:`
  `startrk:` `kuradar:` `vehdyn:`) are filtered — those models link into
  the C oracle but no fixture commands their IUAs, which is also the
  reachability proof for the `Devices` stubs in `src/mtu.rs`.
* `FILE <name> <hex>` writes fixture files (MMUVOL01 volumes) into the
  per-fixture workspace dir; the hex payload is parsed to the end of the
  line (the C probe's line buffer is 128 KiB for exactly this).  `CAT`
  pins dump files as hex so capture/restore is byte-pinned too.

Stock tier pins (sha256, `oracle/stock/`):

```
9a523d965267f8d30ef7b810c4f8a4184fb088a1306e77d260ff1437d771fdeb  mmumodel.c
fb29e68619e5d1ea88d4729f9ca809790c80b746889f1190540acf53b7e10ed3  mtumodel.c
f03687c16afa3188817e2c686b4bfb0498ea6505739820d16f3bf7cc1976aa76  mmumodel.h
3a42df7036e7da161381d23f929f254a31df497ef775950b6ea29c8a471fad53  mtumodel.h
```

`src/fcbustable.rs` (75 read rows + 32 never-receive rows) is GENERATED
from the stock `fcbustable.h` by regex, not hand-typed.

## Goldens (13, all byte-0-diff)

| fixture | what it pins |
|---|---|
| `mtu_time_read` | FIO time read answered + paced drain, BITE/NSP/GPS/RTWD table reads, `unix_now`/`unix_at`, dump/load |
| `mtu_pacing` | atomic message release (nothing before the wire time, all of it after), `POLL` gates, word-time boundary at exactly `k×33 µs` |
| `mtu_wirelog` | `note_arm` listener, words arrive at wire times, MASK/OWN/LOCKED, bus 14 |
| `mtu_envswitch` | `YAGPC_FC_MDM=0` mask change, `YAGPC_FC_ANY_IUA`, `YAGPC_MTU_CENSUS` (IUA-10 **and 12** census lines), unnamed-gpc reply, echo expire off |
| `mtu_echo_carry` | ledger #210: listen-mode echo, backlog carry over a following command, carry overflow drops (`MTU_CARRY_MAX`), `clear_input` |
| `mtu_echo_stale` | echo expiry boundary (`gone = wire + (1+xfer)×33 + margin`) and the 1 ms listening window gating the echo carry |
| `mtu_echo_short` | `YAGPC_MTU_ECHO_STALE_US` floored below the transfer time, so the 200 µs margin alone decides expiry |
| `mtu_carry_fill` | MDM table reads (34/21/4/1-word) answered by the forward MDM, return-word pattern, carry accumulation without overflow |
| `mmu_position_read` | position/POSREQ, paced block read actually delivered (512 words), command-cutoff + block-gap expiry of streamed words, BITE latch clear (read → fault → read shows, next read is zero again), invalid opcode fault, verbose trace t= stamps |
| `mmu_write_stream` | WRITE_ENABLE gate, write-mid-command fault, streamed WRITE intake, dump/load |
| `mmu_volume_dump_load` | MMUVOL01 plain-file volume, data-bearing block reads, capture JSON + blocks.bin hex-pinned, restore + re-read |
| `mmu_overrun_wp` | write-protected volume fault, EOF/clamp of a block-count overrun past the file, position word packing (bof/eof) |
| `mmu_gtg_taps` | listener taps, GPC-to-GPC carry (`YAGPC_GTG`), tap drain/expiry counters |

## Port map / conventions

* Stock's process-wide statics (env caches, wire ring, `mtuTheModel`,
  `__thread` scalars) become per-model fields; the pthread mutex and
  `__atomic` counters collapse to plain fields — the port is sequential
  and `tl_shared/tl_armed/tl_set` keep the same set/read discipline, so
  every transcript is byte-identical for any single-threaded caller.
* Clock injection is the determinism seam: `set_clock`, `set_shared_us`,
  `set_clock_offset`, `set_epoch` take values (stock held `const double*`;
  value-copy is equivalent for the probe's one-value-per-pointer usage).
* `envcache.c`'s pointer-keyed memo is NOT mirrored — Rust reads the env
  per model at first use; fixtures set ENV before any model call so the
  answers coincide, and memoisation is invisible either way.
* `clear_input` semantics are per-device and ported exactly: MTU clears
  everything queued for that computer; MMU clears only its LISTENER tap
  (a commander's reply queue is the unit's own state).

## Deliberately out of tier (named, with why)

* `mmumodel_publish_ready` / `set_discretes`: drive the Discretes register
  through `discretes_publish` and age with `yagpc_monotonic_seconds` (the
  wall clock).  No headless caller exists (the stock probe never calls
  them; the bus reply path never consults them), and the ready rule itself
  (`mm_ready_now`) is exercised indirectly through `in_transfer`/`XFER`.
* Encrypted volume archives (`volsource.c`/7z, the password-never-in-argv
  pipe): I/O tier.  The plain-file branch of `load_volume` is ported and
  pinned, including the error strings and the refuse-on-short-restore rule.
* Device models behind the MDMs (mdmdev crew socket, valve/EIU/MEC/LPS
  reply paths, vehdyn GMT hook): separate ledger tiers; the C oracle links
  them but the stream never issues a command their models answer, so the
  Rust `Devices` answers (false/empty, stock's default-environment answer)
  are the right answers here.
* `YAGPC_MTU_RING` event ring + `mtumodel_dump_ring`: a diagnostic ring
  written by `ring_put` calls; it never feeds back into model state (no
  read path exists except `dump_ring`, which the probe never calls), so
  omitting it is transcript-invisible — which is the unobservability proof.

## Verify

```sh
source ~/.cargo/env
cd yashuttle-models-mem
oracle/build.sh                     # stock C oracle -> oracle/probe
cargo test -j2                      # 10 golden byte-diffs (RUST_TEST_THREADS honoured by golden.rs env lock)
python3 scripts/poison.py           # poison matrix, log at ~/.hermes/cache/scratch/logs/sw150_poison.log
oracle/gen_goldens.sh               # re-derive goldens from the C oracle + Rust self-check
oracle/run_goldens.sh               # committed goldens vs the Rust driver only
```

The crate is not a member of the root workspace (fleet rule: never touch
the root `Cargo.toml`); `cargo test` locally needs either the member line
added uncommitted, or run inside the poison-style scratch copy with an
appended `[workspace]` stanza.

## Quirks found while porting (stock behaviour, pinned as-is)

* The MMU never expires a word inside the block-gap grace (`YAGPC_MMU_BLOCK_GAP`
  × 33 µs, default 256) — beyond it the head words are discarded as the
  bus drains (`wordsLost`).  A command ends the last transfer: every
  still-streamed (paced) queued word is lost at once.
* A position names the GAP after the transport: `position_after` leaves
  `file` where it was (a transfer command carries no file) and sets
  `eof` when the subfile wraps.
* The MTU's atomic-release gate (ledger #240) makes the WHOLE reply
  available at one instant, computed from the command time + word count ×
  33 µs on the shared clock — the goldens pin both the not-ready and the
  released sides of that boundary.
* Backlog carry (`#210`) is always ready regardless of pacing: its wire
  time is already past by construction.
* `SHARED 0` is *set* to 0.0 (the probe comment about "unset" predates the
  model semantics); both drivers pass 0.0 through identically.

## Poison matrix

20 mutants, unique anchors, run by `scripts/poison.py` (scratch copy, own
`CARGO_TARGET_DIR`, `start_new_session` + `killpg` on timeout, sequential,
kill = `cargo test` rc 101; log at `~/.hermes/cache/scratch/logs/sw150_poison.log`).
First run 14/20; the six survivors were all COVERAGE MISSES, each fixed by
extending fixtures (per preamble rule c) — a word-time boundary `RECV` in
`mtu_pacing`, `mtu_echo_stale` (listening window + expiry margin),
`mtu_echo_short` (margin under a low stale floor), an IUA-12 line in the
census fixture, a third BITE read in `mmu_position_read`, and a farther
`MTU_CARRY_MAX` mutation (`2*FF_REPLY_MAX+8 → FF_REPLY_MAX+8`, since 136→128
is provably unobservable through the 42-word carry steps the stream can
produce).  Final run: see log tail.

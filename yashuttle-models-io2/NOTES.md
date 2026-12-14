# yashuttle-models-io2 — the yaGPC2 I/O-model REPORT tier (RAGC #48 row 13, batch sw-150 follow-up)

`std`-only, `#![forbid(unsafe_code)]`.  Ports exactly what the sibling
crate `yashuttle-models-io` (branch `sw-150-models-io`) documents in its
NOTES.md as deliberately NOT ported, and golden-verifies it byte-for-byte
against the stock C:

* **iccmodel report tier** — the lag histogram (8 buckets + min/max +
  negative-lag count), stale-at-command accounting, the FIRST-FULL
  timestamp and full-queue head-age min/mean/max observation, the expiry
  observation counters (runs / skip-for-want-of-clock / oldest head /
  blocked-at-unstamped), the word count queued unstamped, the
  `cmdAsData`/`skipped`/`leftEarly` accounting, and the stderr previews
  `ICCCMD` (capped by `YAGPC_ICCTRACE_MAX`, empty value -> unlimited),
  `ICCSEQ`, `ICCLAG` (60-line cap), `ICCORDER`, `ICCEXPIRE`, `ICCMSG`
  (wanted-header mode AND change-reporting mode) and `ICCMSG-READ`, plus
  the whole `iccmodel_report` transcript and its per-bus/per-reader gates.
* **deumodel dump tier** — every stderr line (`model installed`, `major
  function`, `load started/complete as unit N`, `unheadered fill ...
  ignored`, `transfer abandoned`, `YAGPC_DEUKEYS: unknown key` and
  `delivered`, `YAGPC_DEUTRACE` first-call line), the IBM-float TIMEFILL
  decode with its `nt++ < 4 || nt % 20 == 0` thinning, `deumodel_report`
  (image statistics over `0xc9fb`/`0xc6c6`, `YAGPC_DEUDUMP` big-endian
  image file, `YAGPC_DEUIMAGE` runs with the FCW-glyph renderer
  `deu_render_word`, the counters JSON, the listener line), the
  per-200-command inline report, and every counter the report reads —
  including `dumps`, which stock never increments.

## Verdict

Stock `iccmodel.c` report tier + `deumodel.c` dump tier -> ~1450 lines of
Rust (`src/icc.rs` + the report half of `src/deu.rs`).  Six scenarios,
147 golden lines, byte-identical.  No logic differences found between
stock and the sibling's live-path port; the sibling port's queue/gate/
expiry semantics were reused and re-verified from source here.

## The golden and its mask

This tier is ALL stderr (reports and previews print with
`fprintf(stderr, ...)`), so the goldens in `tests/golden/*.err` are the
stderr transcripts of `oracle/probe.c <scenario>` (stdout discarded).
Stock stamps a few fields with the HOST clock, which cannot be byte-
stable; build.sh masks exactly those, and `tests/co_run.rs::mask()`
applies the identical mask to the Rust capture:

* `t=<num>` after `ICCCMD ` / `ICCSEQ ` / `ICCMSG ` / `ICCMSG-READ ` -> `t=T`
  (`yagpc_monotonic_seconds()`; the Rust port has no host clock and prints
  0.0 there — `crate::monotonic_seconds`)
* `hostGMT=...` -> `hostGMT=T` (the TIMEFILL wall-clock comparison field)
* `wall=<num> s` -> `wall=T s` (the DEUKEYS delivered line)

Everything else — model times scripted through
`iccmodel_note_shared_us`, all counters, all image bytes via the FNV-1a
summary the probe prints for `YAGPC_DEUDUMP`-bus6.bin — is byte-exact
with no masking.

## Scenarios (probe.c; each is a fresh process — the models are statics)

| name | exercises |
|---|---|
| `icc1` | all 8 lag buckets, stale-at-command, unstamped head + blocked expiry, expired word -> skipped position, left-early, order inversion, trace cap 5, queue overflow: drops + FIRST FULL + head ages, clockless reader, report + `clear_input` + second report |
| `icc2` | `YAGPC_ICCMSG` wanted-header mode, `ICCMSG-READ`, report |
| `icc3` | `YAGPC_ICCMSG=` empty -> change-reporting mode (show/suppress/length-change/empty) |
| `icc4` | `YAGPC_ICC_TIMEGATE=0` -> negative lag ("read before they were sent") |
| `deu1` | `DEUMF`, `DEUTRACE`, `DEUKEYS` (unknown key + delivered), unheadered fill, mid-IPL header poll, TIMEFILL x25 (thinning 4+1), format fill, 250-word load complete "as unit 66", MEDS xfer, abandon, listener words, the 200-command inline report, explicit report, `DEUDUMP` file FNV |
| `deu2` | `DEUPRELOADED` + `DEU_EXTRA_PRELOADED`, two units, reports |

## Reproduce

```sh
source ~/.cargo/env
oracle/build.sh                      # stock gcc probe + golden regeneration
# cargo from a scratch COPY of the crate dir (it is not a workspace member):
cp -r yashuttle-models-io2 $SCR/crate && cd $SCR/crate
RUST_TEST_THREADS=1 cargo test --release --test co_run -j2
python3 oracle/poison.py             # 25 mutants, sequential, own scratch+target
```

## Poison menu (25 mutants, all single-anchor; killed-or-proof below)

`icc_hist_bucket` `icc_stalewords_overwrite` `icc_tracecap_off_by_one`
`icc_firstfull_stamp_gate` `icc_headage_mean` `icc_expiry_blocked_continues`
`icc_msg_len_clamp` `icc_msg_change_len_only` `icc_seq_shown_cap`
`icc_lag_shown_cap` `icc_lagneg_gate` `icc_xmitcmds_counter`
`icc_clear_no_count` `icc_msgread_gates` `deu_img_fillpat`
`deu_img_distinct_nonzero` `deu_timefill_thin` `deu_report_200_phase`
`deu_render_textgate` `deu_render_lowmask` `deu_dump_little_endian`
`deu_img_run_wordcap` `deu_listener_line_gate` `deu_wordsout_counter`
`deu_mode_status_gate`.

Harness smoke: `icc_seq_shown_cap` KILLED end-to-end, and an equivalent
edit (lag cap 60 -> 6000, fixtures emit 13 lag lines) verified to
SURVIVE — the harness discriminates, it does not just fail.  Two fixtures
were strengthened after initial survivors, both genuine fixture gaps
kept fixed: no lag sat ON a histogram edge (`icc_hist_bucket`), and the
only `0xc6c6` in the `deu1` image was overwritten by the 250-word dump
fill, so the second fill pattern is now placed in the dump payload
itself and survives into the image the report statistics scan
(`deu_img_fillpat` — killed via the `deu: image .. N fill ..` line).
Result of the full run is recorded in the commit message; survivors are
listed below or must carry a written unobservability proof.

## Quirks kept deliberately (stock, not bugs introduced here)

* `cmdAsData` and `dumps` counters exist and are reported but stock
  increments neither — they print 0; ported as-is.
* The 200-command inline `deumodel_report` fires AFTER `commands++` but
  BEFORE the switch, so the 200th command's own function counter is not
  in its own report (visible in the `deu1` golden).
* `YAGPC_ICCTRACE_MAX` set to the empty string means UNLIMITED (strtol
  parses 0 -> LONG_MAX), not the default.
* TIMEFILL thinning: `nt++ < 4 || nt % 20 == 0` — the post-increment makes
  the 20th (not 21st) fill print.
* `iccmodel_clear_input` zeroes head/count/haveLast but NOT the lag or
  expiry observation counters — the icc1 golden prints two reports around
  it to pin that.

## NOT ported here (out of slice — owned elsewhere; NO [workspace] member added)

* icc dump/load JSON (`iccmodel_dump`/`iccmodel_load`) and `iccmodel_free`
  semantics — sibling crate + ageharness tier.
* The eiu/mec/lps/valve tier — sibling crate `yashuttle-models-io`.
* DEU `YAGPC_DEUTRACE` 5000-call by-bus line is ported but no fixture
  reaches 5000 calls (it would only pad the golden); the DEUKEYS poll/
  wall/sim gates keep the sibling's semantics; the wall clock in the
  delivered line and `deu_wall_seconds` use `std::time::Instant`.

## Post-merge dedupe list (for the consolidation ticket)

When `sw-150-models-io` and this branch are both merged, these are the
parallel implementations to collapse:

1. `yashuttle-models-io::deu` (live path) vs `yashuttle-models-io2::deu`
   (full port incl. reports) — keep this crate's `deu.rs`, make the
   sibling's live-path types/`checksum`/`keycode`/`Batch` parse share it.
2. `yashuttle-models-io::icc` vs `yashuttle-models-io2::icc` — same call:
   fold the report tier into one icc module; the dump/load JSON then lands
   in the merged module too.
3. `getenv`/`scan_f64`/`scan_i_long`/`Svc`/`SvcOut`/`BUSWORD_CMD_SYNC`
   duplicated between the two `lib.rs` files — one shared `yashuttle-
   models-io-common` (or fold io2 into io) once both exist.
4. `oracle/stock/` copies (13 files here, 27 there) and both
   `poison.py`/`build.sh` scripts — one oracle tree per model once merged.
5. `hostlog` (this crate) is the reusable stderr-capture seam; if the
   sibling adopts stderr goldens too, share it.

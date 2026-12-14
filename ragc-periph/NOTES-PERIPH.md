# ragc-periph peripheral-port notes (tracker #47, batch sw-139)

Stock baseline: pinned `/home/erik/workspace/agc-tools-virtualagc` HEAD.
Oracle rebuild: `oracle/build.sh` (STOCK env override; outputs to
`oracle/bin/`, never /tmp). Goldens: `tests/golden/*.in|.out`, diffed by
`tests/sw139_stock_diff.rs`.

## yaACA3 — DONE (protocol tier)

- Ported core (`src/aca3.rs`): `Translate()` raw→±57 deadzone/scaling,
  `UpdateJoystick()` change dispatch, `PrintJoy()` ch31 status word +
  ch170/166/167 1's-complement emission + ch431 mask packet + local
  display line, `ServiceJoystick_sdl()` init/attach state machine with
  axis-parameter derivation (midpoint/deadzone/divisor), `PulseACA()`
  connection manager. SDL/sockets are arguments/events, not code.
- Oracle: stock `yaACA3.c` linked VERBATIM (`-Dmain=stock_main`,
  nanosleep/recv/send/CallSocket renamed to shims, fake `SDL.h` — SDL
  dev headers ABSENT on this machine). 12-tick scripted joystick session,
  0-diff: `aca3_stock_stream_diff`.
- Stock quirk pinned: the ch431 mask packet aliases onto ch31 through the
  stock 8-bit `ParseIoPacket` view (bit 8 = u-bit), so the golden shows
  two `O 0031` packets per status change. yaagc-protocol's parse masks
  0x3F and does NOT reproduce this — the test keeps a stock-faithful
  0x1F replica instead.
- Skipped (GUI/hardware, named): `ServiceJoystick_sdl`'s literal SDL
  calls (device enumeration; modeled), `--pitch/--roll/--yaw` cfg-file
  read/write and the CLI arg parser (env plumbing), the stdout banner's
  `__DATE__/__TIME__` lines (stripped from goldens).

## yaUplinkBlock1 — DONE

- Ported core (`src/uplink_b1.rs`): ASCII→Block-1 keycode map (stock
  main lines 181-204), `OutputKeycode()` ch41 encoding
  `Keycode | ((Keycode^037)<<5) | (Keycode<<10)`, pre-loop + in-loop
  dial state machine.
- Oracle: stock `yaUplinkBlock1.c` linked VERBATIM in `--batch` mode
  (fake `ncurses.h` — ncurses headers ABSENT here; send/usleep/
  CallSocket shimmed). Full 36-line keystroke stream 0-diff:
  `uplink_b1_stock_stream_diff`. Note the stock 8-byte send carries only
  the trailing FormIoPacket initialized (mask line commented out in
  stock); the capture decodes bytes [4..8).
- Skipped (GUI, named): the interactive ncurses branch (`initscr`/
  `getch`; batch mode is the deterministic path), `--port` parsing.

## yaDEDA — non-GTK core DONE; rest of app document-skipped

- `callbacks.c` holds the whole deterministic core: keypad FSM
  (`ProcessDigit` per-key position legality, `OperatorError`, all
  `on_Key*` handlers incl. the `NumOutPacket=10` "CLR not pressed"
  sentinel and the READOUT-after-HOLD revival), the DEDA shift-out path
  (type 040 discrete → ch7 nibble, ch5 READ OUT/ENTR release, 1 s
  virtual-clock timeout → 0x0f fill), and telemetry in (type 027 nibbles
  → 9-packet → 3-digit/sign/5-digit display; in-packet timeout resets).
- Ported in `src/deda.rs`; the `my_gtk_image_set_from_file` HalfSize
  basename scan is ported as `half_size_insert_point`. GTK widget
  plumbing = `DedaEvent::Image` (basename observable).
- Oracle: stock `callbacks.c` compiled VERBATIM against fake `gtk/gtk.h`
  (gtk+-2.0 ABSENT on this machine — `pkg-config --exists gtk+-2.0` →
  GTK2_NO; same typedef-shim precedent as `dsky-rs/oracle/cfg_oracle.c`),
  times()/sysconf()/send() renamed via -D. Two goldens 0-diff:
  `deda_stock_stream_diff` (entry/ENTR/shift-out/telemetry/timeouts/
  OPR-ERR/overflow/READOUT+HOLD) and `deda_halfsize_stock_stream_diff`
  (h-prefix scan).
- Document-skipped (pure GTK app shell, named evidence): `main.c`
  (gtk_init/socket connect loop), `interface.c` + `hCreateMainWindow.c`
  + `support.c` (glade window/widget/pixmap machinery), `Backtrace.c`
  (crash printer). No further deterministic channel logic exists in them:
  every channel/telemetry path lives in `callbacks.c` (verified by
  reading all 6 files; only callbacks.c references FormIoPacketAGS /
  OutputData / ActOnIncomingIO).
- Not ported from callbacks.c: `LocateWidgets`/`ClearTheDisplay` widget
  lookups (NULL-widget semantics), `ShowPackets` malformed-packet hex
  dump (oracle feeds only well-formed packets), the win32 `times()`
  shim, `--relative-pixmaps` prefix switch (prefix invisible to the
  basename-capturing oracle; basename semantics covered).

## Engine co-run tier — why not used here

All three peripherals are socket clients OUTSIDE the AGC (they push
packets to yaAGC over TCP like yaDSKY does), unlike the in-engine
downrupt/dsky Cell-routing peripherals: no `cpu.write_io` channel writes
exist in the stock sources, so the correct differential tier is the
yaAGC/AGS packet-stream 0-diff above (sw-120 `O <ch> <val>` output-twin
contract), not a scripted CPU co-run.

## Mutation kills (sw-139)

8/8 first-pass KILLED (rc=101 + exact `... FAILED` line each), log:
`~/.hermes/cache/scratch/logs/sw139_poison.log` —
aca3_new31_mask, aca3_deadzone, uplink_encode, uplink_map,
deda_sign_slot, deda_entr_word, deda_shift_fill, deda_timeout;
post-restore solo run GREEN rc=0, `git diff --exit-code` clean.

# sw-140 — batch 113 (#48 row 1 second half: yaACA, yaACA2, yaTelemetry, MessageBox, sterm)

## Per-module verdict

| stock module | verdict | Rust home | golden |
|---|---|---|---|
| yaACA (C/allegro, 755 LoC) | PORTED core | `src/aca1.rs` | `aca1_basic` 0-diff |
| yaACA2 (C++/wx, 941 LoC) | PORTED core | `src/aca2.rs` | `aca2_basic` 0-diff |
| yaTelemetry (C++/wx, 1385 LoC) | PORTED framing core | `src/telemetry.rs` | `telemetry_basic` 0-diff + `telemetry_print_clipping` |
| yaDEDA2 (C++/wx, 1183 LoC) | ALREADY COVERED (sw-139 `deda.rs`) — the wx shell is a reskin of the GTK yaDEDA FSM already proven token-identical (`diff` of `HandleDigit`/`OnDigitTimer`/`ClearLine`/`Scroll` against `callbacks.c`: same state updates); no new golden needed | `src/deda.rs` | existing `deda_stock_stream_diff` |
| MessageBox (110 LoC) | DOCUMENT-SKIPPED | — | evidence below |
| sterm (180 LoC) | DOCUMENT-SKIPPED | — | evidence below |

## Document-skip evidence (MessageBox / sterm)

`MessageBox/MessageBox.cpp` + `.h`: 110 lines, `MessageBoxAppClass: public
wxApp` frame wrapping one `wxMessageDialog`; grep for
`socket|recv|send(|FormIoPacket|ParseIoPacket` = 0 hits in both files.
`sterm/sterm.cpp` + `.h`: 180 lines, `StermAppClass: public wxApp`
text-frame; grep `socket|recv|send|open|serial|termios|Read|Write` in
sterm.cpp = 0 hits (the serial/pty plumbing lives in yaAGC `--stdout`,
not here). Deterministic surface <50 LoC pure-GUI wrapper in both — same
precedent as the yaDEDA GUI-shell skip above.

## yaACA2 vs yaACA3 diff report (honest)

Core math IDENTICAL (Translate ch31/170/166/167 encoding): shared as
`aca3::translate_reading` / `aca3::status31_mask` rather than duplicated.
Genuine differences kept in `aca2.rs`:
- wxJoystick enumeration with absent-axis fallback Midpoint=0,
  Deadzone=13, Divisor=2 (SDL aca3 uses axis-enumerated ranges).
- `UpdateJoystick` has no `First` flag: `Last31=-1`, `LastAdjusted*=1000`
  statics; first connected tick emits ch31 pair via the -1 sentinel.
- `OutputTranslated` assigns `LastAdjusted*` in the ARGUMENT list even
  when socket==-1 (stock C sequencing quirk — replicated; the first
  unconnected tick consumes the initial send of 170/166/167).
- `PulseACA`: startup-delay counter + reuses ServerSocket without the
  `IoErrorCount>10` reconnect path aca3 has.
Separate files justified; `aca1.rs` differs again (f32 scale+offset,
inline ±13/2 translate on SCALED values, 8-byte ch431+ch31 burst).

## yaTelemetry scope note

The module's deterministic surface = byte-framer + yaAGC 00/01/10/11
signature + ParseIoPacket dispatch (`feed_byte`/`act_on_incoming_io`,
0-diff golden incl. mid-packet restart shapes and the dead
`IoErrorCount` branch) + `Print()` screen-window clipping
(`clip_print`, incl. the len-0-at-COLS slip the stock guard allows).
`DecodeDigitalDownlink`/downlist specs + Sbuffer rendering live in
`yaAGC/` (yaAGC module's files, listed there in #48), surfaced here as
`TelemetryEvent::Dispatch(ch, val)`.

## Oracle inventory (all stock sources VERBATIM, built by oracle/build.sh)

- `aca1_oracle`: yaACA.c + fake `include/allegro.h` (Allegro dev absent);
  probe `aca1_probe.c` scripts `joy[].pos`, stages yaACA-0.cfg, shims
  send/recv/CallSocket/nanosleep. Golden preamble stripped after the
  `Left roll... negative values.` banner line.
- `aca2_oracle`: yaACA2.cpp + fake `include/wx/_shim.h` (wx dev absent,
  `pkg-config wxgtk-3.0` NO; IMPLEMENT_APP redefined to instantiate only);
  probe `a2_probe.cpp` drives OnInit + per-tick `TimerClass::Notify` via
  the fake `wxTimer::Fire`, labels captured as `L <text>`. Preamble
  stripped after `Refer to` (banner carries `__DATE__`).
- `telem_oracle`: verbatim Notify/ActOnIncomingIO framing loops + stock
  `agc_utilities.o` ParseIoPacket/FormIoPacket; probe `telem_probe.c`.

## Mutation kills (sw-140) — log `~/.hermes/cache/scratch/logs/sw140_poison.log`

KILLED (rc=101): ACA2_XLATE_DZ, ACA2_LAST31, ACA2_LAST31B, ACA1_PITCH_OFF,
ACA1_CLAMP (after anchor correction: condition-only sed was a no-op —
assignment stayed 127), ACA1_DZ, ACA3_STATUS31_ROLLBIT (regression on the
re-extracted shared helper), TELE_SIG, TELE_FRAME.
Honest SURVIVEDs: ACA3_XLATE_DZ (divisor-16 truncation absorbs the +1
deadzone shift for every golden input — equivalent mutant, negative
branch +1 does kill via ACA2), TELE_ERRCOUNT (stock dead branch: the
ActOnIncomingIO signature mask is the ParseIoPacket mask, so
IoErrorCount++ is unreachable in stock and in the port alike).
Process lesson recorded the hard way: poison scripts must restore with
`cp` backups, not `git checkout --` (untracked new ports get CLOBBERED;
v1 run wiped the uncommitted aca3 helper extraction, re-applied + re-greened).

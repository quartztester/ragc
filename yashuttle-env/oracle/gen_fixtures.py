#!/usr/bin/env python3
"""Generate tests/fixtures/NN-*.in (+ .env sidecars) for the rtpacer goldens.
Values are written as raw f64 hex bits so the probe never parses a float
literal. Regenerate then run oracle/run_goldens.sh to refresh goldens."""
import struct, os

def b(x):
    return '%016x' % struct.unpack('<Q', struct.pack('<d', x))[0]

FX = os.path.join(os.path.dirname(__file__), '..', 'tests', 'fixtures')
os.makedirs(FX, exist_ok=True)

T1000 = b(1000.0); T1001 = b(1001.0); T1002 = b(1002.0)
SIM0 = b(500000.0)          # 0.5 s of sim time in microseconds
ONE = b(1.0); F2 = b(2.0); F05 = b(0.5); ZERO = b(0.0); NEG1 = b(-1.0)
NAN = b(float('nan')); TO = b(1000.0); TO2 = b(2000.0)
D = {}  # name -> list of lines
E = {}  # name -> list of env lines

def add(name, lines, env=None):
    D[name] = lines
    E[name] = env or []

add('00-baseline', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO, 'GPCID 3', 'DUMP', 'AHEAD',
 'T '+T1001, 'AHEAD', 'SIM '+b(1500000.0), 'AHEAD', 'WALLMS', 'PAUSED',
 'RESNAME 0', 'RESNAME 1', 'RESNAME 2', 'RESNAME 3', 'RESNAME 99'])

add('01-lead-sleep', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO, 'GPCID 1',
 'SIM '+b(510000.0), 'AHEAD', 'PACE', 'DUMP',   # 10 ms lead -> sleep 10 ms
 'PACE',                                        # lead 0 -> no sleep
 'SIM '+b(511000.0), 'PACE',                    # 1 ms lead <= minSleepMs
 'SIM '+b(514000.0), 'AHEAD', 'PACE',           # 4 ms lead -> sleep 4 ms
 'DUMP',
 'INIT '+ZERO+' '+TO, 'AHEAD', 'PACE',          # factor 0: ahead==0, no sleep
 'INIT '+NAN+' '+TO, 'AHEAD', 'PACE',           # NaN factor guard
 'INIT '+NEG1+' '+TO, 'AHEAD',                  # negative factor guard
 'DUMP'])

add('02-behind-rebase', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'T '+b(1010.0), 'AHEAD', 'REBASE 0', 'AHEAD', 'REBASE 3', 'DUMP',   # behind 10 s, pace why; 2nd rebase: behind -0.0 NOT counted
 'T '+b(1020.0), 'REBASE 2',                             # peer why
 'T '+b(1030.0), 'REBASE 1',                             # wake why
 'T '+b(1040.0), 'RESYNC', 'WALLMS',                     # resync why
 'T '+b(1050.0), 'AHEAD',                                # behind again, no rebase
 'SIM '+b(10000000.0), 'AHEAD', 'REBASE 1',              # ahead -> not counted
 'DUMP'])

add('03-rate-pause', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO, 'GPCID 2',
 'RATEFILE 0', 'PAUSEPOLL', 'AHEAD', 'DUMP',        # paused: ahead forced 0
 'PACE',                                            # paused: no pacing
 'T '+T1001, 'PAUSEPOLL', 'AHEAD',                  # paused: ahead stays +0.0 despite wall drift
 'SIM '+b(520000.0), 'AHEAD',                       # paused: even with sim drift
 'ADVANCE', 'DUMP',                                 # paused: waiting + idle re-anchor
 'RATEFILE -5', 'PAUSEPOLL',                        # v<0 ignored
 'RATEFILE abc', 'PAUSEPOLL',                       # no prefix
 'RATEFILE', 'PAUSEPOLL',                           # empty file: ok==0
 'RATEFILE 0', 'PAUSEPOLL',                         # paused already: silent
 'DUMP'], ['YAGPC_RATE_FILE=1'])

add('04-rate-resume', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO, 'GPCID 2',
 'RATEFILE 0', 'PAUSEPOLL', 'PAUSED',
 'RATEFILE 4', 'PAUSEPOLL', 'DUMP',                 # RESUMED, rate 0 -> 4; re-origin
 'T '+b(1000.1), 'AHEAD',                           # clocks re-origined at 1000
 'RATEFILE 0', 'PAUSEPOLL',
 'RATEFILE  2.5xyz', 'PAUSEPOLL',                   # leading space + junk tail
 'RATEFILE 0x1.8p1', 'PAUSEPOLL',                   # glibc scanf hex float?
 'RATEFILE -0', 'PAUSEPOLL', 'PAUSED', 'DUMP',      # -0.0 == 0.0 -> pause quirk
 'RATEFILE 3.75', 'PAUSEPOLL',                      # %g on the notice line
 'RATEFILE 3.75', 'PAUSEPOLL',                      # same factor: silent
 'RATEFILE 0', 'PAUSEPOLL',
 'RATEFILE 3.75', 'PAUSEPOLL',                      # v==factor BUT paused: resume path
 'DUMP'], ['YAGPC_RATE_FILE=1'])

add('05-rate-throttle', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'RATEFILE 2', 'PAUSEPOLL',                         # pause_poll zeroes throttle
 'RATEFILE 3', 'PACE', 'DUMP',                      # 0 s < 0.5 s: ignored
 'T '+b(1000.6), 'PACE', 'DUMP',                    # 0.6 s: applied
 'RATEFILE 9', 'PACE', 'DUMP'], ['YAGPC_RATE_FILE=1'])

add('06-idle-catchup', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'WAIT 1', 'CANWAKE 1', 'WAKEONADV 0',
 'T '+b(1000.010), 'ENTERIDLE',
 'ADVANCE', 'ADVANCE', 'ADVANCE', 'DUMP',           # 10 ms owed: 5+5+0, capped x2
 'T '+b(1002.0), 'ADVANCE', 'DUMP',                 # idle 1990 ms > 1000 -> timeout
 'WAIT 0', 'ADVANCE', 'DUMP'])                      # wait cleared -> resumed, no advance

add('07-catchup-env', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'WAIT 1', 'T '+b(1000.010), 'ENTERIDLE',
 'ADVANCE', 'ADVANCE',                              # cap 1.25 ms
 'T '+b(1000.011), 'ADVANCE',                       # owed now 0: no ADV
 'DUMP'], ['YAGPC_IDLE_CATCHUP_MS=1.25'])

add('08-catchup-badenv', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'SETCAP '+b(50000.0),                              # env IS set -> override ignored
 'WAIT 1', 'T '+b(1000.010), 'ENTERIDLE',
 'ADVANCE', 'DUMP'],                                # default 5 ms cap wins
 ['YAGPC_IDLE_CATCHUP_MS=junk'])

add('09-cap-override', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'SETCAP '+b(50000.0), 'SETCAP '+ZERO, 'SETCAP '+NEG1,   # 0/-1 ignored by ns>0 guard
 'WAIT 1', 'T '+b(1000.010), 'ENTERIDLE',
 'ADVANCE', 'DUMP'])                                 # ADV 50000, capped, no trace

add('10-catchup-trace', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'WAIT 1', 'T '+b(1000.010), 'ENTERIDLE',
 'ADVANCE',                                         # owed 10 ms -> cap 2 ms > 1 ms: CATCHUP line
 'T '+b(1000.011), 'ADVANCE',                       # owed small: no line
 'DUMP'], ['YAGPC_IDLE_CATCHUP_MS=2', 'YAGPC_IDLE_CATCHUP_TRACE=1'])

add('11-reinit-paused', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO, 'GPCID 5',
 'RATEFILE 0', 'PAUSEPOLL', 'PAUSED',
 'INIT '+F2+' '+TO2,                                # rtpacer_init does NOT clear paused
 'PAUSED', 'DUMP',
 'PAUSEPOLL', 'DUMP'], ['YAGPC_RATE_FILE=1'])

add('12-masked-timeout', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'WAIT 1', 'CANWAKE 0', 'ADVANCE', 'DUMP',          # masked before idle-wall stat
 'CANWAKE 1', 'WAKEONADV 0', 'ENTERIDLE',
 'T '+b(1000.010), 'ADVANCE',                       # waiting, capped advance 5 ms
 'T '+b(1002.0), 'ADVANCE', 'DUMP',                 # timeout
 'WAKEONADV 1', 'ADVANCE', 'DUMP'])                 # advance clears wait -> resumed

add('13-notes', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'NOTELOOP '+b(1.5)+' '+b(3.25), 'NOTELOOP '+b(0.25)+' '+b(0.5),
 'NOTEPEER '+b(0.5)+' 1', 'NOTEPEER '+b(0.25)+' 0',
 'NOTEBUS '+b(0.001), 'NOTEBUS '+b(0.002),
 'NOTEEXEC '+b(0.123456), 'NOTEEXEC '+b(0.123456), 'NOTEEXEC '+b(0.000999),
 'DUMP'])

add('14-pacetrace', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO, 'GPCID 1',
 'PACE',                                            # gap 0 < 2 s: no report
 'SIM '+b(510000.0), 'PACE',                        # sleeps 10 ms, gap still < 2
 'T '+b(1002.5), 'PACE', 'DUMP',                    # report block 1
 'T '+b(1004.0), 'PACE',                            # gap 1.5 < 2: none
 'T '+b(1004.6), 'PACE', 'DUMP'], ['YAGPC_PACETRACE=1'])

add('15-report-math', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO, 'GPCID 7',
 'NOTEEXEC '+b(0.123456), 'NOTEEXEC '+b(0.123456), 'NOTEEXEC '+b(0.000999),
 'NOTEBUS '+b(0.001), 'NOTEPEER '+b(0.5)+' 1', 'NOTEPEER '+b(0.25)+' 0',
 'NOTELOOP '+b(1.5)+' '+b(3.25),
 'T '+b(1001.0), 'REBASE 1',                        # wake write-off 1000 ms
 'WAIT 1', 'T '+b(1001.010), 'ENTERIDLE', 'ADVANCE',
 'SIM '+b(515000.0), 'PACE',                        # sleeps off part of the lead
 'T '+b(1003.6), 'PACE', 'DUMP'], ['YAGPC_PACETRACE=1'])

add('16-gfmt', ['GPRINT '+b(v) for v in [
 0.0, -0.0, float('nan'), float('inf'), float('-inf'),
 0.0001, 1e-5, 9.9999999e-5, 0.0000999999999, 0.000123456789,
 99999.95, 99999.4, 100000.0, 123456.7, 123456.5, 999999.5, 999999.4,
 1234567.0, 1e6, 99999999.0, 1e20, 1e-45, 1e-320,
 0.5, 2.5, 3.75, -123456.7, -0.000123456789, 1048576.0,
 9007199254740993.0, 0.123456789, 123456789012345.0]])

add('17-ahead-factors', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+F2+' '+TO,
 'SIM '+b(510000.0), 'AHEAD',                       # +10 ms sim / 2 = +5 ms
 'T '+b(1000.002), 'AHEAD', 'PACE', 'DUMP',         # lead 3 ms -> sleep 3 ms
 'INIT '+F05+' '+TO, 'AHEAD',                       # behind / 0.5 doubles
 'INIT '+NAN+' '+TO, 'AHEAD', 'PACE',
 'INIT '+NEG1+' '+TO, 'AHEAD',
 'DUMP',
 'INIT '+F2+' '+TO, 'WAIT 1', 'WAKEONADV 0',        # owed scales by factor
 'T '+b(1000.008), 'ENTERIDLE', 'ADVANCE', 'DUMP']) # 3 ms behind x2 > 5 ms cap

add('18-timeout-boundary', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'WAIT 1', 'ENTERIDLE',
 'T '+b(1000.1), 'ADVANCE', 'DUMP',                 # idle 99.999... ms: not > 1000? (TO=1000 ms -> waiting)
 'T '+b(1000.2), 'ADVANCE',                         # idle 200 ms vs TO=1000: waiting
 'INIT '+ONE+' '+b(0.1), 'WAIT 1', 'ENTERIDLE',     # TO = 0.1 ms
 'T '+b(1000.2), 'ADVANCE', 'DUMP'])                # idle 200 ms > 0.1 -> timeout

add('19-advance-stats', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'WAIT 1', 'WAKEONADV 0', 'CANWAKE 1', 'ENTERIDLE',
 'T '+b(1000.010), 'ADVANCE', 'ADVANCE', 'DUMP',    # idlecalls 2, idlewall frozen 0
 'RESYNC', 'DUMP',                                  # rebase behind, idle re-anchor
 'ENTERIDLE', 'T '+b(1000.5), 'ADVANCE', 'DUMP',    # idle 500 ms < 1000: waiting
 'T '+b(1002.0), 'ADVANCE', 'DUMP'])                # timeout

add('20-ratefile-edge', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'RATEFILE', 'PAUSEPOLL',                           # empty file
 'RATEFILE   ', 'PAUSEPOLL',                        # whitespace only
 'RATEFILE .5', 'PAUSEPOLL', 'DUMP',                # 0.5, %g on notice
 'RATEFILE +2e0', 'PAUSEPOLL',                      # explicit sign/exponent
 'RATEFILE 0.0001', 'PAUSEPOLL',                    # %g decimal threshold
 'RATEFILE 100000', 'PAUSEPOLL',
 'RATEFILE 0', 'PAUSEPOLL',                         # pause from positive factor
 'DUMP'], ['YAGPC_RATE_FILE=1'])

add('21-catchup-zeroenv', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'WAIT 1', 'T '+b(1000.010), 'ENTERIDLE',
 'ADVANCE', 'DUMP'],                                # v>0 rejects 0 -> default 5 ms
 ['YAGPC_IDLE_CATCHUP_MS=0'])

add('22-catchup-trailing', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'WAIT 1', 'T '+b(1000.010), 'ENTERIDLE',
 'ADVANCE', 'DUMP'],                                # full-string rule: junk tail rejected
 ['YAGPC_IDLE_CATCHUP_MS=1.5junk'])

add('23-catchup-leadws', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,
 'WAIT 1', 'T '+b(1000.010), 'ENTERIDLE',
 'ADVANCE', 'DUMP'],                                # strtod skips leading blanks: cap 0.5 ms
 ['YAGPC_IDLE_CATCHUP_MS= 0.5'])

add('24-exact-cap', [
 'T '+T1000, 'SIM '+SIM0, 'INIT '+ONE+' '+TO,       # clock FROZEN at wallStart: wallMs exact 0
 'WAIT 1', 'WAKEONADV 0',
 'SIM '+b(490000.0),                                 # sim exactly -10 ms -> owed 1e7
 'ENTERIDLE', 'ADVANCE',                             # capped: ADV 5e6, calls 1
 'ADVANCE',                                          # owed EXACTLY 5e6 == cap: ADV but NOT counted
 'DUMP',
 'ADVANCE', 'DUMP'],                                 # owed 0: no ADV at all
 [])

for name, lines in D.items():
    with open(os.path.join(FX, name + '.in'), 'w') as f:
        f.write('\n'.join(lines) + '\n')
    with open(os.path.join(FX, name + '.env'), 'w') as f:
        f.write('\n'.join(E[name]) + ('\n' if E[name] else ''))
print(f'wrote {len(D)} fixtures')

# sw-116 scripted-input oracle harness (batch 89, issue #21)

`script_dump.c` — stock yaAGC retire-dump with a retire-indexed channel
campaign (same line contract as ../golden + l131_oracle_dump.rs). Build:

    gcc -O1 -I<virtualagc>/yaAGC -o script_dump script_dump.c \
        <virtualagc>/yaAGC/agc_engine.c <virtualagc>/yaAGC/Backtrace.c \
        <virtualagc>/yaAGC/NullAPI.c

Run (rope = ragc-ropes/res/LUMINARY131.ROM, vb.bin-order, BE>>1):

    ./script_dump <rope> 200000 ../golden/sw116_campaign.txt > dump.txt

Golden: `../golden/sw116_l131_scripted_yaagc_200k.txt` was produced by this
exact binary against pinned virtualagc HEAD (agc_engine.c 0-diff baseline),
stock tree UNMODIFIED. Oracle scratch copy of everything:
~/.hermes/cache/scratch/sw116_oracle/.

## sw-117 campaign #2 (batch 90)

Same binary (with the added `D ch val` action = CpuWriteIO). Schedule:
`../golden/sw117_campaign2.txt` (batch-89 events kept byte-identical so the
539-retire GOJAM grid after 91000 stays valid), golden:
`../golden/sw117_campaign2_yaagc_200k.txt`. ragc twin:
`../l131_scripted_dump2.rs`. Coverage: TC uplink ingest landing mid
KEYRUPT→PTC→INTPRET execution (back-to-back U pulses → UPLINK-TOO-FAST
path), Night-Watchman windows under dense ch-traffic bursts, RUPT-lock
arm/check windows with software ch11 RESTART-lamp clears (D 11 1000,
agc_engine.c:649-655). RNRAD shift-in NOT covered: SocketAPI socket path
only, no socket in either harness.

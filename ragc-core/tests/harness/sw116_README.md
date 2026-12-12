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

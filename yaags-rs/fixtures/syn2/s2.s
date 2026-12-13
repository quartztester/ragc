        ORG     4000
TOP     CLA
        ADD     ONE,0
        STO     SUM,0
        ADD     TWO,0
        SUB     SIX,0
        STO     TOP,0
        TOV     MID,0
        TMI     MID,0
        ORG     4010
MID     AXT     3,0
        TIX     SKIP,0
SKIP    TSQ     DIVI,0
        ORG     4020
DIVI    CLA
        ADD     SEV,0
        DVP     TWO,0
        TRA     WAIT,0
        ORG     4030
WAIT    DLY     FINI,0
        ORG     4040
FINI    STO     DONE,0
LOOP    TRA     LOOP,0
        ORG     6000
        TRA     TOP,0
        ORG     2000
SUM     OCT     000000
ONE     OCT     000001
TWO     OCT     000002
SIX     OCT     000006
SEV     OCT     000007
DONE    OCT     000000
        END

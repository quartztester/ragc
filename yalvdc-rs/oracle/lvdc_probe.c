/* lvdc_probe.c — golden-trace probe for the stock yaLVDC LVDC engine.
 *
 * Links the PINNED stock readAssemblies.c + runOneInstruction.c verbatim
 * (see build.sh for the exact gcc line) and drives them for a fixed
 * number of runOneInstruction() calls, dumping one deterministic line
 * per step AFTER each call.  Mirrors the main-loop order of stock
 * yaLVDC.c's free-run inner loop: checkForInterrupts(); then
 * runOneInstruction().  The processInterruptsAndIO()/virtualWire tier
 * (LVDA sockets, typewriter/printer busy fakes, telemetry) is NOT
 * called: runOneInstruction only mutates state.pio[], and PIO reads
 * read state.pio[] back, so the engine tier is closed and
 * deterministic without it.  No realtime pacing (the stock loop's
 * targetCycles wall-clock gate is simply absent), no sockets, no
 * termios kbhit.  This is the yaags-rs/oracle/aea_probe.c pattern.
 *
 * Boot sequence replicates stock main() exactly:
 *   state.prsParityDelayCount = 100;  (wiped by readAssemblies' memset,
 *                                      replicated for fidelity)
 *   readAssemblies();                 (cold-start: readCore skipped)
 *   state.hopSaver = 0; state.hop = 0;
 *
 * Usage: lvdc_probe ASSEMBLY_BASE STEPS [PTC|LVDC]  (e.g. lvdc_probe PAST 2000)
 *   cwd must contain ASSEMBLY_BASE.tsv/.sym/.src (run from a scratch
 *   copy; the pinned tree is read-only).  Env LVDC_PROBE_PR=1 appends a
 *   " PR=%09o" fold column (pins prs[] stores; default off so the
 *   past_ptc_s92 golden stays byte-identical).
 */
#include "yaLVDC.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* --- globals that stock defines in TUs we deliberately do NOT link --- */
int ptc = 1;                    /* default: PAST is the PTC ADAPT self-test */
int runStepN = 0;
unsigned long cycleCount = 0;
FILE *pioLogFile = NULL;
int pioLogFlags = 0;
int printerOctalMode = 0;       /* virtualWire.c */
int panelPause = 0;             /* CIO 240 PROG ERR can set it; we halt */

/* virtualWire.c stub: no sockets, no peripheral clients. */
int pendingVirtualWireActivity(void) { return 0; }

static unsigned long
foldCore(void)
{
    unsigned long s = 0;
    int m, sec, syl, loc;
    for (m = 0; m < 8; m++)
        for (sec = 0; sec < 16; sec++)
            for (syl = 0; syl < 3; syl++)
                for (loc = 0; loc < 256; loc++)
                    s += (unsigned long)(unsigned int)state.core[m][sec][syl][loc];
    return s & 0777777777u;
}

static unsigned long
foldPio(void)
{
    unsigned long s = 0;
    int i;
    for (i = 0; i < 01000; i++)
        s += (unsigned long)(unsigned int)state.pio[i];
    return s & 0777777777u;
}

static unsigned long
foldPrs(void)
{
    unsigned long s = 0;
    int i;
    for (i = 0; i < 01000; i++)
        s += (unsigned long)(unsigned int)state.prs[i];
    return s & 0777777777u;
}

int
main(int argc, char *argv[])
{
    int steps, i, cyclesUsed, prCol;

    if (argc < 3)
    {
        printf("usage: lvdc_probe ASSEMBLY_BASE STEPS [PTC|LVDC]\n");
        return 1;
    }
    steps = atoi(argv[2]);
    if (argc > 3 && !strcmp(argv[3], "LVDC"))
        ptc = 0;
    prCol = getenv("LVDC_PROBE_PR") != NULL;

    /* stock main() sets these before readAssemblies() */
    state.prsParityDelayCount = 100;
    assemblies[numAssemblies++].name = argv[1];
    if (readAssemblies())
    {
        printf("LOADFAIL\n");
        return 1;
    }
    state.hopSaver = 0;
    state.hop = 0;

    for (i = 1; i <= steps; i++)
    {
        int ret;
        checkForInterrupts();
        ret = runOneInstruction(&cyclesUsed);
        if (!ret)
        {
            cycleCount += cyclesUsed;
            processInterruptsAndIO();
        }
        printf("S %05d HOP=%09o ACC=%09o PQ=%09o SAV=%09o INS=%05o CU=%d CY=%lu PD=%d MPC=%d IIC=%d CK=%09lo PK=%09lo",
            i, (unsigned)state.hop, (unsigned)state.acc, (unsigned)state.pq,
            (unsigned)state.hopSaver, (unsigned)(state.lastInstruction & 0177777),
            ret ? 0 : cyclesUsed, cycleCount,
            state.pendingInstruction.pending, state.mpyDivCount,
            state.inhibitInterruptCycles, foldCore(), foldPio());
        if (prCol)
            printf(" PR=%09lo", foldPrs());
        printf("\n");
        if (ret)
        {
            printf("HALT i=%d ret=%d\n", i, ret);
            break;
        }
        if (panelPause)
        {
            printf("PANELPAUSE i=%d\n", i);
            break;
        }
    }
    return 0;
}

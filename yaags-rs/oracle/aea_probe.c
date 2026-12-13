/* aea_probe.c — golden-trace probe for the stock yaAGS AEA engine.
 *
 * Links the PINNED stock aea_engine.c + aea_engine_init.c verbatim (see
 * oracle/build.sh for the exact gcc line) and drives them for a fixed
 * number of aea_engine() calls, dumping one deterministic line per
 * step AFTER each call.  The engine's own stdout messages (e.g.
 * "Unassigned opcode...") interleave with the dump lines in stream
 * order, so the probe's stdout as a whole is the golden stream:
 * no realtime pacing, no sockets, no wall-clock, no readline.
 *
 * Stub TUs replace the socket/DEDA tier (ChannelInputAGS/OutputAGS,
 * DebuggerHookAGS, ChannelRoutineGeneric, UnblockSocket, rfopen) with
 * silent deterministic no-ops; DedaBuffer* live here since stock
 * defines them only in SocketAPI_AGS.c.  This is the dsky-rs/oracle
 * "compile stock C against stubs" pattern.
 *
 * Usage: aea_probe CORE.bin STEPS
 */
#include "aea_engine.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* --- deterministic stubs (see header comment) --- */
FILE *rfopen(const char *Filename, const char *mode) { return fopen(Filename, mode); }
void UnblockSocket(int SocketNum) { (void)SocketNum; }
void ChannelOutputAGS(int Type, int Data) { (void)Type; (void)Data; }
int ChannelInputAGS(ags_t *State) { (void)State; return 0; }
void DebuggerHookAGS(ags_t *State) { (void)State; }
void ChannelRoutineGeneric(void *State, void (*f)(void *, Client_t *)) { (void)State; (void)f; }
int DedaBuffer[9], DedaBufferCount, DedaBufferWanted, DedaBufferReadout, DedaBufferDefault;

ags_t State;

int main(int argc, char *argv[])
{
    int steps, i;
    unsigned sum;
    if (argc != 3) {
        printf("usage: aea_probe CORE.bin STEPS\n");
        return 1;
    }
    steps = atoi(argv[2]);
    if (aea_engine_init(&State, argv[1], NULL) != 0) {
        printf("init failed\n");
        return 1;
    }
    for (i = 1; i <= steps; i++) {
        unsigned s2 = 0;
        int m;
        aea_engine(&State);
        /* fold checksum of erasable core (writes only ever land < 04000)
         * pins every STO/ADZ/SUZ/MPZ/CLZ store without dumping 2K cells */
        for (m = 0; m < 04000; m++)
            s2 += (unsigned)State.Memory[m];
        sum = s2 & 0777777u;
        printf("S %05o PC=%04o A=%06o Q=%06o X=%07o OV=%d H=%d CY=%llu ODC=%06o CK=%06o\n",
               i, State.ProgramCounter, State.Accumulator, State.Quotient,
               State.Index, State.Overflow, State.Halt,
               (unsigned long long)State.CycleCounter,
               State.OutputPorts[IO_ODISCRETES], sum);
    }
    return 0;
}

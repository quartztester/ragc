/* debugger_probe.c — oracle for the DebuggerHookAGS port (increment 3).
 *
 * Links the PINNED stock aea_engine.c + aea_engine_init.c +
 * DebuggerHookAGS.c + symbol_table.c + nbfgets.c verbatim
 * (oracle/build_debugger.sh).  DebugModeAGS=2 so the debugger halts at
 * load; a scripted command session arrives on stdin through the real
 * nbfgets thread, exactly like `yaAGS --debug`.  Stdout is the golden
 * stream; the final SLINE pins surviving state.
 *
 * Determinism: RealTimeAGS stays 0 and NextKeycheckAGS = -1000000 so
 * the "keypress" stop branch (RealTimeAGS >= NextKeycheckAGS) can never
 * fire; the script's last command is CONT, so the REPL is never waiting
 * on stdin when the probe exits.
 *
 * Usage: debugger_probe CORE.bin SYMTAB STEPS   (script on stdin)
 */
#include "aea_engine.h"
#include "agc_symtab.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* --- deterministic stubs (same set as aea_probe.c) --- */
FILE *rfopen(const char *Filename, const char *mode) { return fopen(Filename, mode); }
void UnblockSocket(int SocketNum) { (void)SocketNum; }
void ChannelOutputAGS(int Type, int Data) { (void)Type; (void)Data; }
int ChannelInputAGS(ags_t *State) { (void)State; return 0; }
void ChannelRoutineGeneric(void *State, void (*f)(void *, Client_t *)) { (void)State; (void)f; }
int DedaBuffer[9], DedaBufferCount, DedaBufferWanted, DedaBufferReadout, DedaBufferDefault;

/* mainAGS.c-side globals the debugger reads */
int HaveSymbolsAGS = 0;
char SymbolFileAGS[MAX_FILE_LENGTH + 1];
int DebugDeda = 0;

ags_t State;

int main(int argc, char *argv[])
{
    int steps, i;
    if (argc < 4) {
        printf("usage: debugger_probe CORE.bin SYMTAB STEPS\n");
        return 1;
    }
    steps = atoi(argv[3]);
    strcpy(SymbolFileAGS, argv[2]);
    HaveSymbolsAGS = 1;
    ResetSymbolTable();
    if (ReadSymbolTable(SymbolFileAGS))
        HaveSymbolsAGS = 0;
    DebugModeAGS = 2;
    NextKeycheckAGS = 1000000000; /* RealTimeAGS stays 0: arm can never fire */
    RealTimeAGS = 0;
    if (aea_engine_init(&State, argv[1], NULL))
        return 2;
    for (i = 1; i <= steps; i++) {
        aea_engine(&State);
    }
    printf("SLINE PC=%04o A=%06o Q=%06o X=%04o OV=%d H=%d CY=%llu M4002=%06o M4020=%06o\n",
           State.ProgramCounter, State.Accumulator, State.Quotient,
           State.Index, State.Overflow, State.Halt,
           (unsigned long long)State.CycleCounter,
           State.Memory[04002], State.Memory[04020]);
    return 0;
}

/* obc_probe.c — stock-oracle differential probe for the yaOBC CPU
 * emulator core (sw-145, tracker #48 row 6 + #49).
 *
 * Links the PINNED stock yaOBC.c VERBATIM (-Dmain=stock_main; the enet
 * symbols referenced by the untouched HalSock* functions are satisfied
 * by the no-op stubs below — the probe never starts the enet server or
 * the debugger/HalSock threads; the debugger REPL, symbol-file listing
 * and wall-clock timing tiers are document-skipped, see NOTES.md).
 * HalSockBroadcastString is REPLACED by the stub here (stock defines
 * it in the same file only when linked whole; we rename it via -D),
 * capturing every broadcast as `B <string>` stdout lines.
 *
 * The inbound packet parser and the event-queue drain are TRANSCRIBED
 * loop drivers (telemetry precedent, sw-140): they sit inside
 * while(1) thread/main bodies in stock and cannot be entered directly.
 * The transcriptions at lines cited below touch the STOCK
 * HalSockEvents[] / NumHalSockEvents storage and the STOCK
 * qsort-comparator HalSockEventCmp; only the loop skeleton is copied
 * (yaOBC.c:2436-2471 and yaOBC.c:518-536).
 *
 * Script grammar (stdin):
 *   METHOD mem|sock      install MEM or SOCK HAL fn pointers (main()
 *                        defaults to SOCK, yaOBC.c:449-455)
 *   RUN <0|1>            Run global (0 makes RunOneMachineCycle
 *                        broadcast R/S every cycle)
 *   VERB <n>             Verbosity global
 *   HOPRAW <oct>         HopRegister via BuildAddressFromObcHopRegister
 *   SETHOP <m p s w hwm>
 *   ACC <oct> / PQ <oct>
 *   W <m p s w oct>      raw memory write (default memory is ILLEGAL)
 *   PV <oct> <oct> / CV <oct> <oct>   channel Value cells
 *   WATCH any|write|change
 *   IN <line>            feed one inbound enet packet (transcribed
 *                        HalSockThreadFunction RECEIVE parse + queue)
 *   DRAIN                transcribed main-loop drain vs TotalCycles
 *   STEP <n>             n stock RunOneMachineCycle() calls, each
 *                        followed by a CYC line
 *   CYC                  state line only
 *   MEM <m p s w>        print one word
 *   DUMPCPT              speedup/cycles-per-tick doubles
 *   SAVE <path>          stock WriteBinaryFile
 *   LOAD <path>          stock ReadBinaryFile (sets BinaryFile global)
 *   SAVEIO <path>        stock WriteIoFile
 *   READIO <path>        stock ReadIoFile (sets IoFile global)
 *   IOFLAGS              print the six Emulator* flags as one octal
 *
 * Build: oracle/build.sh.  Never /tmp.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <stdlib.h>
#include "enet/enet.h"

/* Stock globals / functions (yaOBC.c, yaASM.h types). */
#include "yaASM.h" /* -I$STOCK/yaASM */

extern BinaryImage_t Binary;
extern Address_t HopRegister;
extern uint32_t Accumulator, PqRegister;
extern int Run, Port, Verbosity;
extern char *BinaryFile;
extern char *IoFile;
extern int NumHalSockEvents;
extern unsigned long TotalCycles;
extern long CurrentCycles;
extern double Speedup, CyclesPerTick;
extern int EmulatorEndOfSector, EmulatorPause, EmulatorTimeout,
    EmulatorUnimplementedYX, EmulatorBreakpoint, EmulatorWatchpoint,
    IgnoreBreakpoint;
enum WatchmodeType_t { WT_ANY, WT_WRITE, WT_CHANGE };
extern enum WatchmodeType_t WatchmodeType;

typedef int HalOutputFunction_t(int yx, int32_t Value);
typedef int HalInputFunction_t(int yx, int32_t *Value);
HalOutputFunction_t ProOutputFunctionMem, CldOutputFunctionMem,
    ProOutputFunctionSock, CldOutputFunctionSock;
HalInputFunction_t ProInputFunctionMem, CldInputFunctionMem,
    ProInputFunctionSock, CldInputFunctionSock;
typedef struct {
  enum { PRO_ILLEGAL = 0, PRO_TBD, PRO_OUTPUT, PRO_INPUT, PRO_TRS_PULSES,
         PRO_REENT_ATM }
      Direction;
  int Peripheral;
  HalInputFunction_t *Input;
  HalOutputFunction_t *Output;
  int32_t Value;
} ProCategory_t;
typedef struct {
  int Peripheral;
  HalInputFunction_t *Input;
  HalOutputFunction_t *Output;
  int32_t Value;
} CldCategory_t;
extern ProCategory_t ProCategories[64];
extern CldCategory_t CldCategories[64];

void RunOneMachineCycle(void);
void BuildAddressFromObcHopRegister(uint32_t, Address_t *);
void PrintAddress(Address_t *);
int ReadBinaryFile(void);
int WriteBinaryFile(char *);
int ReadIoFile(void);
int WriteIoFile(char *);
void SetCyclesPerTick(double);
int HalSockEventCmp(const void *e1, const void *e2);

/* ---- capture hooks (renames applied by build.sh to BOTH the stock
 * yaOBC.o and this probe.o, so enet.h decls, stock callers and the
 * definitions below all agree; real libenet is linked untouched).
 * Broadcasts print `B <string>` and the packet is destroyed here;
 * enet_host_flush would segfault on the always-NULL `host` global. ---- */

int shim_enet_packet_create_sees = 0;

ENetPacket *shim_enet_packet_create(const void *data, size_t len,
    enet_uint32 flags)
{
  char *s = (char *)data;
  (void)flags;
  printf("B %s\n", s);
  fflush(stdout);
  return NULL;
}

void shim_enet_host_broadcast(ENetHost *h, enet_uint8 ch, ENetPacket *p)
{
  (void)h; (void)ch;
  if (p)
    shim_enet_packet_destroy(p); /* create returned NULL; no-op hook */
}

void shim_enet_host_flush(ENetHost *h) { (void)h; }

void shim_enet_packet_destroy(ENetPacket *p) { (void)p; }

/* ---- CYC dump ---- */

static void dump_state(void)
{
  int flags = 0;
  if (EmulatorBreakpoint) flags |= 1;
  if (EmulatorWatchpoint) flags |= 2;
  if (EmulatorEndOfSector) flags |= 4;
  if (EmulatorPause) flags |= 8;
  if (EmulatorTimeout) flags |= 16;
  if (EmulatorUnimplementedYX) flags |= 32;
  printf("CYC %lu ", TotalCycles);
  printf("ADR=");
  PrintAddress(&HopRegister);
  printf(" HWM=%d ACC=%09o PQ=%09o TMR=%d FLG=%03o\n",
      HopRegister.HalfWordMode, Accumulator & 0377777777,
      PqRegister & 0377777777, (int)((PqRegister >> 28) & 7), flags);
}

/* ---- transcribed loop drivers (cited stock lines) ---- */

/* Stock queue storage (yaOBC.c:197-207), reached with a
 * layout-identical re-declaration of the anonymous struct type. */
typedef struct {
  int Type;
  int yx;
  unsigned long Data;
  unsigned long Count;
  unsigned long Order;
} HalSockEvent_t;
#define MAX_HALSOCK_EVENTS 2048
extern HalSockEvent_t HalSockEvents[MAX_HALSOCK_EVENTS];
extern int NumHalSockEvents;
/* Stock Order counter is function-local in HalSockThreadFunction
 * (yaOBC.c:2398); this driver keeps its own, same semantics. */
static unsigned long ProbeOrder = 0;

/* yaOBC.c:2436-2471 RECEIVE-branch parse, minus thread/mutex/enet.
 * The stock qsort-comparator HalSockEventCmp is used for real. */
int probe_inbound(const char *data)
{
  double f;
  int yx, b;
  unsigned long c, d;
  HalSockEvent_t Event;
  int EventFound = 0;

  if (1 == sscanf(data, "R %lf", &f)) {
    SetCyclesPerTick(f);
    return 0;
  } else if (3 == sscanf(data, "D%02o%1o %lu", &yx, &b, &c) && yx <= 077
      && b <= 1) {
    EventFound = 1;
    Event.Type = 1;
    Event.Data = b;
  } else if (3 == sscanf(data, "P%02o %lu %lu", &yx, &d, &c) && yx <= 077
      && d <= 0377777777) {
    EventFound = 1;
    Event.Type = 0;
    Event.Data = d;
  }
  if (EventFound) {
    Event.yx = yx;
    Event.Count = c;
    Event.Order = ProbeOrder++;
    if (NumHalSockEvents < MAX_HALSOCK_EVENTS) {
      memcpy(&HalSockEvents[NumHalSockEvents++], &Event, sizeof(Event));
      qsort(HalSockEvents, NumHalSockEvents, sizeof(HalSockEvent_t),
          HalSockEventCmp);
    } else if (Verbosity) {
      printf("Event queue full, dropping \"%s\".\n", data);
    }
    return 1;
  }
  return 0;
}

/* yaOBC.c:518-536 main-loop event drain, minus mutex. */
void probe_drain(void)
{
  int i;
  if (NumHalSockEvents > 0 && HalSockEvents[0].Count <= TotalCycles) {
    for (i = 0; i < NumHalSockEvents && HalSockEvents[i].Count <= TotalCycles;
        i++) {
      if (HalSockEvents[i].Type == 0)
        ProCategories[HalSockEvents[i].yx].Value = HalSockEvents[i].Data;
      else
        CldCategories[HalSockEvents[i].yx].Value =
            HalSockEvents[i].Data ? 0377777777 : 0;
    }
    if (i < NumHalSockEvents)
      memmove(&HalSockEvents[0], &HalSockEvents[i],
          (NumHalSockEvents - i) * sizeof(HalSockEvent_t));
    NumHalSockEvents -= i;
  }
}

int main(int argc, char **argv)
{
  char line[512];
  (void)argc;
  (void)argv;
  /* Default: install SOCK drivers like stock main() (yaOBC.c:449-455). */
  int i;
  for (i = 0; i < 64; i++) {
    ProCategories[i].Input = ProInputFunctionSock;
    CldCategories[i].Input = CldInputFunctionSock;
    ProCategories[i].Output = ProOutputFunctionSock;
    CldCategories[i].Output = CldOutputFunctionSock;
  }
  if (argc > 1) { /* memory starts all-ILLEGAL like a fresh load */ }

  while (fgets(line, sizeof(line), stdin)) {
    char cmd[64], arg[256];
    unsigned long v1, v2, v3, v4, v5;
    int n = sscanf(line, "%63s %s", cmd, arg);
    if (n < 1) continue;
    if (!strcmp(cmd, "METHOD")) {
      int sock = !strcmp(arg, "sock");
      for (i = 0; i < 64; i++) {
        ProCategories[i].Input = sock ? ProInputFunctionSock
            : ProInputFunctionMem;
        CldCategories[i].Input = sock ? CldInputFunctionSock
            : CldInputFunctionMem;
        ProCategories[i].Output = sock ? ProOutputFunctionSock
            : ProOutputFunctionMem;
        CldCategories[i].Output = sock ? CldOutputFunctionSock
            : CldOutputFunctionMem;
      }
      printf("METHOD %s\n", arg);
    } else if (!strcmp(cmd, "RUN")) {
      sscanf(arg, "%lu", &v1);
      Run = (int)v1;
    } else if (!strcmp(cmd, "VERB")) {
      sscanf(arg, "%lu", &v1);
      Verbosity = (int)v1;
    } else if (!strcmp(cmd, "HOPRAW")) {
      sscanf(arg, "%lo", &v1);
      BuildAddressFromObcHopRegister((uint32_t)v1, &HopRegister);
    } else if (!strcmp(cmd, "SETHOP")) {
      n = sscanf(line, "%*s %lo %lo %lo %lo %lo", &v1, &v2, &v3, &v4, &v5);
      if (n == 5) {
        HopRegister.Module = v1;
        HopRegister.Page = v2;
        HopRegister.Syllable = v3;
        HopRegister.Word = v4;
        HopRegister.HalfWordMode = v5;
      }
    } else if (!strcmp(cmd, "ACC")) {
      sscanf(arg, "%lo", &v1);
      Accumulator = (uint32_t)v1;
    } else if (!strcmp(cmd, "PQ")) {
      sscanf(arg, "%lo", &v1);
      PqRegister = (uint32_t)v1;
    } else if (!strcmp(cmd, "W")) {
      n = sscanf(line, "%*s %lo %lo %lo %lo %lo", &v1, &v2, &v3, &v4, &v5);
      if (n == 5) Binary[v1][v2][v3][v4] = (uint16_t)v5;
    } else if (!strcmp(cmd, "CATSP")) {
      n = sscanf(line, "%*s %lo %lo %lo", &v1, &v2, &v3);
      if (n == 3) {
        ProCategories[v1].Direction = (int)v2;
        ProCategories[v1].Peripheral = (int)v3;
      }
    } else if (!strcmp(cmd, "CATSC")) {
      n = sscanf(line, "%*s %lo %lo", &v1, &v2);
      if (n == 2) CldCategories[v1].Peripheral = (int)v2;
    } else if (!strcmp(cmd, "PV")) {
      n = sscanf(line, "%*s %lo %lo", &v1, &v2);
      if (n == 2) ProCategories[v1].Value = (int32_t)v2;
    } else if (!strcmp(cmd, "CV")) {
      n = sscanf(line, "%*s %lo %lo", &v1, &v2);
      if (n == 2) CldCategories[v1].Value = (int32_t)v2;
    } else if (!strcmp(cmd, "WATCH")) {
      if (!strcmp(arg, "any")) WatchmodeType = WT_ANY;
      else if (!strcmp(arg, "write")) WatchmodeType = WT_WRITE;
      else WatchmodeType = WT_CHANGE;
    } else if (!strcmp(cmd, "IN")) {
      char *s = strchr(line, ' ');
      if (s) {
        s++;
        s[strcspn(s, "\n")] = 0;
        printf("IN rc=%d\n", probe_inbound(s));
      }
    } else if (!strcmp(cmd, "DRAIN")) {
      probe_drain();
      printf("DRAIN n=%d\n", NumHalSockEvents);
    } else if (!strcmp(cmd, "DUMPQ")) {
      int k;
      for (k = 0; k < NumHalSockEvents; k++)
        printf("Q t=%d yx=%lo d=%lu c=%lu o=%lu\n",
            HalSockEvents[k].Type, (unsigned long)HalSockEvents[k].yx,
            HalSockEvents[k].Data, HalSockEvents[k].Count,
            HalSockEvents[k].Order);
    } else if (!strcmp(cmd, "GETP")) {
      sscanf(arg, "%lo", &v1);
      printf("GETP %lo=%09o\n", v1,
          (unsigned)((unsigned)ProCategories[v1].Value & 0777777777));
    } else if (!strcmp(cmd, "GETC")) {
      sscanf(arg, "%lo", &v1);
      printf("GETC %lo=%d\n", v1, CldCategories[v1].Value != 0);
    } else if (!strcmp(cmd, "STEP")) {
      long k, cnt = 1;
      sscanf(arg, "%lu", &v1);
      cnt = (long)v1;
      for (k = 0; k < cnt; k++) {
        RunOneMachineCycle();
        dump_state();
      }
    } else if (!strcmp(cmd, "CYC")) {
      dump_state();
    } else if (!strcmp(cmd, "MEM")) {
      n = sscanf(line, "%*s %lo %lo %lo %lo", &v1, &v2, &v3, &v4);
      if (n == 4) printf("MEM %lo-%lo-%lo-%lo=%05o\n", v1, v2, v3, v4,
          Binary[v1][v2][v3][v4]);
    } else if (!strcmp(cmd, "DUMPCPT")) {
      printf("CPT spd=%.6f cpt=%.6f\n", Speedup, CyclesPerTick);
    } else if (!strcmp(cmd, "SAVE")) {
      printf("SAVE rc=%d\n", WriteBinaryFile(arg));
    } else if (!strcmp(cmd, "LOAD")) {
      BinaryFile = arg;
      printf("LOAD rc=%d\n", ReadBinaryFile());
    } else if (!strcmp(cmd, "SAVEIO")) {
      printf("SAVEIO rc=%d\n", WriteIoFile(arg));
    } else if (!strcmp(cmd, "READIO")) {
      IoFile = arg;
      printf("READIO rc=%d\n", ReadIoFile());
    } else if (!strcmp(cmd, "IOFLAGS")) {
      printf("IOFLAGS ignore_bp=%d\n", IgnoreBreakpoint);
    } else {
      printf("PROBE-UNKNOWN %s\n", cmd);
      return 2;
    }
  }
  return 0;
}

/* sw-116: scripted-input co-run dump on STOCK yaAGC (LM131, issue #21).
 * Identical retire-stream contract as sw111_oracle/rope_dump.c:
 *   one line per retired instruction "pc A L Q EB FB".
 * Extra input: a schedule file of "<retire> <action> [args]" lines applied
 * AFTER that many retires. All actions go through the SAME stock engine
 * entry points real hardware peripherals use, so any co-run diff is an
 * engine-behavior diff, not an injection-path diff:
 *   K key  CpuWriteIO(15,key) + InterruptRequests[5]   (DSKY KEYRUPT)
 *   R      CpuWriteIO(15,0)                            (key release)
 *   U val  Erasable[0][045]=val + InterruptRequests[7] (INLINK + UPRUPT,
 *          mirrors SocketAPI.c:243-247 ch-0173 uplink ingest)
 *   C      CpuWriteIO(034,0); CpuWriteIO(035,0)        (arm DOWNRUPT 20ms)
 *   I cell [cnt] UnprogrammedIncrement(cell,1) x cnt   (CDU-style pulse
 *          train, non-FIFO; cnt omitted = single pulse)
 *   N n    InterruptRequests[n]=1
 *   B ch val WriteIO(ch,val) raw external input        (SocketAPI input path)
 *   D ch val CpuWriteIO(ch,val) software-side write    (DIGOUT semantics)
 *   S cell val Erasable[0][cell]=val staging write     (RNRAD shift-in
 *          equivalent: stock RequestRadarData is an integrator stub,
 *          SocketAPI.c:513-516, whose only engine-visible effect is this
 *          cell write; pairs with `N 11` = IRW[9] RADARUPT)
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "agc_engine.h"

#define CORE_SIZE (044 * 02000)
static agc_t St;

void BacktraceAdd(agc_t *State, int Cause); /* provided by Backtrace.c */

#define C(Reg) St.Erasable[0][Reg]

typedef struct { int retire; char act; int a1, a2; } Ev;

/* sw-120 output-event recorder (extended dump contract). Stock
 * ChannelOutput calls (via outapi.c) land here; the dump flushes them
 * as `O %05o %05o` lines after each retired-instruction line, in
 * emission order. With stock NullAPI.c linked instead, nothing ever
 * calls sw_out_record and the output is the original retire-only
 * contract. */
typedef struct { int chan, val; } SwOut;
static SwOut sw_pend[1 << 16];
static int sw_npend = 0;

void
sw_out_record (int Channel, int Value)
{
  if (sw_npend < (int) (sizeof sw_pend / sizeof sw_pend[0]))
    {
      sw_pend[sw_npend].chan = Channel;
      sw_pend[sw_npend].val = Value;
      sw_npend++;
    }
}

static void
sw_flush_out (void)
{
  int i;
  for (i = 0; i < sw_npend; i++)
    printf ("O %05o %05o\n", sw_pend[i].chan & 077777,
            sw_pend[i].val & 077777);
  sw_npend = 0;
}

int main(int argc, char **argv)
{
  FILE *f = fopen(argv[1], "rb");
  unsigned char buf[CORE_SIZE * 2];
  int N = argc > 2 ? atoi(argv[2]) : 200000;
  FILE *sf = argc > 3 ? fopen(argv[3], "r") : NULL;
  int i, j, Bank, prevZ, z, pc;
  Ev ev[512];
  int nev = 0, enext = 0, emitted = 0;
  char line[256];

  if (!f) { fprintf(stderr, "no rope\n"); return 2; }
  if (fread(buf, 1, sizeof buf, f) != sizeof buf) { fprintf(stderr, "short rope\n"); return 2; }
  Bank = 2;
  for (i = 0, j = 0; i < CORE_SIZE; i++) {
    St.Fixed[Bank][j++] = (buf[2 * i] * 256 + buf[2 * i + 1]) >> 1;
    if (j == 02000) {
      j = 0;
      if (Bank == 2) Bank = 3; else if (Bank == 3) Bank = 0;
      else if (Bank == 0) Bank = 1; else if (Bank == 1) Bank = 4;
      else Bank++;
    }
  }
  for (i = 0; i < NUM_CHANNELS; i++) St.InputChannel[i] = 0;
  St.InputChannel[030] = 037777;
  St.InputChannel[031] = 077777;
  St.InputChannel[032] = 077777;
  St.InputChannel[033] = 077777;
  for (Bank = 0; Bank < 8; Bank++) for (j = 0; j < 0400; j++) St.Erasable[Bank][j] = 0;
  C(RegZ) = 04000;
  St.NextZ = 04000;
  St.CycleCounter = 0; St.ExtraCode = 0; St.AllowInterrupt = 0;
  St.PendFlag = 0; St.PendDelay = 0; St.ExtraDelay = 0;

  if (sf) {
    while (fgets(line, sizeof line, sf)) {
      int r, n;
      char a;
      if (line[0] == '#' || line[0] == '\n') continue;
      n = sscanf(line, "%d %c %o %o", &r, &a, &ev[nev].a1, &ev[nev].a2);
      if (n < 2) continue;
      if (n < 3) ev[nev].a1 = 0;
      if (n < 4) ev[nev].a2 = 0;
      ev[nev].retire = r;
      ev[nev].act = a;
      if (++nev == 512) break;
    }
    fclose(sf);
    /* sort by retire (insertion, nev small) */
    for (i = 1; i < nev; i++) {
      Ev t = ev[i];
      for (j = i - 1; j >= 0 && ev[j].retire > t.retire; j--) ev[j + 1] = ev[j];
      ev[j + 1] = t;
    }
  }

  prevZ = C(RegZ);
  while (N > 0) {
    pc = C(RegZ);
    agc_engine(&St);
    z = C(RegZ);
    if (z != prevZ) {
      printf("%05o %05o %05o %05o %05o %05o\n",
             pc & 07777, C(RegA) & 077777, C(RegL) & 077777,
             C(RegQ) & 077777, C(RegEB) & 0177777, C(RegFB) & 0177777);
      emitted++;
      N--;
      prevZ = z;
      while (enext < nev && ev[enext].retire <= emitted) {
        Ev *e = &ev[enext++];
        switch (e->act) {
        case 'K':
          CpuWriteIO(&St, 015, e->a1);
          St.InterruptRequests[5] = 1;
          break;
        case 'R':
          CpuWriteIO(&St, 015, 0);
          break;
        case 'U':
          St.Erasable[0][045] = (int16_t)(e->a1 & 077777);
          St.InterruptRequests[7] = 1;
          break;
        case 'C':
          CpuWriteIO(&St, 034, 0);
          CpuWriteIO(&St, 035, 0);
          break;
        case 'I':
          /* sw-120: optional burst count (third field) = CDU-style pulse
           * train; applied as repeated single increments. */
          for (j = 0; j < (e->a2 ? e->a2 : 1); j++)
            UnprogrammedIncrement(&St, e->a1, 1);
          break;
        case 'N':
          St.InterruptRequests[e->a1] = 1;
          break;
        case 'E':
          fprintf(stderr, "TRC %d idx=%o extracode=%o c12=%05o c14=%05o c15=%05o c16=%05o ch15=%05o\n",
                  emitted, (unsigned)St.IndexValue, St.ExtraCode,
                  C(12)&077777, C(14)&077777, C(15)&077777, C(16)&077777,
                  St.InputChannel[15]&077777);
          break;
        case 'B':
          WriteIO(&St, e->a1, e->a2);
          break;
        case 'D':
          /* sw-117: software-side channel write (DIGOUT semantics).
           * ch11 bit 1000 clears the DSKY RESTART lamp (agc_engine.c:649). */
          CpuWriteIO(&St, e->a1, e->a2);
          break;
        case 'S':
          /* sw-120: Erasable staging write (RNRAD shift-in equivalent). */
          St.Erasable[0][e->a1] = (int16_t)(e->a2 & 077777);
          break;
        default:
          break;
        }
      }
      sw_flush_out ();
    }
  }
  fprintf(stderr, "cycles=%lld Z=%05o A=%05o events=%d/%d\n",
          (long long)St.CycleCounter, C(RegZ) & 07777, C(RegA) & 07777,
          enext, nev);
  return 0;
}

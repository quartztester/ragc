/* sw-178: generic rope retire-dump on STOCK yaAGC (copy of l099_dump.c,
 * unchanged semantics) for the TicTacToe demo rope. One line per retired
 * instruction:
 *   "pc A L Q EB FB" (pc = &07777 window form, A/L/Q &077777, EB/FB &0177777)
 * Channels: all-zero + ragc AgcIoSpace::new idle-uplink seed
 * (ch30=037777, ch31..33=077777, EmbeddedDemo.c:136-140). Fresh start Z=4000
 * = TicTacToe power-up vector (source SETLOC 4000).
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "agc_engine.h"

#define CORE_SIZE (044 * 02000)
static agc_t St;

void BacktraceAdd(agc_t *State, int Cause) { (void)State; (void)Cause; }

#define C(Reg) St.Erasable[0][Reg]

int main(int argc, char **argv)
{
  FILE *f = fopen(argv[1], "rb");
  unsigned char buf[CORE_SIZE * 2];
  int N = argc > 2 ? atoi(argv[2]) : 4096;
  int i, j, Bank, prevZ, z, pc;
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

  prevZ = C(RegZ);
  while (N > 0) {
    pc = C(RegZ);
    agc_engine(&St);
    z = C(RegZ);
    if (z != prevZ) {
      printf("%05o %05o %05o %05o %05o %05o\n",
             pc & 07777, C(RegA) & 077777, C(RegL) & 077777,
             C(RegQ) & 077777, C(RegEB) & 0177777, C(RegFB) & 0177777);
      N--;
      prevZ = z;
    }
  }
  fprintf(stderr, "cycles=%lld Z=%05o A=%05o\n",
          (long long)St.CycleCounter, C(RegZ) & 07777, C(RegA) & 07777);
  return 0;
}

/* sw-113 (issue #45): stock yaAGC ground truth for the TCTransient latch.
 * Vectors (all fresh-boot Z=04000, A=0, L=0, Q=0, channels = LM131
 * fixture seed ch30=037777 ch31..33=077777, all else 0):
 *   V1 id11 CS-loop   [CS 100 / TC 4000]  CS latches TCTransient every
 *      cycle (agc_engine.c:2836) -> NoTC never survives a 16-tick TC-trap
 *      window -> alarm must stay SILENT.
 *   V2 id12 RELINT after taken BZF (:2585-2587 + :2604-2611) -> SILENT.
 *   V3 id13 INHINT self-loop: no TC, no transient -> NoTC survives ->
 *      TC TRAP alarm fires (control: BOTH engines must latch ch77 bit 04).
 *   V4 id14 TS-loop [TS 100 / TC 4000]  TS transient (:2941) -> SILENT.
 *   V5 id15 RELINT after taken BZMF (:2614-2617, TookBZMF-only edge) -> SILENT.
 * Dump contract, one line per retire (agc_engine call that changed Z):
 *   "id seq pc A L ch77"   emitted when seq < 20 or ch77 changed.
 * Run 5000 engine calls per vector.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "agc_engine.h"

static agc_t St;

#define C(Reg) St.Erasable[0][Reg]

static void reset(void)
{
  memset(&St, 0, sizeof St);
  St.InputChannel[030] = 037777;
  St.InputChannel[031] = 077777;
  St.InputChannel[032] = 077777;
  St.InputChannel[033] = 077777;
  C(RegZ) = 02000; St.NextZ = 02000;
  St.CycleCounter = 0; St.AllowInterrupt = 0;
}

static void put(unsigned base, const unsigned *w, int n)
{
  int i;
  /* FB=0: window 02000-03777 -> Fixed[0]; row offset = addr & 01777 */
  for (i = 0; i < n; i++) St.Fixed[0][(base + i) & 01777] = (int16_t)w[i];
}

static void run(int id, unsigned base, int n, int ncalls)
{
  int i, prevZ, z, seq = 0; int16_t prevch = -1;
  (void)base;
  prevZ = C(RegZ);
  for (i = 0; i < ncalls; i++) {
    int oldZ = C(RegZ);
    (void)oldZ;
    agc_engine(&St);
    z = C(RegZ);
    if (z != prevZ) {
      int16_t ch = St.InputChannel[077];
      if (seq < 20 || ch != prevch)
        printf("%d %d %05o %06o %06o %06o %06o\n", id, seq,
               prevZ & 07777, C(RegA) & 0177777, C(RegL) & 0177777,
               C(RegQ) & 0177777, ch & 0177777);
      prevch = ch;
      seq++;
      prevZ = z;
    }
  }
  fprintf(stderr, "RETIRES id=%d seq=%d\n", id, seq);
}

int main(void)
{
  /* Encodings verified against Validation.lst: real PAL prefixes every
   * 7-bit-opcode branch with EXTEND (000006); BZF k = ((012+(k>>9-2))<<9)|(k&777) for k in 02000-07777,
   * BZMF k = (062+(k>>9))<<9|(k&777) -> engine EO = base|0100 = 0112-0117 /
   * 0162-0167 (agc_engine.c:2479-2481). */
  { unsigned w[3] = {040100, 000006, (0062u << 9)}; reset(); put(02000, w, 3); run(11, 02000, 3, 5000); }
  { unsigned w[3] = {000004, 000006, (0012u << 9)}; reset(); put(02000, w, 3); run(12, 02000, 3, 5000); }
  { unsigned w[1] = {000004}; reset(); put(02000, w, 1); run(13, 02000, 1, 5000); }
  { unsigned w[3] = {054100, 000006, (0062u << 9)}; reset(); put(02000, w, 3); run(14, 02000, 3, 5000); }
  { unsigned w[5] = {000006, (0062u << 9) | 00002u, 000004, 000006, (0062u << 9)};
    reset(); put(02000, w, 5); run(15, 02000, 5, 5000); }
  return 0;
}

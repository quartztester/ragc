/* sw-XXX diagnostic: stock-yaAGC co-run of the c055 launch-checklist key
 * sequence (VERB 3 7 ENTR 0 1 ENTR PRO) on the SAME deterministic retire
 * schedule used by the ragc-side c055_keys_oracle_dump.rs test. Emits one
 * "pc A L Q EB FB" line per retired instruction (identical format to the
 * sw-111 dump contract) plus "CH10 <val>" lines whenever the ch10 display
 * latch changes and "KEY <code>" / "CH32 <val>" event markers.
 *
 * Channel seed identical to c055_dump.c (idle uplink), fresh start Z=4000.
 * Key interrupts raised exactly like SocketAPI.c:244-245 (InterruptRequests
 * [5] for ch015 writes); PROCEED is a plain ch32 WriteIO with NO interrupt
 * (SocketAPI.c raises none for ch32).
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "agc_engine.h"

#define CORE_SIZE (044 * 02000)
static agc_t St;

void BacktraceAdd(agc_t *State, int Cause) { (void)State; (void)Cause; }

#define C(Reg) St.Erasable[0][Reg]

/* Instrumentation counters defined by the user's local agc_engine.c edits.
 * SocketAPI.c already defines them in the SocketAPI build. */
#ifndef SOCKETAPI_BUILD
long long CI15x = 0, RXcount = 0, RX173 = 0;
int RXlast = 0;
#endif

static int prevCh10 = -1;
static int restarts_left = 4;

/* ragc's night-watchman has no tripped-window (io.rs:437-445: a CPU write
 * to ch77 clears it for good), so the stock engine's re-assertion of the
 * NIGHT WATCHMAN bit for 1.28s after each trip (agc_engine.c:647-648,
 * 2079-2091) restart-storms this bare harness but never the product. Keep
 * the bit out of ch77 so the harness sees the same alarm landscape ragc
 * does. */
static void feed_watchman(void)
{
  St.InputChannel[077] &= ~CH77_NIGHT_WATCHMAN;
  St.NightWatchmanTripped = 0;
}

static void maybe_ch10(void)
{
  int v = St.InputChannel[010] & 077777;
  if (v != prevCh10) { printf("CH10 %05o\n", v); prevCh10 = v; }
}

/* Step until `n` retires (Z change), printing the dump stream. */
static void run(int n)
{
  int prevZ = C(RegZ), z, pc;
  while (n > 0) {
    pc = C(RegZ);
    agc_engine(&St);
    z = C(RegZ);
    if (z != prevZ) {
      printf("%05o %05o %05o %05o %05o %05o\n",
             pc & 07777, C(RegA) & 077777, C(RegL) & 077777,
             C(RegQ) & 077777, C(RegEB) & 0177777, C(RegFB) & 0177777);
      n--;
      prevZ = z;
      feed_watchman();
      if ((z & 07777) == 0 && restarts_left-- > 0)
        fprintf(stderr,
          "RST77: ch77=%05o ch13=%05o ch32=%05o IR=[%d%d%d%d%d%d%d%d%d%d%d]\n",
          St.InputChannel[077], St.InputChannel[013], St.InputChannel[032],
          St.InterruptRequests[0], St.InterruptRequests[1], St.InterruptRequests[2],
          St.InterruptRequests[3], St.InterruptRequests[4], St.InterruptRequests[5],
          St.InterruptRequests[6], St.InterruptRequests[7], St.InterruptRequests[8],
          St.InterruptRequests[9], St.InterruptRequests[10]);
      maybe_ch10();
    }
  }
}

static void key(int kc)
{
  WriteIO(&St, 015, kc);
  St.InterruptRequests[5] = 1;
  printf("KEY %03o\n", kc);
}

int main(int argc, char **argv)
{
  FILE *f = fopen(argv[1], "rb");
  unsigned char buf[CORE_SIZE * 2];
  int i, j, Bank;
  static const int keys[] = { 17, 3, 7, 28, 16, 1, 28 }; /* V 3 7 E 0 1 E */
  unsigned k;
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

  run(200000);                       /* golden warm-up window */
  WriteIO(&St, 030, 017377);         /* CM pad, IMU OPERATE present */
  printf("CH30 17377\n");
  run(10000);
  for (k = 0; k < sizeof keys / sizeof keys[0]; k++) { key(keys[k]); run(30000); }
  WriteIO(&St, 032, 0);              /* PRO pressed: bit 14 low */
  printf("CH32 PRESS\n");
  run(30000);
  WriteIO(&St, 032, 020000);         /* PRO released */
  printf("CH32 REL\n");
  run(3000000);                      /* ~40 s AGC: gyrocompass window */
  fprintf(stderr, "cycles=%lld Z=%05o\n", (long long)St.CycleCounter, C(RegZ) & 07777);
  return 0;
}

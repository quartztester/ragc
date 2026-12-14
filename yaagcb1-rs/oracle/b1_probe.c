/*
 * b1_probe.c — sw-142 golden probe for the Block 1 AGC engine port.
 *
 * Links stock yaAGCb1 executeOneInstruction.c + loadYul.c + loadPads.c +
 * fromYaAGC.c VERBATIM (see build.sh).  Symbols normally living in stock
 * main.c are provided here; the socket/comms tier (SocketAPI.c) is NOT
 * linked — ChannelOutput prints, ChannelInput is a no-op.  The logAGC
 * hook is stubbed (probe passes logFile=NULL, loggingOn=0).
 *
 * Usage: b1_probe ROM.bin [--go=OCT] [--steps=N] [--pads=F] [--uninit]
 * stdout: per-step dump line (plus engine CH/printf lines interleaved
 * in stream order).  The Rust engine co-run mirrors this byte-for-byte.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "yaAGCb1.h"

/* Normally defined in stock main.c. */
uint16_t defaultErasable = 0;
int loggingOn = 0;

/* Comms tier stub (SocketAPI.c deliberately not linked). */
void
ChannelOutput(agcBlock1_t *State, int Channel, int Value)
{
  printf("CH%02o=%06o\n", Channel, Value);
}

/* logAGC hook stub — stock logAGC.c is debug-listing coupled, unlinked. */
void
logAGC(FILE *logFile, uint16_t lastZ)
{
  (void)logFile; (void)lastZ;
}

int
main(int argc, char *argv[])
{
  unsigned go = 02030, steps = 1000, step, j;
  char *rom, *pads = NULL;
  int i, r, keys = 0;
  unsigned until = 0177777, until_ct = 2, until_hits = 0;

  if (argc < 2) { printf("usage: b1_probe ROM.bin [--go=O] [--steps=N] [--pads=F] [--uninit]\n"); return 2; }
  rom = argv[1];
  for (i = 2; i < argc; i++)
    {
      if (1 == sscanf(argv[i], "--go=%o", &go) && go >= 02000 && go < 06000)
        ;
      else if (1 == sscanf(argv[i], "--steps=%u", &steps))
        ;
      else if (!strncmp(argv[i], "--pads=", 7))
        pads = &argv[i][7];
      else if (!strcmp(argv[i], "--uninit"))
        defaultErasable = 0166666;
      else if (!strcmp(argv[i], "--keys"))
        keys = 1;
      else if (2 == sscanf(argv[i], "--until=%o,%u", &until, &until_ct))
        ;
      else if (1 == sscanf(argv[i], "--until=%o", &until))
        until_ct = 2;
      else { printf("bad arg %s\n", argv[i]); return 2; }
    }

  if (loadYul(rom)) { printf("rope load fail\n"); return 3; }
  if (pads && loadPads(pads)) { printf("pad load fail\n"); return 4; }
  regZ = go;

  for (step = 1; step <= steps; step++)
    {
      unsigned ck = 0, ek = 0;
      /* Deterministic virtual ENTER key (no sockets): press while PRONWAIT
         loop-head Z=06046, release when the MASK line Z=06050 executes.
         State machine is step-indexed off engine-visible state only — the
         Rust co-run driver mirrors it exactly. */
      if (keys)
        {
          if (regZ == 06050) regIN0 = 0;
          else if (regZ == 06046) regIN0 = 074;
        }
      r = executeOneInstruction(NULL);
      for (j = 0; j < 02000; j++)
        ck = (ck + (agc.memory[j] & 077777)) & 0777777;
      for (j = 02000; j < MEMORY_SIZE; j++)
        ek = (ek + agc.memory[j]) & 0777777;
      printf("S %05o Z=%06o A=%06o Q=%06o LP=%06o X=%06o BK=%06o "
             "IH=%d IP=%d T3o=%d T4o=%d UL=%d DL=%d "
             "IN0=%06o IN2=%06o B=%06o ZR=%06o BR=%06o "
             "MCT=" FORMAT_64U " TM=%05o,%05o,%05o,%05o OC=%06o "
             "CK=%06o EK=%06o\n",
             step, regZ, regA, regQ, regLP, agc.INDEX, regBank,
             regInhint, agc.INTERRUPTED, agc.overflowedTIME3,
             agc.overflowedTIME4, agc.uplinkReady, agc.downlinkReady,
             regIN0, regIN2, agc.B, regZRUPT, regBRUPT,
             agc.countMCT, ctrTIME1, ctrTIME2, ctrTIME3, ctrTIME4,
             ctrOVCTR, ck, ek);
      if (r) { printf("RET=%d\n", r); break; }
      if (regZ == until && ++until_hits >= until_ct)
        { printf("UNTIL HIT step=%05o\n", step); break; }
    }
  return 0;
}

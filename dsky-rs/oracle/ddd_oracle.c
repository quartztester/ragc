// ddd_oracle.c — differential oracle for dsky-rs downlink decoder.
// Links the REAL stock DecodeDigitalDownlink.c from the pinned VirtualAGC
// tree. Reads: first token = protocol (none|early1|late1|early2|mid2|late2),
// then lines of "channel value" in octal. stdout = stock message stream.
// Build (from dsky-rs/oracle/):
//   gcc -O0 -o /tmp/ddd_oracle ddd_oracle.c \
//       /home/erik/workspace/agc-tools-virtualagc/yaAGC/DecodeDigitalDownlink.c
#include <stdio.h>
#include <string.h>
#include <stdlib.h>

// Don't include agc_engine.h here: its non-static definitions would
// collide with the single-TU definitions in DecodeDigitalDownlink.c
// under gcc >= 10 (-fno-common default).
void DecodeDigitalDownlink(int Channel, int Value, int CmOrLm);
extern int early1, late1, early2, mid2, late2;

int
main(void)
{
  char proto[16];
  int ch, val;
  if (1 != scanf("%15s", proto))
    return 1;
  if (!strcmp(proto, "early1"))
    early1 = 1;
  else if (!strcmp(proto, "late1"))
    late1 = 1;
  else if (!strcmp(proto, "early2"))
    early2 = 1;
  else if (!strcmp(proto, "mid2"))
    mid2 = 1;
  else if (!strcmp(proto, "late2"))
    late2 = 1;
  else if (strcmp(proto, "none"))
    return 2;
  while (2 == scanf("%o %o", &ch, &val))
    DecodeDigitalDownlink(ch, val, 0);
  return 0;
}

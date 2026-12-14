/* telem_probe.c — stock-oracle differential probe for the yaTelemetry
 * packet-emitter surface (sw-140, tracker #48 row 1 'yaTelemetry').
 *
 * The yaTelemetry folder's own deterministic logic is the socket recv
 * framing loop (yaTelemetry.cpp Notify, stock lines ~535-572) plus the
 * yaAGC-signature check / ParseIoPacket dispatch (ActOnIncomingIO, stock
 * lines ~600-619).  The whole .cpp is wxWidgets-shell around those lines
 * and cannot compile without wx dev headers (absent on this box), so the
 * probe reproduces THOSE loops verbatim (cited below) and links the
 * VERBATIM stock ParseIoPacket/FormIoPacket from yaAGC/agc_utilities.c.
 * The yaAGC-folder library call DecodeDigitalDownlink() is the module
 * boundary: the probe stubs it as a `D <ch> <val>` log line (its code
 * lives in yaAGC/, not in the yaTelemetry module folder).
 *
 * Script grammar (stdin):
 *   P <ch> <val>    stock FormIoPacket, then feed 4 bytes
 *   X <b1> <b2>...  feed raw decimal bytes (0-255)
 *   E               flush: print final IoErrorCount if nonzero
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int FormIoPacket(int Channel, int Value, unsigned char *Packet);
int ParseIoPacket(unsigned char *Packet, int *Channel, int *Value, int *uBit);

static int IoErrorCount = 0;

/* Verbatim framing state, stock yaTelemetry.cpp Notify():
 *   static unsigned char Packet[4]; static int PacketSize = 0;
 *   if (0 == (0xc0 & c)) PacketSize = 0;
 *   if (PacketSize != 0 || (0xc0 & c) == 0) { Packet[PacketSize++] = c;
 *     if (PacketSize >= 4) { ActOnIncomingIO (Packet); PacketSize = 0; } }
 */
static unsigned char Packet[4];
static int PacketSize = 0;

/* Verbatim signature check + dispatch, stock ActOnIncomingIO():
 *   if (0x40 != (Packet[1] & 0xc0) || 0x80 != (Packet[2] & 0xc0) ||
 *       0xc0 != (Packet[3] & 0xc0)) return;
 *   if (ParseIoPacket (Packet, &Channel, &Value, &uBit)) goto Error;
 *   if (true) DecodeDigitalDownlink (Channel, Value, CmOrLm); return;
 * Error: IoErrorCount++;
 */
static void feed_byte(unsigned char c)
{
    if (0 == (0xc0 & c))
        PacketSize = 0;
    if (PacketSize != 0 || (0xc0 & c) == 0)
    {
        Packet[PacketSize++] = c;
        if (PacketSize >= 4)
        {
            int Channel, Value, uBit;
            PacketSize = 0; /* stock resets after ActOnIncomingIO returns */
            if (0x40 != (Packet[1] & 0xc0) ||
                0x80 != (Packet[2] & 0xc0) ||
                0xc0 != (Packet[3] & 0xc0))
                return;
            if (ParseIoPacket(Packet, &Channel, &Value, &uBit))
            {
                IoErrorCount++;
                printf("E %d\n", IoErrorCount);
                return;
            }
            printf("O %04o %06o u%d\n", Channel, Value, uBit);
            printf("D %04o %06o\n", Channel, Value);
        }
    }
}

int main(void)
{
    char line[256];
    while (fgets(line, sizeof(line), stdin))
    {
        if (line[0] == 'P')
        {
            int ch, val;
            unsigned char p[4];
            int i;
            if (2 == sscanf(line + 1, "%o %o", &ch, &val))
            {
                FormIoPacket(ch, val, p);
                for (i = 0; i < 4; i++)
                    feed_byte(p[i]);
            }
        }
        else if (line[0] == 'X')
        {
            char *s = line + 1;
            long v;
            while (1 == sscanf(s, "%ld", &v))
            {
                feed_byte((unsigned char)v);
                while (*s && *s != ' ' && *s != '\n' && *s != '\t')
                    s++;
                while (*s == ' ' || *s == '\t')
                    s++;
                if (*s == '\n' || *s == 0)
                    break;
            }
        }
    }
    printf("DONE errors=%d pending=%d\n", IoErrorCount, PacketSize);
    return 0;
}

/* socket_probe.c — oracle for the SocketAPI_AGS co-sim tier (increment 3).
 *
 * Links the PINNED stock yaAGS/SocketAPI_AGS.c verbatim (with recv/send/
 * close renamed to in-memory shims via -D flags) plus FormIoPacketAGS /
 * ParseIoPacketAGS from yaAGC/agc_utilities.c verbatim.  No sockets, no
 * clock: client "wires" are byte queues we script from stdin; the client
 * -> server frame stream, the DEDA keypress/buffer printfs, and the
 * terminal input-port + DedaBuffer state form the golden stream.
 *
 * Script grammar (one per line):
 *   P <client> <octal-type> <octal-data>   4-byte AGS IO packet onto wire
 *   J <client> <hex-byte>                  raw byte (signature-resync path)
 *   G <client>                             hang up (socket -> -1)
 *   R                                ChannelInputAGS pass + PORTS print
 * DebugDeda=1 so all interception printfs land in the stream.
 *
 * Usage: socket_probe  (script on stdin)
 */
#include "yaAEA.h"
#include "aea_engine.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* --- deterministic socket shims (via -Drecv=probe_recv ...) --- */
#define MAXQ 4096
static unsigned char Queues[4][MAXQ];
static int QHead[4], QTail[4];
static unsigned char Sent[4];   /* capture: last send packet */
static int SentLen;

ssize_t
probe_recv(int sock, void *buf, size_t len, int flags)
{
    (void)flags;
    if (sock < 0 || sock > 3 || len != 1) return -1;
    if (QHead[sock] == QTail[sock]) return 0; /* peer would block -> like no data */
    *(unsigned char *)buf = Queues[sock][QHead[sock]++];
    return 1;
}

ssize_t
probe_send(int sock, const void *buf, size_t len, int flags)
{
    (void)flags;
    if (sock < 0) return -1;
    if (len == 4) {
        memcpy(Sent, buf, 4);
        SentLen = 4;
        printf("SEND sock%d: %02x %02x %02x %02x\n", sock, Sent[0], Sent[1], Sent[2], Sent[3]);
    }
    return (ssize_t)len;
}

int
probe_close(int sock)
{
    (void)sock;
    return 0;
}

/* agc_utilities.c wants rfopen */
FILE *rfopen(const char *Filename, const char *mode) { return fopen(Filename, mode); }

/* DEDA shift-register buffer lives in SocketAPI_AGS.c (no extern header) */
extern int DedaBuffer[9], DedaBufferCount, DedaBufferWanted,
    DedaBufferReadout, DedaBufferDefault;

/* SocketAPI_AGS calls the engine sign-extend (static in aea_engine.c);
   byte-identical copy of the 4-line definition. */
int
SignExtendAGS(int i)
{
    if (i & 0400000)
        i |= ~0777777;
    return (i);
}

/* globals normally defined by agc_engine.c (excluded TU) */
int MAX_CLIENTS = 2;
static Client_t ClientArray[2];
Client_t *Clients = ClientArray;
int *ServerSockets;
int NumServers = 0;
int SocketInterlaceReload = 0;   /* full pass every call */
int DebugMode = 0;
int DebugDeda = 1;

int main(void)
{
    char line[256];
    ags_t State;
    int i, pass = 0;
    memset(&State, 0, sizeof(State));
    for (i = 0; i < NUM_IO; i++) {
        State.InputPorts[i] = 0;
        State.OutputPorts[i] = 0777777; /* discrete outputs released */
    }
    Clients[0].Socket = 0;
    Clients[0].Size = 0;
    Clients[1].Socket = 1;
    Clients[1].Size = 0;
    while (fgets(line, sizeof(line), stdin)) {
        if (line[0] == '#' || line[0] == '\n') continue;
        if (line[0] == 'P') {
            int c, t, d;
            sscanf(line + 1, "%d %o %o", &c, &t, &d);
            {
                unsigned char Pkt[4];
                extern int FormIoPacketAGS(int, int, unsigned char *);
                if (FormIoPacketAGS(t, d, Pkt)) {
                    printf("FORMFAIL %o %o\n", t, d);
                    continue;
                }
                Queues[c][QTail[c]++] = Pkt[0];
                Queues[c][QTail[c]++] = Pkt[1];
                Queues[c][QTail[c]++] = Pkt[2];
                Queues[c][QTail[c]++] = Pkt[3];
            }
        } else if (line[0] == 'J') {
            int c, b;
            sscanf(line + 1, "%d %x", &c, &b);
            Queues[c][QTail[c]++] = (unsigned char)b;
        } else if (line[0] == 'G') {
            int c;
            sscanf(line + 1, "%d", &c);
            Clients[c].Socket = -1;
            printf("HANGUP %d\n", c);
        } else if (line[0] == 'R') {
            int j;
            ChannelInputAGS(&State);
            printf("PASS %d:", pass++);
            for (j = 0; j < NUM_IO; j++) {
                if (j % 6 == 0) printf("\n ");
                printf(" %06o", State.InputPorts[j]);
            }
            printf("\nDBUF n=%d w=%d ro=%d: %06o %06o %06o %06o %06o %06o %06o %06o %06o\n",
                   DedaBufferCount, DedaBufferWanted, DedaBufferReadout,
                   DedaBuffer[0], DedaBuffer[1], DedaBuffer[2], DedaBuffer[3],
                   DedaBuffer[4], DedaBuffer[5], DedaBuffer[6], DedaBuffer[7],
                   DedaBuffer[8]);
        }
    }
    printf("DONE passes=%d\n", pass);
    return 0;
}

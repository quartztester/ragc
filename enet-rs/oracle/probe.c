/* enet-rs oracle probe: dumps deterministic wire/state goldens from the
 * stock VirtualAGC enet (libenet 1.3.3) sources, compiled VERBATIM into
 * separate .o files and linked with this probe TU only.
 *
 * Subcommands:
 *   compress <hex> <outLimit>      -> RET n + hex of range-coder output
 *   decompress <hex> <outLimit>    -> RET n + hex of range-coder output
 *   crc <hex>+                     -> enet_crc32 over N buffers, hex BE
 *   cmdsize                        -> commandSizes table 0..12
 *   structs                        -> per-command wire byte layouts
 *   encode <scenario>              -> packet bytes built like send path
 *   decode                         -> decode scenario suite, KEY=VALUE dump
 *
 * All output is deterministic: no sockets, no wall time (host->serviceTime
 * is a plain field we set), no locale.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "enet/enet.h"
#include "enet/protocol.h"
#include "enet/list.h"

/* protocol.c's handle/receive entry points are file-static in this fork.
 * Keep the stock source VERBATIM: include the .c into this probe TU so the
 * statics are reachable; protocol.o is then EXCLUDED from the link. */
#include "protocol.c"

/* compress.c internals are normal externs (T symbols in compress.o) */
extern void *enet_range_coder_create(void);
extern size_t enet_range_coder_compress(void *context, const ENetBuffer *inBuffers,
    size_t inBufferCount, size_t inLimit, enet_uint8 *outData, size_t outLimit);
extern size_t enet_range_coder_decompress(void *context, const enet_uint8 *inData,
    size_t inLimit, enet_uint8 *outData, size_t outLimit);

static void puthex(const unsigned char *p, size_t n)
{
    size_t i;
    for (i = 0; i < n; i++) printf("%02x", p[i]);
}

static size_t unhex(const char *s, unsigned char *out, size_t cap)
{
    size_t n = 0;
    while (*s && n < cap) {
        unsigned v;
        if (sscanf(s, "%2x", &v) != 1) break;
        out[n++] = (unsigned char)v;
        s += 2;
    }
    return n;
}

/* ------------------------------------------------------------------ */
/* host/peer fixtures                                                   */
/* ------------------------------------------------------------------ */

#define MAXPEERS 4
typedef struct {
    ENetHost host;
    ENetPeer peers[MAXPEERS];
    ENetChannel channels[MAXPEERS][2];
} Fixture;

static Fixture fx;

static void fixture_reset(uint32_t serviceTime, int withChecksum, int withCompressor)
{
    memset(&fx, 0, sizeof(fx));
    fx.host.serviceTime = serviceTime;
    fx.host.peerCount = MAXPEERS;
    fx.host.peers = fx.peers;
    fx.host.channelLimit = 2;
    fx.host.checksum = withChecksum ? enet_crc32 : NULL;
    if (withCompressor) {
        fx.host.compressor.context = enet_range_coder_create();
        fx.host.compressor.compress = enet_range_coder_compress;
        fx.host.compressor.decompress = enet_range_coder_decompress;
    }
    fx.host.receivedAddress.host = 0x0A000001u; /* 10.0.0.1 */
    fx.host.receivedAddress.port = 1234;
    {
        int i;
        for (i = 0; i < MAXPEERS; i++) {
            fx.peers[i].host = &fx.host;
            fx.peers[i].incomingPeerID = (size_t)i;
            enet_list_clear(&fx.peers[i].acknowledgements);
            enet_list_clear(&fx.peers[i].sentReliableCommands);
            enet_list_clear(&fx.peers[i].sentUnreliableCommands);
            enet_list_clear(&fx.peers[i].outgoingReliableCommands);
            enet_list_clear(&fx.peers[i].outgoingUnreliableCommands);
            enet_list_clear(&fx.peers[i].dispatchedCommands);
        }
        enet_list_clear(&fx.host.dispatchQueue);
    }
}

/* mimic enet_peer_create defaults (peer.c) for the fields we exercise */
static void peer_setup(int idx, int state, uint8_t channelCount)
{
    ENetPeer *peer = &fx.peers[idx];
    int i;
    peer->host = &fx.host;
    peer->incomingPeerID = (size_t)idx;
    peer->state = (ENetPeerState)state;
    peer->address.host = fx.host.receivedAddress.host;
    peer->address.port = fx.host.receivedAddress.port;
    peer->mtu = ENET_PROTOCOL_MAXIMUM_MTU;
    peer->packetThrottle = ENET_PEER_DEFAULT_PACKET_THROTTLE;
    peer->packetThrottleLimit = ENET_PEER_PACKET_THROTTLE_SCALE;
    peer->packetThrottleInterval = ENET_PEER_PACKET_THROTTLE_INTERVAL;
    peer->packetThrottleAcceleration = ENET_PEER_PACKET_THROTTLE_ACCELERATION;
    peer->packetThrottleDeceleration = ENET_PEER_PACKET_THROTTLE_DECELERATION;
    peer->lowestRoundTripTime = ENET_PEER_DEFAULT_ROUND_TRIP_TIME;
    peer->lastRoundTripTime = ENET_PEER_DEFAULT_ROUND_TRIP_TIME;
    peer->highestRoundTripTimeVariance = 0;
    peer->lastRoundTripTimeVariance = 0;
    peer->roundTripTime = ENET_PEER_DEFAULT_ROUND_TRIP_TIME;
    peer->roundTripTimeVariance = 0;
    enet_list_clear(&peer->acknowledgements);
    enet_list_clear(&peer->sentReliableCommands);
    enet_list_clear(&peer->sentUnreliableCommands);
    enet_list_clear(&peer->outgoingReliableCommands);
    enet_list_clear(&peer->outgoingUnreliableCommands);
    enet_list_clear(&peer->dispatchedCommands);
    if (channelCount > 0) {
        peer->channelCount = channelCount;
        peer->channels = &fx.channels[idx][0];
        memset(peer->channels, 0, sizeof(ENetChannel) * channelCount);
        for (i = 0; i < channelCount; i++) {
            enet_list_clear(&peer->channels[i].incomingReliableCommands);
            enet_list_clear(&peer->channels[i].incomingUnreliableCommands);
        }
    }
}

static void dump_peer(int i)
{
    ENetPeer *p = &fx.peers[i];
    ENetListIterator it;
    int n = 0;
    printf("peer%d.state=%d\n", i, (int)p->state);
    printf("peer%d.incomingDataTotal=%u\n", i, p->incomingDataTotal);
    printf("peer%d.outgoingDataTotal=%u\n", i, p->outgoingDataTotal);
    printf("peer%d.eventData=%u\n", i, p->eventData);
    printf("peer%d.roundTripTime=%u\n", i, p->roundTripTime);
    printf("peer%d.roundTripTimeVariance=%u\n", i, p->roundTripTimeVariance);
    printf("peer%d.lastRoundTripTime=%u\n", i, p->lastRoundTripTime);
    printf("peer%d.lastRoundTripTimeVariance=%u\n", i, p->lastRoundTripTimeVariance);
    printf("peer%d.lowestRoundTripTime=%u\n", i, p->lowestRoundTripTime);
    printf("peer%d.highestRoundTripTimeVariance=%u\n", i, p->highestRoundTripTimeVariance);
    printf("peer%d.packetThrottle=%u\n", i, p->packetThrottle);
    printf("peer%d.packetThrottleEpoch=%u\n", i, p->packetThrottleEpoch);
    printf("peer%d.lastReceiveTime=%u\n", i, p->lastReceiveTime);
    printf("peer%d.earliestTimeout=%u\n", i, p->earliestTimeout);
    printf("peer%d.nextTimeout=%u\n", i, p->nextTimeout);
    printf("peer%d.connectID=%u\n", i, p->connectID);
    printf("peer%d.mtu=%u\n", i, p->mtu);
    printf("peer%d.windowSize=%u\n", i, p->windowSize);
    printf("peer%d.channelCount=%u\n", i, (unsigned)p->channelCount);
    printf("peer%d.incomingSessionID=%u\n", i, p->incomingSessionID);
    printf("peer%d.outgoingSessionID=%u\n", i, p->outgoingSessionID);
    printf("peer%d.outgoingReliableSequenceNumber=%u\n", i, p->outgoingReliableSequenceNumber);
    printf("peer%d.incomingBandwidth=%u\n", i, p->incomingBandwidth);
    printf("peer%d.outgoingBandwidth=%u\n", i, p->outgoingBandwidth);
    printf("peer%d.packetThrottleInterval=%u\n", i, p->packetThrottleInterval);
    printf("peer%d.packetThrottleAcceleration=%u\n", i, p->packetThrottleAcceleration);
    printf("peer%d.packetThrottleDeceleration=%u\n", i, p->packetThrottleDeceleration);
    printf("peer%d.reliableDataInTransit=%u\n", i, p->reliableDataInTransit);
    if (p->channelCount > 0) {
        printf("peer%d.ch0.incomingReliableSequenceNumber=%u\n", i,
               p->channels[0].incomingReliableSequenceNumber);
        printf("peer%d.ch0.usedReliableWindows=%u\n", i,
               p->channels[0].usedReliableWindows);
        printf("peer%d.ch0.reliableWindow0=%u\n", i, p->channels[0].reliableWindows[0]);
        printf("peer%d.ch0.outgoingReliableSequenceNumber=%u\n", i,
               p->channels[0].outgoingReliableSequenceNumber);
    }
    for (it = enet_list_begin(&p->acknowledgements);
         it != enet_list_end(&p->acknowledgements);
         it = enet_list_next(it)) n++;
    printf("peer%d.ackCount=%d\n", i, n);
    n = 0;
    for (it = enet_list_begin(&p->acknowledgements);
         it != enet_list_end(&p->acknowledgements);
         it = enet_list_next(it), n++) {
        ENetAcknowledgement *a = (ENetAcknowledgement *)it;
        size_t fsz;
        printf("peer%d.ack%d.sentTime=%u\n", i, n, a->sentTime);
        printf("peer%d.ack%d.command=0x%02x ch=%u seq=%u\n", i, n,
               a->command.header.command, a->command.header.channelID,
               a->command.header.reliableSequenceNumber);
        /* dump only the deterministic frame prefix (rest of the union is
         * malloc residue) */
        fsz = enet_protocol_command_size(a->command.header.command & ENET_PROTOCOL_COMMAND_MASK);
        if (fsz == 0) fsz = 4;
        printf("peer%d.ack%d.frame=", i, n);
        puthex((const unsigned char *)&a->command, fsz);
        printf("\n");
    }
    n = 0;
    for (it = enet_list_begin(&p->sentReliableCommands);
         it != enet_list_end(&p->sentReliableCommands);
         it = enet_list_next(it)) n++;
    printf("peer%d.sentReliableCount=%d\n", i, n);
    n = 0;
    for (it = enet_list_begin(&p->sentReliableCommands);
         it != enet_list_end(&p->sentReliableCommands);
         it = enet_list_next(it), n++) {
        ENetOutgoingCommand *o = (ENetOutgoingCommand *)it;
        printf("peer%d.sent%d.seq=%u.ch=%u.nextTimeout=%u\n", i, n,
               o->reliableSequenceNumber, o->command.header.channelID, p->nextTimeout);
    }
    n = 0;
    for (it = enet_list_begin(&p->outgoingReliableCommands);
         it != enet_list_end(&p->outgoingReliableCommands);
         it = enet_list_next(it)) n++;
    printf("peer%d.outgoingReliableCount=%d\n", i, n);
    n = 0;
    for (it = enet_list_begin(&p->outgoingReliableCommands);
         it != enet_list_end(&p->outgoingReliableCommands);
         it = enet_list_next(it), n++) {
        ENetOutgoingCommand *o = (ENetOutgoingCommand *)it;
        printf("peer%d.outr%d.seq=%u.ch=%u.cmd=0x%02x\n", i, n,
               o->reliableSequenceNumber, o->command.header.channelID,
               o->command.header.command);
    }
}

static void dump_host_tail(int ret)
{
    printf("ret=%d\n", ret);
    printf("host.commandCount=%u\n", (unsigned)fx.host.commandCount);
    printf("host.bufferCount=%u\n", (unsigned)fx.host.bufferCount);
    printf("host.recalculateBandwidthLimits=%d\n", fx.host.recalculateBandwidthLimits ? 1 : 0);
}

/* run handle_incoming_commands over given bytes, dump everything */
static void run_decode(const char *label, unsigned char *buf, size_t len)
{
    ENetEvent event;
    int ret;
    int i;
    memset(&event, 0, sizeof(event));
    fx.host.receivedData = buf;
    fx.host.receivedDataLength = len;
    ret = enet_protocol_handle_incoming_commands(&fx.host, &event);
    printf("### %s\n", label);
    printf("event.type=%d\n", (int)event.type);
    if (event.type == ENET_EVENT_TYPE_CONNECT || event.type == ENET_EVENT_TYPE_DISCONNECT)
        printf("event.peerID=%d\n", event.peer != NULL ? (int)(event.peer - fx.peers) : -1);
    for (i = 0; i < MAXPEERS; i++) dump_peer(i);
    dump_host_tail(ret);
}

/* ------------------------------------------------------------------ */
/* packet builder: mirrors enet_protocol_send_outgoing_commands framing */
/* ------------------------------------------------------------------ */

/* Build a wire packet: header (+sentTime if flags) (+checksum), cmds,
 * optional checksum append is NOT a thing here; checksum lives in headerData. */
static size_t build_packet(unsigned char *out, size_t cap,
                           uint16_t peerIDField, uint16_t serviceTime,
                           int withSentTime, int withChecksum, uint32_t connectID,
                           const unsigned char *cmds, size_t cmdLen)
{
    unsigned char headerData[8];
    size_t headerSize = 0;
    ENetBuffer buffers[2];
    size_t n = 0;
    uint16_t w;

    w = htons(peerIDField);
    memcpy(headerData + 0, &w, 2);
    headerSize = 2;
    if (withSentTime) {
        w = htons(serviceTime & 0xFFFF);
        memcpy(headerData + 2, &w, 2);
        headerSize = 4;
    }
    if (withChecksum) {
        /* stock stores the connectID seed as a RAW host-order u32 in the
         * checksum slot before running the CRC (see protocol.c send path) */
        uint32_t c = connectID;
        memcpy(headerData + headerSize, &c, 4);
        headerSize += 4;
        buffers[0].data = headerData;
        buffers[0].dataLength = headerSize;
        buffers[1].data = (void *)cmds;
        buffers[1].dataLength = cmdLen;
        c = enet_crc32(buffers, 2);
        memcpy(headerData + headerSize - 4, &c, 4);
    }
    if (headerSize + cmdLen > cap) return 0;
    memcpy(out, headerData, headerSize);
    memcpy(out + headerSize, cmds, cmdLen);
    n = headerSize + cmdLen;
    return n;
}

/* append one framed command to buffer; returns new length */
static size_t put_cmd(unsigned char *b, size_t n, const void *cmd, size_t size)
{
    memcpy(b + n, cmd, size);
    return n + size;
}

/* ------------------------------------------------------------------ */
/* scenarios                                                           */
/* ------------------------------------------------------------------ */

/* state values for THIS fork's enum (enet.h 172-181):
 * DISCONNECTED=0 CONNECTING=1 ACK_CONNECT=2 PEND=3 SUCC=4 CONNECTED=5
 * DISC_LATER=6 DISCONNECTING=7 ACK_DISC=8 ZOMBIE=9 */
#define CONNECTED 5
#define ZOMBIE 9
#define DISCONNECTED_STATE 0

static void scenario_encode(void)
{
    /* E1: ping w/ ACK flag + sent time + checksum, session 2 */
    unsigned char b[256], p[256];
    ENetProtocol c;
    size_t n, m;

    printf("### encode.ping\n");
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_PING | ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
    c.header.channelID = 0xFF;
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolPing));
    m = build_packet(p, sizeof(p), 7 | (2 << 12) | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME,
                     0x1234, 1, 1, 0xC0FFEEu, b, n);
    printf("E1=%zu ", m); puthex(p, m); printf("\n");

    printf("### encode.multi\n");
    /* ack + bandwidth_limit, no sent time, checksum seed 0 */
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_ACKNOWLEDGE;
    c.header.channelID = 1;
    c.acknowledge.receivedReliableSequenceNumber = htons(9);
    c.acknowledge.receivedSentTime = htons(0xBEEF);
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolAcknowledge));
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_BANDWIDTH_LIMIT;
    c.header.channelID = 0xFF;
    c.bandwidthLimit.incomingBandwidth = htonl(100000);
    c.bandwidthLimit.outgoingBandwidth = htonl(200000);
    n = put_cmd(b, n, &c, sizeof(ENetProtocolBandwidthLimit));
    m = build_packet(p, sizeof(p), 3, 0, 0, 1, 0, b, n);
    printf("E2=%zu ", m); puthex(p, m); printf("\n");

    printf("### encode.compressed_ping\n");
    /* compress ping, set COMPRESSED flag. Stock sender computes the checksum
     * over the UNCOMPRESSED commands (checksum happens before compression in
     * send_outgoing_commands), so the CRC covers headerData + plain cmd even
     * though the wire carries the compressed payload. */
    {
        ENetBuffer inb;
        unsigned char comp[128];
        unsigned char plain[8];
        size_t compLen, plainLen;
        void *rc = enet_range_coder_create();
        memset(&c, 0, sizeof(c));
        c.header.command = ENET_PROTOCOL_COMMAND_PING | ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
        c.header.channelID = 0xFF;
        plainLen = put_cmd(plain, 0, &c, sizeof(ENetProtocolPing));
        inb.data = &c;
        inb.dataLength = sizeof(ENetProtocolPing);
        compLen = enet_range_coder_compress(rc, &inb, 1, sizeof(ENetProtocolPing), comp, sizeof(comp));
        printf("compLen=%zu comp=", compLen); puthex(comp, compLen); printf("\n");
        {
            ENetBuffer bs[2];
            unsigned char hd[8];
            uint16_t w;
            uint32_t cc;
            w = htons(5 | ENET_PROTOCOL_HEADER_FLAG_COMPRESSED);
            memcpy(hd, &w, 2);
            cc = 0x11223344u; /* raw host-order seed (stock behavior) */
            memcpy(hd + 2, &cc, 4);
            bs[0].data = hd; bs[0].dataLength = 6;
            bs[1].data = plain; bs[1].dataLength = plainLen;
            cc = enet_crc32(bs, 2);
            memcpy(hd + 2, &cc, 4);
            m = 0;
            memcpy(p, hd, 6); m += 6;
            memcpy(p + m, comp, compLen); m += compLen;
            printf("E3=%zu ", m); puthex(p, m); printf("\n");
        }
    }
}

static void scenario_decode(void)
{
    unsigned char b[512], p[1024];
    size_t n, m;
    ENetProtocol c;

    /* D1: ping accepted (CONNECTED peer 0, chCount 0, w/ sentTime+checksum) */
    fixture_reset(5000, 1, 0);
    peer_setup(0, CONNECTED, 0);
    fx.peers[0].connectID = 0xC0FFEEu;
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_PING | ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
    c.header.channelID = 0xFF;
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolPing));
    m = build_packet(p, sizeof(p), 0 | (2 << 12) | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME,
                     4500, 1, 1, 0xC0FFEEu, b, n);
    fx.peers[0].incomingSessionID = 2;
    run_decode("D1.ping_accept", p, m);

    /* D2: same but corrupted command byte: checksum now covers different
     * payload; rebuilt from scratch since D1's decode mutates p in place */
    m = build_packet(p, sizeof(p), 0 | (2 << 12) | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME,
                     4500, 1, 1, 0xC0FFEEu, b, n);
    p[m - 1] ^= 0x01;
    fixture_reset(5000, 1, 0);
    peer_setup(0, CONNECTED, 0);
    fx.peers[0].connectID = 0xC0FFEEu;
    fx.peers[0].incomingSessionID = 2;
    run_decode("D2.checksum_reject", p, m);

    /* D3: session mismatch reject */
    fixture_reset(5000, 1, 0);
    peer_setup(0, CONNECTED, 0);
    fx.peers[0].connectID = 0xC0FFEEu;
    fx.peers[0].incomingSessionID = 1;
    fx.peers[0].outgoingPeerID = 0;
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_PING | ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
    c.header.channelID = 0xFF;
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolPing));
    m = build_packet(p, sizeof(p), 0 | (2 << 12) | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME,
                     4500, 1, 1, 0xC0FFEEu, b, n);
    run_decode("D3.session_reject", p, m);

    /* D4: address mismatch reject */
    fixture_reset(5000, 1, 0);
    peer_setup(0, CONNECTED, 0);
    fx.peers[0].connectID = 0xC0FFEEu;
    fx.peers[0].address.host = 0x0B0B0B0Bu;
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolPing));
    m = build_packet(p, sizeof(p), 0 | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME, 4500, 1, 1,
                     0xC0FFEEu, b, n);
    run_decode("D4.address_reject", p, m);

    /* D5: acknowledge processed: remove sent cmd, RTT update */
    fixture_reset(6000, 1, 0);
    peer_setup(0, CONNECTED, 1);
    fx.peers[0].connectID = 42;
    /* seed sentReliableCommands with SEND_RELIABLE seq 7 ch 0 sent at 5500 */
    {
        ENetOutgoingCommand *o = calloc(1, sizeof(ENetOutgoingCommand));
        o->command.header.command = ENET_PROTOCOL_COMMAND_SEND_RELIABLE |
                                    ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
        o->command.header.channelID = 0;
        o->reliableSequenceNumber = 7;
        o->sentTime = 5500;
        o->roundTripTimeout = 3000;
        fx.peers[0].nextTimeout = 0;
        enet_list_insert(enet_list_end(&fx.peers[0].sentReliableCommands), o);
    }
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_ACKNOWLEDGE;
    c.header.channelID = 0;
    c.acknowledge.receivedReliableSequenceNumber = htons(7);
    c.acknowledge.receivedSentTime = htons(5500);
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolAcknowledge));
    m = build_packet(p, sizeof(p), 0 | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME, 6000, 1, 1, 42, b, n);
    run_decode("D5.ack_process", p, m);

    /* D5b: ack for unknown seq: still RTT update, no removal, ack not queued
     * (ACK cmd itself has no ACK flag) */
    fixture_reset(6000, 1, 0);
    peer_setup(0, CONNECTED, 1);
    fx.peers[0].connectID = 42;
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_ACKNOWLEDGE;
    c.header.channelID = 0;
    c.acknowledge.receivedReliableSequenceNumber = htons(99);
    c.acknowledge.receivedSentTime = htons(500);
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolAcknowledge));
    m = build_packet(p, sizeof(p), 0 | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME, 6000, 1, 1, 42, b, n);
    run_decode("D5b.ack_unknown", p, m);

    /* D6: disconnect no-ack -> ZOMBIE */
    fixture_reset(7000, 1, 0);
    peer_setup(0, CONNECTED, 0);
    fx.peers[0].connectID = 7;
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_DISCONNECT;
    c.header.channelID = 0xFF;
    c.disconnect.data = htonl(0xDEADBEEFu);
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolDisconnect));
    m = build_packet(p, sizeof(p), 0 | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME, 7000, 1, 1, 7, b, n);
    run_decode("D6.disconnect_plain", p, m);

    /* D6b: disconnect w/ ACK flag -> ACKNOWLEDGING_DISCONNECT + ack queued */
    fixture_reset(7000, 1, 0);
    peer_setup(0, CONNECTED, 0);
    fx.peers[0].connectID = 7;
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_DISCONNECT | ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
    c.header.channelID = 0xFF;
    c.disconnect.data = htonl(1u);
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolDisconnect));
    m = build_packet(p, sizeof(p), 0 | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME, 7000, 1, 1, 7, b, n);
    run_decode("D6b.disconnect_ack", p, m);

    /* D7: bandwidth limit + throttle configure in one packet */
    fixture_reset(1000, 1, 0);
    peer_setup(0, CONNECTED, 0);
    fx.host.outgoingBandwidth = 200000;
    fx.peers[0].connectID = 1;
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_BANDWIDTH_LIMIT;
    c.header.channelID = 0xFF;
    c.bandwidthLimit.incomingBandwidth = htonl(100000);
    c.bandwidthLimit.outgoingBandwidth = htonl(200000);
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolBandwidthLimit));
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_THROTTLE_CONFIGURE;
    c.header.channelID = 0xFF;
    c.throttleConfigure.packetThrottleInterval = htonl(3333);
    c.throttleConfigure.packetThrottleAcceleration = htonl(3);
    c.throttleConfigure.packetThrottleDeceleration = htonl(4);
    n = put_cmd(b, n, &c, sizeof(ENetProtocolThrottleConfigure));
    m = build_packet(p, sizeof(p), 0, 0, 0, 1, 1, b, n);
    run_decode("D7.bw_throttle_pair", p, m);

    /* D8: compressed ping (E3 builder) accepted by peer 0 */
    fixture_reset(2000, 1, 1);
    peer_setup(0, CONNECTED, 0);
    fx.peers[0].connectID = 0x11223344u;
    {
        ENetBuffer inb;
        unsigned char comp[128];
        unsigned char hd[8];
        ENetBuffer bs[2];
        uint16_t w;
        uint32_t cc;
        void *rc = enet_range_coder_create();
        memset(&c, 0, sizeof(c));
        c.header.command = ENET_PROTOCOL_COMMAND_PING | ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
        c.header.channelID = 0xFF;
        n = put_cmd(b, 0, &c, sizeof(ENetProtocolPing));
        inb.data = &c;
        inb.dataLength = sizeof(ENetProtocolPing);
        {
            size_t compLen;
            w = htons(0 | ENET_PROTOCOL_HEADER_FLAG_COMPRESSED);
            memcpy(hd, &w, 2);
            cc = 0x11223344u; /* seed slot: raw host-order (matches decode) */
            memcpy(hd + 2, &cc, 4);
            compLen = enet_range_coder_compress(rc, &inb, 1,
                             sizeof(ENetProtocolPing), comp, sizeof(comp));
            bs[0].data = hd; bs[0].dataLength = 6;
            bs[1].data = b; bs[1].dataLength = n; /* crc over UNCOMPRESSED (stock) */
            cc = enet_crc32(bs, 2);
            memcpy(hd + 2, &cc, 4);
            m = 0;
            memcpy(p, hd, 6); m += 6;
            memcpy(p + m, comp, compLen); m += compLen;
        }
        run_decode("D8.compressed_ping", p, m);
    }

    /* D9: truncated second command: ping ok, half-ack dropped */
    fixture_reset(100, 1, 0);
    peer_setup(0, CONNECTED, 0);
    fx.peers[0].connectID = 5;
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_PING | ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
    c.header.channelID = 0xFF;
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolPing));
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_ACKNOWLEDGE;
    c.header.channelID = 0;
    n = put_cmd(b, n, &c, 3); /* truncated: only 3 of 8 bytes */
    m = build_packet(p, sizeof(p), 0 | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME, 100, 1, 1, 5, b, n);
    run_decode("D9.truncated_second", p, m);

    /* D10: connect duplicate reject: peer0 CONNECTED same addr+connectID */
    fixture_reset(3000, 0, 0);
    peer_setup(0, CONNECTED, 1);
    fx.peers[0].connectID = 555;
    /* peers 1-3 are state 0 == DISCONNECTED in this fork; D10 dup-check only
     * counts non-DISCONNECTED peers, so seed a CONNECTED duplicate via peer0 */
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_CONNECT;
    c.header.channelID = 0xFF;
    c.connect.connectID = htonl(555);
    c.connect.channelCount = htonl(2);
    c.connect.mtu = htonl(1400);
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolConnect));
    m = build_packet(p, sizeof(p), ENET_PROTOCOL_MAXIMUM_PEER_ID, 0, 0, 0, 0, b, n);
    run_decode("D10.connect_duplicate_reject", p, m);

    /* D11: connect accepted into free slot 1 */
    fixture_reset(3000, 0, 0);
    peer_setup(0, CONNECTED, 1);
    fx.peers[0].connectID = 555;
    fx.peers[1].state = DISCONNECTED_STATE;
    fx.peers[1].address.host = 0;
    fx.peers[1].incomingPeerID = 1;
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_CONNECT;
    c.header.channelID = 0xFF;
    c.connect.connectID = htonl(777);
    c.connect.channelCount = htonl(2);
    c.connect.mtu = htonl(1400);
    c.connect.windowSize = htonl(65536);
    c.connect.incomingBandwidth = htonl(65536);
    c.connect.outgoingBandwidth = htonl(131072);
    c.connect.packetThrottleInterval = htonl(1000);
    c.connect.packetThrottleAcceleration = htonl(5);
    c.connect.packetThrottleDeceleration = htonl(6);
    c.connect.incomingSessionID = 1;
    c.connect.outgoingSessionID = 2;
    c.connect.outgoingPeerID = htons(9);
    c.connect.data = htonl(0xABCD);
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolConnect));
    m = build_packet(p, sizeof(p), ENET_PROTOCOL_MAXIMUM_PEER_ID, 0, 0, 0, 0, b, n);
    run_decode("D11.connect_accept", p, m);

    /* D12: ping w/o sentTime: ACK-flag policy breaks loop (no ack queued) */
    fixture_reset(5000, 1, 0);
    peer_setup(0, CONNECTED, 0);
    fx.peers[0].connectID = 0xC0FFEEu;
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_PING | ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
    c.header.channelID = 0xFF;
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolPing));
    m = build_packet(p, sizeof(p), 0, 0, 0, 1, 0xC0FFEEu, b, n);
    run_decode("D12.ping_no_senttime", p, m);

    /* D13: queue_ack window-drop policy: seq in boundary window */
    fixture_reset(100, 1, 0);
    peer_setup(0, CONNECTED, 1);
    fx.peers[0].connectID = 3;
    fx.peers[0].channels[0].incomingReliableSequenceNumber = 0x1000 * 7;
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_PING | ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
    c.header.channelID = 0;
    c.header.reliableSequenceNumber = htons(0x1000 * 7 + 0x1000 * 7); /* wrap u16 */
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolPing));
    m = build_packet(p, sizeof(p), 0 | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME, 100, 1, 1, 3, b, n);
    run_decode("D13.ack_window_drop", p, m);

    /* D14: peerID == MAX (connect-only) with non-CONNECT cmd: framing break */
    fixture_reset(100, 1, 0);
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_PING | ENET_PROTOCOL_COMMAND_FLAG_ACKNOWLEDGE;
    c.header.channelID = 0xFF;
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolPing));
    m = build_packet(p, sizeof(p), ENET_PROTOCOL_MAXIMUM_PEER_ID | ENET_PROTOCOL_HEADER_FLAG_SENT_TIME,
                     100, 1, 1, 0, b, n);
    run_decode("D14.null_peer_nonconnect", p, m);

    /* D15: peerID out of range */
    fixture_reset(100, 0, 0);
    memset(&c, 0, sizeof(c));
    c.header.command = ENET_PROTOCOL_COMMAND_PING;
    c.header.channelID = 0xFF;
    n = put_cmd(b, 0, &c, sizeof(ENetProtocolPing));
    m = build_packet(p, sizeof(p), MAXPEERS + 1, 0, 0, 0, 0, b, n);
    run_decode("D15.peerid_out_of_range", p, m);
}

/* ------------------------------------------------------------------ */

int main(int argc, char **argv)
{
    if (argc > 1 && strcmp(argv[1], "compress") == 0) {
        unsigned char in[65536], out[65536];
        size_t inLen = unhex(argv[2], in, sizeof(in));
        size_t outLimit = (size_t)atol(argv[3]);
        ENetBuffer b;
        void *rc = enet_range_coder_create();
        size_t n;
        b.data = in; b.dataLength = inLen;
        n = enet_range_coder_compress(rc, &b, 1, inLen, out, outLimit);
        printf("RET=%zu ", n); puthex(out, n); printf("\n");
        return 0;
    }
    if (argc > 1 && strcmp(argv[1], "decompress") == 0) {
        unsigned char in[65536], out[65536];
        size_t inLen = unhex(argv[2], in, sizeof(in));
        size_t outLimit = (size_t)atol(argv[3]);
        void *rc = enet_range_coder_create();
        size_t n = enet_range_coder_decompress(rc, in, inLen, out, outLimit);
        printf("RET=%zu ", n); puthex(out, n); printf("\n");
        return 0;
    }
    if (argc > 1 && strcmp(argv[1], "crc") == 0) {
        ENetBuffer bs[16];
        static unsigned char store[16][65536];
        int i, cnt = argc - 2;
        for (i = 0; i < cnt; i++)
            bs[i].dataLength = unhex(argv[2 + i], store[i], sizeof(store[i])),
            bs[i].data = store[i];
        printf("CRC=%08x\n", enet_crc32(bs, cnt));
        return 0;
    }
    if (argc > 1 && strcmp(argv[1], "cmdsize") == 0) {
        int i;
        for (i = 0; i < 13; i++)
            printf("cmdsize[%d]=%zu\n", i, enet_protocol_command_size((enet_uint8)i));
        return 0;
    }
    if (argc > 1 && strcmp(argv[1], "structs") == 0) {
        ENetProtocol c;
        int i;
        static const int sizes[] = {0};
        (void)sizes;
        printf("sizeof.header=%zu\n", sizeof(ENetProtocolHeader));
        printf("sizeof.commandHeader=%zu\n", sizeof(ENetProtocolCommandHeader));
#define DUMP(m, sz) do { memset(&c, 0, sizeof(c)); c.m; \
    printf("wire.%s=", #m); puthex((unsigned char *)&c, (sz)); printf("\n"); } while (0)
        printf("cmdsize_raw:");
        for (i = 0; i < 13; i++) printf(" %zu", enet_protocol_command_size((enet_uint8)i));
        printf("\n");
        memset(&c, 0, sizeof(c));
        c.header.command = 1; c.header.channelID = 0x21;
        c.header.reliableSequenceNumber = htons(0x1111);
        c.acknowledge.receivedReliableSequenceNumber = htons(0x2222);
        c.acknowledge.receivedSentTime = htons(0x3333);
        printf("wire.acknowledge="); puthex((unsigned char *)&c, enet_protocol_command_size(1)); printf("\n");

        c.header.command = 2; c.header.channelID = 0x22;
        c.header.reliableSequenceNumber = 0;
        c.connect.outgoingPeerID = htons(0x0ABC);
        c.connect.incomingSessionID = 1; c.connect.outgoingSessionID = 2;
        c.connect.mtu = htonl(1400); c.connect.windowSize = htonl(65536);
        c.connect.channelCount = htonl(3); c.connect.incomingBandwidth = htonl(0x11111111);
        c.connect.outgoingBandwidth = htonl(0x22222222);
        c.connect.packetThrottleInterval = htonl(0x33333333);
        c.connect.packetThrottleAcceleration = htonl(0x44444444);
        c.connect.packetThrottleDeceleration = htonl(0x55555555);
        c.connect.connectID = htonl(0x66666666); c.connect.data = htonl(0x77777777);
        printf("wire.connect="); puthex((unsigned char *)&c, enet_protocol_command_size(2)); printf("\n");

        c.header.command = 3;
        c.verifyConnect.mtu = htons(1400); /* NOTE: verifyConnect.mtu is u32 */
        memset(&c, 0, sizeof(c));
        c.header.command = 3; c.header.channelID = 0x23;
        c.verifyConnect.outgoingPeerID = htons(0x0ABC);
        c.verifyConnect.incomingSessionID = 1; c.verifyConnect.outgoingSessionID = 2;
        c.verifyConnect.mtu = htonl(1400); c.verifyConnect.windowSize = htonl(65536);
        c.verifyConnect.channelCount = htonl(3); c.verifyConnect.incomingBandwidth = htonl(0x11111111);
        c.verifyConnect.outgoingBandwidth = htonl(0x22222222);
        c.verifyConnect.packetThrottleInterval = htonl(0x33333333);
        c.verifyConnect.packetThrottleAcceleration = htonl(0x44444444);
        c.verifyConnect.packetThrottleDeceleration = htonl(0x55555555);
        c.verifyConnect.connectID = htonl(0x66666666);
        printf("wire.verify_connect="); puthex((unsigned char *)&c, enet_protocol_command_size(3)); printf("\n");

        memset(&c, 0, sizeof(c));
        c.header.command = 4; c.header.channelID = 0x24;
        c.disconnect.data = htonl(0xDEADBEEF);
        printf("wire.disconnect="); puthex((unsigned char *)&c, enet_protocol_command_size(4)); printf("\n");

        memset(&c, 0, sizeof(c));
        c.header.command = 5; c.header.channelID = 0xFF;
        printf("wire.ping="); puthex((unsigned char *)&c, enet_protocol_command_size(5)); printf("\n");

        memset(&c, 0, sizeof(c));
        c.header.command = 6; c.header.channelID = 0;
        c.sendReliable.dataLength = htons(5);
        c.header.reliableSequenceNumber = htons(0x1234);
        printf("wire.send_reliable="); puthex((unsigned char *)&c, enet_protocol_command_size(6)); printf("\n");

        memset(&c, 0, sizeof(c));
        c.header.command = 7; c.header.channelID = 1;
        c.sendUnreliable.unreliableSequenceNumber = htons(0x0007);
        c.sendUnreliable.dataLength = htons(5);
        printf("wire.send_unreliable="); puthex((unsigned char *)&c, enet_protocol_command_size(7)); printf("\n");

        memset(&c, 0, sizeof(c));
        c.header.command = 8; c.header.channelID = 2;
        c.sendFragment.startSequenceNumber = htons(0x0003);
        c.sendFragment.dataLength = htons(0x0010);
        c.sendFragment.fragmentCount = htonl(0x11111111);
        c.sendFragment.fragmentNumber = htonl(0x22222222);
        c.sendFragment.totalLength = htonl(0x33333333);
        c.sendFragment.fragmentOffset = htonl(0x44444444);
        printf("wire.send_fragment="); puthex((unsigned char *)&c, enet_protocol_command_size(8)); printf("\n");

        memset(&c, 0, sizeof(c));
        c.header.command = 9; c.header.channelID = 3;
        c.sendUnsequenced.unsequencedGroup = htons(0x001F);
        c.sendUnsequenced.dataLength = htons(0x0008);
        printf("wire.send_unsequenced="); puthex((unsigned char *)&c, enet_protocol_command_size(9)); printf("\n");

        memset(&c, 0, sizeof(c));
        c.header.command = 10; c.header.channelID = 0xFF;
        c.bandwidthLimit.incomingBandwidth = htonl(0x000186A0);
        c.bandwidthLimit.outgoingBandwidth = htonl(0x00030D40);
        printf("wire.bandwidth_limit="); puthex((unsigned char *)&c, enet_protocol_command_size(10)); printf("\n");

        memset(&c, 0, sizeof(c));
        c.header.command = 11; c.header.channelID = 0xFF;
        c.throttleConfigure.packetThrottleInterval = htonl(1000);
        c.throttleConfigure.packetThrottleAcceleration = htonl(2);
        c.throttleConfigure.packetThrottleDeceleration = htonl(3);
        printf("wire.throttle_configure="); puthex((unsigned char *)&c, enet_protocol_command_size(11)); printf("\n");

        memset(&c, 0, sizeof(c));
        c.header.command = 12; c.header.channelID = 4;
        c.sendFragment.startSequenceNumber = htons(0x0009);
        c.sendFragment.dataLength = htons(0x0006);
        c.sendFragment.fragmentCount = htonl(2);
        c.sendFragment.fragmentNumber = htonl(1);
        c.sendFragment.totalLength = htonl(0x00000100);
        c.sendFragment.fragmentOffset = htonl(0x0000000A);
        /* stock quirk: commandSizes[12] == sizeof(ENetProtocolSendFragment) */
        printf("wire.send_unreliable_fragment=");
        puthex((unsigned char *)&c, enet_protocol_command_size(12)); printf("\n");
        return 0;
    }
    if (argc > 1 && strcmp(argv[1], "encode") == 0) {
        scenario_encode();
        return 0;
    }
    if (argc > 1 && strcmp(argv[1], "decode") == 0) {
        scenario_decode();
        return 0;
    }
    fprintf(stderr, "usage: probe compress|decompress|crc|cmdsize|structs|encode|decode ...\n");
    return 2;
}

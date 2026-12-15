/* yashuttle-bcenet oracle driver (#48 row 13, batch sw-149).
 *
 * Drives the VERBATIM stock bcenet_framer.c (oracle/stock/) through argv-
 * selected scenarios and prints a deterministic transcript that the Rust
 * golden tests reproduce byte-for-byte.
 *
 * Why a transport shim: bcenet_framer.c's only dependency is the six
 * bcenet_transport_* entry points declared in bcenet_transport.h. The stock
 * bcenet_transport.c implementation is sockets/threads/wall-clock (evidence-
 * skip verdict, see NOTES.md), so this probe provides those six functions
 * with a deterministic recorder/injector: sends print `TX ...` lines, peer
 * datagrams are pre-injected per bus. The FRAMER itself — the part under
 * golden — is stock code, compiled verbatim, unmodified.
 *
 * The stock bcenet_transport.c is compiled by build.sh as a build check but
 * NOT linked (this file supplies its entry points).
 */
#define _DEFAULT_SOURCE
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "bcenet_transport.h"
#include "bcenet_framer.h"

#define MOCK_MAX_BUS 24
/* queue_full holds 17 undrained datagrams (RECV_QUEUE_WORDS/1024 + 1). */
#define MOCK_DGRAM_CAP 32

typedef struct { uint16_t w[1024]; size_t n; } Dgram;

struct BceNetTransport {
    int gpcId;
    bool opened[MOCK_MAX_BUS + 1];
    Dgram inj[MOCK_MAX_BUS + 1][MOCK_DGRAM_CAP];
    size_t injHead[MOCK_MAX_BUS + 1];
    size_t injCount[MOCK_MAX_BUS + 1];
};

BceNetTransport *bcenet_transport_create(int gpcId) {
    BceNetTransport *t = calloc(1, sizeof *t);
    t->gpcId = (gpcId >= 0 && gpcId <= 5) ? gpcId : 1;
    return t;
}

void bcenet_transport_free(BceNetTransport *t) { free(t); }

bool bcenet_transport_open_bus(BceNetTransport *t, int busID, int gpcId) {
    (void)t; (void)busID; (void)gpcId;
    if (busID < 0 || busID > MOCK_MAX_BUS) return false;
    t->opened[busID] = true;
    return true;
}

bool bcenet_transport_send(BceNetTransport *t, int busID, int gpcId, int iua,
                           bool isShuttleBus, const uint16_t *words, size_t wordCount) {
    printf("TX bus=%d gpc=%d iua=%d shuttle=%d w=%zu", busID, gpcId, iua,
           isShuttleBus ? 1 : 0, wordCount);
    for (size_t i = 0; i < wordCount; i++) printf(" 0x%04x", words[i]);
    printf("\n");
    (void)t;
    return true;
}

void bcenet_transport_pump(BceNetTransport *t) { (void)t; }
void bcenet_transport_poll_ready(BceNetTransport *t) { (void)t; }

bool bcenet_transport_bus_ready(const BceNetTransport *t, int busID, int gpcId) {
    (void)t; (void)gpcId;
    return busID >= 0 && busID <= MOCK_MAX_BUS &&
           t->injCount[busID] > t->injHead[busID];
}

bool bcenet_transport_recv(BceNetTransport *t, int busID, int gpcId, int iua,
                           bool isShuttleBus, uint16_t *outWords,
                           size_t maxWords, size_t *outCount) {
    (void)gpcId; (void)iua; (void)isShuttleBus;
    if (busID < 0 || busID > MOCK_MAX_BUS ||
        t->injHead[busID] >= t->injCount[busID])
        return false;
    Dgram *d = &t->inj[busID][t->injHead[busID] % MOCK_DGRAM_CAP];
    t->injHead[busID]++;
    size_t n = d->n < maxWords ? d->n : maxWords;
    memcpy(outWords, d->w, n * sizeof d->w[0]);
    *outCount = n;
    return true;
}

/* ---- probe-side helpers (not stock) ---- */

static void inject(BceNetTransport *t, int bus, const uint16_t *w, size_t n) {
    size_t idx = t->injCount[bus] % MOCK_DGRAM_CAP;
    memcpy(t->inj[bus][idx].w, w, n * sizeof w[0]);
    t->inj[bus][idx].n = n;
    t->injCount[bus]++;
}

static GpcServiceOutput call(BceNetFramer *f, GpcServiceNumber n, int bus, int addr, uint32_t word) {
    GpcServiceInput in;
    GpcServiceOutput out;
    memset(&in, 0, sizeof in);
    in.busID = bus; in.address = addr; in.in.word = word;
    bcenet_framer_service(f, n, &in, &out);
    return out;
}

static void print_xmit(int bus, GpcServiceOutput o) { printf("XMIT bus=%d ok=%d\n", bus, o.out.xmit.ok); }
static void print_poll(int bus, GpcServiceOutput o) { printf("POLL bus=%d avail=%d\n", bus, o.out.poll.available); }
static void print_word(int bus, GpcServiceOutput o) {
    printf("WORD bus=%d avail=%d", bus, o.out.recv.available);
    if (o.out.recv.available) printf(" word=0x%08x", o.out.recv.word);
    printf("\n");
}
static void print_pw(BceNetFramer *f, int bus) {
    double held = 0.0;
    bool r = bcenet_framer_peer_wait(f, bus, false, &held);
    printf("PW bus=%d ret=%d\n", bus, r ? 1 : 0);
}

/* ---- scenarios ---- */

static void sc_cmd_codec(void) {
    BceNetTransport *t = bcenet_transport_create(1);
    BceNetFramer *f = bcenet_framer_create(t, 1);
    print_xmit(6, call(f, GPC_SVC_XMIT_CMD, 6, 3, 0x00123456));
    print_xmit(6, call(f, GPC_SVC_XMIT_CMD, 6, 3, 0xFFABCDEF)); /* 24-bit mask */
    print_xmit(25, call(f, GPC_SVC_XMIT_CMD, 25, 3, 0x123456)); /* out of range */
    print_poll(-1, call(f, GPC_SVC_RECV_POLL, -1, 0, 0));       /* out of range */
    bcenet_framer_free(f);
    bcenet_transport_free(t);
}

static void sc_words(void) {
    BceNetTransport *t = bcenet_transport_create(1);
    BceNetFramer *f = bcenet_framer_create(t, 1);
    /* IUA fallback: data word before any command goes out with iua 0. */
    print_xmit(6, call(f, GPC_SVC_XMIT_WORD, 6, 0, 0x00AA));
    print_xmit(6, call(f, GPC_SVC_XMIT_CMD, 6, 7, 0x00123456));
    print_xmit(6, call(f, GPC_SVC_XMIT_WORD, 6, 0, 0x00BB)); /* iua from cmd */
    print_xmit(6, call(f, GPC_SVC_XMIT_WORD, 6, 0, 0x0000));
    print_xmit(6, call(f, GPC_SVC_XMIT_WORD, 6, 0, 0xFFFF));
    bcenet_framer_free(f);
    bcenet_transport_free(t);
}

static void sc_recv_queue(void) {
    BceNetTransport *t = bcenet_transport_create(1);
    BceNetFramer *f = bcenet_framer_create(t, 1);
    const uint16_t d1[] = {0xCAFE}, d2[] = {0xBABE, 0xF00D};
    inject(t, 6, d1, 1);
    inject(t, 6, d2, 2);
    print_poll(6, call(f, GPC_SVC_RECV_POLL, 6, 0, 0));
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));
    print_poll(6, call(f, GPC_SVC_RECV_POLL, 6, 0, 0));
    bcenet_framer_free(f);
    bcenet_transport_free(t);
}

static void sc_cmd_clear(void) {
    BceNetTransport *t = bcenet_transport_create(1);
    BceNetFramer *f = bcenet_framer_create(t, 1);
    const uint16_t stale[] = {0x0007}, fresh[] = {0x0009};
    inject(t, 6, stale, 1);
    print_poll(6, call(f, GPC_SVC_RECV_POLL, 6, 0, 0));  /* drains 0x0007 */
    print_xmit(6, call(f, GPC_SVC_XMIT_CMD, 6, 4, 0x00ABCDEF)); /* clears */
    inject(t, 6, fresh, 1);
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));  /* 0x0009 only */
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));
    bcenet_framer_free(f);
    bcenet_transport_free(t);
}

static void sc_fanout(void) {
    BceNetTransport *t = bcenet_transport_create(1);
    BceNetFramer *f1 = bcenet_framer_create(t, 1);
    BceNetFramer *f2 = bcenet_framer_create(t, 2);
    print_poll(6, call(f1, GPC_SVC_RECV_POLL, 6, 0, 0));  /* marks bus used */
    print_poll(6, call(f2, GPC_SVC_RECV_POLL, 6, 0, 0));
    const uint16_t d[] = {0x1111, 0x2222};
    inject(t, 6, d, 2);
    print_word(6, call(f1, GPC_SVC_RECV_WORD, 6, 0, 0));  /* f1 drains, fans to f2 */
    print_word(6, call(f1, GPC_SVC_RECV_WORD, 6, 0, 0));
    print_word(6, call(f2, GPC_SVC_RECV_WORD, 6, 0, 0));  /* fan copies */
    print_word(6, call(f2, GPC_SVC_RECV_WORD, 6, 0, 0));
    const uint16_t stale2[] = {0x3333};
    inject(t, 6, stale2, 1);                               /* observer gets stale word */
    print_word(6, call(f1, GPC_SVC_RECV_WORD, 6, 0, 0));   /* f1 drains 0x3333, fans */
    print_xmit(6, call(f1, GPC_SVC_XMIT_CMD, 6, 2, 0x00ABCDEF)); /* clears observer */
    print_word(6, call(f2, GPC_SVC_RECV_WORD, 6, 0, 0));  /* 0x80ABCDEF cmd-sync */
    print_word(6, call(f2, GPC_SVC_RECV_WORD, 6, 0, 0));
    print_xmit(6, call(f1, GPC_SVC_XMIT_CMD, 6, 2, 0xFFABCDEF)); /* >24-bit: mask */
    print_word(6, call(f2, GPC_SVC_RECV_WORD, 6, 0, 0));  /* mark is 0x80abcdef, not 0xffabcdef */
    print_word(6, call(f1, GPC_SVC_RECV_WORD, 6, 0, 0));  /* own cmd not echoed back */
    bcenet_framer_free(f1);
    bcenet_framer_free(f2);
    bcenet_transport_free(t);
}

static void sc_clear_input(void) {
    BceNetTransport *t = bcenet_transport_create(1);
    BceNetFramer *f = bcenet_framer_create(t, 1);
    const uint16_t d1[] = {0x0001}, d2[] = {0x0002};
    inject(t, 6, d1, 1);
    inject(t, 6, d2, 1);
    print_poll(6, call(f, GPC_SVC_RECV_POLL, 6, 0, 0));
    printf("CLEAR n=%zu\n", bcenet_framer_clear_input(f));
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));
    bcenet_framer_free(f);
    bcenet_transport_free(t);
}

static void sc_peer_wait(void) {
    BceNetTransport *t = bcenet_transport_create(1);
    BceNetFramer *f = bcenet_framer_create(t, 1);
    const uint16_t probe_d[] = {0x0005}, reply[] = {0x0009};
    print_poll(6, call(f, GPC_SVC_RECV_POLL, 6, 0, 0));   /* bus used */
    print_pw(f, 6);                                        /* no command owed */
    inject(t, 6, probe_d, 1);                              /* peer live */
    print_poll(6, call(f, GPC_SVC_RECV_POLL, 6, 0, 0));
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));
    print_xmit(6, call(f, GPC_SVC_XMIT_CMD, 6, 5, 0x00001234));
    inject(t, 6, reply, 1);
    print_pw(f, 6);                                        /* word arrives */
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));
    print_pw(f, 6);                                        /* full-budget timeout */
    bcenet_framer_trust_peers_once(f);
    print_pw(f, 6);                                        /* cmd already spent */
    bcenet_framer_free(f);
    bcenet_transport_free(t);
}

/* Queue-full fan semantics: the 17th 1024-word datagram (16*1024+1024 >
 * RECV_QUEUE_WORDS) restarts the quiet observer queue but DROPS onto our
 * own (with a stderr note). Pins the quiet flag and the cap constant. */
static void sc_queue_full(void) {
    BceNetTransport *t = bcenet_transport_create(1);
    BceNetFramer *f1 = bcenet_framer_create(t, 1);
    BceNetFramer *f2 = bcenet_framer_create(t, 2);
    print_poll(6, call(f1, GPC_SVC_RECV_POLL, 6, 0, 0));  /* mark bus used */
    print_poll(6, call(f2, GPC_SVC_RECV_POLL, 6, 0, 0));
    static uint16_t big[1024];
    for (size_t i = 0; i < 1024; i++) big[i] = (uint16_t)i;
    for (int k = 0; k < 17; k++) inject(t, 6, big, 1024);
    print_poll(6, call(f1, GPC_SVC_RECV_POLL, 6, 0, 0));  /* drains 17, fans */
    size_t n1 = 0, n2 = 0;
    while (call(f1, GPC_SVC_RECV_WORD, 6, 0, 0).out.recv.available) n1++;
    while (call(f2, GPC_SVC_RECV_WORD, 6, 0, 0).out.recv.available) n2++;
    printf("F1 n=%zu\nF2 n=%zu\n", n1, n2);
    bcenet_framer_free(f1);
    bcenet_framer_free(f2);
    bcenet_transport_free(t);
}

/* peer_wait holds ONLY when a reply is owed: a live peer's unsolicited word
 * must NOT be waited for/consumed by peer_wait without an outstanding cmd. */
static void sc_pw_owes(void) {
    BceNetTransport *t = bcenet_transport_create(1);
    BceNetFramer *f = bcenet_framer_create(t, 1);
    const uint16_t probe_d[] = {0x0005}, unsolicited[] = {0x0003};
    print_poll(6, call(f, GPC_SVC_RECV_POLL, 6, 0, 0));   /* bus used */
    inject(t, 6, probe_d, 1);
    print_poll(6, call(f, GPC_SVC_RECV_POLL, 6, 0, 0));   /* peer live */
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));
    inject(t, 6, unsolicited, 1);                         /* no cmd owed */
    print_pw(f, 6);                                       /* stock: false */
    print_word(6, call(f, GPC_SVC_RECV_WORD, 6, 0, 0));   /* word still queued */
    bcenet_framer_free(f);
    bcenet_transport_free(t);
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe <scenario>\n"); return 2; }
    const char *s = argv[1];
    if (!strcmp(s, "cmd_codec"))   sc_cmd_codec();
    else if (!strcmp(s, "words"))  sc_words();
    else if (!strcmp(s, "recv_queue")) sc_recv_queue();
    else if (!strcmp(s, "cmd_clear"))  sc_cmd_clear();
    else if (!strcmp(s, "fanout")) sc_fanout();
    else if (!strcmp(s, "clear_input")) sc_clear_input();
    else if (!strcmp(s, "peer_wait"))   sc_peer_wait();
    else if (!strcmp(s, "queue_full"))  sc_queue_full();
    else if (!strcmp(s, "pw_owes"))     sc_pw_owes();
    else { fprintf(stderr, "unknown scenario %s\n", s); return 2; }
    return 0;
}

/* probe.c — scripted oracle driver for the yaGPC2 I/O-model REPORT tier
 * (RAGC #48 row 13, batch sw-150 follow-up): iccmodel's stderr
 * instrumentation and deumodel's dump knobs.  argv[1] selects a
 * scenario:
 *
 *   icc1 icc2 icc3 icc4 deu1 deu2
 *
 * Everything observable in this tier is on STDERR (reports, previews,
 * trace lines), so the goldens are the stderr transcripts; stdout is
 * discarded.  Host-volatile fields (monotonic t=, hostGMT=, wall=) are
 * masked in post-processing on both sides.  Every model time is scripted
 * through iccmodel_note_shared_us, so everything else is byte-exact.
 * Each scenario runs in a fresh process: the models are file statics. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "iccmodel.h"
#include "deumodel.h"
#include "busword.h"

/* ------------------------------------------------------------------ icc */

static IccModel *M;

static void svc_icc(int gpc, GpcServiceNumber s, int bus, uint32_t w,
                    GpcServiceOutput *o) {
    GpcServiceInput in;
    memset(&in, 0, sizeof in);
    memset(o, 0, sizeof *o);
    in.busID = bus;
    in.in.word = w;
    iccmodel_service(M, gpc, s, &in, o);
}
static void note(int gpc, double t) { iccmodel_note_shared_us(M, gpc, t); }

/* poll/word pair until empty, like a BCE emptying the wire */
static int drain_icc(int gpc, int bus) {
    GpcServiceOutput o;
    int n = 0;
    for (;;) {
        svc_icc(gpc, GPC_SVC_RECV_POLL, bus, 0, &o);
        if (!o.out.poll.available) break;
        svc_icc(gpc, GPC_SVC_RECV_WORD, bus, 0, &o);
        n++;
    }
    return n;
}

/* one full transfer: command (&0x1ff = data words - 1) + its data words */
static void xfer_icc(int bus, int from, uint32_t cmd) {
    GpcServiceOutput o;
    unsigned len = (cmd & 0x1ffu) + 1u;
    svc_icc(from, GPC_SVC_XMIT_CMD, bus, cmd, &o);
    for (unsigned i = 1; i <= len; i++)
        svc_icc(from, GPC_SVC_XMIT_WORD, bus, 0x1000u + i, &o);
}

/* A full SSIP buffer: 124 data words, message length at position 8 and
 * the message at 74..123, exactly as TFICC's TICCVBLG/TICCBUFF layout. */
static void ssip_icc(int bus, int from, uint16_t msgLen, const uint16_t *msg,
                     unsigned nmsg) {
    GpcServiceOutput o;
    svc_icc(from, GPC_SVC_XMIT_CMD, bus, 0x28007Bu, &o); /* &0x1ff = 123 */
    for (unsigned i = 1; i <= 124; i++) {
        uint32_t w = 0;
        if (i == 8) w = msgLen;
        else if (i >= 74 && i < 74 + nmsg) w = msg[i - 74];
        svc_icc(from, GPC_SVC_XMIT_WORD, bus, w, &o);
    }
}

static void scen_icc1(void) {
    setenv("YAGPC_ICCTRACE", "1", 1);
    setenv("YAGPC_ICCTRACE_MAX", "5", 1);   /* trace cap */
    setenv("YAGPC_ICCSEQ", "1", 1);
    setenv("YAGPC_ICCLAG", "1", 1);
    setenv("YAGPC_ICCORDER", "1", 1);
    setenv("YAGPC_ICC_EXPIRE_US", "100000", 1);
    M = iccmodel_create();
    GpcServiceOutput o;

    /* presence; readers come up with a shared clock at 0 (GPC5 keeps
     * none, for the want-of-a-clock counter) */
    svc_icc(2, GPC_SVC_RECV_POLL, 1, 0, &o);
    svc_icc(3, GPC_SVC_RECV_POLL, 1, 0, &o);
    svc_icc(4, GPC_SVC_RECV_POLL, 4, 0, &o);
    note(1, 0.0); note(2, 0.0); note(3, 0.0); note(4, 0.0);

    /* P2: every histogram bucket, read by GPC4 on its own bus 4.  Lags
     * sit ON the bucket edges so the >= boundary is load-bearing. */
    double lags[] = { 0, 1000, 50000, 100000, 150000, 200000, 1000000, 2000000 };
    for (int i = 0; i < 8; i++) {
        double s = 1e6 * (i + 1);
        note(1, s);
        svc_icc(1, GPC_SVC_XMIT_CMD, 4, 0x280001u, &o);
        svc_icc(1, GPC_SVC_XMIT_WORD, 4, 0xA0u + i, &o);
        svc_icc(1, GPC_SVC_XMIT_WORD, 4, 0xB0u + i, &o);
        note(4, s + lags[i]);
        drain_icc(4, 4);
    }
    note(1, 9e6);   /* stale-at-command: an unread word standing on the
                     * wire when the next command goes out -- twice, so
                     * the word sum differs from any single count */
    svc_icc(1, GPC_SVC_XMIT_CMD, 4, 0x280001u, &o);
    note(1, 9.1e6);
    svc_icc(1, GPC_SVC_XMIT_CMD, 4, 0x280001u, &o);
    svc_icc(1, GPC_SVC_XMIT_WORD, 4, 0xC3u, &o);
    note(1, 9.3e6);
    svc_icc(1, GPC_SVC_XMIT_CMD, 4, 0x280001u, &o);
    note(4, 9.4e6);
    drain_icc(4, 4);   /* all three transfers are stale by now: expired */

    /* P3a: words queued before the sender had a shared clock (GPC5),
     * and the expiry stopping at such a head */
    svc_icc(5, GPC_SVC_RECV_POLL, 1, 0, &o);          /* GPC5 present, no clock */
    note(2, 150000.0);
    svc_icc(5, GPC_SVC_XMIT_CMD, 1, 0x280002u, &o);   /* unstamped x3 */
    svc_icc(5, GPC_SVC_XMIT_WORD, 1, 0x11u, &o);
    svc_icc(5, GPC_SVC_XMIT_WORD, 1, 0x22u, &o);
    drain_icc(2, 1);

    /* P3b: an expired word in the middle of a transfer -> skipped
     * position */
    note(3, 50000.0);
    svc_icc(3, GPC_SVC_XMIT_CMD, 1, 0x280002u, &o);
    svc_icc(3, GPC_SVC_XMIT_WORD, 1, 0x31u, &o);
    svc_icc(3, GPC_SVC_XMIT_WORD, 1, 0x32u, &o);
    svc_icc(2, GPC_SVC_RECV_POLL, 1, 0, &o);
    svc_icc(2, GPC_SVC_RECV_WORD, 1, 0, &o);
    svc_icc(2, GPC_SVC_RECV_WORD, 1, 0, &o);          /* cmd + 2 first words */
    note(3, 210000.0);
    svc_icc(3, GPC_SVC_XMIT_WORD, 1, 0x33u, &o);      /* stamps 210000 too */
    note(3, 50000.0);
    svc_icc(3, GPC_SVC_XMIT_WORD, 1, 0x34u, &o);
    note(3, 210000.0);
    svc_icc(3, GPC_SVC_XMIT_WORD, 1, 0x35u, &o);
    note(2, 210000.0);
    drain_icc(2, 1);                                   /* 0x34 expires first */

    /* P3c: move to a new transfer before finishing the last -- the
     * reader's last word was mid-transfer B, the next word it can take
     * is position 1 of transfer D (D's command word expired first). */
    note(3, 400000.0);
    svc_icc(3, GPC_SVC_XMIT_CMD, 1, 0x280002u, &o);
    svc_icc(3, GPC_SVC_XMIT_WORD, 1, 0x41u, &o);
    note(2, 400000.0);
    svc_icc(2, GPC_SVC_RECV_POLL, 1, 0, &o);
    svc_icc(2, GPC_SVC_RECV_WORD, 1, 0, &o);
    svc_icc(2, GPC_SVC_RECV_WORD, 1, 0, &o);          /* B cmd + B word 1 */
    svc_icc(3, GPC_SVC_XMIT_CMD, 1, 0x280001u, &o);   /* D cmd @400000 */
    note(3, 530000.0);
    svc_icc(3, GPC_SVC_XMIT_WORD, 1, 0x51u, &o);
    svc_icc(3, GPC_SVC_XMIT_WORD, 1, 0x52u, &o);
    note(2, 530000.0);
    drain_icc(2, 1);       /* D cmd expired -> D word 1 read "too early" */

    /* then read the LATER command on bus 1 before the EARLIER one on
     * bus 2 -> inverted by time order */
    note(3, 450000.0);
    svc_icc(3, GPC_SVC_XMIT_CMD, 2, 0x280001u, &o);   /* bus 2, sent EARLIER */
    svc_icc(3, GPC_SVC_XMIT_WORD, 2, 0x61u, &o);
    svc_icc(3, GPC_SVC_XMIT_WORD, 2, 0x62u, &o);
    note(2, 530000.0);
    drain_icc(2, 2);

    /* P4: bus 5 with one read transfer, then the queue overflowing */
    note(1, 390000.0);
    svc_icc(1, GPC_SVC_XMIT_CMD, 5, 0x280001u, &o);
    svc_icc(1, GPC_SVC_XMIT_WORD, 5, 0x71u, &o);
    svc_icc(1, GPC_SVC_XMIT_WORD, 5, 0x72u, &o);
    note(3, 395000.0);
    drain_icc(3, 5);
    note(1, 400000.0);
    svc_icc(1, GPC_SVC_XMIT_CMD, 5, 0x28007Bu, &o);   /* 2047 words @400000 */
    for (int i = 1; i <= 2046; i++)
        svc_icc(1, GPC_SVC_XMIT_WORD, 5, (uint32_t)i, &o);
    note(1, 410000.0);
    svc_icc(1, GPC_SVC_XMIT_WORD, 5, 0xF001u, &o);    /* 3 drops @410000 */
    svc_icc(1, GPC_SVC_XMIT_WORD, 5, 0xF002u, &o);
    svc_icc(1, GPC_SVC_XMIT_WORD, 5, 0xF003u, &o);
    note(3, 420000.0);
    svc_icc(3, GPC_SVC_RECV_POLL, 5, 0, &o);          /* expiry runs, head ages */

    /* P4c: a reader that never gets a clock */
    svc_icc(5, GPC_SVC_RECV_POLL, 3, 0, &o);
    note(1, 500000.0);
    svc_icc(1, GPC_SVC_XMIT_CMD, 3, 0x280001u, &o);
    svc_icc(1, GPC_SVC_XMIT_WORD, 3, 0x81u, &o);
    svc_icc(1, GPC_SVC_XMIT_WORD, 3, 0x82u, &o);
    drain_icc(5, 3);                                   /* clockless -> always due */

    iccmodel_report(M);
    fprintf(stderr, "cleared %d\n", iccmodel_clear_input(M, 2));
    iccmodel_report(M);
    iccmodel_free(M);
}

static void scen_icc2(void) {
    setenv("YAGPC_ICCMSG", "4142,ffff", 1);   /* wanted-header mode */
    setenv("YAGPC_ICC_EXPIRE_US", "0", 1);
    M = iccmodel_create();
    GpcServiceOutput o;
    note(1, 1000.0); note(2, 1000.0);
    svc_icc(2, GPC_SVC_RECV_POLL, 1, 0, &o);

    uint16_t msg[6] = { 0x4142, 0x0001, 0x0002, 0x0003, 0x0004, 0x0005 };
    ssip_icc(1, 1, 6, msg, 6);                        /* wanted -> shown */
    drain_icc(2, 1);                                   /* read in full */
    ssip_icc(1, 1, 6, msg, 6);                         /* wanted again */
    drain_icc(2, 1);
    uint16_t msg2[6] = { 0x2222, 1, 2, 3, 4, 5 };
    ssip_icc(1, 1, 6, msg2, 6);                        /* not wanted -> silent */
    drain_icc(2, 1);
    uint16_t msg3[1] = { 0xFFFF };                     /* the second header */
    ssip_icc(1, 1, 1, msg3, 1);
    drain_icc(2, 1);
    uint16_t msgl[50];                                 /* over-long message:
                                                        * the 50-word print
                                                        * clamp is load-bearing */
    for (int i = 0; i < 50; i++) msgl[i] = (uint16_t)(0x100 + i);
    msgl[0] = 0x4142;
    ssip_icc(1, 1, 60, msgl, 50);
    drain_icc(2, 1);
    iccmodel_report(M);
    fprintf(stderr, "cleared %d\n", iccmodel_clear_input(M, 2));
    iccmodel_free(M);
}

static void scen_icc3(void) {
    setenv("YAGPC_ICCMSG", "", 1);            /* change-reporting mode */
    M = iccmodel_create();
    GpcServiceOutput o;
    note(1, 1000.0); note(2, 1000.0);
    svc_icc(2, GPC_SVC_RECV_POLL, 1, 0, &o);

    uint16_t a[4] = { 0x1111, 2, 3, 4 };
    ssip_icc(1, 1, 4, a, 4);                           /* new -> shown */
    ssip_icc(1, 1, 4, a, 4);                           /* unchanged -> silent */
    uint16_t b[4] = { 0x9999, 2, 3, 4 };
    ssip_icc(1, 1, 4, b, 4);                           /* changed -> shown */
    uint16_t c[5] = { 0x9999, 2, 3, 4, 5 };
    ssip_icc(1, 1, 5, c, 5);                           /* longer -> shown */
    uint16_t z[1] = { 0x9999 };
    ssip_icc(1, 1, 0, z, 1);                           /* empty -> silent */
    ssip_icc(1, 1, 0, z, 1);                           /* still empty -> silent */
    iccmodel_report(M);
    iccmodel_free(M);
}

static void scen_icc4(void) {
    setenv("YAGPC_ICC_TIMEGATE", "0", 1);    /* pre-#260: deliver anyway */
    setenv("YAGPC_ICCLAG", "1", 1);
    M = iccmodel_create();
    GpcServiceOutput o;
    svc_icc(2, GPC_SVC_RECV_POLL, 1, 0, &o);
    note(1, 300000.0);
    svc_icc(1, GPC_SVC_XMIT_CMD, 1, 0x280001u, &o);
    svc_icc(1, GPC_SVC_XMIT_WORD, 1, 0x91u, &o);
    svc_icc(1, GPC_SVC_XMIT_WORD, 1, 0x92u, &o);
    note(2, 100000.0);
    drain_icc(2, 1);                                   /* read BEFORE sent */
    iccmodel_report(M);
    iccmodel_free(M);
}

/* ------------------------------------------------------------------ deu */

static uint64_t fnv1a64(const char *path) {
    FILE *f = fopen(path, "rb");
    uint64_t h = 1469598103934665603ULL;
    long size = 0;
    if (!f) { fprintf(stderr, "dump missing %s\n", path); return 0; }
    unsigned char buf[8192];
    size_t n;
    while ((n = fread(buf, 1, sizeof buf, f)) > 0) {
        size += (long)n;
        for (size_t i = 0; i < n; i++) { h ^= buf[i]; h *= 1099511628211ULL; }
    }
    fclose(f);
    fprintf(stderr, "dump %s size=%ld fnv=%016llx\n",
            strrchr(path, '/') ? strrchr(path, '/') + 1 : path,
            size, (unsigned long long)h);
    return h;
}

static DeuModel *DEU_G;
static void dsvc(DeuModel *d, int gpc, GpcServiceNumber s, uint32_t w,
                 GpcServiceOutput *o) {
    GpcServiceInput in;
    memset(&in, 0, sizeof in);
    memset(o, 0, sizeof *o);
    in.busID = 6;
    in.in.word = w;
    deumodel_service_as(d, gpc, s, &in, o);
}
static GpcServiceOutput DO;   /* one shared scratch output */
static long DCMD;             /* commands this scenario has sent */

static void dcmd(uint32_t func, uint32_t count) {
    dsvc(DEU_G, 0, GPC_SVC_XMIT_CMD, (10u << 19) | (func << 9) | count, &DO);
    DCMD++;
}
static void dword(uint32_t w) { dsvc(DEU_G, 0, GPC_SVC_XMIT_WORD, w, &DO); }
static void ddrain(int gpc) {
    for (;;) {
        dsvc(DEU_G, gpc, GPC_SVC_RECV_POLL, 0, &DO);
        if (!DO.out.poll.available) break;
        dsvc(DEU_G, gpc, GPC_SVC_RECV_WORD, 0, &DO);
    }
}

static void ibm48(double v, uint16_t w[3]) {
    int sign = v < 0;
    if (sign) v = -v;
    int ex = 0;
    while (v >= 1.0) { v /= 16.0; ex++; }
    uint64_t frac = (uint64_t)(v * 1099511627776.0 + 0.5);
    w[0] = (uint16_t)((sign ? 0x8000u : 0u) | (unsigned)((64 + ex) << 8) |
                      ((frac >> 32) & 0xffu));
    w[1] = (uint16_t)(frac >> 16);
    w[2] = (uint16_t)frac;
}

static void scen_deu1(void) {
    setenv("YAGPC_DEUMF", "2", 1);            /* SM */
    setenv("YAGPC_DEUTRACE", "1", 1);
    setenv("YAGPC_TIMEFILL", "1", 1);
    setenv("YAGPC_DEUIMAGE", "1", 1);
    const char *tmp = getenv("PROBE_TMP");
    if (tmp == NULL) tmp = ".";
    char pfx[512];
    snprintf(pfx, sizeof pfx, "%s/deuimg", tmp);
    setenv("YAGPC_DEUDUMP", pfx, 1);
    setenv("YAGPC_DEUKEYS", "ITEM,BOGUS,EXEC", 1);
    setenv("YAGPC_DEUKEYS_AFTER", "1", 1);

    DEU_G = deumodel_create(6);

    dcmd(0x010, 0); ddrain(0);                /* poll 1: keys delivered */
    dcmd(0x38c, 3); dword(5); dword(0x100); dword(0x200);   /* unheadered */
    dcmd(0x38c, 5); dword(3); dword(0x100); dword(0xc9fb); dword(0xc6c6);
    dword(0x1234);                            /* load started */
    dcmd(0x010, 0); ddrain(0);                /* header-only poll mid-IPL */

    for (int k = 0; k < 24; k++) {            /* the timefill thinning */
        uint16_t m[3], e[3];
        ibm48(100.0 + 0.5 * k, m);
        ibm48(100.25 + 0.5 * k, e);
        dcmd(0x380, 7);
        for (int i = 0; i < 3; i++) dword(m[i]);
        for (int i = 0; i < 3; i++) dword(e[i]);
        dword(0x1234u + k);
    }
    dcmd(0x380, 5); dword(1); dword(2); dword(3); dword(4); dword(5); /* too short */

    dcmd(0x394, 4); dword(2); dword(0x200); dword(0xD3C3); dword(0xC9FB);

    uint16_t pl[252];
    pl[0] = 250; pl[1] = 0x1c;
    for (int i = 0; i < 250; i++) pl[2 + i] = 0xc9fb;
    pl[2 + 1]  = 0x0042;      /* DEU_ID_ADDR -> "as unit 66" */
    pl[2 + 5]  = 0xc6c6;      /* survives in the final image: the second
                               * fill pattern in the statistics */
    pl[2 + 10] = 0x0000;
    pl[2 + 11] = 0x0001;      /* geometry: prints as blanks */
    pl[2 + 12] = 0xC1C2;      /* "AB" */
    pl[2 + 13] = 0xC3C4;      /* "CD" */
    pl[2 + 14] = 0xC082;      /* low codes -> ][ */
    pl[2 + 15] = 0x0000;
    pl[2 + 20] = 0x0000;
    pl[2 + 21] = 0x4001;      /* not text at all */
    pl[2 + 22] = 0xC001;      /* g1=low[1] -> ']' */
    pl[2 + 23] = 0x0000;
    pl[2 + 24] = 0x3FFF;      /* two glyphs from the low table */
    pl[2 + 25] = 0x0000;
    dcmd(0x3a0, 252);
    for (int i = 0; i < 252; i++) dword(pl[i]);   /* load complete as unit 66 */

    dcmd(0x040, 0); ddrain(0);                /* BITE */
    dcmd(0x398, 100);                         /* MEDS TRANSFER */
    for (int i = 0; i < 100; i++) dword((uint32_t)(0xE000 + i));
    dcmd(0x123, 0);                           /* unknown function */
    dcmd(0x080, 0);                           /* RESET SPL */

    dcmd(0x38c, 6); dword(4); dword(0x300); dword(1);   /* abandoned x3 */
    dcmd(0x124, 0);

    /* listening computers: GPC1 commands a BITE, GPC2 hears echo+reply */
    dsvc(DEU_G, 1, GPC_SVC_XMIT_CMD, (10u << 19) | (0x040u << 9), &DO); DCMD++;
    dsvc(DEU_G, 2, GPC_SVC_RECV_POLL, 0, &DO);
    for (int i = 0; i < 8; i++)
        dsvc(DEU_G, 2, GPC_SVC_RECV_WORD, 0, &DO);

    while (DCMD < 199) { dcmd(0x1ff, 0); }    /* the 200-command report fires here */
    dcmd(0x1ff, 0); dcmd(0x1ff, 0);
    deumodel_report(DEU_G);                   /* explicit end-of-run report */
    char path[600];
    snprintf(path, sizeof path, "%s-bus6.bin", pfx);
    fnv1a64(path);
    deumodel_free(DEU_G);
}

static void scen_deu2(void) {
    setenv("YAGPC_DEUPRELOADED", "1", 1);
    setenv("YAGPC_DEU_EXTRA_PRELOADED", "1", 1);
    DEU_G = deumodel_create(6);
    deumodel_report(DEU_G);
    DeuModel *d7 = deumodel_create(7);
    deumodel_report(d7);
    dcmd(0x010, 0); ddrain(0);                /* preloaded: full reply at once */
    deumodel_report(d7);
    deumodel_free(d7);
    deumodel_free(DEU_G);
}

int main(int argc, char **argv) {
    const char *s = argc > 1 ? argv[1] : "";
    if (!strcmp(s, "icc1")) scen_icc1();
    else if (!strcmp(s, "icc2")) scen_icc2();
    else if (!strcmp(s, "icc3")) scen_icc3();
    else if (!strcmp(s, "icc4")) scen_icc4();
    else if (!strcmp(s, "deu1")) scen_deu1();
    else if (!strcmp(s, "deu2")) scen_deu2();
    else { fprintf(stderr, "unknown scenario '%s'\n", s); return 2; }
    return 0;
}

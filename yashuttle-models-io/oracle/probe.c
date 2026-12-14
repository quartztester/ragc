/* probe.c — scripted oracle driver for the yaGPC2 I/O-model tier
 * (RAGC #48 row 13, batch sw-150): eiumodel, deumodel, iccmodel,
 * lpsmodel, mecmodel, valvemodel.  argv[1] selects a scenario:
 *
 *   eiu mec icc iccdump deu deukeys valve lps
 *
 * Every double is printed as its raw IEEE-754 bits in 16 hex digits, so
 * the goldens are byte-exact regardless of printf float formatting; the
 * Rust port prints the same words from to_bits().  Words print %04x /
 * %08x.  The Rust co_run test replays the identical script and compares
 * bytes.  Scenarios are seeded fresh per process: the models are file
 * statics, so each run of the probe is one golden. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "eiumodel.h"
#include "mecmodel.h"
#include "iccmodel.h"
#include "lpsmodel.h"
#include "valvemodel.h"
#include "deumodel.h"
#include "busword.h"

static void pd(const char *tag, double d) {
    uint64_t b;
    memcpy(&b, &d, 8);
    printf("%s %016llx\n", tag, (unsigned long long)b);
}
static void pw(const char *tag, const uint16_t *w, int n) {
    printf("%s", tag);
    for (int i = 0; i < n; i++) printf(" %04x", w[i]);
    printf("\n");
}
static void pnz(const char *tag, const uint16_t *w, int nw) {
    /* nonzero words only: tag idx=word,... */
    printf("%s", tag);
    for (int i = 0; i < nw; i++) if (w[i]) printf(" %d=%04x", i, w[i]);
    printf("\n");
}
static void pi(const char *tag, long v) { printf("%s %ld\n", tag, v); }

/* ------------------------------------------------------------------ eiu */

static const unsigned EIU_IUA[4] = { 0, 17, 23, 24 };
static uint32_t eiu_cmd_word(int e) { return ((uint32_t)EIU_IUA[e] << 19) | 0x4C001u; }
static uint32_t eiu_rdw_word(int e) { return ((uint32_t)EIU_IUA[e] << 19) | 0x04005u; }
static uint32_t eiu_mfw_word(int e) { return ((uint32_t)EIU_IUA[e] << 19) | 0x0401Fu; }

static void eiu_cmd(int e, uint16_t c, double t) {
    uint16_t w[2] = { c, 0 };
    eiu_command(13 + e, eiu_cmd_word(e), w, 2, t);
    uint16_t z[2] = { 0, 0 };            /* the word cleared, as PASS does */
    eiu_command(13 + e, eiu_cmd_word(e), z, 2, t);
}
static void eiu_status(const char *tag, int bus, int e, double t) {
    uint16_t out[6];
    eiu_reply(bus, eiu_rdw_word(e), 6, out, t);
    pw(tag, out, 6);
    pd("pc", eiu_pc_percent(e, t));
}

static void scen_eiu(void) {
    setenv("YAGPC_SSME_FAIL", "2@10", 1);
    setenv("YAGPC_SSME_K104", "104", 1);

    /* addressing / word counts */
    pi("eng_b14_iua17", eiu_engine(14, eiu_rdw_word(1)));
    pi("eng_b17_iua23", eiu_engine(17, eiu_mfw_word(2)));
    pi("eng_b13_iua17", eiu_engine(13, eiu_rdw_word(1)));
    pi("eng_b18_iua17", eiu_engine(18, eiu_rdw_word(1)));
    pi("eng_b14_iua18", eiu_engine(14, ((18u << 19) | 0x04005u)));
    pi("rw_hfe_b14", eiu_read_words(14, eiu_rdw_word(1), 0));
    pi("rw_hfe_b15", eiu_read_words(15, eiu_rdw_word(1), 0));
    pi("rw_hfe_b17", eiu_read_words(17, eiu_rdw_word(1), 0));
    pi("rw_mfe_b14", eiu_read_words(14, eiu_mfw_word(1), 0));
    pi("rw_mfe_b17", eiu_read_words(17, eiu_mfw_word(1), 0));
    pi("rw_hfe_armed2", eiu_read_words(14, eiu_rdw_word(1), 2));
    pi("is_cmd", eiu_is_command(eiu_cmd_word(1)) ? 1 : 0);
    pi("is_rd", eiu_is_command(eiu_rdw_word(1)) ? 1 : 0);

    /* the launch sequence (test_eiumodel.c): engines 3, 2, 1, 120 ms apart */
    double tStart[4] = { 0, 0.24, 0.12, 0.0 };
    for (int e = 3; e >= 1; e--) {
        eiu_cmd(e, 0x8F00, tStart[e]);
        eiu_cmd(e, 0x8100, tStart[e]);
    }
    /* the status lag: a read at the command time shows nothing, +20 ms the
     * accepted status, and a re-read shows none again (one frame only) */
    eiu_status("r_start0", 14, 1, 0.0);
    eiu_status("r_start_p20", 14, 1, 0.020);
    eiu_status("r_start_p40", 14, 1, 0.040);
    /* the exact lag boundary: engine 3 started at t=0, and a read at
     * t=0.020 s — lag exactly — is where the owed status is consumed.
     * Bus 17 (secondary path) so engine 1's path-0 reads are untouched */
    eiu_status("lagEdge3", 17, 3, 0.020);

    /* start ramp and mainstage: sample every engine every 0.25 s */
    for (int i = 0; i <= 17; i++) {
        double t = 0.25 * i;
        for (int e = 1; e <= 3; e++) {
            char tag[16];
            snprintf(tag, sizeof tag, "s%d", e);
            eiu_status(tag, 13 + e, e, t);
        }
    }
    double tIgn = 6.6;                              /* first start + 6.6 s */

    /* YAGPC_SSME_FAIL=2@10: ME2 shuts itself down 10 s after SRB ignition */
    double t = tIgn + 9.9;
    for (int e = 1; e <= 3; e++) {
        char tag[16];
        snprintf(tag, sizeof tag, "pre%d", e);
        eiu_status(tag, 13 + e, e, t);
    }
    double pcBefore = eiu_pc_percent(2, t);
    pd("pcBefore", pcBefore);
    t = tIgn + 10.04;
    eiu_status("fail0", 15, 2, t);
    for (int i = 1; i <= 3; i++) {
        char tag[16];
        snprintf(tag, sizeof tag, "fail%d", i);
        eiu_status(tag, 15, 2, t + 0.04 * i);
    }
    pd("pc_fail_1s", eiu_pc_percent(2, tIgn + 11.0));
    eiu_status("fail_post", 15, 2, tIgn + 12.6);
    eiu_status("other_post", 14, 1, tIgn + 12.6);

    /* throttle commands: 104 -> YAGPC_SSME_K104=104, 72, and 60 -> clamp 67 */
    eiu_cmd(1, (uint16_t)((104 + 6) << 8), tIgn + 13.0);
    pd("pc104", eiu_pc_percent(1, tIgn + 18.0));
    eiu_cmd(3, (uint16_t)((72 + 6) << 8), tIgn + 13.0);
    pd("pc72", eiu_pc_percent(3, tIgn + 18.0));
    eiu_cmd(3, (uint16_t)((60 + 6) << 8), tIgn + 18.5);
    pd("pc60clamped", eiu_pc_percent(3, tIgn + 30.0));
    /* K60 (0x4200) is OUTSIDE the throttle field 0x4700..0x7300, so the
     * line above is a rejection and its target is unchanged; K65 IS in
     * the field and clamps up to the 67% minimum power level */
    eiu_cmd(3, (uint16_t)((65 + 6) << 8), tIgn + 30.1);
    pd("pc65clamp67", eiu_pc_percent(3, tIgn + 35.0));

    /* shutdown without enable: not allowed now (status 10) */
    eiu_status("noShutPre", 14, 1, tIgn + 20.0);
    eiu_cmd(1, 0x9C00, tIgn + 20.0);
    eiu_status("noShut", 14, 1, tIgn + 20.05);
    /* with enable: accepted; phases 5 -> 6 and the post modes */
    eiu_cmd(1, 0x8A00, tIgn + 20.1);
    eiu_cmd(1, 0x9C00, tIgn + 20.1);
    eiu_status("shut1", 14, 1, tIgn + 20.2);
    eiu_status("shut2", 14, 1, tIgn + 20.6);
    eiu_status("shut3", 14, 1, tIgn + 21.5);
    /* LO2 dump only in post-shutdown; terminate sets mode 7 */
    eiu_cmd(1, 0x9100, tIgn + 21.6);
    eiu_status("dumpOk", 14, 1, tIgn + 21.65);
    eiu_cmd(1, 0x9000, tIgn + 21.7);
    eiu_status("term", 14, 1, tIgn + 21.75);
    /* an unknown command code: not allowed */
    eiu_cmd(1, 0x7F00, tIgn + 21.8);
    eiu_status("unknown", 14, 1, tIgn + 21.85);
    /* limit enable/inhibit show on the status word bit 0x0100 */
    eiu_cmd(2, 0x8900, tIgn + 22.0);
    eiu_status("limitOn", 15, 2, tIgn + 22.05);
    eiu_cmd(2, 0x8800, tIgn + 22.1);
    eiu_status("limitOff", 15, 2, tIgn + 22.15);
    /* a secondary-path read carries the same status word on bus 17 */
    eiu_status("secPath", 17, 1, tIgn + 22.2);
    /* a re-sent identical command is not new: no status owed */
    eiu_cmd(2, 0x8800, tIgn + 22.3);
    eiu_status("dupCmd", 15, 2, tIgn + 22.35);

    /* save/load: 3x16 doubles, rebased by tCap */
    double b[48];
    int n = eiu_save(b, 48);
    pi("saveN", n);
    for (int i = 0; i < 48; i++) { char tag[16]; snprintf(tag, sizeof tag, "sv%d", i); pd(tag, b[i]); }
    eiu_load(b, 47, tIgn);                    /* wrong size: ignored */
    eiu_load(b, 48, tIgn);                    /* rebased to t - tIgn */
    for (int i = 0; i < 48; i++) { char tag[16]; snprintf(tag, sizeof tag, "ld%d", i); pd(tag, b[i]); }
    /* the rebased state keeps running from relative time */
    eiu_status("rebase", 15, 2, 0.04);
}

/* ------------------------------------------------------------------ mec */

static uint32_t mec_cword(unsigned iua) { return ((uint32_t)iua << 19) | 0x60003u; }
static uint32_t mec_nword(unsigned iua) { return ((uint32_t)iua << 19) | 0x22C00u; }
static void mec_crit(int iua, uint16_t a, uint16_t b, uint16_t c, uint16_t d, double t) {
    uint16_t w[4] = { a, b, c, d };
    mec_command(iua == 18 ? 14 : 15, mec_cword((unsigned)iua), w, 4, t);
}
static void mec_ncset(int iua, uint16_t v, double t) {
    uint16_t w[1] = { v };
    mec_command(iua == 18 ? 14 : 15, mec_nword((unsigned)iua), w, 1, t);
}
static void mec_state(const char *tag) {
    printf("%s", tag);
    for (int e = 0; e < MEC_NEVENTS; e++)
        printf(" %d/%d", mec_armed((enum MecEvent)e) ? 1 : 0,
               mec_fired_at((enum MecEvent)e) >= 0.0 ? 1 : 0);
    printf("\n");
    for (int e = 0; e < MEC_NEVENTS; e++) { char t2[24]; snprintf(t2, sizeof t2, "fired%d", e); pd(t2, mec_fired_at((enum MecEvent)e)); }
}

static void scen_mec(void) {
    pi("owns_b14_iua18", mec_owns(14, mec_cword(18)) ? 1 : 0);
    pi("owns_b14_iua20", mec_owns(14, mec_cword(20)) ? 1 : 0);
    pi("owns_b13_iua18", mec_owns(13, mec_cword(18)) ? 1 : 0);
    pi("owns_b14_iua17", mec_owns(14, mec_cword(17)) ? 1 : 0);
    pi("words_crit", mec_words(mec_cword(18)));
    pi("words_ncset", mec_words(mec_nword(18)));
    pi("words_rst", mec_words(((18u << 19) | 0x21C00u)));
    pi("words_mrst", mec_words(((18u << 19) | 0x2C000u)));

    mec_state("init");
    /* arm SRM ignition on MEC1 */
    mec_crit(18, 0x3EAC, 0, 0, 0, 1.0);
    mec_state("armed_srm");
    /* N/C set bits, then the fire words: SRM fires (arm still in slot 3) */
    mec_ncset(18, 0x1000, 6.6);
    mec_crit(18, 0x3E6A, 0x3E42, 0x3EAC, 0, 6.6);
    mec_state("fired_srm");
    /* ET SEPARATION fires WITHOUT ARM: its fire pair + N/C bit 0x0001,
     * arm word 0xE117 never present */
    mec_ncset(18, 0x1001, 10.0);
    mec_crit(18, 0xE168, 0xE199, 0, 0, 10.0);
    mec_state("fired_etsep_noarm");
    /* arm the ET umbilical, then a master reset clears the arms only */
    mec_crit(18, 0xC121, 0, 0, 0, 11.0);
    mec_state("armed_etumb");
    {
        uint32_t mrst = (18u << 19) | 0x2C000u;
        mec_note_command(14, mrst, 11.5);
    }
    mec_state("after_mrst");
    /* MEC2 is independent: arming T-0 there does not move MEC1 slots */
    mec_crit(20, 0xCEDC, 0, 0, 0, 12.0);
    mec_state("mec2_armed_t0");
    /* SRB SEPARATION fires on MEC2 (fire3 0x0100) */
    mec_ncset(20, 0x0100, 125.5);
    mec_crit(20, 0x316A, 0x319B, 0x3154, 0, 125.5);
    mec_state("mec2_fired_srb");

    double b[10];
    int n = mec_save(b, 10);
    pi("saveN", n);
    for (int i = 0; i < 10; i++) { char tag[16]; snprintf(tag, sizeof tag, "sv%d", i); pd(tag, b[i]); }
    mec_load(b, 9, 0.0);                       /* wrong size: ignored */
    mec_load(b, 10, 5.0);                      /* fired times rebased -5 s */
    mec_state("after_load");

    /* an NCSET with no words is not a set; a short CRIT leaves slots */
    {
        uint32_t cw = mec_cword(18);
        mec_command(14, cw, NULL, 0, 130.0);
    }
    mec_state("ncset_no_words");
}

/* ------------------------------------------------------------------ icc */

typedef struct { IccModel *m; } Icc;

static void icc_xmit(IccModel *m, int bus, int from, int svc, uint32_t word) {
    GpcServiceInput in;
    GpcServiceOutput out;
    memset(&in, 0, sizeof in);
    memset(&out, 0, sizeof out);
    in.busID = bus;
    in.in.word = word;
    iccmodel_service(m, from, (GpcServiceNumber)svc, &in, &out);
    pi("xok", out.out.xmit.ok ? 1 : 0);
}
static bool icc_poll(IccModel *m, int bus, int rx) {
    GpcServiceInput in;
    GpcServiceOutput out;
    memset(&in, 0, sizeof in);
    memset(&out, 0, sizeof out);
    in.busID = bus;
    iccmodel_service(m, rx, GPC_SVC_RECV_POLL, &in, &out);
    return out.out.poll.available;
}
static bool icc_recv(IccModel *m, int bus, int rx, uint32_t *word) {
    GpcServiceInput in;
    GpcServiceOutput out;
    memset(&in, 0, sizeof in);
    memset(&out, 0, sizeof out);
    in.busID = bus;
    iccmodel_service(m, rx, GPC_SVC_RECV_WORD, &in, &out);
    if (!out.out.recv.available) return false;
    *word = out.out.recv.word;
    return true;
}
enum { SVC_CMD = GPC_SVC_XMIT_CMD, SVC_WORD = GPC_SVC_XMIT_WORD };

static void scen_icc(void) {
    const int bus = YAGPC_ICC_BUS_FIRST;
    const int QUEUE = 2048, extra = 500, total = QUEUE + extra;

    /* (a) test_icc_queue.c harvested: overflow drops the OLDEST words.
     * No shared clock, so at[] stays -1 and expiry cannot fire. */
    IccModel *m = iccmodel_create();
    pi("empty_poll", icc_poll(m, bus, 2) ? 1 : 0);
    icc_xmit(m, bus, 1, SVC_CMD, 0x28007bu);
    for (int i = 0; i < total; i++) icc_xmit(m, bus, 1, SVC_WORD, (uint32_t)i);
    int held = 0;
    uint32_t first = 0, last = 0, w;
    while (icc_recv(m, bus, 2, &w)) {
        if (held == 0) first = w;
        last = w;
        held++;
        if (held > total + 8) break;
    }
    pi("held", held);
    printf("first %08x last %08x\n", first, last);
    icc_xmit(m, bus, 1, SVC_WORD, 0xbeefu);
    bool got = icc_recv(m, bus, 2, &w);
    printf("recover %d %08x\n", got ? 1 : 0, got ? w : 0u);
    /* clear_input discards what is queued for a machine */
    icc_xmit(m, bus, 1, SVC_WORD, 0x1u);
    pi("cleared", (long)iccmodel_clear_input(m, 2));
    pi("after_clear", icc_poll(m, bus, 2) ? 1 : 0);
    iccmodel_free(m);

    /* (b) presence: a computer that never touched the bus is not queued
     * for; a transfer that reaches a present reader carries the command
     * word marked command sync. */
    m = iccmodel_create();
    icc_xmit(m, 1, 1, SVC_CMD, 0x28007bu);          /* GPC3 never polled */
    icc_xmit(m, 1, 1, SVC_WORD, 0x111u);
    pi("unannounced_poll", icc_poll(m, 1, 3) ? 1 : 0);
    uint32_t aw;
    pi("unannounced_recv", icc_recv(m, 1, 3, &aw) ? 1 : 0);
    icc_poll(m, 1, 2);                              /* GPC2 announces */
    icc_xmit(m, 1, 1, SVC_CMD, 0x28007bu);
    for (uint32_t k = 0; k < 5; k++) icc_xmit(m, 1, 1, SVC_WORD, 0x200u + k);
    while (icc_recv(m, 1, 2, &w)) printf("rx2 %08x\n", w);
    pi("sender_self", icc_poll(m, 1, 1) ? 1 : 0);   /* a sender is not its own reader */
    /* a second bus is its own wire */
    icc_xmit(m, 2, 2, SVC_CMD, 0x28007bu);
    while (icc_recv(m, 2, 1, &w)) printf("b1_rx1 %08x\n", w);

    /* (c) the shared clock: the time gate and the expiry. */
    iccmodel_note_shared_us(m, 1, 0.0);
    iccmodel_note_shared_us(m, 2, 0.0);
    icc_xmit(m, 1, 1, SVC_CMD, 0x28007bu);          /* len 124 */
    icc_xmit(m, 1, 1, SVC_WORD, 0x333u);
    iccmodel_note_shared_us(m, 2, 5000.0);          /* 5 ms later, within 10 ms */
    pi("due5ms_poll", icc_poll(m, 1, 2) ? 1 : 0);
    while (icc_recv(m, 1, 2, &w)) printf("clock_rx %08x\n", w);
    iccmodel_note_shared_us(m, 1, 10000.0);
    icc_xmit(m, 1, 1, SVC_CMD, 0x28007bu);
    icc_xmit(m, 1, 1, SVC_WORD, 0x444u);
    iccmodel_note_shared_us(m, 2, 25000.0);         /* 15 ms old: expired */
    pi("expired_poll", icc_poll(m, 1, 2) ? 1 : 0);
    pi("expired_recv", icc_recv(m, 1, 2, &w) ? 1 : 0);
    iccmodel_note_shared_us(m, 1, 40000.0);
    iccmodel_note_shared_us(m, 2, 39000.0);         /* reader clock BEFORE send */
    icc_xmit(m, 1, 1, SVC_CMD, 0x28007bu);
    iccmodel_note_shared_us(m, 2, 39500.0);
    pi("gate_poll", icc_poll(m, 1, 2) ? 1 : 0);     /* not due yet */
    iccmodel_note_shared_us(m, 2, 40000.0);
    pi("gate_due", icc_poll(m, 1, 2) ? 1 : 0);
    while (icc_recv(m, 1, 2, &w)) printf("gate_rx %08x\n", w);
    iccmodel_free(m);
}

static void scen_iccdump(void) {
    /* a small, controlled wire state, dumped; the JSON text IS the golden */
    const int bus = YAGPC_ICC_BUS_FIRST;
    IccModel *m = iccmodel_create();
    icc_poll(m, bus, 2);
    iccmodel_note_shared_us(m, 1, 100.0);
    iccmodel_note_shared_us(m, 2, 100.0);
    icc_xmit(m, bus, 1, SVC_CMD, 0x28007bu);        /* 124-word transfer */
    for (uint32_t k = 0; k < 5; k++) icc_xmit(m, bus, 1, SVC_WORD, 0x500u + k);
    iccmodel_note_shared_us(m, 2, 300.5);
    uint32_t w;
    icc_recv(m, bus, 2, &w);
    icc_recv(m, bus, 2, &w);
    iccmodel_note_shared_us(m, 2, 400.0);
    icc_xmit(m, bus, 1, SVC_CMD, 0x28007bu);
    const char *path = getenv("ICCDUMP_PATH");
    if (path == NULL) path = "iccdump.json";
    pi("dump", iccmodel_dump(m, path, 1000.0, 0x6u) ? 1 : 0);
    FILE *f = fopen(path, "rb");
    if (f) {
        int c;
        while ((c = fgetc(f)) != EOF) fputc(c, stdout);
        fclose(f);
    }
    iccmodel_free(m);
}

/* ------------------------------------------------------------------ deu */

static void deu_svc(DeuModel *d, int svc, uint32_t word, bool *avail, uint32_t *got) {
    GpcServiceInput in;
    GpcServiceOutput out;
    memset(&in, 0, sizeof in);
    memset(&out, 0, sizeof out);
    in.busID = 6;   /* the bus deumodel_create(6) installed on */
    (void)d; (void)word;
    deumodel_service(d, (GpcServiceNumber)svc, &in, &out);
    if (avail) *avail = out.out.poll.available;
    if (got) *got = out.out.recv.word;
}
static DeuModel *DEU; /* only ever one at a time */

static void deu_cmdw(uint32_t func, uint32_t count) {
    GpcServiceInput in;
    GpcServiceOutput out;
    memset(&in, 0, sizeof in);
    memset(&out, 0, sizeof out);
    in.busID = 6;
    in.in.word = (10u << 19) | (func << 9) | count;
    deumodel_service(DEU, GPC_SVC_XMIT_CMD, &in, &out);
}
static void deu_word(uint16_t w) {
    GpcServiceInput in;
    GpcServiceOutput out;
    memset(&in, 0, sizeof in);
    memset(&out, 0, sizeof out);
    in.busID = 6;
    in.in.word = w;
    deumodel_service(DEU, GPC_SVC_XMIT_WORD, &in, &out);
}
static void deu_recv_all(const char *tag) {
    bool avail;
    uint32_t w;
    deu_svc(DEU, GPC_SVC_RECV_POLL, 0, &avail, NULL);
    if (!avail) { printf("%s none\n", tag); return; }
    printf("%s", tag);
    int n = 0;
    while (deu_svc(DEU, GPC_SVC_RECV_WORD, 0, &avail, &w), avail) {
        printf(" %04x", (unsigned)(w & 0xffffu));
        if (++n > 80) break;
    }
    printf("\n");
}
static uint32_t mkcmd(uint32_t func, uint32_t count) { return (10u << 19) | (func << 9) | count; }

static void scen_deu(void) {
    DEU = deumodel_create(6);

    /* an unloaded unit: poll carries header 0x0001 (IPL required) */
    deu_cmdw(0x010, 0);
    deu_recv_all("poll0");
    /* BITE: 5 words, bite1 without IPL_DONE */
    deu_cmdw(0x040, 0);
    deu_recv_all("bite0");

    /* a small fill (payload 2) starts the load: iplRunning now true, so a
     * poll is answered with the header alone */
    deu_cmdw(0x38c, 4);
    deu_word(2); deu_word(0x10); deu_word(0xcabc); deu_word(0xcacd);
    deu_cmdw(0x010, 0);
    deu_recv_all("poll_iplrunning");

    /* a headerless block (length word disagrees) is rejected */
    deu_cmdw(0x38c, 5);
    deu_word(99); deu_word(0); deu_word(1); deu_word(2); deu_word(3);

    /* a TIME FILL is not a fill: 7 IBM-float words pass */
    deu_cmdw(0x380, 7);
    deu_word(0x4000); deu_word(0); deu_word(0);        /* mission 4.0 s */
    deu_word(0x2000); deu_word(0); deu_word(0);        /* event 2.0 s */
    deu_word(0x0007);

    /* the MEDS transfer takes its fixed 100 words with no header */
    deu_cmdw(0x398, 100);
    for (int i = 0; i < 100; i++) deu_word((uint16_t)(0xA000 + i));

    /* a partial transfer abandoned by a new command: in_transfer true,
     * then the poll abandons it and the unit answers normally */
    deu_cmdw(0x38c, 10);
    deu_word(8); deu_word(0); deu_word(1);
    pi("in_transfer", deumodel_in_transfer(DEU) ? 1 : 0);
    deu_cmdw(0x010, 0);
    pi("in_transfer_after", deumodel_in_transfer(DEU) ? 1 : 0);
    deu_recv_all("poll_abandoned");

    /* the final fill: payload exactly 250 ends the load; BITE now carries
     * IPL_DONE and the full poll returns */
    deu_cmdw(0x38c, 252);
    deu_word(250); deu_word(0x10);
    for (int i = 0; i < 250; i++) deu_word((uint16_t)(0x4000 + 7 * i));
    deu_cmdw(0x010, 0);
    deu_recv_all("poll_ipled");
    deu_cmdw(0x040, 0);
    deu_recv_all("bite_ipled");
    deu_cmdw(0x080, 0);                                 /* RESET/SPL */
    deu_cmdw(0x394, 4);                                 /* a format fill */
    deu_word(2); deu_word(0x800); deu_word(0xc0de); deu_word(0xf00d);
    deu_cmdw(0x010, 0);
    deu_recv_all("poll_after_fmt");

    /* an unknown function is counted and ignored */
    deu_cmdw(0x0FF, 0);
    deu_recv_all("poll_unknown");

    /* a wrong bus: transmits are accepted, nothing is ever available */
    {
        GpcServiceInput in;
        GpcServiceOutput out;
        memset(&in, 0, sizeof in);
        memset(&out, 0, sizeof out);
        in.busID = 7;
        deumodel_service(DEU, GPC_SVC_RECV_POLL, &in, &out);
        pi("otherbus_poll", out.out.poll.available ? 1 : 0);
        in.in.word = mkcmd(0x010, 0);
        deumodel_service(DEU, GPC_SVC_XMIT_CMD, &in, &out);
        pi("otherbus_cmd_ok", out.out.xmit.ok ? 1 : 0);
    }
    /* a commander + a listener: the listener first sees the command word
     * with command sync, then its own copy of the unit's reply */
    {
        GpcServiceInput in;
        GpcServiceOutput out;
        memset(&in, 0, sizeof in);
        memset(&out, 0, sizeof out);
        in.busID = 6;
        in.in.word = mkcmd(0x010, 0);
        deumodel_service_as(DEU, 1, GPC_SVC_XMIT_CMD, &in, &out);
        memset(&in, 0, sizeof in);
        memset(&out, 0, sizeof out);
        in.busID = 6;
        deumodel_service_as(DEU, 2, GPC_SVC_RECV_POLL, &in, &out);
        pi("l_poll", out.out.poll.available ? 1 : 0);
        deumodel_service_as(DEU, 2, GPC_SVC_RECV_WORD, &in, &out);
        printf("l_echo %08x\n", (unsigned)out.out.recv.word);
        deumodel_service_as(DEU, 2, GPC_SVC_RECV_WORD, &in, &out);
        printf("l_w0 %04x\n", (unsigned)(out.out.recv.word & 0xffffu));
        /* the commander reads its own reply */
        memset(&in, 0, sizeof in);
        memset(&out, 0, sizeof out);
        in.busID = 6;
        deumodel_service_as(DEU, 1, GPC_SVC_RECV_WORD, &in, &out);
        printf("c_w0 %04x\n", (unsigned)(out.out.recv.word & 0xffffu));
    }
    deumodel_free(DEU);
}

static void scen_deukeys(void) {
    setenv("YAGPC_DEUKEYS", "ITEM,1,EXEC;NOPE,EXEC", 1);
    setenv("YAGPC_DEUKEYS_AFTER", "2", 1);
    DEU = deumodel_create(6);
    /* poll 1: normal; poll 2: the first batch lands (header |= 0x0008,
     * count word ff03, keys packed 3-to-a-word at bit 1); poll 3: the
     * second batch has only an unknown key: it consumes its slot and
     * sends nothing; poll 4: normal again */
    for (int i = 1; i <= 4; i++) {
        char tag[24];
        snprintf(tag, sizeof tag, "kp%d", i);
        deu_cmdw(0x010, 0);
        deu_recv_all(tag);
    }
    deumodel_free(DEU);
}

/* ---------------------------------------------------------------- valve */

static uint16_t OW[2][5][16][3];     /* [F=0/A=1][unit 1-4][card][ch] */
static uint16_t osrc(char mdm, int unit, unsigned card, unsigned ch) {
    if (unit < 1 || unit > 4 || card >= 16 || ch >= 3) return 0;
    return OW[mdm == 'F' ? 0 : 1][unit][card][ch];
}
static void oset(char mdm, int unit, unsigned card, unsigned ch, uint16_t mask) {
    OW[mdm == 'F' ? 0 : 1][unit][card][ch] |= mask;
}
static void oclr(char mdm, int unit, unsigned card, unsigned ch, uint16_t mask) {
    OW[mdm == 'F' ? 0 : 1][unit][card][ch] &= (uint16_t)~mask;
}

static const char *VNAME[] = {
    "L RCS TK ISOL 1/2", "R RCS TK ISOL 1/2", "L RCS TK ISOL 3/4/5",
    "R RCS TK ISOL 3/4/5", "L RCS XFEED 1/2", "R RCS XFEED 1/2",
    "L RCS XFEED 3/4/5", "R RCS XFEED 3/4/5", "L OMS XFEED A",
    "R OMS XFEED A", "L OMS XFEED B", "R OMS XFEED B",
    "LO2 POGO RECIRC PV20", "LO2 POGO RECIRC PV21",
    "E1 LH2 PREVALVE PV4", "E2 LH2 PREVALVE PV5", "E3 LH2 PREVALVE PV6",
    "LO2 OVERBOARD BLEED PV19", "E1 LO2 PREVALVE", "E2 LO2 PREVALVE",
    "E3 LO2 PREVALVE", "LO2 17-IN FEEDLINE DISCONNECT",
    "LH2 17-IN FEEDLINE DISCONNECT", "ET UMBILICAL LATCHES",
    "VENT DOORS GRP 1 (FWD 1&2)", "VENT DOORS GRP 2 (PB 3,4,7)",
    "VENT DOORS GRP 3 (PB 5)", "VENT DOORS GRP 5 (PB 6)",
    "VENT DOORS GRP 6 (AFT 8&9)", "MPS TVC ISOL VALVE 1",
    "MPS TVC ISOL VALVE 2", "MPS TVC ISOL VALVE 3",
};
#define NVN ((int)(sizeof VNAME / sizeof VNAME[0]))

static void valve_fracs(const char *tag) {
    for (int i = 0; i < NVN; i++) {
        char t2[48];
        snprintf(t2, sizeof t2, "%s/%s", tag, VNAME[i]);
        pd(t2, valve_open_fraction(VNAME[i]));
    }
}
static void valve_print_inputs(const char *tag) {
    uint16_t a[54], f[13];
    memset(a, 0, sizeof a);
    memset(f, 0, sizeof f);
    for (int u = 1; u <= 4; u++) {
        char t2[32];
        memset(a, 0, sizeof a);
        snprintf(t2, sizeof t2, "%s/A%d", tag, u);
        valve_inputs('A', u, a, 54);
        pnz(t2, a, 54);
        memset(f, 0, sizeof f);
        snprintf(t2, sizeof t2, "%s/F%d", tag, u);
        valve_inputs('F', u, f, 13);
        pnz(t2, f, 13);
    }
}
/* drive the LPS to GO FOR AUTO SEQUENCE over the bus protocol */
static void lps_give_auto(void) {
    uint32_t cmdI = (17u << 19) | (0x3u << 15);          /* INTERROGATE */
    lps_command_line("go_auto");
    lps_read_words(cmdI, 0);
    uint16_t out[1];
    lps_reply(cmdI, 1, out);
    uint32_t cmdG = (17u << 19) | (0x5u << 15);          /* GO-AHEAD */
    int n = lps_read_words(cmdG, 0);
    uint16_t msg[32];
    lps_reply(cmdG, n, msg);
}

static void scen_valve(void) {
    valve_set_output_source(osrc);
    valve_update(0.0);                    /* first call only pins the clock */
    valve_fracs("pad");
    valve_print_inputs("in_pad");
    pi("lps_auto_before", lps_auto_sequence_given() ? 1 : 0);
    /* a real step BEFORE the auto sequence: ground-held valves are held
     * closed against their springs, everything else runs its own drive */
    valve_update(0.5);
    valve_fracs("preAuto");
    lps_give_auto();
    pi("lps_auto_after", lps_auto_sequence_given() ? 1 : 0);

    /* the ground lets go: the spring-open POGO valves open in 1 s */
    valve_update(1.0);
    valve_fracs("t1");
    valve_print_inputs("in_t1");

    /* vent door group 1 opens: F card 2 ch 0 bit 0x4000, 5 s stroke */
    oset('F', 2, 2, 0, 0x4000);
    for (double t = 2.0; t < 7.5; t += 1.0) {
        valve_update(t);
        char tag[16];
        snprintf(tag, sizeof tag, "t%.0f", t);
        valve_fracs(tag);
    }
    valve_print_inputs("in_doors_open");
    /* hold: open AND close commanded together drive nothing */
    oset('F', 2, 10, 0, 0x8000);
    valve_update(8.0);
    valve_fracs("hold");
    oclr('F', 2, 2, 0, 0x4000);           /* now only close: 5 s back */
    valve_update(9.0);
    valve_fracs("close1s");

    /* E1 LH2 prevalve opens (A U1 card 7 ch 0 0x0040), 1 s */
    oset('A', 1, 7, 0, 0x0040);
    valve_update(10.0);
    valve_update(11.0);
    valve_fracs("lh2open");
    valve_print_inputs("in_lh2");

    /* E1 LO2 prevalve closes from its pad-open state, 1 s */
    oset('A', 1, 7, 0, 0x0080);
    valve_update(12.0);
    valve_update(13.0);
    valve_fracs("lo2close");
    valve_print_inputs("in_lo2");

    /* the ET umbilical latches unlock: A U2 card 12 ch 1 0x0600, 0.5 s */
    oset('A', 2, 12, 1, 0x0600);
    valve_update(13.5);
    valve_fracs("latch_half");
    valve_update(14.5);
    valve_fracs("latch_open");
    valve_print_inputs("in_latch");

    /* PV19 spring-open closes under its close command, 0.5 s stroke */
    oset('A', 2, 12, 0, 0x4000);
    valve_update(15.0);
    valve_fracs("pv19");

    /* save/load: a short capture leaves the rest at their pad state */
    double b[64];
    int n = valve_save(b, 64);
    pi("saveN", n);
    for (int i = 0; i < n; i++) { char t2[16]; snprintf(t2, sizeof t2, "sv%d", i); pd(t2, b[i]); }
    double short_cap[3] = { 0.25, 0.5, 0.75 };
    valve_load(short_cap, 3);
    valve_fracs("shortload");
    pi("unknown_valve_neg", valve_open_fraction("NOPE") == -1.0 ? 1 : 0);
}

/* ------------------------------------------------------------------ lps */

static double gmt_fixed(void) { return 123456.75; }
static double gmt_none(void) { return -1.0; }

static uint32_t ldb_cmd(unsigned op, unsigned count) {
    return (17u << 19) | (op << 15) | count;
}
static void lps_interrogate(void) {
    uint32_t c = ldb_cmd(0x3, 0);
    int n = lps_read_words(c, 0);
    uint16_t out[1] = { 0 };
    lps_reply(c, n > 0 ? n : 1, out);
    pi("itg_words", n);
    pw("itg", out, 1);
}
static void lps_deliver(const char *tag) {
    uint32_t c = ldb_cmd(0x5, 0);
    int n = lps_read_words(c, 0);
    uint16_t msg[32];
    memset(msg, 0, sizeof msg);
    bool ok = lps_reply(c, n, msg);
    printf("%s ok=%d n=%d", tag, ok ? 1 : 0, n);
    for (int i = 0; i < n; i++) printf(" %04x", msg[i]);
    printf("\n");
}

static void scen_lps(void) {
    pi("owns_b12", lps_owns(12, ldb_cmd(0x3, 0)) ? 1 : 0);
    pi("owns_b13", lps_owns(13, ldb_cmd(0x3, 0)) ? 1 : 0);
    pi("owns_b11", lps_owns(11, ldb_cmd(0x3, 0)) ? 1 : 0);
    pi("owns_iua16", lps_owns(12, (16u << 19) | (0x3u << 15)) ? 1 : 0);

    /* empty bus: "no need for the bus" */
    lps_interrogate();

    /* the countdown command lines */
    lps_set_gmt_source(gmt_fixed);
    lps_command_line("hold");
    lps_command_line("gmtlo +10");            /* floor(123456.75)+10 = 123466 */
    lps_command_line("gmtlo=99999");
    lps_command_line("code 7 1234 abcd");
    lps_command_line("bypass_a");
    lps_command_line("GO_AUTO");              /* case-insensitive */
    lps_command_line("nonsense");             /* unknown: dropped with a note */

    lps_interrogate();                        /* 0x6000 | n-1, n = 6 */
    lps_deliver("m1");                        /* HOLD */
    lps_deliver("m2");                        /* GMTLO 123466 */
    lps_deliver("m3");
    lps_deliver("m4");
    lps_deliver("m5");
    lps_deliver("m6");                        /* GO FOR AUTO SEQUENCE */
    pi("auto_seq", lps_auto_sequence_given() ? 1 : 0);
    lps_interrogate();                        /* empty again */

    /* an INTERROGATE WITH DATA promises 0xB000; a STATUS REQUEST answers 0 */
    {
        uint32_t c = ldb_cmd(0xD, 0);
        pi("intdata_words", lps_read_words(c, 0));
        uint16_t out[1] = { 0 };
        lps_reply(c, 1, out);
        pw("intdata", out, 1);
        c = ldb_cmd(0x2, 0);
        pi("statreq_words", lps_read_words(c, 0));
        out[0] = 0;
        lps_reply(c, 1, out);
        pw("statreq", out, 1);
    }
    /* a GO-AHEAD armed for a different count than the message: the armed
     * count is what the bus reads */
    lps_command_line("resume");
    {
        uint32_t c = ldb_cmd(0x5, 0);
        pi("ga_armed4", lps_read_words(c, 4));
        uint16_t msg[4];
        memset(msg, 0, sizeof msg);
        lps_reply(c, 4, msg);
        pw("ga4", msg, 4);
    }
    /* a GO-AHEAD with an empty queue */
    {
        uint32_t c = ldb_cmd(0x5, 0);
        pi("ga_empty", lps_read_words(c, 0));
    }

    /* the queue bound: 20 enqueues, 16 delivered, the 17th..20th dropped
     * (a drop does not consume a transaction id) */
    for (int i = 0; i < 20; i++) lps_command_line("hold");
    int nd = 0;
    for (;;) {
        uint32_t c = ldb_cmd(0x5, 0);
        int n = lps_read_words(c, 0);
        if (n <= 0) break;
        uint16_t msg[32];
        lps_reply(c, n, msg);
        nd++;
    }
    pi("overflow_delivered", nd);
    lps_command_line("resume");               /* the next id continues */
    lps_deliver("after_overflow");

    /* gmtlo +N is refused while the GMT is unknown */
    lps_set_gmt_source(gmt_none);
    lps_command_line("gmtlo +5");
    lps_interrogate();                        /* still no need for the bus */
    lps_command_line("gmtlo=55");             /* absolute is fine */
    lps_deliver("gmt_abs");

    /* a GPC transmission: the sumcheck is verified (its effect is a note on
     * stderr; the state outcome is only the counters, so this call exists
     * to prove the entry point's shape, not to be goldened). */
    {
        uint32_t c = ldb_cmd(0x9, 4);
        pi("is_tx", lps_is_transmit(c) ? 1 : 0);
        pi("tx_words", lps_transmit_words(c));
        uint16_t resp[5] = { (uint16_t)((6u << 11) | 7u), 1, 0, 1000, 0 };
        unsigned s = 0;
        for (int i = 0; i < 4; i++) s += resp[i];
        resp[4] = (uint16_t)s;
        lps_write(c, resp, 5);
        pi("not_tx", lps_is_transmit(ldb_cmd(0x3, 0)) ? 1 : 0);
    }

    /* save/load: the flag and the last transaction id */
    double b[2] = { 0, 0 };
    pi("saveN", lps_save(b, 2));
    pd("saved0", b[0]);
    pd("saved1", b[1]);
    lps_load(b, 2);
    double z[2] = { 0, 0 };
    pi("loaded_save", lps_save(z, 2));
    pd("loaded0", z[0]);
    pd("loaded1", z[1]);
    lps_load(z, 1);                           /* n=1: only the flag moves */
    double z2[2] = { 0, 0 };
    lps_save(z2, 2);
    pd("after_n1", z2[1]);
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe <scenario>\n"); return 2; }
    const char *s = argv[1];
    if (!strcmp(s, "eiu")) scen_eiu();
    else if (!strcmp(s, "mec")) scen_mec();
    else if (!strcmp(s, "icc")) scen_icc();
    else if (!strcmp(s, "iccdump")) scen_iccdump();
    else if (!strcmp(s, "deu")) scen_deu();
    else if (!strcmp(s, "deukeys")) scen_deukeys();
    else if (!strcmp(s, "valve")) scen_valve();
    else if (!strcmp(s, "lps")) scen_lps();
    else { fprintf(stderr, "unknown scenario '%s'\n", s); return 2; }
    fflush(stdout);
    return 0;
}

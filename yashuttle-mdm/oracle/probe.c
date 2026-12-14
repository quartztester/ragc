/* argv-driven golden probe for the yaGPC2 mdm tier (mdmdev.c + discretes.c).
 *
 * Links the stock TUs in oracle/stock/ VERBATIM.  Everything they reach
 * outside the tier is stubbed here deterministically:
 *   - the socket family (socket/bind/sendto/recv/recvfrom/recvmmsg/fcntl/
 *     close/setsockopt) is an in-process datagram bus with a per-port FIFO
 *     and a stdout wire tap, so multicast timing cannot perturb a golden;
 *   - yagpc_monotonic_seconds() is a fake clock the scenarios advance;
 *   - every sibling device model (vehdyn, startrk, kuradar, landaids, adta,
 *     eiu, mec, valve, lps, json, envcache) is stubbed to its headless
 *     "nothing wired" answer -- see NOTES.md for the deviation ledger;
 *     vehdyn_enabled() is pinned 0, so every dynamics-gated arm of
 *     mdmdev.c reads its at-rest constant, exactly as a run without a
 *     vehicle model does.
 *
 * Usage: probe <scenario>        (stdout+stderr form the golden)
 */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/uio.h>

#include "mdmdev.h"
#include "discretes.h"
#include "vehdyn.h"
#include "mecmodel.h"
#include "json.h"

#define FF(c) ((uint32_t)((10u << 19) | (c)))
#define FA(c) ((uint32_t)((12u << 19) | (c)))

/* ------------------------------------------------------------------ */
/* fake monotonic clock                                                */
static double g_now = 100.0;
double yagpc_monotonic_seconds(void) { return g_now; }
char *yagpc_getenv(const char *k) { return getenv(k); }

/* ------------------------------------------------------------------ */
/* in-process socket shim                                              */
#define MAXSOCK 48
#define QMAX 64
#define QLEN 96
typedef struct { int used; int port; } Sock;
typedef struct { int used; int n; uint8_t b[QLEN]; } Pkt;
static Sock g_sk[MAXSOCK];
static Pkt g_q[MAXSOCK][QMAX];
static int g_qh[MAXSOCK], g_qt[MAXSOCK];

static int fdix(int fd) { return (fd >= 100 && fd < 100 + MAXSOCK) ? fd - 100 : -1; }

int socket(int domain, int type, int proto) {
    (void)domain; (void)type; (void)proto;
    for (int i = 0; i < MAXSOCK; i++)
        if (!g_sk[i].used) { g_sk[i].used = 1; g_sk[i].port = 0; g_qh[i] = g_qt[i] = 0; return 100 + i; }
    errno = EMFILE; return -1;
}
int bind(int fd, const struct sockaddr *a, socklen_t l) {
    (void)l; int i = fdix(fd); if (i < 0) return -1;
    g_sk[i].port = ntohs(((const struct sockaddr_in *)a)->sin_port);
    return 0;
}
static void qpush(int i, const uint8_t *b, int n) {
    if (n > QLEN) n = QLEN;
    Pkt *p = &g_q[i][g_qt[i]];
    if (p->used) return;                 /* queue full: drop, like UDP */
    p->used = 1; p->n = n; memcpy(p->b, b, (size_t)n);
    g_qt[i] = (g_qt[i] + 1) % QMAX;
}
ssize_t sendto(int fd, const void *buf, size_t len, int flags,
               const struct sockaddr *to, socklen_t al) {
    (void)fd; (void)flags; (void)al;
    int port = ntohs(((const struct sockaddr_in *)to)->sin_port);
    printf("WIRE port=%d len=%d ", port, (int)len);
    const uint8_t *b = (const uint8_t *)buf;
    for (size_t i = 0; i < len; i++) printf("%02x", b[i]);
    printf("\n");
    for (int i = 0; i < MAXSOCK; i++)
        if (g_sk[i].used && g_sk[i].port == port) qpush(i, b, (int)len);
    return (ssize_t)len;
}
static ssize_t qpop(int fd, void *buf, size_t len) {
    int i = fdix(fd); if (i < 0) return -1;
    Pkt *p = &g_q[i][g_qh[i]];
    if (!p->used) { errno = EAGAIN; return -1; }
    size_t n = (p->n < (int)len) ? (size_t)p->n : len;
    memcpy(buf, p->b, n);
    p->used = 0; g_qh[i] = (g_qh[i] + 1) % QMAX;
    return (ssize_t)n;
}
ssize_t recv(int fd, void *buf, size_t len, int flags) { (void)flags; return qpop(fd, buf, len); }
ssize_t recvfrom(int fd, void *buf, size_t len, int flags, struct sockaddr *f, socklen_t *l) {
    (void)flags; (void)f; (void)l; return qpop(fd, buf, len);
}
int recvmmsg(int fd, struct mmsghdr *msgs, unsigned vlen, int flags, struct timespec *to) {
    (void)flags; (void)to;
    unsigned got = 0;
    while (got < vlen) {
        ssize_t n = qpop(fd, msgs[got].msg_hdr.msg_iov->iov_base,
                         msgs[got].msg_hdr.msg_iov->iov_len);
        if (n < 0) break;
        msgs[got].msg_len = (unsigned)n; got++;
    }
    return (int)got;
}
int close(int fd) { int i = fdix(fd); if (i >= 0) g_sk[i].used = 0; return 0; }
int fcntl(int fd, int cmd, ...) { (void)fd; (void)cmd; return 0; }
int setsockopt(int fd, int lv, int op, const void *v, socklen_t l) { (void)fd;(void)lv;(void)op;(void)v;(void)l; return 0; }

/* ------------------------------------------------------------------ */
/* sibling-module stubs: the headless "nothing wired" answers          */
static PhysState g_ps;                    /* never read: vehdyn pinned off */
bool vehdyn_enabled(void) { return false; }
const PhysState *vehdyn_state(void) { return &g_ps; }
void vehdyn_sensed_dv(double out[3]) { out[0] = out[1] = out[2] = 0; }
int vehdyn_ascent_phase(void) { return 0; }
void vehdyn_advance(double us) { (void)us; }
double vehdyn_propellant(int m) { (void)m; return 0.0; }
bool vehdyn_oms_burning(int e) { (void)e; return false; }
double vehdyn_oms_thrust(int e) { (void)e; return 0.0; }
double vehdyn_oms_on_seconds(int e) { (void)e; return 0.0; }
double vehdyn_jet_on_seconds(int k) { (void)k; return 0.0; }
const char *vehdyn_jet_name(int k) { (void)k; return "-"; }
int vehdyn_jet_index(const char *n) { (void)n; return -1; }
void vehdyn_set_fire_words(const uint16_t ff[5], const uint16_t fa[5], double us) { (void)ff;(void)fa;(void)us; }
void vehdyn_set_oms(int e, bool coils, bool powered, double p, double y, double us) { (void)e;(void)coils;(void)powered;(void)p;(void)y;(void)us; }
void vehdyn_set_tvc(const double cmd[5][2]) { (void)cmd; }
void vehdyn_set_aerosurf(const double cmd[6], int bf) { (void)cmd;(void)bf; }
void vehdyn_set_nws(double d) { (void)d; }
double vehdyn_nws(void) { return 0.0; }
void vehdyn_set_aft_rcs_feed(int p, int g, bool oms) { (void)p;(void)g;(void)oms; }
double vehdyn_oms_gimbal(int e, int a) { (void)e;(void)a; return 0.0; }
void vehdyn_gear(double *pos, int wow[3]) { *pos = 0.0; wow[0]=wow[1]=wow[2]=0; }
bool vehdyn_et_propellant(double *lo2, double *lh2) { (void)lo2;(void)lh2; return false; }
double vehdyn_srb_pc_psia(void) { return 14.7; }
void vehdyn_landing_status(uint16_t w[2]) { w[0]=w[1]=0; }
void vehdyn_apds_lights(uint16_t w[2]) { w[0]=w[1]=0; }
void vehdyn_apds_panel(uint16_t sw, uint16_t pb) { (void)sw;(void)pb; }
double vehdyn_apds_ring(void) { return 0.0; }
void vehdyn_set_brakes(double l, double r) { (void)l;(void)r; }
void vehdyn_hardwired(unsigned w) { (void)w; }
void vehdyn_aerosurf_pos(double p[7]) { for (int i = 0; i < 7; i++) p[i] = 0.0; }
void vehdyn_aero_coeffs(double m, double a, double de, double dbf, double dsb, double c[3]) { (void)m;(void)a;(void)de;(void)dbf;(void)dsb;(void)c; }
void vehdyn_specific_force(double s[3]) { s[0]=s[1]=s[2]=0; }
double vehdyn_gmt(double t) { (void)t; return -1.0; }
bool vehdyn_state_at(double t, double r[3], double v[3]) { (void)t;(void)r;(void)v; return false; }
void vehdyn_navbase_ef(double r[3], double v[3], double C[3][3]) { (void)r;(void)v;(void)C; }
int vehdyn_target_count(void) { return 0; }
bool vehdyn_target(int k, int *id, double r[3], double v[3], double q[4]) { (void)k;(void)id;(void)r;(void)v;(void)q; return false; }
int vehdyn_targets_save(double *b, int max) { (void)b;(void)max; return 0; }
void vehdyn_targets_load(const double *b, int n) { (void)b;(void)n; }
int vehdyn_save(double *b, int max) { (void)b;(void)max; return 0; }
double vehdyn_load(const double *b, int n) { (void)b;(void)n; return -1.0; }
void vehdyn_report(void) {}
double vehdyn_unix(double t) { (void)t; return -1.0; }
double vehdyn_rcs_load_kg(int m) { (void)m; return 1.0; }
double vehdyn_oms_load_kg(int e) { (void)e; return 1.0; }
double vehdyn_oms_gauge_full_kg(void) { return 1.0; }
double vehdyn_rcs_gauge_pct0(int m) { (void)m; return 0.0; }
void vehdyn_set_propellant(int m, double kg) { (void)m;(void)kg; }
double vehdyn_srb_ignition_t(void) { return -1.0; }
int vehdyn_docked(void) { return 0; }
int vehdyn_dock_contacts(void) { return 0; }
void vehdyn_ground_state(double *h, double *gs) { *h = 0; *gs = 0; }
void vehdyn_reset(double t) { (void)t; }
void vehdyn_set_attitude(const double q[4], const double w[3]) { (void)q;(void)w; }
void vehdyn_set_gmt_zero(double u) { (void)u; }
void vehdyn_probes(double p[2]) { (void)p; }
bool vehdyn_air_data(double *pP, double *ma, double *al, double *be, double *q) { (void)pP;(void)ma;(void)al;(void)be;(void)q; return false; }
void vehdyn_set_rv(const double r[3], const double v[3]) { (void)r;(void)v; }
void vehdyn_set_ground_provider(double (*fn)(double)) { (void)fn; }
double vehdyn_air_density(double h) { (void)h; return 0.0; }
void vehdyn_cg_offset(double b[3]) { (void)b; }
double phys_earth_rate(void) { return 0.0; }
void phys_inertial_to_earth(double t, double M[3][3]) { (void)t; memset(M, 0, sizeof M[0]*3); }

int startrk_unit(int u) { (void)u; return 0; }
void startrk_command(int u, uint16_t w, double t) { (void)u;(void)w;(void)t; }
void startrk_read(int u, uint16_t w[3], double t) { (void)u;(void)t; w[0]=w[1]=w[2]=0; }
void startrk_hardware(int u, bool p, bool d, double t) { (void)u;(void)p;(void)d;(void)t; }
int startrk_save(double *b, int max) { (void)b;(void)max; return 0; }
void startrk_load(const double *b, int n, double t) { (void)b;(void)n;(void)t; }
void startrk_report(void) {}

void kuradar_panel(uint16_t w, double t) { (void)w;(void)t; }
void kuradar_read(uint16_t w[10], double t) { (void)w;(void)t; }
int kuradar_save(double *b, int max) { (void)b;(void)max; return 0; }
void kuradar_load(const double *b, int n, double t) { (void)b;(void)n;(void)t; }
void kuradar_report(void) {}

void landaids_tacan_gpc(int u, int gpc) { (void)u;(void)gpc; }
void landaids_tacan_command(int u, uint16_t c, uint16_t a) { (void)u;(void)c;(void)a; }
void landaids_tacan_glitch(int u, double d, double t) { (void)u;(void)d;(void)t; }
double landaids_ground_ft(double dflt) { return dflt; }
void landaids_mls(int u, uint16_t w[3]) { (void)u; w[0]=w[1]=w[2]=0; }
void landaids_tacan_ra(int u, uint16_t w[7]) { (void)u; for (int i=0;i<7;i++) w[i]=0; }
void landaids_init(void) {}

void adta_words(int u, uint16_t w[6]) { (void)u; for (int i=0;i<6;i++) w[i]=0; }
uint16_t adta_probe_bits(int k) { (void)k; return 0; }

int eiu_engine(int bus, uint32_t cmd) { (void)bus;(void)cmd; return 0; }
bool eiu_is_command(uint32_t cmd) { (void)cmd; return false; }
int eiu_read_words(int bus, uint32_t cmd, int armed) { (void)bus;(void)cmd;(void)armed; return 0; }
void eiu_command(int bus, uint32_t cmd, const uint16_t *w, int n, double t) { (void)bus;(void)cmd;(void)w;(void)n;(void)t; }
bool eiu_reply(int bus, uint32_t cmd, int n, uint16_t *out, double t) { (void)bus;(void)cmd;(void)n;(void)out;(void)t; return false; }
int eiu_save(double *b, int max) { (void)b;(void)max; return 0; }
void eiu_load(const double *b, int n, double t) { (void)b;(void)n;(void)t; }
void eiu_report(void) {}
double eiu_pc_percent(int e, double t) { (void)e;(void)t; return 0.0; }

bool mec_owns(int bus, uint32_t cmd) { (void)bus;(void)cmd; return false; }
int mec_words(uint32_t cmd) { (void)cmd; return 0; }
void mec_note_command(int bus, uint32_t cmd, double t) { (void)bus;(void)cmd;(void)t; }
void mec_command(int bus, uint32_t cmd, const uint16_t *w, int n, double t) { (void)bus;(void)cmd;(void)w;(void)n;(void)t; }
bool mec_armed(enum MecEvent e) { (void)e; return false; }
double mec_fired_at(enum MecEvent e) { (void)e; return -1.0; }
int mec_save(double *b, int max) { (void)b;(void)max; return 0; }
void mec_load(const double *b, int n, double t) { (void)b;(void)n;(void)t; }
void mec_report(void) {}

void valve_inputs(char m, int k, uint16_t *w, int n) { (void)m;(void)k;(void)w;(void)n; }
double valve_open_fraction(const char *name) { (void)name; return 0.0; }
void valve_set_output_source(uint16_t (*fn)(char, int, unsigned, unsigned)) { (void)fn; }
void valve_update(double t) { (void)t; }
int valve_save(double *b, int max) { (void)b;(void)max; return 0; }
void valve_load(const double *b, int n) { (void)b;(void)n; }
void valve_report(void) {}

bool lps_owns(int bus, uint32_t cmd) { (void)bus;(void)cmd; return false; }
void lps_note_command(uint32_t cmd) { (void)cmd; }
int lps_read_words(uint32_t cmd, int armed) { (void)cmd;(void)armed; return 0; }
bool lps_reply(uint32_t cmd, int n, uint16_t *out) { (void)cmd;(void)n;(void)out; return false; }
bool lps_is_transmit(uint32_t cmd) { (void)cmd; return false; }
int lps_transmit_words(uint32_t cmd) { (void)cmd; return 0; }
void lps_write(uint32_t cmd, const uint16_t *w, int n) { (void)cmd;(void)w;(void)n; }
void lps_open(int base) { (void)base; }
void lps_set_gmt_source(double (*fn)(void)) { (void)fn; }
int lps_save(double *b, int max) { (void)b;(void)max; return 0; }
void lps_load(const double *b, int n) { (void)b;(void)n; }
void lps_report(void) {}
int lps_test_queue(const char *p) { (void)p; return 0; }

JsonValue *json_parse(const char *t) { (void)t; return NULL; }
void json_free(JsonValue *v) { (void)v; }
JsonValue *json_obj_get(const JsonValue *v, const char *k) { (void)v;(void)k; return NULL; }
int json_arr_count(const JsonValue *v) { (void)v; return 0; }
JsonValue *json_arr_get(const JsonValue *v, int i) { (void)v;(void)i; return NULL; }
double json_as_number(const JsonValue *v, double d) { (void)v; return d; }
const char *json_as_string(const JsonValue *v, const char *d) { (void)v; return d; }
bool json_is_null_or_missing(const JsonValue *v) { return v == NULL; }

/* ------------------------------------------------------------------ */
/* scenario helpers                                                    */
static void readprint(int bus, uint32_t cmd, int n) {
    uint16_t w[64]; for (int i = 0; i < 64; i++) w[i] = 0xBEEF;
    int ok = mdmdev_reply(bus, cmd, n > 64 ? 64 : n, w, -1.0);
    printf("R bus=%d cmd=%05x n=%d ok=%d w=", bus, cmd, n, ok);
    for (int i = 0; i < n; i++) printf(" %04x", w[i]);
    printf("\n");
}
static void writecmd(int bus, uint32_t cmd, const uint16_t *w, int n, double us) {
    mdmdev_output(bus, cmd, w, n, us);
}
static void w1(int bus, uint32_t cmd, uint16_t v, double us) { writecmd(bus, cmd, &v, 1, us); }
/* mode-8 write command: card, channel 0-15, set (top bit) or reset, count */
static uint32_t wcmd(uint32_t iua, unsigned card, unsigned ch, int set, unsigned n) {
    return (iua << 19) | (8u << 14) | (card << 10) | (((set ? 0x10u : 0u) | ch) << 5) | (n - 1u);
}

static void dsc_send(int port, const uint8_t *b, int n) {
    struct sockaddr_in to = {0};
    to.sin_family = AF_INET;
    to.sin_addr.s_addr = inet_addr("239.255.1.1");
    to.sin_port = htons((uint16_t)port);
    sendto(140, b, (size_t)n, 0, (struct sockaddr *)&to, sizeof to);
}
static void dsc_set(int port, int reg, uint32_t mask) {
    uint8_t b[8] = { 0,1, 0,(uint8_t)reg, (uint8_t)(mask>>24),(uint8_t)(mask>>16),(uint8_t)(mask>>8),(uint8_t)mask };
    dsc_send(port, b, 8);
}
static void dsc_reset(int port, int reg, uint32_t mask) {
    uint8_t b[8] = { 0,2, 0,(uint8_t)reg, (uint8_t)(mask>>24),(uint8_t)(mask>>16),(uint8_t)(mask>>8),(uint8_t)mask };
    dsc_send(port, b, 8);
}
static void dsc_show(Discretes *d, const char *tag) {
    printf("%s A=%08x B=%08x OUT=%08x FV=%08x CF=%08x drA=%08x drB=%08x gen=%u msg=%lu\n",
           tag, discretes_value(d, DISCRETES_REG_A), discretes_value(d, DISCRETES_REG_B),
           discretes_value(d, DISCRETES_REG_OUT), discretes_value(d, DISCRETES_REG_FAILVOTE),
           discretes_value(d, DISCRETES_REG_CFAIL),
           discretes_driven_mask(d, DISCRETES_REG_A), discretes_driven_mask(d, DISCRETES_REG_B),
           discretes_generation(d), discretes_message_count(d));
}

/* ------------------------------------------------------------------ */
/* mdm scenarios (headless: vehdyn off, siblings zeroed)               */
static void sc_hfe(void) {
    for (int bus = 20; bus <= 23; bus++) {
        readprint(bus, FF(0x082E8), 36);       /* HFE_FF_READ  */
        readprint(bus, FF(0x082C5), 21);       /* MFE_FF_READ  */
    }
    for (int bus = 14; bus <= 17; bus++) {
        readprint(bus, FA(0x0836E), 54);       /* HFE_FA_READ  */
        readprint(bus, FA(0x082A5), 34);       /* MFE_FA_READ  */
    }
    readprint(16, FA(0x25A40), 1);             /* PC_FA_READ  FA3 */
    readprint(17, FA(0x25A40), 1);             /*            FA4  */
    readprint(15, FA(0x25A40), 1);             /* FA2: unanswered */
    readprint(20, FF(0x26C05), 6);             /* ADTA_READ (sibling zeros)   */
    readprint(20, FF(0x26C22), 3);             /* MLS_READ                      */
    readprint(20, FF(0x24006), 7);             /* TACAN_RA_READ                 */
    readprint(20, FF(0x24C69), 10);            /* RR_READ (unanswered)          */
    readprint(20, FF(0x24C42), 3);             /* STU_READ (no tracker)         */
    readprint(18, FF(0x082E8), 36);            /* bus 18: not an MDM            */
    readprint(20, FF(0x082E8), 0);             /* n=0                           */
}

static void sc_imu(void) {
    uint16_t c1[2] = { 0x3456u, 0x8400u };     /* hi gain + slew X+ bit         */
    w1(20, FF(0x20C01), 0x3456, -1.0);         /* one word: cmd2 kept at 0      */
    readprint(20, FF(0x24C0D), 14);
    uint16_t c2[2] = { 0x3456u, 0x8400u };
    writecmd(20, FF(0x20C01), c2, 2, -1.0);
    readprint(20, FF(0x24C0D), 14);
    readprint(20, FF(0x24C0D), 20);            /* words past 14 are zero        */
    writecmd(21, FF(0x20C01), c1, 2, -1.0);
    writecmd(22, FF(0x20C01), c1, 2, -1.0);
    for (int bus = 20; bus <= 22; bus++) readprint(bus, FF(0x27C00), 1);
    readprint(23, FF(0x27C00), 1);             /* u4: unanswered                */
    for (int bus = 20; bus <= 22; bus++) readprint(bus, FF(0x082E8), 36);
    readprint(20, FA(0x24C0D), 14);            /* IUA mix: FA bus, FF cmd       */
}

static void sc_jets(void) {
    const uint32_t FFB = 0x23600u, FAA = 0x22A00u;   /* set chan on card13/card10 */
    readprint(20, FF(0x082E8), 36);
    w1(20, FF(FFB), 0xF000, 0.0);
    readprint(20, FF(0x082E8), 6);                   /* words 3,5: pc lag, drv on */
    mdmdev_test_clock_us(20000.0);
    readprint(20, FF(0x082E8), 6);
    w1(20, FF(0x23601), 0x0F00, 25000.0);            /* +jet2-4 bits, multi-word  */
    readprint(20, FF(0x082E8), 6);
    mdmdev_test_clock_us(27000.0);
    readprint(20, FF(0x082E8), 6);
    w1(20, FF(FFB), 0xF000, 40000.0);                /* RESET same word           */
    readprint(20, FF(0x082E8), 6);
    mdmdev_test_clock_us(79999.0);
    readprint(20, FF(0x082E8), 6);                   /* off lag still held        */
    mdmdev_test_clock_us(80000.0);
    readprint(20, FF(0x082E8), 6);
    w1(20, FF(0x21400), 0xF000, 80000.0);            /* card 5 = A bits: ignored  */
    readprint(20, FF(0x082E8), 6);
    w1(14, FA(FAA), 0xFF00, 80000.0);                /* FA1 jets 1-8              */
    readprint(14, FA(0x0836E), 23);                  /* word 21 = pc | 0x00E0     */
    w1(14, FA(0x22A11), 0x00C0, 80000.0);            /* FA card10 ch0+1: mask 2-3 */
    readprint(14, FA(0x0836E), 23);
    mdmdev_test_clock_us(130000.0);
    readprint(14, FA(0x0836E), 23);
    w1(14, FA(FAA), 0xFF00, 130000.0);               /* reset                     */
    readprint(14, FA(0x0836E), 23);
    /* PC_OFF_LAG edge: a true RESET (chan bit 0x10 clear), sample at
       off+39999.5us (glow held) and off+40000.0us (glow gone exactly) */
    w1(14, FA(0x22800), 0xFF00, 130000.0);           /* FA1 jets RESET            */
    mdmdev_test_clock_us(169999.5);
    readprint(14, FA(0x0836E), 23);                  /* word 21: pc glow < 40000  */
    mdmdev_test_clock_us(170000.0);
    readprint(14, FA(0x0836E), 23);                  /* word 21: gone at 40000    */
}

static void sc_readback(void) {
    struct { uint32_t cmd; uint16_t v; } ws[] = {
        { wcmd(10, 5, 0, 1, 1), 0x1234 },   { wcmd(10, 13, 0, 1, 1), 0xF0F0 },
        { wcmd(10, 2, 0, 1, 1), 0x0606 },   { wcmd(10, 10, 0, 1, 1), 0x4444 },
        { wcmd(10, 2, 1, 1, 1), 0x1100 },   { wcmd(10, 2, 2, 1, 1), 0x0011 },
        { wcmd(10, 5, 1, 1, 1), 0x8000 },   { wcmd(10, 10, 1, 1, 1), 0x2000 },
        { wcmd(10, 10, 2, 1, 1), 0x0800 },  { wcmd(10, 10, 0, 0, 1), 0x0044 },
    };
    for (size_t i = 0; i < sizeof ws / sizeof ws[0]; i++) w1(20, ws[i].cmd, ws[i].v, -1.0);
    readprint(20, FF(0x08543), 4);
    readprint(20, FF(0x08583), 4);
    readprint(20, FF(0x085C3), 4);
    readprint(20, FF(0x08601), 1);
    readprint(20, FF(0x083EA), 12);
    readprint(21, FF(0x08543), 4);                   /* FF2: nothing written      */
    struct { uint32_t cmd; uint16_t v; } aw[] = {
        { wcmd(12, 2, 0, 1, 1), 0xAAAA },  { wcmd(12, 2, 1, 1, 1), 0xBBBB },
        { wcmd(12, 7, 0, 1, 1), 0xCCCC },  { wcmd(12, 7, 1, 1, 1), 0xDDDD },
        { wcmd(12, 7, 2, 1, 1), 0xEEEE },  { wcmd(12, 10, 0, 1, 1), 0x1111 },
        { wcmd(12, 10, 1, 1, 1), 0x2222 }, { wcmd(12, 12, 0, 1, 1), 0x3333 },
        { wcmd(12, 12, 1, 1, 1), 0x4444 }, { wcmd(12, 12, 2, 1, 1), 0x5555 },
        { wcmd(12, 15, 0, 1, 1), 0x6666 }, { wcmd(12, 15, 1, 1, 1), 0x7777 },
        { wcmd(12, 15, 2, 1, 1), 0x8888 },
    };
    for (size_t i = 0; i < sizeof aw / sizeof aw[0]; i++) w1(14, aw[i].cmd, aw[i].v, -1.0);
    readprint(14, FA(0x08545), 6);
    readprint(14, FA(0x085CB), 12);
    readprint(14, FA(0x08707), 8);
    readprint(14, FA(0x087C3), 4);
    readprint(14, FA(0x085CB), 20);                  /* past len: zeros           */
}

static void crew_dg(int unit, int op, int type, int card, int ch, const uint16_t *vals, int n) {
    uint8_t b[64];
    if (8 + 2 * n > 64) return;
    b[0] = 0; b[1] = (uint8_t)op; b[2] = 0; b[3] = (uint8_t)type;
    b[4] = (uint8_t)card; b[5] = (uint8_t)ch;
    b[6] = (uint8_t)(n >> 8); b[7] = (uint8_t)n;
    for (int i = 0; i < n; i++) { b[8 + 2 * i] = (uint8_t)(vals[i] >> 8); b[9 + 2 * i] = (uint8_t)vals[i]; }
    int port = 16900 + 100 + unit - 1;
    dsc_send(port, b, 8 + 2 * n);
}

static void sc_crew(int enabled) {
    mdmdev_crew_open(16900);
    readprint(21, FF(0x082E8), 36);                  /* before any contact        */
    uint16_t v8 = 0x0008, v2 = 0x0300, v3 = 0x0040, v4 = 0x1234;
    crew_dg(2, 1, 2, 4, 0, &v8, 1);                  /* SET DIH card4 ch0         */
    crew_dg(1, 1, 1, 15, 0, &v3, 1);                 /* SET DIL card15 ch0        */
    crew_dg(6, 1, 2, 3, 1, &v2, 1);                  /* FA2 OMS ENG               */
    readprint(21, FF(0x082E8), 36);
    readprint(20, FF(0x082C5), 21);                  /* MFE carries the same 13   */
    readprint(15, FA(0x0836E), 54);                  /* FA2 word 19               */
    v4 = 0x9999; crew_dg(2, 4, 2, 4, 0, &v4, 1);     /* VALUE replaces            */
    readprint(21, FF(0x082E8), 36);
    crew_dg(2, 2, 2, 4, 0, &v8, 1);                  /* RESET                     */
    readprint(21, FF(0x082E8), 36);
    crew_dg(2, 1, 4, 4, 0, &v8, 1);                  /* DOH type: ignored         */
    readprint(21, FF(0x082E8), 36);
    crew_dg(9, 1, 2, 4, 0, &v8, 1);                  /* unit 9 out of range       */
    uint16_t aid[8] = { 1, -2, 3, -4, 5, -6, 7, -8 };
    crew_dg(1, 4, 6, 1, 0, aid, 8);                  /* RHC card 1                */
    uint16_t aid7[7] = { 100, 200, -300, 400, -500, 600, -700 };
    crew_dg(1, 4, 6, 14, 0, aid7, 7);                /* RHC card 14               */
    readprint(20, FF(0x082E8), 36);
    uint8_t junk[4] = { 0, 1, 0, 2 };
    dsc_send(16900 + 100, junk, 4);                  /* short datagram            */
    crew_dg(1, 1, 2, 9, 2, &v8, 1);                  /* TACAN GPC contact         */
    readprint(20, FF(0x082E8), 36);
    if (enabled) {
        w1(20, FF(0x23600), 0xF000, -1.0);           /* ff write -> DOH publish   */
        w1(20, FF(0x20400), 0x0001, -1.0);           /* card 2: lamp             */
    }
    readprint(21, FF(0x082E8), 36);
}

static void crew_raw(int unit, const uint8_t *b, int n) { dsc_send(16900 + 100 + unit - 1, b, n); }
static void dg_t(int unit, int op, int type, int card, int ch, int cnt) {
    uint8_t b[12] = { 0,(uint8_t)op, 0,(uint8_t)type,(uint8_t)card,(uint8_t)ch, (uint8_t)(cnt >> 8),(uint8_t)cnt,
                      0,1, 0,2 };
    crew_raw(unit, b, 8 + 2 * cnt);
}
static void sc_crewtypes(void) {
    mdmdev_crew_open(16900);          /* device model OFF: crewHeard gates all answers */
    uint8_t short4[4] = { 0,4, 0,7 }; crew_raw(1, short4, 4);       /* len<8            */
    readprint(20, FF(0x082E8), 36);
    dg_t(1, 4, 7, 3, 2, 1);                                        /* STU: no tracker  */
    readprint(20, FF(0x082E8), 36);
    dg_t(1, 4, 9, 0, 0, 1);                                         /* KU on FF1: k!=3  */
    readprint(20, FF(0x082E8), 36);
    dg_t(1, 4, 11, 0, 0, 1);                                        /* APDS: cnt<2      */
    readprint(20, FF(0x082E8), 36);
    dg_t(1, 4, 12, 0, 0, 1);                                        /* BRK: cnt<2       */
    readprint(20, FF(0x082E8), 36);
    dg_t(1, 1, 2, 4, 0, 1);                                         /* op SET type2: latches */
    readprint(20, FF(0x082E8), 36);
    dg_t(1, 4, 6, 1, 0, 2);                                         /* AID value 2 ch   */
    dg_t(3, 4, 9, 0, 0, 1);                                         /* KU on FF3: heard */
    dg_t(1, 4, 8, 0, 0, 1);                                         /* HW               */
    dg_t(1, 4, 11, 0, 0, 2);                                        /* APDS 2 words     */
    dg_t(1, 4, 12, 0, 0, 2);                                        /* BRK 2 words      */
    dg_t(1, 3, 4, 1, 7, 1);                                         /* op VALUE type4 DOH: ignored */
    readprint(20, FF(0x082E8), 36);                                  /* aid words 21-22  */
    dg_t(3, 1, 2, 4, 1, 1);
    readprint(22, FF(0x082E8), 36);
    mdmdev_report();
}

static void sc_uplink(void) {
    mdmdev_crew_open(16900);                           /* binds the uplink socket  */
    readprint(20, FF(0x26420), 1);                   /* no ground yet: unanswered */
    uint8_t hello[6] = { 'U','P','L','1', 0, 0 };
    dsc_send(16900 + 99, hello, 6);
    readprint(20, FF(0x26420), 1);                   /* NSP1 powered              */
    readprint(21, FF(0x26420), 1);                   /* NSP1 read on FF2: 0       */
    readprint(20, FF(0x27020), 1);
    readprint(20, FF(0x25000), 1);
    uint8_t buf[6 + 6 * 3] = { 'U','P','L','1', 0, 3 };
    for (int i = 0; i < 18; i++) buf[6 + i] = (uint8_t)(0xA0 + i);
    dsc_send(16900 + 99, buf, 6 + 18);
    buf[5] = 1; buf[6] = 'B';
    dsc_send(16900 + 99, buf, 12);
    uint8_t bad[8] = { 'X','P','L','1', 0, 1, 0, 0 };
    dsc_send(16900 + 99, bad, 8);                    /* bad magic                 */
    readprint(20, FF(0x26C7F), 32);                  /* first buffer              */
    readprint(20, FF(0x26C7F), 32);                  /* second                    */
    readprint(20, FF(0x26C7F), 32);                  /* empty: zeros, DATA off    */
    readprint(21, FF(0x26C7F), 32);                  /* FF2: NSP2 no data         */
    readprint(18, FF(0x26420), 1);                   /* not an MDM bus            */
}

static void sc_gps(void) {
    uint16_t m1[32] = {0};
    m1[0] = 0xAAAA; m1[1] = 0x4000u | 0x2000u | 0x0080u | 0x0001u;  /* INIT + asks */
    writecmd(20, FF(0x22C5F), m1, 32, -1.0);
    readprint(20, FF(0x26C5F), 32);                  /* vehdyn off: unanswered    */
    m1[1] = 0x8000;                                   /* NAV                      */
    writecmd(20, FF(0x22C5F), m1, 32, -1.0);
    m1[0] = 0xBBBB;                                   /* message 3: no mode change */
    writecmd(21, FF(0x22C5F), m1, 2, -1.0);
    readprint(21, FF(0x26C5F), 32);
    readprint(23, FF(0x26C5F), 32);                   /* u4: never answered        */
    writecmd(20, FF(0x22C5F), m1, 1, -1.0);           /* n<2: nothing acted on     */
}

static void sc_downlink(void) {
    mdmdev_crew_open(16900);
    uint32_t pcmmu = (3u << 21) | (5u << 17);
    uint32_t other = (2u << 21) | (5u << 17);
    uint32_t tb0 = (0u << 14);
    mdmdev_downlist_tap(1, 1, other | tb0, 1000.0);   /* not the PCMMU           */
    mdmdev_downlist_tap(1, 0, 0x1111, 1000.0);        /* word with no write armed */
    mdmdev_downlist_tap(1, 1, pcmmu | tb0 | (4u - 1u), 1000.0);   /* tb0 off0 x4  */
    mdmdev_downlist_tap(1, 0, 0x1111, 1000.0);
    mdmdev_downlist_tap(1, 0, 0x2222, 1000.0);
    mdmdev_downlist_tap(1, 0, 0x3333, 1000.0);
    mdmdev_downlist_tap(1, 0, 0x4444, 1000.0);
    mdmdev_downlist_tap(1, 0, 0x5555, 1000.0);        /* past the write count     */
    mdmdev_downlist_tap(1, 1, pcmmu | tb0 | (5u << 5) | 1u, 1000.0); /* off5 x2    */
    mdmdev_downlist_tap(1, 0, 0x6666, 1000.0);
    mdmdev_downlist_tap(1, 0, 0x7777, 1000.0);
    mdmdev_downlist_tap(1, 1, (3u << 21) | (0xFu << 17) | tb0 | (6u - 1u), 2000.0); /* EOM */
    mdmdev_downlist_tap(1, 1, (3u << 21) | (0xEu << 17) | tb0 | (2u - 1u), 2500.0); /* EOM2, op 1110 */
    uint32_t tb2 = (2u << 14);
    mdmdev_downlist_tap(2, 1, pcmmu | tb2, 1000.0);   /* gpc2, toggle buffer 2    */
    mdmdev_downlist_tap(2, 0, 0xAAAA, 1000.0);
    mdmdev_downlist_tap(2, 1, (3u << 21) | (0xFu << 17) | tb2 | (1u - 1u), 3000.0);
    mdmdev_downlist_tap(0, 1, pcmmu, 1000.0);         /* gpc out of range         */
    mdmdev_downlist_tap(6, 1, pcmmu, 1000.0);
    mdmdev_downlist_tap(1, 1, (3u << 21) | (0xFu << 17) | (300u << 5), 4000.0); /* n>hi clip? n=off+1=301>DL_MAX? */
    mdmdev_report();
}

static void sc_fcrelay(void) {
    mdmdev_crew_open(16900);
    uint32_t meds = (15u << 19) | (1u << 18) | 0x3FFFu;  /* IUA 15, bit 18 set  */
    uint16_t w[4] = { 1, 2, 3, 4 };
    writecmd(20, meds, w, 4, -1.0);                    /* first send              */
    writecmd(20, meds, w, 4, -1.0);                    /* identical: suppressed   */
    w[3] = 5;
    writecmd(20, meds, w, 4, -1.0);                    /* changed: sent           */
    writecmd(24, meds, w, 4, -1.0);                    /* fc5: out of range       */
    uint16_t big[33]; memset(big, 0, sizeof big);
    writecmd(21, meds, big, 33, -1.0);                 /* n>32: dropped           */
    for (int i = 0; i < 50; i++) writecmd(20, meds, w, 4, -1.0);  /* refresh due */
    uint32_t meds2 = meds ^ 0x10u;                     /* a second slot           */
    writecmd(20, meds2, w, 4, -1.0);
    writecmd(20, meds, w, 4, 900000.0);                /* clock-paced send        */
    mdmdev_report();
}

static void sc_dec(void) {
    uint16_t w4[4] = { 0x1111, 0x2222, 0x3333, 0x4444 };
    uint16_t w1v[1] = { 0xFFFF };
    writecmd(20, wcmd(10, 2, 0, 1, 1), w1v, 1, -1.0);            /* ch0 set all    */
    writecmd(20, wcmd(10, 2, 0, 0, 1), (const uint16_t[]){0x0FFF}, 1, -1.0); /* reset complement */
    writecmd(20, wcmd(10, 2, 14, 1, 4), w4, 4, -1.0);            /* ch14..17: 16,17 clip */
    readprint(20, FF(0x083EA), 12);       /* shows o[2][0..2]                   */
    readprint(20, FF(0x08583), 4);        /* o[13][0], o[2][0]                  */
    uint16_t aod[2] = { 0x0102, 0x0304 };
    writecmd(20, wcmd(10, 8, 7, 1, 2), aod, 2, -1.0);            /* AOD card 8 ch7 */
    readprint(20, FF(0x082E8), 36);
    writecmd(14, wcmd(12, 4, 3, 1, 2), aod, 2, -1.0);            /* FA AOD card 4  */
    readprint(14, FA(0x0836E), 54);
    readprint(20, FA(0x0836E), 54);       /* FF bus with FA cmd: unanswered      */
}

static void sc_modes(void) {
    readprint(20, FF(0x082E8), 36);       /* device model OFF: unanswered        */
    mdmdev_crew_open(16900);
    readprint(20, FF(0x082E8), 36);       /* crew open but unheard: still none   */
    uint16_t v = 0x0200;
    crew_dg(3, 1, 2, 12, 1, &v, 1);
    readprint(22, FF(0x082E8), 36);       /* contact only                        */
    readprint(22, FF(0x082C5), 21);       /* MFE at word 8                       */
    readprint(15, FA(0x0836E), 54);       /* FA: no contact: unanswered          */
    uint16_t fv = 0x0080;
    crew_dg(6, 1, 2, 3, 0, &fv, 1);
    readprint(15, FA(0x0836E), 54);       /* FA2 contact at word 18              */
    uint16_t aid[8] = { 9, 8, 7, 6, 5, 4, 3, 2 };
    crew_dg(2, 4, 6, 1, 0, aid, 8);
    readprint(21, FF(0x082E8), 36);       /* off-model aid words 21-28           */
    mdmdev_report();
}

static void sc_report(void) {
    readprint(20, FF(0x082E8), 36);
    readprint(14, FA(0x0836E), 54);
    uint16_t c[2] = { 1, 0x8000 };
    writecmd(20, FF(0x20C01), c, 2, -1.0);
    readprint(20, FF(0x24C0D), 14);
    uint16_t m1[32] = {0}; m1[0] = 0xAAAA; m1[1] = 0x8000;
    writecmd(20, FF(0x22C5F), m1, 32, -1.0);
    readprint(20, FF(0x26C5F), 32);
    w1(20, FF(0x23600), 0xF000, 0.0);
    mdmdev_report();
}

/* ------------------------------------------------------------------ */
/* discretes scenarios                                                 */
static void sc_dsc_wire(void) {
    for (int src = 0; src <= 6; src++)
        for (int rd = 0; rd <= 6; rd++) {
            uint32_t m = 0x00000888u | (uint32_t)((src * 7 + rd) & 1 ? 0x00400000u : 0x10000000u);
            printf("ROT %d>%d %08x -> %08x\n", src, rd, m, discretes_rotate_out(src, rd, m));
        }
    for (unsigned c = 0; c < 16; c++)
        printf("CODE %u %s\n", c, discretes_sync_code_name(c));
    Discretes *d = discretes_create(3);
    printf("NEW enabled=%d gpc=%d code=%u\n", discretes_enabled(d), discretes_gpc_id(d),
           discretes_sync_code_out(d));
    printf("VAL nul dA=%08x msg=%lu gen=%u ageA0=%.1f\n",
           discretes_driven_mask(d, DISCRETES_REG_A), discretes_message_count(d),
           discretes_generation(d), discretes_bit_age(d, DISCRETES_REG_A, 0));
    discretes_free(d);
    discretes_free(NULL);
    printf("NULL A=%08x en=%d id=%d code=%u msg=%lu gen=%u\n",
           discretes_value(NULL, 1), discretes_enabled(NULL), discretes_gpc_id(NULL),
           discretes_sync_code_out(NULL), discretes_message_count(NULL),
           discretes_generation(NULL));
    discretes_poll(NULL);
    if (discretes_poll_one(NULL)) printf("BAD\n");
    discretes_apply_external(NULL, 1, 1, true);
    discretes_apply_external_pair(NULL, 1, 1, 1);
    discretes_publish(NULL, 1, 1, true);
    discretes_set_canonical(NULL, 1, 1);
    discretes_publish_out(NULL, 0, 1);
    discretes_publish_failvote(NULL, 1);
    discretes_publish_cfail(NULL, true);
    printf("NULLSAFE ok\n");
}

static void sc_dsc_port(void) {
    printf("BASE %d OFF %d\n", yagpc_port_base(), YAGPC_DISCRETES_OFFSET);
}

static void sc_dsc_bus(void) {
    Discretes *d3 = discretes_create(3), *d4 = discretes_create(4);
    const int P3 = 16900 + 80 + 3, P4 = 16900 + 80 + 4;
    dsc_show(d3, "INIT");
    discretes_publish(d3, DISCRETES_REG_A, 0x00000040u, true);   /* own MM2 READY */
    discretes_poll_one(d3);
    dsc_show(d3, "SELF");
    printf("AGE self=%.3f never=%.1f\n", discretes_bit_age(d3, DISCRETES_REG_A, 25),
           discretes_bit_age(d3, DISCRETES_REG_A, 26));
    dsc_set(P3, DISCRETES_REG_A, 0x80000000u);          /* external HALT (bit 0)  */
    dsc_reset(P3, DISCRETES_REG_A, 0x00000002u);        /* nothing set to clear   */
    discretes_poll_one(d3);                             /* one datagram only      */
    dsc_show(d3, "EXT1");
    discretes_poll_one(d3);
    dsc_show(d3, "EXT2");
    printf("AGE halt=%.3f\n", discretes_bit_age(d3, DISCRETES_REG_A, 0));
    discretes_set_canonical(d3, DISCRETES_REG_B, 0xDEADBEEF);
    dsc_send(P3, (const uint8_t *)"\x00\x03\x00\x02\x00\x00\x00\x00", 8);  /* REQUEST B */
    discretes_poll_one(d3);                             /* own VALUE: ignored     */
    dsc_show(d3, "REQ");
    dsc_send(P3, (const uint8_t *)"\x00\x04\x00\x01\x80\x00\x00\x00", 8);  /* VALUE A: ignored */
    dsc_send(P3, (const uint8_t *)"\x00\x09\x00\x01\x80\x00\x00\x00", 8);  /* op 9: ignored    */
    dsc_send(P3, (const uint8_t *)"\x00\x01\x00\x63\x80\x00\x00\x00", 8);  /* reg 99: ignored  */
    dsc_send(P3, (const uint8_t *)"\x00\x01\x00\x01", 4);                  /* short: ignored   */
    dsc_send(P3, (const uint8_t *)"\x00\x01\x00\x03\x80\x00\x00\x00", 8);  /* SET OUT: ignored */
    dsc_send(P3, (const uint8_t *)"\x00\x01\x00\x04\x10\x00\x00\x00", 8);  /* SET FV: ignored  */
    while (discretes_poll_one(d3)) {}
    dsc_show(d3, "GUARD");
    discretes_set_local_wired(d3, DISCRETES_REG_A, 0x00800000u);
    dsc_set(P3, DISCRETES_REG_A, 0x00800001u);          /* wired bit + bit 31       */
    discretes_poll_one(d3);
    dsc_show(d3, "WIRED");
    discretes_apply_external(d4, DISCRETES_REG_A, 0x00000004u, true);   /* d4 RUN   */
    discretes_apply_external_pair(d4, DISCRETES_REG_A, 0x08000000u, 0x00000004u);
    dsc_show(d4, "PAIR");
    uint32_t out0 = 0x00000888u;
    discretes_publish_out(d3, 0, out0);                 /* null 111               */
    dsc_show(d3, "OUT1");
    discretes_publish_out(d3, out0, 0x00000880u);       /* SVC 100                */
    dsc_show(d3, "OUT2");
    discretes_publish_out(d3, 0x00000880u, 0x00000880u);/* no change              */
    dsc_show(d3, "OUT3");
    while (discretes_poll_one(d3)) {}                   /* own OUT loopback: gone */
    dsc_show(d3, "OUTLB");
    discretes_publish_failvote(d3, 0x1FFu);             /* masked to 0x1F         */
    discretes_publish_failvote(d3, 0x1Fu);              /* no-op                  */
    discretes_publish_failvote(d3, 0x07u);
    discretes_publish_cfail(d3, true);
    discretes_publish_cfail(d3, true);
    discretes_publish_cfail(d3, false);
    dsc_show(d3, "FAILV");
    /* staleness: 32 poll_ones per 0.1 s of fake clock, stale at 1.5 s */
    discretes_publish_to(d4, 3, DISCRETES_REG_A, 0x00000100u, true);
    while (discretes_poll_one(d3)) {}
    dsc_show(d3, "FRESH");
    for (int tick = 0; tick < 40; tick++) {   /* attentive clamps +0.05/sample */
        g_now += 0.1;
        for (int i = 0; i < 32; i++) discretes_poll_one(d3);
        if (tick == 29 || tick == 39) {
            char tag[32]; snprintf(tag, sizeof tag, "STALE t=%d", tick);
            dsc_show(d3, tag);
        }
    }
    printf("AGE halt=%.3f stby=%.3f\n", discretes_bit_age(d3, DISCRETES_REG_A, 0),
           discretes_bit_age(d3, DISCRETES_REG_A, 20));
    /* the batched poll(): gate every 32 calls + 250 us */
    for (int i = 0; i < 40; i++) discretes_poll(d3);    /* clock now > lastPoll   */
    dsc_set(P3, DISCRETES_REG_A, 0x00000100u);
    dsc_set(P3, DISCRETES_REG_A, 0x00000200u);
    dsc_set(P3, DISCRETES_REG_A, 0x00000400u);
    for (int i = 0; i < 33; i++) { g_now += 0.001; discretes_poll(d3); }
    dsc_show(d3, "BATCH");
    /* exact staleness boundary on a fresh instance: run the attentive clock
       118 ticks on the +0.05 grid, stamp there, then 30 more ticks -- the
       double-precision age is then EXACTLY 1.5 s (== staleSec): fresh under
       the stock `<=`, stale under `<`; one more tick is stale under both */
    Discretes *d5 = discretes_create(5);
    g_now = 500.0;
    for (int tick = 0; tick < 118; tick++) {
        g_now += 0.05;
        for (int i = 0; i < 32; i++) discretes_poll_one(d5);
    }
    discretes_apply_external(d5, DISCRETES_REG_A, 0x80000000u, true);
    for (int tick = 0; tick < 30; tick++) {
        g_now += 0.05;
        for (int i = 0; i < 32; i++) discretes_poll_one(d5);
    }
    dsc_show(d5, "EDGE");                            /* age == 1.5: bit 31 driven */
    printf("AGE edge=%.3f past_would_be=%.3f\n", discretes_bit_age(d5, DISCRETES_REG_A, 0),
           discretes_bit_age(d5, DISCRETES_REG_A, 1));
    g_now += 0.05;
    for (int i = 0; i < 32; i++) discretes_poll_one(d5);
    dsc_show(d5, "PAST");                            /* 1.55 > 1.5: reverted */
    discretes_free(d3); discretes_free(d4); discretes_free(d5);
}

static void sc_dsc_hist(void) {
    Discretes *d3 = discretes_create(3), *d4 = discretes_create(4);
    const int P4 = 16900 + 80 + 4;
    discretes_note_sim_us(d3, 1234567.0);
    discretes_publish_out(d3, 0, 0x00000888u);          /* null 111 */
    discretes_publish_out(d3, 0x888u, 0x880u);          /* SVC      */
    discretes_publish_out(d3, 0x880u, 0x0u);            /* dead     */
    printf("CODE out=%u\n", discretes_sync_code_out(d3));
    discretes_publish_to(d4, 3, DISCRETES_REG_A, 0x00000808u, true); /* N+1 STBY+SYNC */
    discretes_poll_one(d3);
    discretes_publish_to(d4, 3, DISCRETES_REG_A, 0x00000800u, false); /* drop STBY     */
    discretes_poll_one(d3);
    discretes_note_io_done(d3, 7, false);
    discretes_note_io_done(d3, 7, true);
    discretes_note_io_done(d3, 300, false);             /* bce out of range       */
    discretes_note_svc(d3, 0x12345678u, 0x01ABCu, 0x004200FFu);
    g_now += 0.25;
    for (int i = 0; i < 32; i++) discretes_poll_one(d3);
    discretes_dump_history(d3, "sync failure");
    discretes_dump_history(d4, "other");
    discretes_note_svc(NULL, 1, 2, 3);
    discretes_note_io_done(NULL, 1, false);
    discretes_note_read(d3, 0xABCD);                    /* reads off: no record   */
    discretes_free(d3); discretes_free(d4);
}

/* ------------------------------------------------------------------ */
int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc < 2) { fprintf(stderr, "usage: %s <scenario>\n", argv[0]); return 2; }
    const char *s = argv[1];
    if (!strcmp(s, "hfe") || !strcmp(s, "imu") || !strcmp(s, "jets") ||
        !strcmp(s, "readback") || !strcmp(s, "uplink") || !strcmp(s, "gps") ||
        !strcmp(s, "downlink") || !strcmp(s, "fcrelay") || !strcmp(s, "dec") ||
        !strcmp(s, "report")) {
        setenv("YAGPC_MDM_DEVICES", "1", 1);
    }
    if      (!strcmp(s, "hfe")) sc_hfe();
    else if (!strcmp(s, "imu")) sc_imu();
    else if (!strcmp(s, "jets")) sc_jets();
    else if (!strcmp(s, "readback")) sc_readback();
    else if (!strcmp(s, "crew")) { setenv("YAGPC_MDM_DEVICES", "1", 1); sc_crew(1); }
    else if (!strcmp(s, "uplink")) sc_uplink();
    else if (!strcmp(s, "gps")) sc_gps();
    else if (!strcmp(s, "downlink")) sc_downlink();
    else if (!strcmp(s, "fcrelay")) sc_fcrelay();
    else if (!strcmp(s, "dec")) sc_dec();
    else if (!strcmp(s, "modes")) sc_modes();
    else if (!strcmp(s, "crewtypes")) sc_crewtypes();
    else if (!strcmp(s, "report")) sc_report();
    else if (!strcmp(s, "dsc_wire")) sc_dsc_wire();
    else if (!strcmp(s, "dsc_port")) sc_dsc_port();
    else if (!strcmp(s, "dsc_port_bad")) { setenv("NSTS_BUS_PORT_BASE", "nope", 1); sc_dsc_port(); }
    else if (!strcmp(s, "dsc_port_ok")) { setenv("NSTS_BUS_PORT_BASE", "17000", 1); sc_dsc_port(); }
    else if (!strcmp(s, "dsc_bus")) { setenv("NSTS_BUS_PORT_BASE", "16900", 1); sc_dsc_bus(); }
    else if (!strcmp(s, "dsc_hist")) {
        setenv("NSTS_BUS_PORT_BASE", "16900", 1);
        setenv("YAGPC_SYNC_HISTORY", "16", 1);
        setenv("YAGPC_SYNCTRACE", "1", 1);
        sc_dsc_hist();
    }
    else { fprintf(stderr, "unknown scenario %s\n", s); return 2; }
    fflush(stdout);
    return 0;
}

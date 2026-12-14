/* probe.c — stock-C oracle for the ADTA tier (RAGC #48 row 13, batch sw-150).
 *
 * argv[1] selects a scenario; every scenario is self-contained and prints its
 * own input lines, so the goldens are fully self-describing.  Doubles print as
 * raw IEEE-754 bits in 16 hex digits (no shared printf formatting); u16 words
 * print as 04x.  adtaair.c is compiled VERBATIM; the five vehdyn_* reads it
 * makes are stubbed here from scenario constants (the Rust port passes the
 * same values as its AirData/probe arguments).  Table release is selected by
 * the real YAGPC_ADTA_RELEASE env through stock envcache.c.
 */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "adtaair.h"
#include "adtatables.h"
#include "adtatables30.h"
#include "startable.h"
#include "vehdyn.h"

/* ---- stubbed vehdyn seam (values set per scenario below) ---- */
static bool g_en;
static double g_p, g_mach, g_alpha, g_beta, g_q, g_wheel, g_gear, g_pos[2];

bool vehdyn_enabled(void) { return g_en; }
bool vehdyn_air_data(double *p, double *m, double *a, double *b, double *q) {
    *p = g_p; *m = g_mach; *a = g_alpha; *b = g_beta; *q = g_q;
    return true;
}
void vehdyn_ground_state(double *w, double *gs) { if (w) *w = g_wheel; if (gs) *gs = 0; }
void vehdyn_gear(double *pos, int wow[3]) { if (pos) *pos = g_gear; if (wow) { wow[0] = wow[1] = wow[2] = 0; } }
void vehdyn_probes(double pos[2]) { pos[0] = g_pos[0]; pos[1] = g_pos[1]; }
/* unreferenced by adtaair.c; only here so a full vehdyn.h contract links */
void vehdyn_advance(double t) { (void)t; }

static void pd(const char *tag, const double *d, int n) {
    printf("%s", tag);
    for (int i = 0; i < n; i++) {
        uint64_t b;
        memcpy(&b, &d[i], 8);
        printf(" %016llx", (unsigned long long)b);
    }
    printf("\n");
}

static void dump34(void) {
    pd("MB_AOA", ADT_MB_AOA, 11);
    pd("MB_PT", ADT_MB_PT, 15);
    pd("MB_SP", ADT_MB_SP, 18);
    for (int i = 0; i < 19; i++) pd("KS", ADT_KS[i], 5);
    for (int i = 0; i < 16; i++) pd("KP", ADT_KP[i], 5);
    for (int i = 0; i < 12; i++) pd("KA", ADT_KA[i], 4);
    pd("M30_AOA", ADT30_MB_AOA, 11);
    pd("M30_PT", ADT30_MB_PT, 15);
    pd("M30_SP", ADT30_MB_SP, 18);
    for (int i = 0; i < 19; i++) pd("K30S", ADT30_KS[i], 5);
    for (int i = 0; i < 16; i++) pd("K30P", ADT30_KP[i], 5);
    for (int i = 0; i < 12; i++) pd("K30A", ADT30_KA[i], 4);
    for (int i = 0; i < STAR_TABLE_N; i++) {
        pd("ST", STAR_TABLE[i].u, 3);
        pd("SM", &STAR_TABLE[i].mag, 1);
        printf("SN %d %s\n", STAR_TABLE[i].id, STAR_TABLE[i].name);
    }
}

static void set_scen(int sc) {
    g_en = true;
    g_p = 2116.2; g_mach = 0.3; g_alpha = 2.0; g_beta = 0.0; g_q = 100.0;
    g_wheel = 1e9; g_gear = 0.0; g_pos[0] = 1.0; g_pos[1] = 1.0;
    switch (sc) {
    case 1: g_en = false; break;
    case 3: g_mach = 1.05; g_alpha = 14.0; break;
    case 4: g_mach = 2.2; g_alpha = 8.0; g_p = 500.0; break;
    case 5: g_mach = 0.05; break;
    case 6: g_mach = 3.4; g_alpha = 30.0; break;
    case 7: g_wheel = 4000.0; g_gear = 0.5; g_alpha = 12.0; break;
    case 8: g_pos[0] = 1.0; g_pos[1] = 0.5; g_wheel = 12.0; break;
    case 9: g_p = -10000.0; g_mach = 0.1; break;
    case 10: g_mach = 4.0; g_alpha = -10.0; g_p = 30.0; g_wheel = 4999.0; g_gear = 1.0; g_pos[0] = 0.95; g_pos[1] = 0.0; break;
    case 11: g_p = 60000.0; g_mach = 3.0; g_alpha = 20.0; break;
    case 12: g_p = 300.0; g_mach = 1.4; g_alpha = -10.0; break;
    case 13: g_alpha = 25.0; break;
    default: break;
    }
}

static void words(void) {
    pd("IN", (double[]){g_p, g_mach, g_alpha, g_wheel, g_gear}, 5);
    uint16_t w[6];
    adta_words(1, w);
    printf("W %04x %04x %04x %04x %04x %04x\n", w[0], w[1], w[2], w[3], w[4], w[5]);
    pd("PB", g_pos, 2);
    for (int u = 1; u <= 4; u++) printf("P %d %04x\n", u, adta_probe_bits(u));
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe SCENARIO\n"); return 2; }
    const char *sc = argv[1];
    if (!strcmp(sc, "dump")) { dump34(); return 0; }
    for (int i = 1; i <= 13; i++) {
        char n[16];
        snprintf(n, sizeof n, "w%d", i);
        if (!strcmp(sc, n)) {
            set_scen(i);
            words();
            return 0;
        }
    }
    fprintf(stderr, "unknown scenario %s\n", sc);
    return 2;
}

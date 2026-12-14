/* probe.c — stock-C oracle for the entryaero tier (RAGC #48 row 13, batch sw-150).
 *
 * argv[1] selects a scenario; each scenario prints its own inputs, so the
 * goldens are self-describing.  All doubles print as raw IEEE-754 bits in 16
 * hex digits, floats in 8 (no shared printf formatting).  The table-lookup
 * logic below (ea_brk / EA_TAB / ea_coeffs / vehdyn_aero_coeffs) is stock
 * vehdyn.c VERBATIM (build.sh asserts every non-blank line exists in
 * stock/vehdyn.c) compiled against stock/entryaero.h.  entry_aero itself
 * reads a dozen vehdyn state globals; per the adta probe-arg precedent those
 * reads are lifted to arguments here (tagged LIFTED, expressions
 * otherwise digit-for-digit stock) — the Rust port passes the same values to
 * the same expressions.
 */
#include <ctype.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "entryaero.h"

#define IN_M 0.0254
#define VD_PI 3.14159265358979323846
#define ASC_SREF_M2 (2690.0 * 0.09290304)
#define EA_NM  (int)(sizeof EA_MACH / sizeof EA_MACH[0])
#define EA_NA  (int)(sizeof EA_ALPHA / sizeof EA_ALPHA[0])
#define EA_NE  (int)(sizeof EA_DE / sizeof EA_DE[0])
#define EA_NBF (int)(sizeof EA_DBF / sizeof EA_DBF[0])
#define EA_NSB (int)(sizeof EA_DSB / sizeof EA_DSB[0])
#define EA_CREF_M   (474.8 * IN_M)
#define EA_BREF_M   (936.68 * IN_M)
#define EA_ALT_M    130000.0

double probe_w[3]; /*LIFTED st.w for entry_aero_pure (set per scenario in main path) */

/* ---- stock vehdyn.c 1650-1690, verbatim ---- */
/* Index and fraction of v in x[0..n-1], clamped to the ends. */
static int ea_brk(const double *x, int n, double v, double *f) {
    if (v <= x[0]) { *f = 0.0; return 0; }
    if (v >= x[n - 1]) { *f = 1.0; return n - 2; }
    int i = 0;
    while (i < n - 2 && v > x[i + 1]) i++;
    *f = (v - x[i]) / (x[i + 1] - x[i]);
    return i;
}

/* One table at (Mach, alpha, deflection index d with fraction fd). */
#define EA_TAB(T, nd, d, fd, out) do {                                          \
    for (int j_ = 0; j_ < 3; j_++) {                                            \
        double a0_ = T[im][ia][d][j_] + fd * (T[im][ia][(d) + ((nd) > 1)][j_] - T[im][ia][d][j_]); \
        double a1_ = T[im][ia + 1][d][j_] + fd * (T[im][ia + 1][(d) + ((nd) > 1)][j_] - T[im][ia + 1][d][j_]); \
        double b0_ = T[im + 1][ia][d][j_] + fd * (T[im + 1][ia][(d) + ((nd) > 1)][j_] - T[im + 1][ia][d][j_]); \
        double b1_ = T[im + 1][ia + 1][d][j_] + fd * (T[im + 1][ia + 1][(d) + ((nd) > 1)][j_] - T[im + 1][ia + 1][d][j_]); \
        double m0_ = a0_ + fa * (a1_ - a0_), m1_ = b0_ + fa * (b1_ - b0_);     \
        (out)[j_] += m0_ + fm * (m1_ - m0_);                                    \
    } } while (0)

static void ea_coeffs(double mach, double alpha, double de, double dbf, double dsb, double c[3]) {
    static double logM[EA_NM];
    static int ready;
    if (!ready) { for (int i = 0; i < EA_NM; i++) logM[i] = log(EA_MACH[i]); ready = 1; }
    double fm, fa, fe, fb, fs;
    int im = ea_brk(logM, EA_NM, log(mach > 0.05 ? mach : 0.05), &fm);
    int ia = ea_brk(EA_ALPHA, EA_NA, alpha, &fa);
    int ie = ea_brk(EA_DE, EA_NE, de, &fe);
    int ib = ea_brk(EA_DBF, EA_NBF, dbf, &fb);
    int is = ea_brk(EA_DSB, EA_NSB, dsb, &fs);
    c[0] = c[1] = c[2] = 0.0;
    EA_TAB(EA_BASE, 1, 0, 0.0, c);
    EA_TAB(EA_D_ELEVON, EA_NE, ie, fe, c);
    EA_TAB(EA_D_BODYFLAP, EA_NBF, ib, fb, c);
    EA_TAB(EA_D_SPEEDBRAKE, EA_NSB, is, fs, c);
}

void vehdyn_aero_coeffs(double mach, double alpha, double de, double dbf, double dsb, double c[3]) {
    ea_coeffs(mach, alpha, de, dbf, dsb, c);
}
/* ---- end verbatim block ---- */

/* stock qmat_body (vehdyn.c:2007), verbatim — the probe's caller-side rotation */
static void qmat_body(const double q[4], double R[3][3]) {
    double w = q[0], x = q[1], y = q[2], z = q[3];
    R[0][0] = 1 - 2 * (y * y + z * z); R[0][1] = 2 * (x * y - w * z); R[0][2] = 2 * (x * z + w * y);
    R[1][0] = 2 * (x * y + w * z); R[1][1] = 1 - 2 * (x * x + z * z); R[1][2] = 2 * (y * z - w * x);
    R[2][0] = 2 * (x * z - w * y); R[2][1] = 2 * (y * z + w * x); R[2][2] = 1 - 2 * (x * x + y * y);
}

/* stock entry_aero (vehdyn.c:1695-1779) with the vehdyn-state reads lifted to
 * arguments (LIFTED tags mark each substitution; everything else is the
 * stock text digit-for-digit).  Results land in the stock debug globals. */
static double cgB[3], eaMach, eaCN, eaCA, eaCM;

static bool entry_aero_pure(double f[3], double tau[3],
                            double h /*LIFTED height_msl_m(st.r)*/, double rho /*LIFTED us1976*/,
                            double T /*LIFTED us1976*/, const double vb[3] /*LIFTED air_velocity+qmat*/,
                            const double surfPos[6] /*LIFTED*/, double bfPos /*LIFTED*/,
                            double gearPos /*LIFTED*/, double hw_ft /*LIFTED geodetic-16-ground*/) {
    if (h > EA_ALT_M) return false;
    double sp = sqrt(vb[0] * vb[0] + vb[1] * vb[1] + vb[2] * vb[2]);
    const double D2 = 180.0 / VD_PI;
    double al = atan2(vb[2], vb[0]) * D2, be = asin(vb[1] / sp) * D2;
    double mach = sp / sqrt(1.4 * 287.05 * T), q = 0.5 * rho * sp * sp;
    double de = 0.25 * (surfPos[0] + surfPos[1] + surfPos[2] + surfPos[3]);
    double c[3];
    ea_coeffs(mach, al, de, bfPos, surfPos[4], c);
    c[1] += 0.010 * gearPos;                                    /* gear drag */
    {
        static const double hb[] = {0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.8, 1.0};
        static const double dcl[] = {0.150, 0.082, 0.037, 0.021, 0.014, 0.010, 0.003, 0.0};
        static const double dcd[] = {-0.0125, -0.0087, -0.0059, -0.0036, -0.0017, 0.0, 0.0, 0.0};
        double hw = hw_ft; /*LIFTED geodetic_h_ft - ground_here - 16*/
        if (hw < 0.0) hw = 0.0;
        double x = hw / 78.06;
        if (x < 1.0) {
            int i = 0;
            while (i < 6 && x > hb[i + 1]) i++;
            double f2 = (x - hb[i]) / (hb[i + 1] - hb[i]);
            double dl = dcl[i] + f2 * (dcl[i + 1] - dcl[i]), dd = dcd[i] + f2 * (dcd[i + 1] - dcd[i]);
            double r = al / D2;
            c[0] += dl * cos(r) + dd * sin(r);
            c[1] += -dl * sin(r) + dd * cos(r);
        }
    }
    double qs = q * ASC_SREF_M2;
    double lat[9], frac;
    {
        static double logL[sizeof EA_LAT_MACH / sizeof EA_LAT_MACH[0]];
        static int ready;
        const int nl = (int)(sizeof EA_LAT_MACH / sizeof EA_LAT_MACH[0]);
        if (!ready) { for (int i = 0; i < nl; i++) logL[i] = log(EA_LAT_MACH[i]); ready = 1; }
        int i = ea_brk(logL, nl, log(mach > 0.05 ? mach : 0.05), &frac);
        for (int k = 0; k < 9; k++) lat[k] = EA_LAT[i][k] + frac * (EA_LAT[i + 1][k] - EA_LAT[i][k]);
    }
    double w[3]; /*LIFTED st.w from probe_w */
    w[0] = probe_w[0]; w[1] = probe_w[1]; w[2] = probe_w[2];
    double da = 0.25 * ((surfPos[0] + surfPos[1]) - (surfPos[2] + surfPos[3]));
    double dr = surfPos[5];
    double cy = lat[0] * be + lat[3] * da + lat[6] * dr;
    double cn = lat[1] * be + lat[4] * da + lat[7] * dr;
    double cl = lat[2] * be + lat[5] * da + lat[8] * dr;
    double dmp[5], fd;
    {
        const int nd = (int)(sizeof EA_DAMP_ALPHA / sizeof EA_DAMP_ALPHA[0]);
        int i = ea_brk(EA_DAMP_ALPHA, nd, al, &fd);
        for (int k = 0; k < 5; k++) dmp[k] = EA_DAMP[i][k] + fd * (EA_DAMP[i + 1][k] - EA_DAMP[i][k]);
    }
    double bs = EA_BREF_M / (2.0 * sp), cs = EA_CREF_M / (2.0 * sp);
    double cm = c[2] + dmp[0] * w[1] * cs;
    cl += bs * (dmp[1] * w[0] + dmp[2] * w[2]);
    cn += bs * (dmp[3] * w[0] + dmp[4] * w[2]);
    double fk[3] = { -c[1] * qs, cy * qs, -c[0] * qs }, pB[3];   /* CA aft, CY right, CN up (-Z) */
    pB[0] = -(1076.7 - 1100.0) * IN_M; pB[1] = 0.0 * IN_M; pB[2] = -(375.0 - 375.0) * IN_M; /* to_body */
    {
        double r[3] = { pB[0] - cgB[0], pB[1] - cgB[1], pB[2] - cgB[2] };
        tau[0] += r[1] * fk[2] - r[2] * fk[1];
        tau[1] += r[2] * fk[0] - r[0] * fk[2];
        tau[2] += r[0] * fk[1] - r[1] * fk[0];
        for (int i = 0; i < 3; i++) f[i] += fk[i];
    }
    tau[0] += cl * qs * EA_BREF_M;
    tau[1] += cm * qs * EA_CREF_M;
    tau[2] += cn * qs * EA_BREF_M;
    eaMach = mach; eaCN = c[0]; eaCA = c[1]; eaCM = cm;
    return true;
}

double probe_w[3];

/* ---- printing helpers ---- */
static void pd(const char *tag, const double *d, int n) {
    printf("%s", tag);
    for (int i = 0; i < n; i++) {
        uint64_t b;
        memcpy(&b, &d[i], 8);
        printf(" %016llx", (unsigned long long)b);
    }
    printf("\n");
}

static void pf(const char *tag, const float *d, int n) {
    printf("%s", tag);
    for (int i = 0; i < n; i++) {
        uint32_t b;
        memcpy(&b, &d[i], 4);
        printf(" %08lx", (unsigned long)b);
    }
    printf("\n");
}

static void dump(void) {
    pd("MACH", EA_MACH, 24);
    pd("ALPHA", EA_ALPHA, 26);
    pd("DE", EA_DE, 10);
    pd("DBF", EA_DBF, 5);
    pd("DSB", EA_DSB, 7);
    pf("BASE", &EA_BASE[0][0][0][0], 24 * 26 * 1 * 3);
    pf("ELEVON", &EA_D_ELEVON[0][0][0][0], 24 * 26 * 10 * 3);
    pf("BODYFLAP", &EA_D_BODYFLAP[0][0][0][0], 24 * 26 * 5 * 3);
    pf("SPEEDBRAKE", &EA_D_SPEEDBRAKE[0][0][0][0], 24 * 26 * 7 * 3);
    pd("LATM", EA_LAT_MACH, 34);
    for (int i = 0; i < 34; i++) pd("LAT", EA_LAT[i], 9);
    pd("DAMPA", EA_DAMP_ALPHA, 10);
    for (int i = 0; i < 10; i++) pd("DAMP", EA_DAMP[i], 5);
}

static const double scen[14][5] = {
    { 0.30,   2.0,  -5.0,  -11.7,  0.0 },  /* c1 subsonic, flap TE down */
    { 0.04,   8.0,   0.0,    0.0,  0.0 },  /* c2 mach clamp low */
    { 0.05,   8.0,   0.0,    0.0,  0.0 },  /* c3 mach exactly at clamp constant */
    { 0.40,   0.0, -40.0, -11.7,   0.0 },  /* c4 exact grid corners */
    { 1.05,  14.0,  12.5,   8.0,   33.0 }, /* c5 transonic, all fractions interior */
    { 16.0,  38.0, -2.5,   12.0,   62.5 }, /* c6 hypersonic, interior cells */
    { 30.0,  46.0,  20.0,  22.5,  98.6 },  /* c7 both table ends exact */
    { 10.0, -10.0,  25.0,  30.0, 200.0 },  /* c8 de/dbf/dsb clamps high */
    { 6.0,   -4.0, -40.0, -20.0,   0.0 },  /* c9 alpha lo clamp, elevon lo exact */
    { 0.50,   7.0,   0.0,    0.0,   0.0 }, /* c10 BASE-only interior */
    { 3.33,  17.7,   3.3,   4.4,   5.5 },  /* c11 off-grid everything */
    { 2.0,    7.0,  -5.0,    0.0,  70.0 }, /* c12 speedbrake straddles 55/70 */
    { 2.0,   10.0,  10.0,    8.0,  33.0 }, /* c13 alpha exact interior knot, others interior */
    { 20.0,  45.0,   7.5,   -1.0,  12.5 }, /* c14 alpha in LAST axis interval, mach knot 20 exact */
};

static void coeffs(int k) {
    const double *s = scen[k - 1];
    pd("IN", s, 5);
    double c[3];
    vehdyn_aero_coeffs(s[0], s[1], s[2], s[3], s[4], c);
    pd("EA", c, 3);
}

typedef struct {
    double h, rho, temp, vb[3], cg[3], gear, hw, w[3], surf[6], bf;
} Ent;

static Ent ent(int k) {
    Ent e = { 60000.0, 1.0e-4, 220.0, { 800.0, 30.0, 120.0 }, { 0.3, 0.1, -0.2 },
              0.0, 5000.0, { 0.01, -0.02, 0.005 }, { -8.0, -12.0, 4.0, 0.0, 25.0, -10.0 }, 8.0 };
    switch (k) {
    case 1: break;
    case 2: e.h = 130001.0; break;                   /* above EA_ALT_M -> false */
    case 3: e.h = 130000.0; break;                   /* boundary: inclusive */
    case 4: e.gear = 1.0; e.hw = 5000.0; break;      /* gear drag on, ground effect off */
    case 5: e.gear = 1.0; e.hw = 0.5; break;         /* ground effect in */
    case 6: e.hw = 70.0; break;                      /* walk arm (x ~ .897) */
    case 7: e.hw = 700.0; break;                     /* x >= 1: skip */
    case 8: e.hw = -50.0; break;                     /* negative wheel height clamp */
    case 9: e.h = 3000.0; e.rho = 0.9; e.temp = 288.15;
            e.vb[0] = 120.0; e.vb[1] = -20.0; e.vb[2] = 15.0;
            e.gear = 0.5; e.hw = 40.0; e.bf = 16.3;
            e.surf[4] = 98.6; e.surf[5] = 27.1; break;
    case 10: memset(e.surf, 0, sizeof e.surf); e.bf = 0.0;
             e.w[0] = e.w[1] = e.w[2] = 0.0; e.gear = 0.0; e.hw = 1e5; break;
    case 11: e.vb[1] = 300.0; e.vb[2] = -400.0; e.w[0] = -0.2; e.w[2] = 0.3; break;
    default: fprintf(stderr, "bad entry scenario\n"); exit(2);
    }
    return e;
}

static void entry(int k) {
    Ent e = ent(k);
    double R[3][3], vb2[3], f[3] = {0}, tau[3] = {0};
    pd("IN", (double[]){ e.h, e.rho, e.temp, e.gear, e.hw, e.bf }, 6);
    pd("VB", e.vb, 3);
    pd("CG", e.cg, 3);
    pd("W", e.w, 3);
    pd("SF", e.surf, 6);
    double q[4] = { 0.9238795325112867, 0.0, 0.3826834323650898, 0.0 }; /* +45 deg about y */
    qmat_body(q, R);
    for (int i = 0; i < 3; i++)
        vb2[i] = R[0][i] * e.vb[0] + R[1][i] * e.vb[1] + R[2][i] * e.vb[2];
    pd("VBB", vb2, 3);
    memcpy(cgB, e.cg, sizeof cgB);
    probe_w[0] = e.w[0]; probe_w[1] = e.w[1]; probe_w[2] = e.w[2];
    int ok = entry_aero_pure(f, tau, e.h, e.rho, e.temp, vb2, e.surf, e.bf, e.gear, e.hw);
    printf("OK %d\n", ok);
    if (ok) {
        pd("F", f, 3);
        pd("T", tau, 3);
        pd("DBG", (double[]){ eaMach, eaCN, eaCA, eaCM }, 4);
    }
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe SCENARIO\n"); return 2; }
    const char *sc = argv[1];
    if (!strcmp(sc, "dump")) { dump(); return 0; }
    if (sc[0] == 'c' && sc[1]) { coeffs(atoi(sc + 1)); return 0; }
    if (sc[0] == 'e' && sc[1]) { entry(atoi(sc + 1)); return 0; }
    fprintf(stderr, "unknown scenario %s\n", sc);
    return 2;
}

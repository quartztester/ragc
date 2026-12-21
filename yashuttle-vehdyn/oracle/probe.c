/* probe.c — scripted oracle driver for the vehdyn tier (RAGC #48 row 13).
 *
 * argv[1] selects a scenario.  Every double is printed as its raw IEEE-754
 * bits in 16 hex digits, so the goldens are byte-exact regardless of printf
 * float formatting; the Rust port prints the same words from to_bits().
 * All state printed is the TRUTH state (M50, m, m/s). */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "vehdyn.h"
#include "physics.h"
#include "eiumodel.h"
#include "mecmodel.h"

static void pd(const char *tag, const double *d, int n) {
    printf("%s", tag);
    for (int i = 0; i < n; i++) {
        uint64_t b;
        memcpy(&b, &d[i], 8);
        printf(" %016llx", (unsigned long long)b);
    }
    printf("\n");
}

static void pstate(const char *tag) {
    const PhysState *s = vehdyn_state();
    double v[15];
    v[0] = s->t;
    memcpy(v + 1, s->r, 24);
    memcpy(v + 4, s->v, 24);
    memcpy(v + 7, s->q, 32);
    memcpy(v + 11, s->w, 24);
    v[14] = s->mass;
    pd(tag, v, 15);
}

/* ---- the launch-sequence helpers, same words as test_eiumodel.c ---- */
static const unsigned IUA[4] = { 0, 17, 23, 24 };
static uint32_t eiu_cword(int e) { return ((uint32_t)IUA[e] << 19) | 0x4C001u; }
static void eiu_send(int e, uint16_t c, double t) {
    uint16_t w[2] = { c, 0 };
    eiu_command(13 + e, eiu_cword(e), w, 2, t);
    uint16_t z[2] = { 0, 0 };
    eiu_command(13 + e, eiu_cword(e), z, 2, t);
}

#define MEC_CRIT 0x60003u
#define MEC_NCSET 0x22C00u
static uint32_t mec_cword(unsigned iua) { return (iua << 19) | MEC_CRIT; }
static uint32_t mec_nword(unsigned iua) { return (iua << 19) | MEC_NCSET; }
/* the flight cadence: ARM words, the N/C set bits, then a critical word
 * carrying each event's two fire words -- an event fires when its fire
 * words are in the slots AND its set bit is in, evaluated at the next
 * critical word (mecmodel.c). */
static void mec_arm_all(double tArm, uint16_t ncset) {
    static const uint16_t arms[3] = { 0x3EAC, 0x3154, 0xE117 };  /* SRM, SRB SEP, ET SEP */
    for (int i = 0; i < 3; i++) {
        uint16_t w[4] = { arms[i], 0, 0, 0 };
        mec_command(14, mec_cword(18), w, 4, tArm);
    }
    mec_command(14, mec_nword(18), &ncset, 1, tArm);
}
static void mec_go(uint16_t f1, uint16_t f2, double t) {
    uint16_t w[4] = { f1, f2, 0, 0 };
    mec_command(14, mec_cword(18), w, 4, t);
}

static void sc_coast(void) {
    vehdyn_advance(0.0);
    for (int k = 1; k <= 30; k++) {
        vehdyn_advance(k * 20e6);
        pstate("S");
    }
}

static void sc_jets(void) {
    uint16_t ff[5] = { 0 }, fa[5] = { 0 };
    vehdyn_advance(0.0);
    for (int k = 1; k <= 60; k++) {          /* 0.5 s steps to 30 s */
        double t = k * 0.5;
        memset(ff, 0, sizeof ff);
        memset(fa, 0, sizeof fa);
        if (t >= 10.0 && t < 11.0) ff[1] |= 0x2000;   /* F1U */
        if (t >= 20.0 && t < 21.0) fa[3] |= 0x4000;   /* L2U */
        vehdyn_set_fire_words(ff, fa, t * 1e6);
        vehdyn_advance(t * 1e6);
        if (k % 10 == 0) pstate("S");
    }
    double v[9];
    memcpy(v, vehdyn_state()->r, 24);        /* final state tail */
    for (int m = 0; m < 5; m++) v[3 + m] = vehdyn_propellant(m);
    v[8] = vehdyn_jet_on_seconds(vehdyn_jet_index("F1U"));
    pd("T", v, 9);
    double dv[3];
    vehdyn_sensed_dv(dv);
    v[0] = vehdyn_jet_on_seconds(vehdyn_jet_index("L2U"));
    memcpy(v + 1, dv, 24);
    pd("U", v, 4);
}

static void sc_oms(void) {
    vehdyn_advance(0.0);
    for (int k = 1; k <= 50; k++) {          /* 0.5 s steps to 25 s */
        double t = k * 0.5;
        int fire = (t >= 5.0 && t < 8.0);
        vehdyn_set_oms(1, fire, 1, 1.5, -2.0, t * 1e6);
        vehdyn_advance(t * 1e6);
        if (k % 10 == 0) pstate("S");
    }
    double v[6];
    v[0] = vehdyn_oms_gimbal(1, 0);
    v[1] = vehdyn_oms_gimbal(1, 1);
    v[2] = vehdyn_oms_on_seconds(1);
    v[3] = vehdyn_oms_burning(1) ? 1.0 : 0.0;
    v[4] = vehdyn_propellant(3);
    v[5] = vehdyn_propellant(4);
    pd("T", v, 6);
}

static void sc_ascent(void) {
    setenv("YAGPC_VEHDYN_PAD", "1", 1);
    vehdyn_advance(0.0);                     /* reset into ASC_PAD */
    /* SSME start, engine 3, 2, 1, 120 ms apart (test_eiumodel.c) */
    static const double tStart[4] = { 0, 0.24, 0.12, 0.0 };
    for (int e = 3; e >= 1; e--) {
        eiu_send(e, 0x8F00, tStart[e]);
        eiu_send(e, 0x8100, tStart[e]);
    }
    /* the MEC1 pyro script: SRM ignition at 6.5, SRB sep at 125.5.
     * (No ET sep: nothing flies a gravity turn here, so the stack is
     * subterranean by 470 s and the orbiter fly-on would be meaningless.) */
    double step = 0.5, tend = 460.0;
    static const double tvcOn[5][2] = { { 2.0, 1.0 }, { 2.0, 1.0 }, { 2.0, -1.0 },
                                        { 0.5, 0.0 }, { 0.5, 0.0 } };
    static const double tvcOff[5][2] = { { 0, 0 }, { 0, 0 }, { 0, 0 }, { 0, 0 }, { 0, 0 } };
    mec_arm_all(1.0, 0x1100);
    for (int k = 1; k <= (int)(tend / step); k++) {
        double t = k * step;
        if (t == 30.0) vehdyn_set_tvc(tvcOn);    /* off nominal: SSME + SRB gimbal */
        if (t == 100.0) vehdyn_set_tvc(tvcOff);  /* back through the rate limiter */
        if (t == 6.5) mec_go(0x3E6A, 0x3E42, t);       /* SRM IGNITION */
        if (t == 125.5) mec_go(0x316A, 0x319B, t);     /* SRB SEPARATION */
        vehdyn_advance(t * 1e6);
        if (k % 50 == 0) {                   /* every 25 s */
            pstate("A");
            double v[13];
            v[0] = vehdyn_ascent_phase();
            double lo2 = 0, lh2 = 0;
            vehdyn_et_propellant(&lo2, &lh2);
            v[1] = lo2;
            v[2] = lh2;
            v[3] = vehdyn_srb_ignition_t();
            v[4] = vehdyn_srb_pc_psia();
            vehdyn_specific_force(v + 5);
            double p, m, a, b, q;
            int ok = vehdyn_air_data(&p, &m, &a, &b, &q);
            v[8] = ok ? p : -1.0;
            v[9] = ok ? m : -1.0;
            v[10] = ok ? q : -1.0;
            v[11] = vehdyn_propellant(0);
            v[12] = vehdyn_propellant(3);
            pd("B", v, 13);
        }
    }
}

static void sc_entry(void) {
    vehdyn_advance(0.0);
    double r[3] = { 6518137.0, 0.0, 0.0 };
    double v[3] = { -200.0, 7495.0, 40.0 };
    vehdyn_set_rv(r, v);
    for (int k = 1; k <= 400; k++) {
        double t = k * 1.0;
        vehdyn_advance(t * 1e6);
        if (k % 10 == 0) {
            pstate("E");
            double p, m, a, b, q;
            int ok = vehdyn_air_data(&p, &m, &a, &b, &q);
            double w[4] = { ok ? p : -1.0, ok ? m : -1.0, ok ? a : -1.0, ok ? q : -1.0 };
            pd("F", w, 4);
        }
    }
}

/* A fake ground provider: stock vehdyn.c exposes the hook landaids.c uses to
 * register the runway table's ground (a null provider = the run's plane). */
static double prov_ft = 8.3;
static double fake_provider(double dflt) { (void)dflt; return prov_ft; }

/* ON THE RUNWAY, mirrored from test_vehdyn.c's runway block: dropped level
 * from a foot and a half with the gear down at KSC, settles on the default
 * 8.3 ft plane; then a provider registers 20 ft BELOW the plane and the
 * vehicle drops onto it (the ground-here and ground-provider paths). */
static void sc_land(void) {
    vehdyn_advance(0.0);
    vehdyn_hardwired(0x8000u);                       /* ARM */
    vehdyn_hardwired(0x4000u);                       /* DN */
    vehdyn_advance(12e6);                            /* down and locked */
    double lat = 28.6 * 3.14159265358979323846 / 180, lon = -80.7 * 3.14159265358979323846 / 180, aft = 20925741.4698;
    double f = 1.0 / 298.3, dd = (1 - f) * (1 - f), c = cos(lat), sn = sin(lat);
    double nN = aft / sqrt(c * c + sn * sn * dd), hft = 8.3 + 18.4 + 1.5;
    double rEf0[3] = { (nN + hft) * c * cos(lon) * 0.3048, (nN + hft) * c * sin(lon) * 0.3048,
                       (dd * nN + hft) * sn * 0.3048 };
    double Me[3][3], r[3], pole[3], we = phys_earth_rate(), v[3];
    phys_inertial_to_earth(12.0, Me);
    phys_earth_pole(pole);
    for (int i = 0; i < 3; i++) r[i] = Me[0][i] * rEf0[0] + Me[1][i] * rEf0[1] + Me[2][i] * rEf0[2];
    v[0] = we * (pole[1] * r[2] - pole[2] * r[1]);
    v[1] = we * (pole[2] * r[0] - pole[0] * r[2]);
    v[2] = we * (pole[0] * r[1] - pole[1] * r[0]);
    vehdyn_set_rv(r, v);
    double Nf[3] = { -sn * cos(lon), -sn * sin(lon), c }, Ef[3] = { -sin(lon), cos(lon), 0 },
           Df[3] = { -c * cos(lon), -c * sin(lon), -sn }, Rm[3][3];
    for (int i = 0; i < 3; i++) {
        Rm[i][0] = Me[0][i] * Nf[0] + Me[1][i] * Nf[1] + Me[2][i] * Nf[2];
        Rm[i][1] = Me[0][i] * Ef[0] + Me[1][i] * Ef[1] + Me[2][i] * Ef[2];
        Rm[i][2] = Me[0][i] * Df[0] + Me[1][i] * Df[1] + Me[2][i] * Df[2];
    }
    double qw = 0.5 * sqrt(1.0 + Rm[0][0] + Rm[1][1] + Rm[2][2]);
    double q[4] = { qw, (Rm[2][1] - Rm[1][2]) / (4 * qw), (Rm[0][2] - Rm[2][0]) / (4 * qw),
                    (Rm[1][0] - Rm[0][1]) / (4 * qw) };
    double w0[3] = { 0, 0, 0 };
    vehdyn_set_attitude(q, w0);
    vehdyn_advance(12e6 + 4e6);                      /* settle on the plane */
    pstate("L");
    double pos; int wow[3];
    vehdyn_gear(&pos, wow);
    double wf = 0, gs = 0;
    vehdyn_ground_state(&wf, &gs);
    double g[6] = { pos, (double)wow[0], (double)wow[1], (double)wow[2], wf, gs };
    pd("M", g, 6);
    prov_ft = 8.3 - 20.0;                            /* the surface drops 20 ft */
    vehdyn_set_ground_provider(fake_provider);
    vehdyn_advance(12e6 + 12e6);
    pstate("L");
    vehdyn_ground_state(&wf, &gs);
    double g2[2] = { wf, gs };
    pd("N", g2, 2);
}

/* THE ATMOSPHERE'S HEIGHT on MSL: a 60 km skip with YAGPC_GEOID_DELH_FT set
 * (the air data reads the atmosphere DELH feet lower than the ellipsoid). */
static void sc_geoid(void) {
    setenv("YAGPC_GEOID_DELH_FT", "1840.0", 1);
    vehdyn_advance(0.0);
    double r0[3] = { 6438137.0, 0.0, 0.0 };
    double v0[3] = { -400.0, 1500.0, 0.0 };
    vehdyn_set_rv(r0, v0);
    for (int k = 1; k <= 40; k++) {
        double t = k * 1.0;
        vehdyn_advance(t * 1e6);
        if (k % 4 == 0) {
            pstate("G");
            double p, m, a, b, qq;
            int ok = vehdyn_air_data(&p, &m, &a, &b, &qq);
            double w[4] = { ok ? p : -1.0, ok ? m : -1.0, ok ? a : -1.0, ok ? qq : -1.0 };
            pd("H", w, 4);
        }
    }
}

/* TAXI: 60 m/s due east over the EDW runway threshold (fixture alt 2250 ft),
 * gear down — the entry-aero ground-effect strip (hw = ground_here - 16) sees
 * real q here, which a settled vehicle never gives it. */
static void sc_taxi(void) {
    vehdyn_advance(0.0);
    vehdyn_hardwired(0x8000u);
    vehdyn_hardwired(0x4000u);
    vehdyn_advance(12e6);
    double lat = 0.609225, lon = -2.049762, aft = 20925741.4698;
    double f = 1.0 / 298.3, dd = (1 - f) * (1 - f), c = cos(lat), sn = sin(lat);
    double nN = aft / sqrt(c * c + sn * sn * dd), hft = 2250.0 + 18.4 + 1.5;
    double rEf0[3] = { (nN + hft) * c * cos(lon) * 0.3048, (nN + hft) * c * sin(lon) * 0.3048,
                       (dd * nN + hft) * sn * 0.3048 };
    double Me[3][3], r[3], pole[3], we = phys_earth_rate(), v[3];
    phys_inertial_to_earth(12.0, Me);
    phys_earth_pole(pole);
    for (int i = 0; i < 3; i++) r[i] = Me[0][i] * rEf0[0] + Me[1][i] * rEf0[1] + Me[2][i] * rEf0[2];
    double Ef[3] = { -sin(lon), cos(lon), 0 };
    double wxr[3] = { pole[1] * r[2] - pole[2] * r[1],
                      pole[2] * r[0] - pole[0] * r[2],
                      pole[0] * r[1] - pole[1] * r[0] };
    double eastI[3];
    for (int i = 0; i < 3; i++) eastI[i] = Me[0][i] * Ef[0] + Me[1][i] * Ef[1] + Me[2][i] * Ef[2];
    for (int i = 0; i < 3; i++) v[i] = we * wxr[i] + 60.0 * eastI[i];
    vehdyn_set_rv(r, v);
    /* body X east (into the velocity: alpha ~ 0), Y south, Z down */
    double Nf[3] = { -sn * cos(lon), -sn * sin(lon), c },
           Df[3] = { -c * cos(lon), -c * sin(lon), -sn }, Rm[3][3];
    for (int i = 0; i < 3; i++) {
        Rm[i][0] = Me[0][i] * Ef[0] + Me[1][i] * Ef[1] + Me[2][i] * Ef[2];
        Rm[i][1] = -(Me[0][i] * Nf[0] + Me[1][i] * Nf[1] + Me[2][i] * Nf[2]);
        Rm[i][2] = -(Me[0][i] * Df[0] + Me[1][i] * Df[1] + Me[2][i] * Df[2]);
    }
    double qw = 0.5 * sqrt(1.0 + Rm[0][0] + Rm[1][1] + Rm[2][2]);
    double q[4] = { qw, (Rm[2][1] - Rm[1][2]) / (4 * qw), (Rm[0][2] - Rm[2][0]) / (4 * qw),
                    (Rm[1][0] - Rm[0][1]) / (4 * qw) };
    double w0[3] = { 0, 0, 0 };
    vehdyn_set_attitude(q, w0);
    /* the EDW table ground: a provider at the fixture's 2250 ft, registered
     * only once the rig sits on it (the 8.3 ft plane default would drop it) */
    prov_ft = 2250.0;
    vehdyn_set_ground_provider(fake_provider);
    for (int k = 1; k <= 120; k++) {         /* 0.1 s steps: the gear spring needs them */
        vehdyn_advance((12.0 + 0.1 * k) * 1e6);
        if (k % 20 == 0) {
            pstate("T");
            double pos; int wow[3];
            vehdyn_gear(&pos, wow);
            double wf = 0, gs = 0;
            vehdyn_ground_state(&wf, &gs);
            double g[6] = { pos, (double)wow[0], (double)wow[1], (double)wow[2], wf, gs };
            pd("U", g, 6);
        }
    }
}

int main(int argc, char **argv) {
    setenv("YAGPC_VEHDYN", "1", 1);
    const char *sc = argc > 1 ? argv[1] : "coast";
    if (!strcmp(sc, "coast")) sc_coast();
    else if (!strcmp(sc, "jets")) sc_jets();
    else if (!strcmp(sc, "oms")) sc_oms();
    else if (!strcmp(sc, "ascent")) sc_ascent();
    else if (!strcmp(sc, "entry")) sc_entry();
    else if (!strcmp(sc, "land")) sc_land();
    else if (!strcmp(sc, "geoid")) sc_geoid();
    else if (!strcmp(sc, "taxi")) sc_taxi();
    else {
        fprintf(stderr, "probe: unknown scenario %s\n", sc);
        return 2;
    }
    return 0;
}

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

int main(int argc, char **argv) {
    setenv("YAGPC_VEHDYN", "1", 1);
    const char *sc = argc > 1 ? argv[1] : "coast";
    if (!strcmp(sc, "coast")) sc_coast();
    else if (!strcmp(sc, "jets")) sc_jets();
    else if (!strcmp(sc, "oms")) sc_oms();
    else if (!strcmp(sc, "ascent")) sc_ascent();
    else if (!strcmp(sc, "entry")) sc_entry();
    else {
        fprintf(stderr, "probe: unknown scenario %s\n", sc);
        return 2;
    }
    return 0;
}

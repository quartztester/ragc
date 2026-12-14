/* vehstub.c — the vehdyn seam the stock sensors link against in the oracle.
 *
 * kuradar.c / landaids.c / startrk.c call exactly nine vehdyn_* functions.
 * This stub implements them over scripted, fully-deterministic state the
 * probe drives; the Rust crate's `veh::Vehicle` is the same seam.  The
 * navbase convention here (place = state r/v, C = qmat(q)) is the stub's
 * definition, mirrored digit-for-digit by Rust `Vehicle::navbase_ef`. */
#include <string.h>

#include <stdbool.h>
#include "vehdyn.h"

static PhysState st;
static int enabled = 0;
static double gmt0 = 0.0;
static struct { int id; double r[3], v[3], q[4]; } tgts[8];
static int nTgt;
static double airP, airM, cgOff[3];
static double (*groundProv)(double);

static void qmat(const double q[4], double R[3][3]) {
    double w = q[0], x = q[1], y = q[2], z = q[3];
    R[0][0] = 1 - 2 * (y * y + z * z); R[0][1] = 2 * (x * y - w * z); R[0][2] = 2 * (x * z + w * y);
    R[1][0] = 2 * (x * y + w * z); R[1][1] = 1 - 2 * (x * x + z * z); R[1][2] = 2 * (y * z - w * x);
    R[2][0] = 2 * (x * z - w * y); R[2][1] = 2 * (y * z + w * x); R[2][2] = 1 - 2 * (x * x + y * y);
}

bool vehdyn_enabled(void) { return enabled; }
const PhysState *vehdyn_state(void) { return &st; }
double vehdyn_unix(double t) { return gmt0 > 0 ? gmt0 + t : 0.0; }

void vehdyn_navbase_ef(double rEf[3], double vEf[3], double Cbe[3][3]) {
    memcpy(rEf, st.r, 24);
    memcpy(vEf, st.v, 24);
    qmat(st.q, Cbe);
}

void vehdyn_cg_offset(double b[3]) { memcpy(b, cgOff, 24); }

bool vehdyn_air_data(double *pPsf, double *mach, double *alphaDeg, double *betaDeg, double *qPsf) {
    if (pPsf) *pPsf = airP;
    if (mach) *mach = airM;
    (void)alphaDeg; (void)betaDeg; (void)qPsf;
    return 1;
}

int vehdyn_target_count(void) { return nTgt; }

bool vehdyn_target(int k, int *norad, double r[3], double v[3], double q[4]) {
    if (k < 0 || k >= nTgt) return false;
    *norad = tgts[k].id;
    memcpy(r, tgts[k].r, 24);
    memcpy(v, tgts[k].v, 24);
    memcpy(q, tgts[k].q, 32);
    return true;
}

void vehdyn_set_ground_provider(double (*fn)(double)) { groundProv = fn; }

/* ---- stub-only setters the probe drives ---- */
int vehstub_ground_provider_set(void) { return groundProv != 0; }
void vehstub_enable(int e) { enabled = e; }
void vehstub_state(double t, const double r[3], const double v[3], const double q[4], const double w[3]) {
    st.t = t;
    memcpy(st.r, r, 24);
    memcpy(st.v, v, 24);
    memcpy(st.q, q, 32);
    memcpy(st.w, w, 24);
    st.mass = 90000.0;
    memset(st.I, 0, sizeof st.I);
}
void vehstub_gmt(double g) { gmt0 = g; }
void vehstub_add_target(int id, const double r[3], const double v[3], const double q[4]) {
    if (nTgt >= 8) return;
    tgts[nTgt].id = id;
    memcpy(tgts[nTgt].r, r, 24);
    memcpy(tgts[nTgt].v, v, 24);
    memcpy(tgts[nTgt].q, q, 32);
    nTgt++;
}
void vehstub_clear_targets(void) { nTgt = 0; }
void vehstub_air(double p, double m) { airP = p; airM = m; }
void vehstub_cg(const double b[3]) { memcpy(cgOff, b, 24); }

/* probe.c — scripted oracle driver for the sensor tier (RAGC #48 row 13).
 *
 * argv[1] is a scenario script (tests/fixtures/script_*.txt, shared verbatim
 * with the Rust co-run tests).  Every double is printed as its raw IEEE-754
 * bits in 16 hex digits, so the goldens are byte-exact regardless of printf
 * float formatting; words are %04x.  Line grammar (identical in
 * tests/co_run.rs):
 *   ENABLE n | STATE t rx ry rz vx vy vz qw qx qy qz wx wy wz | GMT g
 *   TGT id rx ry rz vx vy vz qw qx qy qz | CLEARTGT | CG x y z | AIR p m
 *   NOISELESS n | KUPANEL w t | KUREAD t | KUSAVE | KULOAD tCap
 *   NOVA | MLS t | RADA u t | TCMD u ctrl ant | TGPC u n | TGLITCH u deg until
 *   GROUND dflt | GPROV | STHW k pow door t | STCMD k cmd t | STREAD k t
 *   STSAVE | STLOAD tCap | SUN t | TTGT k t | CENT p | MOUNT k | REPORT
 * Operational stderr (the modules' trace prints) goes to /dev/null; REPORT
 * re-captures the two report functions' stderr into the golden. */
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "kuradar.h"
#include "landaids.h"
#include "startrk.h"

int vehstub_ground_provider_set(void);
void vehstub_enable(int);
void vehstub_state(double, const double[3], const double[3], const double[4], const double[3]);
void vehstub_gmt(double);
void vehstub_add_target(int, const double[3], const double[3], const double[4]);
void vehstub_clear_targets(void);
void vehstub_air(double, double);
void vehstub_cg(const double[3]);

static void pd(const double *d, int n) {
    for (int i = 0; i < n; i++) {
        uint64_t b;
        memcpy(&b, &d[i], 8);
        printf(" %016llx", (unsigned long long)b);
    }
}

static double kuSave[8];
static int nKuSave;
static double stSave[256];
static int nStSave;

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe SCRIPT\n"); return 2; }
    freopen("/dev/null", "w", stderr);           /* operational traces: not goldened */
    FILE *fp = fopen(argv[1], "r");
    if (!fp) { printf("ERR cannot read %s\n", argv[1]); return 2; }
    char line[1024];
    while (fgets(line, sizeof line, fp)) {
        char *tok[24];
        int nt = 0;
        char save[1024];
        strcpy(save, line);
        char *saver = NULL;
        for (char *s = strtok_r(save, " \t\r\n", &saver); s && nt < 24; s = strtok_r(NULL, " \t\r\n", &saver))
            tok[nt++] = s;
        if (nt == 0 || tok[0][0] == '#') continue;
        double n1 = nt > 1 ? atof(tok[1]) : 0.0;
        double n2 = nt > 2 ? atof(tok[2]) : 0.0;
        double n3 = nt > 3 ? atof(tok[3]) : 0.0;
        double n4 = nt > 4 ? atof(tok[4]) : 0.0;
        if (!strcmp(tok[0], "ENABLE")) vehstub_enable((int)n1);
        else if (!strcmp(tok[0], "STATE")) {
            double t = n1, r[3] = { atof(tok[2]), atof(tok[3]), atof(tok[4]) };
            double v[3] = { atof(tok[5]), atof(tok[6]), atof(tok[7]) };
            double q[4] = { atof(tok[8]), atof(tok[9]), atof(tok[10]), atof(tok[11]) };
            double w[3] = { atof(tok[12]), atof(tok[13]), atof(tok[14]) };
            vehstub_state(t, r, v, q, w);
        }
        else if (!strcmp(tok[0], "GMT")) vehstub_gmt(n1);
        else if (!strcmp(tok[0], "TGT")) {
            double r[3] = { atof(tok[2]), atof(tok[3]), atof(tok[4]) };
            double v[3] = { atof(tok[5]), atof(tok[6]), atof(tok[7]) };
            double q[4] = { atof(tok[8]), atof(tok[9]), atof(tok[10]), atof(tok[11]) };
            vehstub_add_target((int)n1, r, v, q);
        }
        else if (!strcmp(tok[0], "CLEARTGT")) vehstub_clear_targets();
        else if (!strcmp(tok[0], "CG")) { double b[3] = { n1, n2, n3 }; vehstub_cg(b); }
        else if (!strcmp(tok[0], "AIR")) vehstub_air(n1, n2);
        else if (!strcmp(tok[0], "NOISELESS")) kuradar_test_noiseless((int)n1 != 0);
        else if (!strcmp(tok[0], "KUPANEL")) kuradar_panel((uint16_t)lround(n1), n2);
        else if (!strcmp(tok[0], "KUREAD")) {
            uint16_t w[10];
            KuTruth tr;
            kuradar_read(w, n1);
            kuradar_test_truth(&tr);
            printf("K");
            for (int i = 0; i < 10; i++) printf(" %04x", w[i]);
            double d[5] = { tr.rangeFt, tr.rdotFps, tr.u[0], tr.u[1], tr.u[2] };
            pd(d, 5);
            printf(" %d %d\n", tr.locked, tr.visible);
        }
        else if (!strcmp(tok[0], "KUSAVE")) {
            nKuSave = kuradar_save(kuSave, 8);
            printf("S %d", nKuSave);
            pd(kuSave, nKuSave);
            printf("\n");
        }
        else if (!strcmp(tok[0], "KULOAD")) kuradar_load(kuSave, nKuSave, n1);
        else if (!strcmp(tok[0], "NOVA")) landaids_init();
        else if (!strcmp(tok[0], "MLS")) {
            uint16_t w[3];
            landaids_mls(1, w);
            printf("M %04x %04x %04x\n", w[0], w[1], w[2]);
        }
        else if (!strcmp(tok[0], "RADA")) {
            uint16_t w[7];
            landaids_tacan_ra((int)n1, w);
            printf("R");
            for (int i = 0; i < 7; i++) printf(" %04x", w[i]);
            printf("\n");
        }
        else if (!strcmp(tok[0], "TCMD")) landaids_tacan_command((int)n1, (uint16_t)lround(n2), (uint16_t)lround(n3));
        else if (!strcmp(tok[0], "TGPC")) landaids_tacan_gpc((int)n1, (int)n2);
        else if (!strcmp(tok[0], "TGLITCH")) landaids_tacan_glitch((int)n1, n2, n3);
        else if (!strcmp(tok[0], "GROUND")) { double d = landaids_ground_ft(n1); printf("G"); pd(&d, 1); printf("\n"); }
        else if (!strcmp(tok[0], "GPROV")) printf("P %d\n", vehstub_ground_provider_set());
        else if (!strcmp(tok[0], "STHW")) startrk_hardware((int)n1, (int)n2 != 0, (int)n3 != 0, n4);
        else if (!strcmp(tok[0], "STCMD")) startrk_command((int)n1, (uint16_t)lround(n2), n3);
        else if (!strcmp(tok[0], "STREAD")) {
            uint16_t w[3];
            int k = (int)n1;
            if (k < 1 || k > 2) continue;
            startrk_read(k, w, n2);
            printf("T %04x %04x %04x %d\n", w[0], w[1], w[2], startrk_test_locked(k));
        }
        else if (!strcmp(tok[0], "STSAVE")) {
            nStSave = startrk_save(stSave, 250);
            printf("S %d", nStSave);
            pd(stSave, nStSave);
            printf("\n");
        }
        else if (!strcmp(tok[0], "STLOAD")) startrk_load(stSave, nStSave, n1);
        else if (!strcmp(tok[0], "SUN")) { double u[3]; startrk_test_sun(n1, u); printf("U"); pd(u, 3); printf("\n"); }
        else if (!strcmp(tok[0], "TTGT")) {
            double hv[2], mag, rng, ph;
            int id = startrk_test_target((int)n1, n2, hv, &mag, &rng, &ph);
            if (!id) printf("N 0\n");
            else {
                double d[5] = { hv[0], hv[1], mag, rng, ph };
                printf("N %d", id);
                pd(d, 5);
                printf("\n");
            }
        }
        else if (!strcmp(tok[0], "CENT")) { double c = startrk_test_centroid(n1); printf("C"); pd(&c, 1); printf("\n"); }
        else if (!strcmp(tok[0], "MOUNT")) { double m[9]; startrk_test_mount((int)n1, m); printf("A"); pd(m, 9); printf("\n"); }
        else if (!strcmp(tok[0], "REPORT")) {
            fflush(stdout);
            freopen("probe_err.tmp", "w", stderr);
            kuradar_report();
            startrk_report();
            fflush(stderr);
            freopen("/dev/null", "w", stderr);
            FILE *ef = fopen("probe_err.tmp", "r");
            if (ef) {
                char el[512];
                while (fgets(el, sizeof el, ef)) {
                    size_t L = strlen(el);
                    while (L && (el[L - 1] == '\n' || el[L - 1] == '\r')) el[--L] = 0;
                    printf("!%s\n", el);
                }
                fclose(ef);
            }
        }
        else { printf("ERR unknown %s\n", tok[0]); return 2; }
    }
    fclose(fp);
    fflush(stdout);
    return 0;
}

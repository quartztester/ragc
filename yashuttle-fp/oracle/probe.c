/* argv-driven driver over the STOCK floatIBM.c — calls fibm_* verbatim,
 * prints one result line per input line. Used to generate the byte goldens
 * in tests/golden/. Input files are harvested from the stock
 * test/floatIBM_fixtures.h (see oracle/harvest_inputs.py).
 *
 * usage: probe <op> <input-file>
 *   ops: accessors normalize compe addE subE mulE mulQeE mulQeS divE
 *        cvfx cvfl floatrt tofloat
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "stock/floatIBM.h"

static double bits_to_double(uint64_t bits) {
    double d;
    memcpy(&d, &bits, 8);
    return d;
}

static uint64_t double_to_bits(double d) {
    uint64_t bits;
    memcpy(&bits, &d, 8);
    return bits;
}

int main(int argc, char **argv) {
    if (argc != 3) {
        fprintf(stderr, "usage: probe <op> <input-file>\n");
        return 2;
    }
    const char *op = argv[1];
    FILE *in = fopen(argv[2], "r");
    if (!in) { perror("open"); return 2; }

    char line[256];
    while (fgets(line, sizeof line, in)) {
        unsigned long hi1 = 0, lo1 = 0, hi2 = 0, lo2 = 0;
        unsigned long long vbits = 0;
        long v32 = 0;
        int n = sscanf(line, "%lx %lx %lx %lx", &hi1, &lo1, &hi2, &lo2);
        FloatIBM a = fibm_from64((uint32_t)hi1, (uint32_t)lo1);
        FloatIBM b = fibm_from64((uint32_t)hi2, (uint32_t)lo2);

        if (!strcmp(op, "accessors")) {
            uint64_t fb = fibm_gfracbits(&a);
            printf("%08x %08x %d %d %08x %08x\n",
                   fibm_to32(&a), fibm_to64y(&a), fibm_gsign(&a), fibm_gexp(&a),
                   (uint32_t)(fb >> 32), (uint32_t)(fb & 0xFFFFFFFFu));
        } else if (!strcmp(op, "normalize")) {
            fibm_normalize(&a);
            printf("%08x %08x\n", fibm_to64x(&a), fibm_to64y(&a));
        } else if (!strcmp(op, "compe")) {
            printf("%d\n", fibm_compe_anomalous(&a, &b));
        } else if (!strcmp(op, "cvfx")) {
            FloatIBMCvfxResult r = fibm_cvfx(&a);
            printf("%08x %d\n", (uint32_t)r.result, r.exc);
        } else if (!strcmp(op, "cvfl")) {
            n = sscanf(line, "%ld", &v32); (void)n;
            FloatIBM r = fibm_cvfl((int32_t)v32);
            printf("%08x %08x\n", fibm_to64x(&r), fibm_to64y(&r));
        } else if (!strcmp(op, "floatrt")) {
            n = sscanf(line, "%llx", &vbits); (void)n;
            FloatIBM r = fibm_from_float(bits_to_double((uint64_t)vbits));
            printf("%08x %08x %016llx\n", fibm_to64x(&r), fibm_to64y(&r),
                   (unsigned long long)double_to_bits(fibm_to_float(&r)));
        } else if (!strcmp(op, "tofloat")) {
            printf("%016llx\n", (unsigned long long)double_to_bits(fibm_to_float(&a)));
        } else {
            FloatIBMResult (*fn)(const FloatIBM *, const FloatIBM *) = NULL;
            if (!strcmp(op, "addE")) fn = fibm_addE;
            else if (!strcmp(op, "subE")) fn = fibm_subE;
            else if (!strcmp(op, "mulE")) fn = fibm_mulE;
            else if (!strcmp(op, "mulQeE")) fn = fibm_mulQeE;
            else if (!strcmp(op, "mulQeS")) fn = fibm_mulQeS;
            else if (!strcmp(op, "divE")) fn = fibm_divE;
            else { fprintf(stderr, "bad op\n"); return 2; }
            FloatIBMResult r = fn(&a, &b);
            printf("%d %08x %08x\n", r.exc, fibm_to64x(&r.result), fibm_to64y(&r.result));
        }
    }
    fclose(in);
    return 0;
}

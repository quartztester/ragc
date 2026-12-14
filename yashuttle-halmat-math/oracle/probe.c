/* probe.c — yaHALMAT2 H2 tier oracle driver (batch sw-151, #48 row 15).
 *
 * Drives the VERBATIM stock H2 sources (stock/) directly and prints raw
 * bits for everything: IBM hex-float words as %08x msw/lsw pairs, every
 * native double as its raw IEEE-754 pattern in 16 hex digits (batch
 * standard), strings raw between ~~ markers. Rust tests/golden.rs
 * reproduces these lines from the port and byte-compares.
 *
 * literal.c/ebcdic.c are only present because stock value.c calls
 * literal.c's ibm_hex_float_to_double (the H1 seam); they compile with
 * no HAVE_ZLIB (the popen-gzip fallback paths are never reached by the
 * probe), so this oracle needs no zlib at all.
 *
 * Usage: probe <scenario>   (value | random | matrix | trig1 | trig2)
 */
#include <stdio.h>
#include <stdint.h>
#include <math.h>
#include <string.h>
#include <inttypes.h>

#include "value.h"
#include "hal_fpu.h"
#include "hal_random.h"
#include "hal_matrix.h"
#include "hal_transcendental.h"

static void pw(const char *tag, halmat_scalar_t s) {
    printf("%s %08x %08x %d\n", tag, s.msw, s.lsw, (int)s.double_precision);
}

static void pd(const char *tag, double d) {
    uint64_t bits;
    memcpy(&bits, &d, sizeof bits);
    printf("%s %016llx\n", tag, (unsigned long long)bits);
}

static void ps(const char *tag, const char *s) {
    printf("%s ~%s~\n", tag, s);
}

static void pn(const char *tag, long v) { printf("%s %ld\n", tag, v); }

static void pfpu(const char *tag, hal_fpu_state_t *f) {
    printf("%s f1=%08x f3=%08x f5=%08x f7=%08x\n", tag, f->f1, f->f3, f->f5, f->f7);
}

/* literal double -> scalar words, printing the words first */
static halmat_scalar_t fd(double v, bool dbl) {
    halmat_scalar_t s = halmat_scalar_from_double(v, dbl);
    return s;
}

static halmat_scalar_t mkw(uint32_t msw, uint32_t lsw, bool dbl) {
    halmat_scalar_t s;
    s.double_precision = dbl;
    s.msw = msw;
    s.lsw = lsw;
    return s;
}

/* ------------------------------------------------------------ value */
static void sc_value(void) {
    int32_t ints[] = {0, 1, -1, 15, 16, -16, 32767, -32768, 100000, 2147483647, -2147483647 - 1};
    for (size_t i = 0; i < sizeof ints / sizeof ints[0]; i++) {
        for (int d = 0; d < 2; d++) {
            char t[32];
            sprintf(t, "FROMI%d_%d", (int)ints[i], d);
            pw(t, halmat_scalar_from_integer(ints[i], d != 0));
        }
    }
    double tv[] = {0.5, -0.5, 1.5, 2.5, 3.5, -7.5, -7.2, 7.2, 100.5, 0.9, 2.9, 7.6,
                   -50000000000.0, 2000000000.0, -2000000000.0, 2147483648.0, 0.0,
                   /* clamp-edge pins (poison gate): CVFX edges at the
                    * rounded value, and int32-wide just under the clamp */
                   32766.9, 32767.8, -32767.9, -32768.2, 2147483646.6};
    for (size_t i = 0; i < sizeof tv / sizeof tv[0]; i++) {
        for (int d = 0; d < 2; d++) {
            halmat_scalar_t s = fd(tv[i], d != 0);
            char t[48];
            sprintf(t, "TOI_%d", d);
            pn(t, (long)halmat_scalar_to_integer(s));
            sprintf(t, "TOIW_%d", d);
            pn(t, (long)halmat_scalar_to_integer_wide(s));
            sprintf(t, "TOIWIDE_%d", d);
            pn(t, (long)halmat_double_to_integer_wide(tv[i]));
        }
    }
    double fv[] = {0.0, -0.0, 0.1, 1.0, 3.75, 3383.5, -2.5, 1e100, 1e-100,
                   123456789.0, 16.0, 0.0625, 0.06249999, -1e-300, 268435456.0};
    for (size_t i = 0; i < sizeof fv / sizeof fv[0]; i++) {
        for (int d = 0; d < 2; d++) {
            halmat_scalar_t s = fd(fv[i], d != 0);
            char t[48];
            sprintf(t, "FD_%d", d);
            pw(t, s);
            sprintf(t, "FD2D_%d", d);
            pd(t, halmat_scalar_to_double(s));
        }
    }
    struct { uint32_t msw, lsw; bool dbl; } tw[] = {
        {0x41200000u, 0u, false}, {0x40200000u, 0u, false}, {0xc1100000u, 0u, false},
        {0x00000000u, 0x10000000u, true},  /* char 0, fraction-only (unnormalized) */
        {0xffffffffu, 0xffffffffu, true},  /* sign+char127+full fraction */
        {0x41100000u, 0x00000001u, true},  /* 1.0 + 1 lsb of double fraction */
        {0x47f00000u, 0u, false},          /* char 127 = max */
    };
    for (size_t i = 0; i < sizeof tw / sizeof tw[0]; i++) {
        char t[32];
        sprintf(t, "TD%zu", i);
        pd(t, halmat_scalar_to_double(mkw(tw[i].msw, tw[i].lsw, tw[i].dbl)));
    }

    /* arithmetic: value pairs (single and mixed-precision) */
    struct { double a, b; } ar[] = {
        {1.5, 2.25}, {2.25, 1.5}, {1.0, -1.0}, {3.0, 3.0}, {1e20, 1.0},
        {1.0, 1e-8}, {16777216.0, 1.0}, {0.0, 5.0}, {5.0, 0.0}, {2.0, 4.0},
        {100.0, 0.001}, {-7.5, 2.5}, {1e30, 1e-30}, {1.0, 2.44140625e-5},  /* 16^-4 align */
        {1.0, 1.0 / 67108864.0},  /* char-diff 6 align */
    };
    for (size_t i = 0; i < sizeof ar / sizeof ar[0]; i++) {
        for (int d = 0; d < 3; d++) { /* 0: S,S  1: D,S  2: D,D */
            halmat_scalar_t a = fd(ar[i].a, d != 0);
            halmat_scalar_t b = fd(ar[i].b, d != 2);
            char t[16];
            sprintf(t, "ADD_%d", d); pw(t, halmat_scalar_add(a, b));
            sprintf(t, "SUB_%d", d); pw(t, halmat_scalar_sub(a, b));
            sprintf(t, "SUBR_%d", d); pw(t, halmat_scalar_sub(b, a));
            sprintf(t, "MUL_%d", d); pw(t, halmat_scalar_multiply(a, b));
            halmat_scalar_t q;
            bool ok = halmat_scalar_divide(a, b, &q);
            sprintf(t, "DIV_%d", d);
            if (ok) pw(t, q); else pn(t, -1);
            sprintf(t, "DIVR_%d", d);
            ok = halmat_scalar_divide(b, a, &q);
            if (ok) pw(t, q); else pn(t, -1);
        }
    }
    /* exact cancellation + zero-dividend/divisor corners on raw words */
    {
        halmat_scalar_t one = mkw(0x41100000u, 0u, true);
        halmat_scalar_t zero = halmat_scalar_zero(true);
        halmat_scalar_t q;
        pw("CANCEL", halmat_scalar_sub(one, one));
        pn("DIVZERO", (long)halmat_scalar_divide(one, zero, &q));
        pw("DIVZERODIV", (halmat_scalar_divide(zero, one, &q), q));
        /* characteristic clamp corners (id: clamps to [0,127], documented) */
        halmat_scalar_t big = mkw(0x47f00000u, 0u, false); /* char127 max single */
        pw("MULOVF", halmat_scalar_multiply(big, big));
        pw("ADDNEGU", halmat_scalar_sub(mkw(0x01100000u, 0u, false), mkw(0x47f00000u, 0u, false)));
    }

    /* WRITE-format strings */
    double fmtv[] = {0.0, 3.75, 1.4142132, -0.5, 1e100, 1e-8, 12345.678, 268435456.0, -1234.5};
    for (size_t i = 0; i < sizeof fmtv / sizeof fmtv[0]; i++) {
        char t[32];
        halmat_scalar_t s = fd(fmtv[i], false);
        char buf[32];
        halmat_scalar_format(s, buf, sizeof buf);
        sprintf(t, "FMTS%zu", i);
        ps(t, buf);
        s = fd(fmtv[i], true);
        halmat_scalar_format(s, buf, sizeof buf);
        sprintf(t, "FMTD%zu", i);
        ps(t, buf);
    }
    /* true-zero words with sign bit set stay " 0.0" (true-zero rule) */
    {
        char buf[32];
        halmat_scalar_format(mkw(0x80000000u, 0u, false), buf, sizeof buf);
        ps("FMT_NEGZERO", buf);
    }
}

/* ------------------------------------------------------------ random */
static void sc_random(void) {
    int32_t cv[] = {0, 1, -1, 1435, 65539, 2147483647, -2147483647 - 1};
    for (size_t i = 0; i < sizeof cv / sizeof cv[0]; i++) {
        pn("CVFL_IN", (long)cv[i]);
        pw("CVFL", hrfp_cvfl(cv[i]));
    }
    /* hrfp primitives on fixed word pairs */
    struct { uint32_t am, al, bm, bl; } pr[] = {
        {0x41100000u, 0u, 0x41200000u, 0u},          /* 1.0 d, 2.0 d */
        {0x41100000u, 0u, 0xc1100000u, 0u},          /* 1.0, -1.0 */
        {0x00000000u, 0x10000000u, 0x41100000u, 0u}, /* unnormalized frac-only vs 1.0 */
        {0x41200000u, 0x8000000u, 0x3d200000u, 0u},  /* 2.05d-ish x 2^-15 */
        {0xc3100000u, 0u, 0x41100000u, 0x1u},        /* -64-ish d x tiny-double */
        {0x47100000u, 0u, 0x3d200000u, 0u},          /* 16^7 x 2^-15 */
    };
    for (size_t i = 0; i < sizeof pr / sizeof pr[0]; i++) {
        halmat_scalar_t a = mkw(pr[i].am, pr[i].al, true), b = mkw(pr[i].bm, pr[i].bl, true);
        char t[16];
        sprintf(t, "ADDE_%zu", i); pw(t, hrfp_addE(&a, &b));
        sprintf(t, "SUBE_%zu", i); pw(t, hrfp_subE(&a, &b));
        sprintf(t, "MULE_%zu", i); pw(t, hrfp_mulE(&a, &b));
        sprintf(t, "MULQE_%zu", i); pw(t, hrfp_mulQeE(&a, &b));
        if (pr[i].bm || pr[i].bl) { sprintf(t, "DIVE_%zu", i); pw(t, hrfp_divE(&a, &b)); }
    }
    /* align-drop corners inside addE (shift >= 13/14) */
    for (int sh = 12; sh <= 15; sh++) {
        halmat_scalar_t a = mkw(0x41100000u, 0x00000001u, true);
        char tbuf[16];
        int e = 65 - sh; /* char-diff sh vs a (a is char 65) */
        halmat_scalar_t b;
        b.double_precision = true;
        b.lsw = 0u;
        b.msw = ((uint32_t)e << 24) | 0x400000u; /* fraction 6*16^-1 */
        sprintf(tbuf, "ADDSH%d", sh); pw(tbuf, hrfp_addE(&a, &b));
        sprintf(tbuf, "SUBSH%d", sh); pw(tbuf, hrfp_subE(&a, &b));
    }
    /* RANU: 24 fresh draws, seed+f1 after each */
    {
        hal_random_state_t rng;
        hal_fpu_state_t fpu;
        hal_random_init(&rng);
        hal_fpu_init(&fpu);
        for (int i = 0; i < 24; i++) {
            halmat_scalar_t x = hal_random_next(&rng, &fpu);
            printf("RANU %d %08x %08x %d seed=%08x\n", i, x.msw, x.lsw,
                   (int)x.double_precision, (unsigned)rng.seed);
        }
        pfpu("RANU_END", &fpu);
    }
    /* RANU with a nonzero incoming f1 leak (hal_fpu.h chain) */
    {
        hal_random_state_t rng;
        hal_fpu_state_t fpu;
        hal_random_init(&rng);
        hal_fpu_init(&fpu);
        fpu.f1 = 0x41200000u;
        for (int i = 0; i < 8; i++) {
            halmat_scalar_t x = hal_random_next(&rng, &fpu);
            printf("RANUL %d %08x %08x %d f1=%08x\n", i, x.msw, x.lsw,
                   (int)x.double_precision, fpu.f1);
        }
    }
    /* RANDOMG: 5 fresh draws */
    {
        hal_random_state_t rng;
        hal_fpu_state_t fpu;
        hal_random_init(&rng);
        hal_fpu_init(&fpu);
        for (int i = 0; i < 5; i++) {
            halmat_scalar_t x = hal_randomg_next(&rng, &fpu);
            printf("RANDG %d %08x %08x %d f1=%08x\n", i, x.msw, x.lsw,
                   (int)x.double_precision, fpu.f1);
        }
    }
    /* id 40 repro shape: X=RANDOM;Y=RANDOM;Z=X**2+Y**2 (value.c arith);
     * V=RANDOM; — the exact chain that exposed the alignment bug */
    {
        hal_random_state_t rng;
        hal_fpu_state_t fpu;
        hal_random_init(&rng);
        hal_fpu_init(&fpu);
        for (int it = 0; it < 3; it++) {
            halmat_scalar_t x = hal_random_next(&rng, &fpu);
            halmat_scalar_t y = hal_random_next(&rng, &fpu);
            halmat_scalar_t x2 = halmat_scalar_multiply(x, x);
            halmat_scalar_t y2 = halmat_scalar_multiply(y, y);
            halmat_scalar_t z = halmat_scalar_add(x2, y2);
            halmat_scalar_t v = hal_random_next(&rng, &fpu);
            printf("CHAIN%d ", it);
            printf("%08x %08x | %08x %08x | %08x %08x | %08x %08x | f1=%08x\n",
                   x.msw, x.lsw, y.msw, y.lsw, z.msw, z.lsw, v.msw, v.lsw, fpu.f1);
        }
    }
}

/* ------------------------------------------------------------ matrix */
static void print_mat(const char *tag, const halmat_scalar_t *m, int n) {
    for (int i = 0; i < n * n; i++) {
        char t[24];
        sprintf(t, "%s_%d", tag, i);
        pw(t, m[i]);
    }
}

static void fill(halmat_scalar_t *m, const int *vals, int n, bool dbl) {
    for (int i = 0; i < n * n; i++) m[i] = halmat_scalar_from_double((double)vals[i], dbl);
}

static void sc_matrix(void) {
    hal_fpu_state_t fpu;

    /* N==2 closed form, with and without an incoming f1 leak */
    {
        int v2[] = {2, 1, 1, 3};
        halmat_scalar_t in[4], out[4];
        for (int leak = 0; leak < 2; leak++) {
            hal_fpu_init(&fpu);
            if (leak) fpu.f1 = 0x40800000u; /* 0.5 leftover */
            fill(in, v2, 2, false);
            bool ok = hal_matrix_invert_single(in, 2, out, &fpu);
            pn("INV2_OK", (long)ok);
            print_mat("INV2", out, 2);
            pfpu("INV2_F", &fpu);
        }
    }
    /* N==3 (MM14S3 branch) */
    {
        int v3[] = {4, 3, 2, 1, 5, 7, 3, 1, 6};
        halmat_scalar_t in[9], out[9];
        hal_fpu_init(&fpu);
        fill(in, v3, 3, false);
        pn("INV3_OK", (long)hal_matrix_invert_single(in, 3, out, &fpu));
        print_mat("INV3", out, 3);
        pfpu("INV3_F", &fpu);
    }
    /* general N==4 */
    {
        int v4[] = {2, 1, 0, 0, 1, 3, 1, 0, 0, 1, 4, 1, 0, 0, 1, 5};
        halmat_scalar_t in[16], out[16];
        hal_fpu_init(&fpu);
        fill(in, v4, 4, false);
        pn("INV4_OK", (long)hal_matrix_invert_single(in, 4, out, &fpu));
        print_mat("INV4", out, 4);
        pfpu("INV4_F", &fpu);
        fill(in, v4, 4, true);
        pn("INVD4_OK", (long)hal_matrix_invert_double(in, 4, out));
        print_mat("INVD4", out, 4);
    }
    /* singular cases, incl. the repeated-singular determinism shape
     * (test_repeated_singular_inverse.hal) */
    {
        int s2[] = {1, 2, 2, 4};
        int s3[] = {1, 2, 3, 2, 4, 6, 1, 1, 1};
        int z4[] = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
        halmat_scalar_t in[16], out[16];
        hal_fpu_init(&fpu);
        fill(in, s2, 2, false);
        for (int r = 0; r < 3; r++) pn("SING2", (long)hal_matrix_invert_single(in, 2, out, &fpu));
        fill(in, s3, 3, false);
        for (int r = 0; r < 3; r++) {
            pn("SING3", (long)hal_matrix_invert_single(in, 3, out, &fpu));
            pfpu("SING3_F", &fpu);
        }
        fill(in, z4, 4, false);
        pn("SING4", (long)hal_matrix_invert_single(in, 4, out, &fpu));
        fill(in, s2, 2, true);
        pn("SINGD2", (long)hal_matrix_invert_double(in, 2, out));
        fill(in, s3, 3, true);
        pn("SINGD3", (long)hal_matrix_invert_double(in, 3, out));
    }
    /* determinant, general N>=4 path (MM12SN) */
    {
        int v4[] = {3, 1, 0, 2, 1, 4, 1, 0, 0, 1, 5, 1, 2, 0, 1, 6};
        halmat_scalar_t in[16];
        fill(in, v4, 4, false);
        pw("DET4", hal_matrix_determinant_single(in, 4));
        int v5[] = {5, 1, 0, 0, 2, 1, 4, 1, 0, 0, 0, 1, 5, 1, 0, 0, 0, 1, 6, 1, 2, 0, 0, 1, 7};
        halmat_scalar_t in5[25];
        for (int i = 0; i < 25; i++) in5[i] = halmat_scalar_from_double((double)v5[i], false);
        pw("DET5", hal_matrix_determinant_single(in5, 5));
    }
    /* double-precision inverses N==2/N==3 */
    {
        int v2[] = {2, 1, 1, 3};
        int v3[] = {4, 3, 2, 1, 5, 7, 3, 1, 6};
        halmat_scalar_t in[9], out[9];
        fill(in, v2, 2, true);
        pn("INVD2_OK", (long)hal_matrix_invert_double(in, 2, out));
        print_mat("INVD2", out, 2);
        fill(in, v3, 3, true);
        pn("INVD3_OK", (long)hal_matrix_invert_double(in, 3, out));
        print_mat("INVD3", out, 3);
    }
    /* out-of-range n guard */
    {
        halmat_scalar_t in[1] = {mkw(0x41100000u, 0u, false)}, out[1];
        hal_fpu_init(&fpu);
        pn("INV0", (long)hal_matrix_invert_single(in, 0, out, &fpu));
        pn("INVD9", (long)hal_matrix_invert_double(in, 9, out));
    }
}

/* ------------------------------------------------- transcendentals 1 */
static void sc_trig1(void) {
    hal_fpu_state_t fpu;

    struct { const char *tag; double v; } ex[] = {
        {"EXP0", 0.0}, {"EXP1", 2.0}, {"EXPN", -1.0}, {"EXPP", 50.0}, {"EXPQ", -100.0},
    };
    for (size_t i = 0; i < sizeof ex / sizeof ex[0]; i++) {
        hal_fpu_init(&fpu);
        halmat_scalar_t x = fd(ex[i].v, false);
        pw(ex[i].tag, hal_exp_single(x, &fpu));
        pfpu(ex[i].tag, &fpu);
    }
    struct { const char *tag; double v; } lg[] = {
        {"LOG1", 1.0}, {"LOG2", 2.0}, {"LOGH", 0.5}, {"LOGL", 0.001},
        {"LOGM", 0.99999}, {"LOGT", 1.5},
    };
    for (size_t i = 0; i < sizeof lg / sizeof lg[0]; i++) {
        hal_fpu_init(&fpu);
        halmat_scalar_t x = fd(lg[i].v, false);
        pw(lg[i].tag, hal_log_single(x, &fpu));
        pfpu(lg[i].tag, &fpu);
    }
    /* LOG then top-level F1 reset then LOG again (interp's documented
     * top-level behavior) + ATANH's no-reset internal ACALL LOG */
    {
        hal_fpu_init(&fpu);
        halmat_scalar_t x = fd(2.0, false);
        pw("LOGC1", hal_log_single(x, &fpu));
        pfpu("LOGC1", &fpu);
        fpu.f1 = 0; /* top-level reset */
        pw("LOGC2", hal_log_single(x, &fpu));
        pfpu("LOGC2", &fpu);
    }
    struct { const char *tag; double v; } an[] = {
        {"ATANT", 0.00001}, {"ATANS", 0.1}, {"ATANH1", 0.5}, {"ATANH2", -0.5}, {"ATANS2", -0.1},
    };
    for (size_t i = 0; i < sizeof an / sizeof an[0]; i++) {
        hal_fpu_init(&fpu);
        halmat_scalar_t x = fd(an[i].v, false);
        pw(an[i].tag, hal_atanh_single(x, &fpu));
        pfpu(an[i].tag, &fpu);
    }
    struct { const char *tag; double v; } as[] = {
        {"ASINHZ", -0.5}, {"ASINHA", 0.5}, {"ASINHT", 0.0001}, {"ASINHB", 200.0}, {"ASINHC", -200.0},
    };
    for (size_t i = 0; i < sizeof as / sizeof as[0]; i++) {
        hal_fpu_init(&fpu);
        halmat_scalar_t x = fd(as[i].v, false);
        pw(as[i].tag, hal_asinh_single(x, &fpu));
        pfpu(as[i].tag, &fpu);
    }
    struct { const char *tag; double v; } sh[] = {
        {"SINH0", 0.0}, {"SINHA", 0.5}, {"SINHB", 2.0}, {"SINHC", -2.0}, {"SINHD", 100.0},
    };
    for (size_t i = 0; i < sizeof sh / sizeof sh[0]; i++) {
        hal_fpu_init(&fpu);
        halmat_scalar_t x = fd(sh[i].v, false);
        pw(sh[i].tag, hal_sinh_single(x, &fpu));
        pfpu(sh[i].tag, &fpu);
    }
    struct { const char *tag; double v; } ch[] = {
        {"COSH0", 0.0}, {"COSHA", 0.5}, {"COSHB", 100.0},
    };
    for (size_t i = 0; i < sizeof ch / sizeof ch[0]; i++) {
        hal_fpu_init(&fpu);
        halmat_scalar_t x = fd(ch[i].v, false);
        pw(ch[i].tag, hal_cosh_single(x, &fpu));
        pfpu(ch[i].tag, &fpu);
    }
    struct { const char *tag; double v; } th[] = {
        {"TANHA", 0.00001}, {"TANHB", 0.1}, {"TANHC", 0.5}, {"TANHD", 2.0}, {"TANHE", -2.0}, {"TANHF", 10.0},
    };
    for (size_t i = 0; i < sizeof th / sizeof th[0]; i++) {
        hal_fpu_init(&fpu);
        halmat_scalar_t x = fd(th[i].v, false);
        pw(th[i].tag, hal_tanh_single(x, &fpu));
        pfpu(th[i].tag, &fpu);
    }
    struct { const char *tag; double v; } ac[] = {
        {"ACOSHA", 1.0}, {"ACOSHB", 1.5}, {"ACOSHC", 5.0}, {"ACOSHD", 1000000.0},
    };
    for (size_t i = 0; i < sizeof ac / sizeof ac[0]; i++) {
        hal_fpu_init(&fpu);
        halmat_scalar_t x = fd(ac[i].v, false);
        pw(ac[i].tag, hal_arccosh_single(x, &fpu));
        pfpu(ac[i].tag, &fpu);
    }
    struct { const char *tag; double v; } sq[] = {
        {"SQRTA", 1.25}, {"SQRTB", 2.0}, {"SQRTC", 0.0625}, {"SQRTD", 100.0},
    };
    for (size_t i = 0; i < sizeof sq / sizeof sq[0]; i++) {
        hal_fpu_init(&fpu);
        halmat_scalar_t x = fd(sq[i].v, false);
        pw(sq[i].tag, hal_sqrt_single(x, &fpu));
        pfpu(sq[i].tag, &fpu);
    }
    /* raw-word inputs at the first-diff points of the poison
     * distinguishability sweeps (oracle/sweep/): atanh just past the
     * 0.125 threshold boundary, tanh just past 0.6374, sqrt inputs
     * whose A0-seed ULP survives into the answer */
    {
        hal_fpu_init(&fpu);
        pw("ATANSW", hal_atanh_single(mkw(0x40200040u, 0u, false), &fpu));
        pfpu("ATANSW", &fpu);
        hal_fpu_init(&fpu);
        pw("TANHW", hal_tanh_single(mkw(0x40A34000u, 0u, false), &fpu));
        pfpu("TANHW", &fpu);
        hal_fpu_init(&fpu);
        pw("SQRTW1", hal_sqrt_single(mkw(0x66003255u, 0u, false), &fpu));
        pfpu("SQRTW1", &fpu);
        hal_fpu_init(&fpu);
        pw("SQRTW2", hal_sqrt_single(mkw(0x3C013871u, 0u, false), &fpu));
        pfpu("SQRTW2", &fpu);
    }
    /* the trace-verified ASINH(-0.5)->SQRT(1.25) chain in one fpu state */
    {
        hal_fpu_init(&fpu);
        halmat_scalar_t a = fd(-0.5, false);
        pw("ASQ_A", hal_asinh_single(a, &fpu));
        pfpu("ASQ_A", &fpu);
        halmat_scalar_t s = fd(1.25, false);
        pw("ASQ_S", hal_sqrt_single(s, &fpu));
        pfpu("ASQ_S", &fpu);
    }
}

/* ------------------------------------------------- transcendentals 2 */
static void sc_trig2(void) {
    /* DSQRT — id 63 repro (TOTAL/COUNT=3383.5) + corners + the raw
     * first-diff input from the dsqrt_thresh distinguishability sweep
     * (mantissa in the [0x20000000,0x30000000) table-select band) */
    double dv[] = {3383.5, 2.0, 1.0, 0.25};
    for (size_t i = 0; i < sizeof dv / sizeof dv[0]; i++) {
        pw("DSQRT", hal_sqrt_double(fd(dv[i], true)));
    }
    pw("DSQRTW", hal_sqrt_double(mkw(0x40408000u, 0u, true)));
    /* TAN single incl. near-singularity (error 12) */
    double tv[] = {0.1, 1.0, 2.0, 3.0, -0.7, 1.5707963, 0.7853981};
    for (size_t i = 0; i < sizeof tv / sizeof tv[0]; i++) {
        bool sing = false;
        halmat_scalar_t r = hal_tan_single(fd(tv[i], false), &sing);
        printf("TAN %d %08x %08x %d\n", (int)sing, r.msw, r.lsw, (int)r.double_precision);
    }
    /* DTAN double (GOOGLE-PARALLAX shape: TAN(ANGULAR_SHIFT 2**(-1))) */
    double dtv[] = {0.25, 1.0, 1.5707, 3.5, -0.3};
    for (size_t i = 0; i < sizeof dtv / sizeof dtv[0]; i++) {
        bool sing = false;
        halmat_scalar_t r = hal_tan_double(fd(dtv[i], true), &sing);
        printf("DTAN %d %08x %08x %d\n", (int)sing, r.msw, r.lsw, (int)r.double_precision);
    }
    /* QDEDR (every double "/" compiles to this — id 69) */
    {
        struct { double a, b; } qd[] = {{5.0, 3.0}, {1.0, 3.0}, {7.0, 9.0}, {-2.0, 8.0}, {1e20, 3.0}};
        for (size_t i = 0; i < sizeof qd / sizeof qd[0]; i++) {
            pw("QDEDR", hal_qdedr_double(fd(qd[i].a, true), fd(qd[i].b, true)));
        }
    }
    /* ATAN single: every reduction path */
    double av[] = {0.0, 0.00001, 0.1, 0.25, 0.268, 1.0, 2.0, 100.0};
    for (size_t i = 0; i < sizeof av / sizeof av[0]; i++) {
        pw("ATAN", hal_atan_single(fd(av[i], false)));
    }
    /* ARCTAN2 single quadrants + corners */
    {
        struct { double s, c; } a2[] = {
            {1, 1}, {1, -1}, {-1, 1}, {-1, -1}, {3, 4}, {0, 1}, {1, 0},
            {0.5, -0.5}, {-2, -2}, {0.00001, 1}, {100, 0.01},
        };
        for (size_t i = 0; i < sizeof a2 / sizeof a2[0]; i++) {
            pw("ATAN2S", hal_atan2_single(fd(a2[i].s, false), fd(a2[i].c, false)));
        }
    }
    /* ARCTAN2 double: quadrants, id-51 K=3 pivot (5/3 shape), and the
     * CHKHI/CHKLO/SCALE + delta paths (16**±k constructed scalars) */
    {
        struct { double s, c; } a2[] = {
            {1, 1}, {-1, 1}, {1, -1}, {-1, -1}, {5, 3}, {0, 2}, {2, 0},
        };
        for (size_t i = 0; i < sizeof a2 / sizeof a2[0]; i++) {
            pw("ATAN2D", hal_atan2_double(fd(a2[i].s, true), fd(a2[i].c, true)));
        }
        pw("ATAN2D_PIO2", hal_atan2_double(fd(1.0, true), fd(pow(16.0, 17.0), true)));
        pw("ATAN2D_ZERO", hal_atan2_double(fd(1.0, true), fd(pow(16.0, 20.0), true)));
        pw("ATAN2D_SC1", hal_atan2_double(fd(pow(16.0, -60.0), true), fd(pow(16.0, -52.0), true)));
        pw("ATAN2D_SC2", hal_atan2_double(fd(pow(16.0, 61.0), true), fd(pow(16.0, 50.0), true)));
        pw("ATAN2D_NEGS", hal_atan2_double(fd(-1.0, true), fd(-3.0, true)));
    }
    /* EXP/LOG f1-chain into TAN: shared register file across calls */
    {
        hal_fpu_state_t fpu;
        hal_fpu_init(&fpu);
        pw("CH_EXP", hal_exp_single(fd(1.0, false), &fpu));
        pfpu("CH_EXP", &fpu);
        pw("CH_LOG", hal_log_single(fd(2.0, false), &fpu));
        pfpu("CH_LOG", &fpu);
        bool sing = false;
        pw("CH_TAN", hal_tan_single(fd(0.5, false), &sing));
        pw("CH_SQ", hal_sqrt_single(fd(2.0, false), &fpu));
        pfpu("CH_SQ", &fpu);
        pw("CH_SIN", hal_sinh_single(fd(2.0, false), &fpu));
        pfpu("CH_SIN", &fpu);
    }
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: %s <value|random|matrix|trig1|trig2>\n", argv[0]);
        return 2;
    }
    if (!strcmp(argv[1], "value")) sc_value();
    else if (!strcmp(argv[1], "random")) sc_random();
    else if (!strcmp(argv[1], "matrix")) sc_matrix();
    else if (!strcmp(argv[1], "trig1")) sc_trig1();
    else if (!strcmp(argv[1], "trig2")) sc_trig2();
    else {
        fprintf(stderr, "unknown scenario %s\n", argv[1]);
        return 2;
    }
    return 0;
}

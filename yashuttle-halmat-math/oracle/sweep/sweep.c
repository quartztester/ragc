/* sweep.c — stock-vs-mutated-stock distinguishability sweep (poison gate
 * evidence for yashuttle-halmat-math, batch sw-151).
 *
 * Same code compiled twice: once against the pristine stock sources, once
 * against a copy with ONE mutant constant edited (run_sweeps.sh drives
 * that with sed on the stock #defines). Both binaries print the same raw
 * input grid -> raw output words; `cmp` decides whether the mutated
 * constant is distinguishable ANYWHERE in the swept grid, at bit level.
 *
 * Usage: sweep <exp|log|atanh|tanh|sqrt|dsqrt|dtan|lecra>
 * Output: one line per case, raw %08x words (never rounded decimals).
 */
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <stdlib.h>

#include "value.h"
#include "hal_fpu.h"
#include "hal_random.h"
#include "hal_matrix.h"
#include "hal_transcendental.h"

static halmat_scalar_t mk(uint32_t msw, uint32_t lsw, bool dbl) {
    halmat_scalar_t s;
    s.double_precision = dbl;
    s.msw = msw;
    s.lsw = lsw;
    return s;
}

/* deterministic LCG so base and mutant runs see identical grids */
static uint64_t lcg = 0x5DEECE66Dull;
static uint32_t rnd(void) {
    lcg = lcg * 6364136223846793005ull + 1442695040888963407ull;
    return (uint32_t)(lcg >> 32);
}

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    const char *sc = argv[1];
    hal_fpu_state_t fpu;

    if (!strcmp(sc, "exp")) {
        /* dense char/mantissa grid + 400k random words over the whole
         * single-precision space (incl. beyond the caller's domain guard
         * — the guard is caller-side, the routine itself still runs) */
        for (uint32_t ch = 0x30; ch <= 0x7F; ch++)
            for (uint32_t sig = 0; sig < 2; sig++)
                for (uint32_t m = 0x100000u; m < 0x1000000u; m += 0x100000u) {
                    uint32_t w = (sig << 31) | (ch << 24) | m;
                    hal_fpu_init(&fpu);
                    halmat_scalar_t r = hal_exp_single(mk(w, 0, false), &fpu);
                    printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
                }
        for (int i = 0; i < 400000; i++) {
            uint32_t w = rnd() & 0xFF7FFFFFu; /* char byte kept in range */
            hal_fpu_init(&fpu);
            halmat_scalar_t r = hal_exp_single(mk(w, 0, false), &fpu);
            printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
        }
    } else if (!strcmp(sc, "log")) {
        /* boundary band around SQRT(2)/2 mantissa: EVERY single-precision
         * mantissa whose shifted comparison operand can reach the
         * LOG_CONST_LIMIT tie position, step 1 across 0x5A7000..0x5A9800 */
        for (uint32_t ch = 0x40; ch <= 0x64; ch++) {
            for (uint32_t m = 0x5A7000u; m <= 0x5A9800u; m++) {
                uint32_t w = (ch << 24) | m;
                hal_fpu_init(&fpu);
                halmat_scalar_t r = hal_log_single(mk(w, 0, false), &fpu);
                printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
            }
            for (uint32_t m = 0x100000u; m < 0x1000000u; m += 0x80000u) {
                uint32_t w = (ch << 24) | m;
                hal_fpu_init(&fpu);
                halmat_scalar_t r = hal_log_single(mk(w, 0, false), &fpu);
                printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
            }
        }
        for (int i = 0; i < 200000; i++) {
            uint32_t w = (rnd() & 0x7F7FFFFFu) | 0x40000000u;
            hal_fpu_init(&fpu);
            halmat_scalar_t r = hal_log_single(mk(w, 0, false), &fpu);
            printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
        }
    } else if (!strcmp(sc, "atanh")) {
        /* gap band between MLIM-mutated (0.125) and real (0.1875)
         * thresholds: every mantissa in [0x1E0000, 0x340000] step 0x40,
         * char 0x40, both signs, plus dense randoms in [0,1) */
        for (uint32_t sig = 0; sig < 2; sig++) {
            for (uint32_t m = 0x1E0000u; m <= 0x340000u; m += 0x40u) {
                uint32_t w = (sig << 31) | (0x40u << 24) | m;
                hal_fpu_init(&fpu);
                halmat_scalar_t r = hal_atanh_single(mk(w, 0, false), &fpu);
                printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
            }
            for (uint32_t ch = 0x30; ch < 0x41; ch++)
                for (uint32_t m = 0x100000u; m < 0x1000000u; m += 0x4000u) {
                    uint32_t w = (sig << 31) | (ch << 24) | m;
                    hal_fpu_init(&fpu);
                    halmat_scalar_t r = hal_atanh_single(mk(w, 0, false), &fpu);
                    printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
                }
        }
    } else if (!strcmp(sc, "tanh")) {
        for (uint32_t sig = 0; sig < 2; sig++) {
            for (uint32_t m = 0x000000u; m < 0x1000000u; m += 0x1000u) {
                uint32_t w = (sig << 31) | (0x40u << 24) | m;
                hal_fpu_init(&fpu);
                halmat_scalar_t r = hal_tanh_single(mk(w, 0, false), &fpu);
                printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
            }
            for (uint32_t ch = 0x41; ch <= 0x42; ch++)
                for (uint32_t m = 0x100000u; m < 0x1000000u; m += 0x10000u) {
                    uint32_t w = (sig << 31) | (ch << 24) | m;
                    hal_fpu_init(&fpu);
                    halmat_scalar_t r = hal_tanh_single(mk(w, 0, false), &fpu);
                    printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
                }
        }
    } else if (!strcmp(sc, "sqrt")) {
        for (uint32_t ch = 0x20; ch <= 0x60; ch++)
            for (uint32_t m = 0x100000u; m < 0x1000000u; m += 0x200000u) {
                uint32_t w = (ch << 24) | m;
                hal_fpu_init(&fpu);
                halmat_scalar_t r = hal_sqrt_single(mk(w, 0, false), &fpu);
                printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
            }
        for (int i = 0; i < 400000; i++) {
            uint32_t w = (rnd() & 0x7F7FFFFFu);
            hal_fpu_init(&fpu);
            halmat_scalar_t r = hal_sqrt_single(mk(w, 0, false), &fpu);
            printf("%08x %08x %08x %08x\n", w, r.msw, r.lsw, fpu.f1);
        }
    } else if (!strcmp(sc, "dsqrt")) {
        /* dense mantissa grid across the 0x20000000 table-select
         * threshold (post-shift r7), several chars, lsw patterns */
        uint32_t lsws[4] = {0u, 0x80000000u, 0xFFFFFFFFu, 0x12345678u};
        for (uint32_t ch = 0x40; ch <= 0x48; ch++)
            for (uint32_t m = 0x000000u; m < 0x1000000u; m += 0x8000u)
                for (int k = 0; k < 4; k++) {
                    uint32_t w = (ch << 24) | m;
                    halmat_scalar_t r = hal_sqrt_double(mk(w, lsws[k], true));
                    printf("%08x %08x %08x\n", w, r.msw, r.lsw);
                }
        for (int i = 0; i < 200000; i++) {
            uint32_t w = (rnd() & 0x7F7FFFFFu) | 0x41000000u;
            halmat_scalar_t r = hal_sqrt_double(mk(w, rnd(), true));
            printf("%08x %08x %08x\n", w, r.msw, r.lsw);
        }
    } else if (!strcmp(sc, "dtan")) {
        for (uint32_t sig = 0; sig < 2; sig++)
            for (uint32_t ch = 0x40; ch <= 0x42; ch++)
                for (uint32_t m = 0x000000u; m < 0x1000000u; m += 0x4000u) {
                    uint32_t w = (sig << 31) | (ch << 24) | m;
                    bool sing = false;
                    halmat_scalar_t r = hal_tan_double(mk(w, (uint32_t)(m * 2654435761u), true), &sing);
                    printf("%d %08x %08x %08x\n", (int)sing, r.msw, r.lsw, w);
                }
        for (int i = 0; i < 200000; i++) {
            uint32_t w = rnd() & 0x7F7FFFFFu;
            w = (w & 0x807FFFFFu) | (0x41u << 24);
            bool sing = false;
            halmat_scalar_t r = hal_tan_double(mk(w, rnd(), true), &sing);
            printf("%d %08x %08x %08x\n", (int)sing, r.msw, r.lsw, w);
        }
    } else if (!strcmp(sc, "atan2")) {
        /* SCALE-block band: |SINARG| characteristic raw < 0x0D (where
         * the +13 rescale fires and the mutant's +12 differs), delta
         * kept inside [-51,15) so the early PI/2 / zero exits do not
         * preempt, plus the exp_sin >= 0x7D (NEG3) side as control */
        for (uint32_t sch = 0x01; sch <= 0x0C; sch++) {
            uint32_t cchars[4] = {sch + 3, sch >= 4 ? sch - 4 : 0x40, 0x41, 0x45};
            for (int c = 0; c < 4; c++)
                for (uint32_t mm = 0; mm < 64; mm++) {
                    uint32_t sw = (sch << 24) | (0x100000u + mm * 0x2B17u);
                    uint32_t cw = (cchars[c] << 24) | (0x100000u + mm * 0x9E37u);
                    halmat_scalar_t r = hal_atan2_double(
                        mk(sw, (uint32_t)(mm * 2654435761u), true),
                        mk(cw, (uint32_t)(mm * 40503u), true));
                    printf("%08x %08x %08x\n", sw, cw, r.msw);
                    printf("%08x\n", r.lsw);
                }
        }
        for (uint32_t sch = 0x7D; sch <= 0x7F; sch++)
            for (uint32_t mm = 0; mm < 256; mm++) {
                uint32_t sw = (sch << 24) | (0x100000u + mm * 0x1F1u);
                uint32_t cw = (0x41u << 24) | (0x100000u + mm);
                halmat_scalar_t r = hal_atan2_double(
                    mk(sw, mm * 7, true), mk(cw, mm * 13, true));
                printf("%08x %08x %08x\n", sw, cw, r.msw);
                printf("%08x\n", r.lsw);
            }
    } else if (!strcmp(sc, "lecra")) {
        /* LECR distinguishability through determinant_single only:
         * determinant_single's mx_div dividends are the constant 1.0 and
         * mx_negate_ws sees zeros in temp1/det exactly where the mutant
         * differs; the general invert path is NOT swept because the
         * stock C mx_div hangs on a zero DIVIDEND (normalize loop lacks
         * a !=0 guard — a C-emulation bug unreachable on the original
         * RTL's bounded division, and outside the goldenable domain).
         * Trial cap via argv[2] allows range trimming on stock hangs. */
        uint32_t pool[7] = {0u, 0x80000000u, 0x41100000u, 0xC1100000u,
                            0x40A00000u, 0x41200000u, 0x42100000u};
        int trials = argc > 2 ? atoi(argv[2]) : 20000;
        for (int trial = 0; trial < trials; trial++) {
            halmat_scalar_t in[16];
            for (int i = 0; i < 16; i++) {
                in[i] = mk(pool[rnd() % 7u], 0, false);
                /* force a unit on the diagonal: guarantees a nonzero
                 * pivot candidate exists at every elimination step */
                if ((i % 5) == 0) in[i] = mk(i == 15 ? 0x42100000u : 0x41100000u, 0, false);
            }
            halmat_scalar_t d = hal_matrix_determinant_single(in, 4);
            printf("%08x\n", d.msw);
            fflush(stdout); /* hang forensics: last line = last survived */
        }
    } else {
        return 2;
    }
    return 0;
}

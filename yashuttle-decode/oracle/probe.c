/* sw-149 decode-table oracle probe: calls the stock yaGPC2 decoder
 * (cpu_instr.c + util.c pb engine + envcache.c) VERBATIM and dumps
 * canonical decode lines for golden diffing against yashuttle-decode.
 *
 * Modes:
 *   dump-table              65536 lines "<hw1:%04x> <nm|UNDEFINED>"
 *   dump-decode <hw2-dec>   65536 lines, full canonical decode line
 *   decode-pairs            reads "hw1 hw2" decimal pairs on stdin,
 *                           one canonical decode line each
 *   tostr-pairs             same stdin grammar, one stock instr_to_str
 *                           line each (toStr disassembly grammar)
 *   dump-tostr <hw2-dec>    65536 lines, instr_to_str over every hw1
 *
 * Canonical decode line (matched):
 *   "%04x %04x %s len=%d ext=%d ia=%d ii=%d addr=%d idx=%d op=%d type=%d"
 *   then one " %c=%u" per present field char, ASCII order, then "\n".
 *   ia/ii print -1 when hasIa/hasIi is false.  UNDEFINED lines are the
 *   three leading tokens only.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "stock/cpu_instr.h"
#include "stock/instr.h"

static void dump_decode(uint32_t hw1, uint32_t hw2) {
    DInstr v;
    const InstrDesc *d = instr_decode(hw1, hw2, &v);
    if (!d) {
        printf("%04x %04x UNDEFINED\n", hw1, hw2);
        return;
    }
    printf("%04x %04x %s len=%d ext=%d ia=%d ii=%d addr=%d idx=%d op=%d type=%d",
           hw1, hw2, d->nm, v.niaIncr, v.extended ? 1 : 0,
           v.hasIa ? (int)v.ia : -1,
           v.hasIi ? (int)v.ii : -1,
           v.addrWidth, v.indexWidth, v.opType, (int)d->pb.type);
    for (int c = 0; c < DINSTR_FIELD_TABLE_SIZE; c++)
        if (v.present[c]) printf(" %c=%u", c, v.field[c]);
    printf("\n");
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe dump-table|dump-decode <hw2>|decode-pairs\n"); return 2; }
    cpu_instr_table_init();
    if (!strcmp(argv[1], "dump-table")) {
        for (uint32_t hw = 0; hw < 65536u; hw++) {
            DInstr v;
            const InstrDesc *d = instr_decode(hw, 0, &v);
            printf("%04x %s\n", hw, d ? d->nm : "UNDEFINED");
        }
        return 0;
    }
    if (!strcmp(argv[1], "dump-decode")) {
        if (argc < 3) return 2;
        uint32_t hw2 = (uint32_t)strtoul(argv[2], NULL, 10);
        for (uint32_t hw = 0; hw < 65536u; hw++) dump_decode(hw, hw2);
        return 0;
    }
    if (!strcmp(argv[1], "decode-pairs")) {
        unsigned long h1, h2;
        while (scanf("%lu %lu", &h1, &h2) == 2) dump_decode((uint32_t)h1, (uint32_t)h2);
        return 0;
    }
    if (!strcmp(argv[1], "tostr-pairs") || !strcmp(argv[1], "dump-tostr")) {
        uint32_t fixed = 0;
        if (!strcmp(argv[1], "dump-tostr")) {
            if (argc < 3) return 2;
            fixed = (uint32_t)strtoul(argv[2], NULL, 10);
        }
        char out[256];
        unsigned long h1 = 0, h2 = 0;
        int sweep = !strcmp(argv[1], "dump-tostr");
        if (sweep) {
            for (uint32_t hw = 0; hw < 65536u; hw++) {
                instr_to_str(hw, fixed, out, sizeof out);
                printf("%s\n", out);
            }
            return 0;
        }
        while (scanf("%lu %lu", &h1, &h2) == 2) {
            instr_to_str((uint32_t)h1, (uint32_t)h2, out, sizeof out);
            printf("%s\n", out);
        }
        return 0;
    }
    return 2;
}

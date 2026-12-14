/* VERBATIM copies of the five pure statics from stock debugger.c
 * (lines 125-182 and 1085-1125 of debugger.c @ this repo's stock tree):
 *   format_addr_plain, format_addr, resolve_addr, tokenize,
 *   split_digit_suffix
 * They are `static` in debugger.c, so the oracle cannot link them; they
 * are copied here byte-for-byte instead, with two documented surgeries:
 *   1. `static` removed (external linkage for the probe).
 *   2. format_addr/resolve_addr take `const SymbolTable *sym` where the
 *      stock takes `const AGEHarness *age` and only ever touches
 *      `age->sym` (mechanical s/age->sym/*sym/).
 * Everything else in debugger.c (REPL loop, dispatch, show_*, cmd_*) is
 * stdin/stdout/AGEHarness-coupled and DOCUMENT-SKIP (jWiz precedent). */
#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "symboltable.h"
#include "strfmt.h"

#define DEBUGGER_MAX_TOKENS 8 /* debugger.c:20 */

/* debugger.c:125 */
void format_addr_plain(uint32_t addr, char *out, size_t outSize) {
    as_hex(out, outSize, (long long)addr, 5);
}

/* debugger.c:132 */
void format_addr(const SymbolTable *sym, uint32_t addr, char *out, size_t outSize) {
    char hex[16];
    as_hex(hex, sizeof hex, (long long)addr, 5);

    const Symbol *label = symtable_get_label_at(sym, addr);
    if (label) {
        snprintf(out, outSize, "%s <%s>", hex, label->name);
        return;
    }
    const char *sect = symtable_get_section_at(sym, addr);
    if (sect) {
        for (int i = 0; i < sym->sectionCount; i++) {
            if (strcmp(sym->sections[i].name, sect) == 0) {
                uint32_t offset = addr - sym->sections[i].address;
                char offHex[16];
                as_hex(offHex, sizeof offHex, (long long)offset, 3);
                snprintf(out, outSize, "%s <%s+%s>", hex, sect, offHex);
                return;
            }
        }
    }
    snprintf(out, outSize, "%s", hex);
}

/* debugger.c:158 */
bool resolve_addr(const SymbolTable *sym, const char *s, uint32_t *out) {
    const char *p = s;
    if (p[0] == '0' && (p[1] == 'x' || p[1] == 'X')) p += 2;
    bool isHex = *p != '\0';
    for (const char *q = p; isHex && *q; q++) {
        if (!isxdigit((unsigned char)*q)) isHex = false;
    }
    if (isHex) {
        *out = (uint32_t)strtoul(p, NULL, 16);
        return true;
    }

    char upper[64];
    size_t n = 0;
    for (const char *q = s; *q && n < sizeof(upper) - 1; q++, n++) upper[n] = (char)toupper((unsigned char)*q);
    upper[n] = '\0';

    for (int i = 0; i < sym->symbolCount; i++) {
        if (sym->symbols[i].name && strcmp(sym->symbols[i].name, upper) == 0) {
            *out = sym->symbols[i].address;
            return true;
        }
    }
    return false;
}

/* debugger.c:1085 */
int tokenize(char *line, char *tokens[DEBUGGER_MAX_TOKENS]) {
    int n = 0;
    char *p = strtok(line, " \t");
    while (p && n < DEBUGGER_MAX_TOKENS) {
        tokens[n++] = p;
        p = strtok(NULL, " \t");
    }
    return n;
}

/* debugger.c:1101 */
int split_digit_suffix(char *tokens[DEBUGGER_MAX_TOKENS], int argc) {
    if (argc == 0 || argc >= DEBUGGER_MAX_TOKENS) return argc;
    char *tok = tokens[0];
    if (strcmp(tok, "x32") == 0) return argc;

    char *p = tok;
    while (*p && !isdigit((unsigned char)*p)) p++;
    if (p == tok || *p == '\0') return argc; /* no letters, or no digits at all */
    for (char *q = p; *q; q++) {
        if (!isdigit((unsigned char)*q)) return argc; /* letters after the digit run too -- leave it alone */
    }

    /* Copy the digit run out BEFORE truncating tok in place -- p+1 would
     * otherwise point one byte past the digit we just overwrote with the
     * new NUL terminator, not at a copy of it. */
    static char digitBuf[32];
    size_t digitLen = strlen(p);
    if (digitLen >= sizeof(digitBuf)) return argc;
    memcpy(digitBuf, p, digitLen + 1);

    *p = '\0';
    for (int i = argc; i > 1; i--) tokens[i] = tokens[i - 1];
    tokens[1] = digitBuf;
    return argc + 1;
}

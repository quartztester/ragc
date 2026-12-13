/* symtab_probe.c — oracle for the symbol_table.c port (increment 3).
 *
 * Links the PINNED stock symbol_table.c + nbfgets.c verbatim (plus the
 * engine TUs, so the same stub set as aea_probe applies) and drives
 * ReadSymbolTable / WhatIsSymbol / ResolveSymbol / DumpSymbols /
 * DumpFiles / ResolveLineAGS / ListSource* over fixture symtabs.
 * Stdout is the golden stream.  See oracle/build_symtab.sh.
 *
 * Usage: symtab_probe SYMTAB [MISSING_SYMTAB]
 */
#include "aea_engine.h"
#include "agc_symtab.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stddef.h>

/* --- deterministic stubs (same set as aea_probe.c) --- */
FILE *rfopen(const char *Filename, const char *mode) { return fopen(Filename, mode); }
void UnblockSocket(int SocketNum) { (void)SocketNum; }
void ChannelOutputAGS(int Type, int Data) { (void)Type; (void)Data; }
int ChannelInputAGS(ags_t *State) { (void)State; return 0; }
void DebuggerHookAGS(ags_t *State) { (void)State; }
void ChannelRoutineGeneric(void *State, void (*f)(void *, Client_t *)) { (void)State; (void)f; }
int DedaBuffer[9], DedaBufferCount, DedaBufferWanted, DedaBufferReadout, DedaBufferDefault;

/* layout pins: the Rust parser hardcodes these offsets */
static void
Layout (void)
{
    printf ("SIZEOF sf=%d sym=%d line=%d addr=%d\n",
            (int)sizeof (SymbolFile_t), (int)sizeof (Symbol_t),
            (int)sizeof (SymbolLine_t), (int)sizeof (Address_t));
    printf ("OFFSYM ns=%d name=%d val=%d type=%d fn=%d ln=%d\n",
            (int)offsetof (Symbol_t, Namespace), (int)offsetof (Symbol_t, Name),
            (int)offsetof (Symbol_t, Value), (int)offsetof (Symbol_t, Type),
            (int)offsetof (Symbol_t, FileName), (int)offsetof (Symbol_t, LineNumber));
    printf ("OFFLINE addr=%d fn=%d ln=%d\n",
            (int)offsetof (SymbolLine_t, CodeAddress),
            (int)offsetof (SymbolLine_t, FileName),
            (int)offsetof (SymbolLine_t, LineNumber));
}

extern int SymbolTableSize, LineTableSize, NumberFiles;
extern char SourceFiles[128][256];
Symbol_t *ResolveSymbol (char *Name, int TypeMask);
SymbolLine_t *ResolveLineAGS (int Address12);
int ReadSymbolTable (char *fname);
void WhatIsSymbol (char *SymbolName, int Arch);
void DumpSymbols (const char *Pattern, int Arch);
void DumpFiles (const char *Pattern);
void ListSource (char *SourceFile, int LineNumber);
void ListBackupSource (void);
void ListSourceRange (int LineNumberFrom, int LineNumberTo);
int ListSourceLine (char *SourceFile, int LineNumber, char *Contents);
SymbolLine_t *ResolveLineNumber (int LineNumber);

static const char *WhatisNames[] = {
    "START", "BUF", "ONE", "ZERO", "BADONE", "LOOP", "ZZZ", "SUM", "BUF2"
};
static const char *SymPatterns[] = {
    "S", "^B", "e$", "ONE", ".*", "[", "^(ONE|ZERO)$"
};
static const char *FilePatterns[] = {
    "MAIN", "s$", ".*", "["
};

int
main (int argc, char *argv[])
{
    size_t i, j;
    static const int Lines[] = { 00005, 02000, 00007, 01777, 04000 };
    Symbol_t *S;
    SymbolLine_t *L;

    if (argc < 2) {
        printf ("usage: symtab_probe SYMTAB [MISSING]\n");
        return 1;
    }
    Layout ();
    printf ("OPENMISS=%d\n", ReadSymbolTable (argv[argc > 2 ? 2 : 1]));
    printf ("READ=%d\n", ReadSymbolTable (argv[1]));
    printf ("SIZES ns=%d nl=%d nf=%d\n", SymbolTableSize, LineTableSize, NumberFiles);
    for (i = 0; i < (size_t)NumberFiles; i++)
        printf ("FILE[%d]=%s\n", (int)i, SourceFiles[i]);
    for (i = 0; i < sizeof (WhatisNames) / sizeof (*WhatisNames); i++)
        WhatIsSymbol ((char *)WhatisNames[i], ARCH_AGS);
    /* type-mask behavior: print resolve hits/misses */
    for (i = 0; i < sizeof (WhatisNames) / sizeof (*WhatisNames); i++) {
        S = ResolveSymbol ((char *)WhatisNames[i], SYMBOL_LABEL);
        printf ("RESLBL %s %s\n", WhatisNames[i],
                S ? S->Name : "(nil)");
        S = ResolveSymbol ((char *)WhatisNames[i], SYMBOL_VARIABLE | SYMBOL_REGISTER);
        printf ("RESVAR %s %s\n", WhatisNames[i],
                S ? S->Name : "(nil)");
    }
    for (i = 0; i < sizeof (SymPatterns) / sizeof (*SymPatterns); i++)
        DumpSymbols ((char *)SymPatterns[i], ARCH_AGS);
    for (i = 0; i < sizeof (FilePatterns) / sizeof (*FilePatterns); i++)
        DumpFiles ((char *)FilePatterns[i]);
    for (i = 0; i < sizeof (Lines) / sizeof (*Lines); i++) {
        L = ResolveLineAGS (Lines[i]);
        printf ("RESLINE %04o %s %d\n", Lines[i],
                L ? L->FileName : "(nil)", L ? (int)L->LineNumber : -1);
    }
    /* source listing tiers (fixtures ship the .s files next to symtab) */
    printf ("--LS1--\n"); ListSource ("main.s", 6);
    printf ("--LS2--\n"); ListSource (NULL, -1);          /* continue */
    printf ("--LS3--\n"); ListSource (NULL, 3);           /* around 3 */
    printf ("--LS4--\n"); ListBackupSource ();
    printf ("--LS5--\n"); ListSourceRange (1, 2);
    printf ("--LS6--\n"); ListSource ("nope.s", 1);
    printf ("--LS7--\n"); ListSourceRange (5, 2);
    printf ("--LS8--\n"); printf ("%d\n", ListSourceLine ("util.s", 2, "[0042]  "));
    printf ("--LS9--\n"); printf ("%d\n", ListSourceLine ("util.s", 1, "[0043]  "));
    printf ("--LS10--\n"); printf ("%d\n", ListSourceLine ("gone.s", 1, "[0044]  "));
    printf ("--LS11--\n"); printf ("RLN=%s\n",
        ResolveLineNumber (6) ? ResolveLineNumber (6)->FileName : "(nil)");
    printf ("--LS12--\n"); ListSource (NULL, 100);        /* past EOF */
    printf ("END\n");
    return 0;
}

/* H4 probe: drives main.c's statics verbatim (included below, main
 * renamed) plus debug_color_by_name from the linked stock debug.c.
 *
 * Modes:  probe start <corpus> | unescape <corpus> | color <corpus>
 * Output is one line per corpus input, in order (the input count printed
 * on stderr is the sweep assertion); raw values, no flourishes.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define main stock_main_unused
#include "stock/main.c"
#undef main

int main(int argc, char **argv) {
    if (argc != 3) {
        fprintf(stderr, "usage: probe start|unescape|color <corpus-file>\n");
        return 2;
    }
    FILE *f = fopen(argv[2], "rb");
    if (!f) { perror(argv[2]); return 2; }
    char line[4096];
    long count = 0;
    while (fgets(line, sizeof(line), f)) {
        size_t n = strlen(line);
        if (n && line[n - 1] == '\n') line[n - 1] = '\0';
        count++;
        if (strcmp(argv[1], "start") == 0) {
            int64_t t = 0;
            if (parse_start_time(line, &t)) printf("%lld\n", (long long)t);
            else printf("ERR\n");
        } else if (strcmp(argv[1], "unescape") == 0) {
            char *r = unescape_c_string(line);
            for (unsigned char *p = (unsigned char *)r; *p; p++) printf("%02x", *p);
            printf("\n");
            free(r);
        } else if (strcmp(argv[1], "color") == 0) {
            int code = -12345;
            if (debug_color_by_name(line, &code)) printf("%d\n", code);
            else printf("ERR\n");
        } else {
            return 2;
        }
    }
    fclose(f);
    fprintf(stderr, "inputs=%ld\n", count);
    return 0;
}

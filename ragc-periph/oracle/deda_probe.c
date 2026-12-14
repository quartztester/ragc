/* deda_probe.c — stock-oracle differential probe for the yaDEDA non-GTK
 * protocol core (sw-139, tracker #47 row 'yaDEDA').
 *
 * The other object file for this binary is the PINNED stock
 * yaDEDA/src/callbacks.c compiled VERBATIM against a fake gtk/gtk.h
 * (GTK2 absent on this machine), with times()/sysconf()/send() renamed to
 * shims via -D flags.  Widget pointers are never dereferenced by the DEDA
 * logic; gtk_image_set_from_file (reached through the stock
 * my_gtk_image_set_from_file prefix/half-size logic) is captured here as
 * `D <basename>` display events.  OutputData()'s send() is decoded with
 * the stock ParseIoPacketAGS (linked from yaAGC/agc_utilities.c) into
 * `O <type> <data>` lines (octal).
 *
 * Script grammar (stdin, octal values unless marked):
 *   H <0|1>       set HalfSize
 *   P <0|1>       set ShowPackets
 *   T <tick>      set virtual times() clock (decimal)
 *   K <key> <p|r> press/release a key: 0-9 + - ENTR READOUT CLR HOLD
 *   I <type> <data>   deliver an AGS-protocol message (FormIoPacketAGS
 *                     built by the stock packet former, then fed to the
 *                     stock ActOnIncomingIO)
 *
 * Build: see build.sh.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stddef.h>
#include <sys/times.h>
#include <sys/types.h>

typedef struct _GtkWidget GtkWidget;
typedef GtkWidget GtkImage;

int FormIoPacketAGS(int Type, int Data, unsigned char *Packet);
int ParseIoPacketAGS(unsigned char *Packet, int *Type, int *Data);

/* stock callbacks.c entry points */
void ActOnIncomingIO(GtkWidget *widget, unsigned char *Packet);
void on_KeyEntr_pressed(GtkWidget *b, void *u);
void on_KeyEntr_released(GtkWidget *b, void *u);
void on_KeyReadOut_pressed(GtkWidget *b, void *u);
void on_KeyReadOut_released(GtkWidget *b, void *u);
void on_KeyClr_pressed(GtkWidget *b, void *u);
void on_KeyClr_released(GtkWidget *b, void *u);
void on_KeyHold_pressed(GtkWidget *b, void *u);
void on_KeyHold_released(GtkWidget *b, void *u);
void on_Key0_pressed(GtkWidget *b, void *u);
void on_Key1_pressed(GtkWidget *b, void *u);
void on_Key2_pressed(GtkWidget *b, void *u);
void on_Key3_pressed(GtkWidget *b, void *u);
void on_Key4_pressed(GtkWidget *b, void *u);
void on_Key5_pressed(GtkWidget *b, void *u);
void on_Key6_pressed(GtkWidget *b, void *u);
void on_Key7_pressed(GtkWidget *b, void *u);
void on_Key8_pressed(GtkWidget *b, void *u);
void on_Key9_pressed(GtkWidget *b, void *u);
void on_KeyPlus_pressed(GtkWidget *b, void *u);
void on_KeyMinus_pressed(GtkWidget *b, void *u);

/* --- globals stock callbacks.c expects from the GTK app ------------ */
int RelativePixmaps = 0;
int HalfSize = 0;
int ServerSocket = -1;
int ShowPackets = 0;

/* --- shims --------------------------------------------------------- */
GtkWidget *lookup_widget(GtkWidget *w, const char *name) { (void)w; (void)name; return NULL; }
void gtk_main_quit(void) {}
static clock_t g_clock = 0;
clock_t shim_times(struct tms *t) { if (t) memset(t, 0, sizeof(*t)); return g_clock; }
long shim_sysconf(int name) { (void)name; return 100; }
ssize_t shim_send(int fd, const void *buf, size_t len, int fl)
{
    const unsigned char *b = (const unsigned char *)buf;
    (void)fd; (void)len; (void)fl;
    {
        int type, data;
        unsigned char pkt[4];
        memcpy(pkt, b, 4);
        if (0 == ParseIoPacketAGS(pkt, &type, &data))
            printf("O %03o %07o\n", type, data);
        else
            printf("O BAD %02x%02x%02x%02x\n", b[0], b[1], b[2], b[3]);
    }
    return 4;
}
void gtk_image_set_from_file(GtkImage *Image, const char *Filename)
{
    const char *base = strrchr(Filename, '/');
    (void)Image;
    printf("D %s\n", base ? base + 1 : Filename);
}

static void key(const char *name, int press)
{
    void (*f)(GtkWidget *, void *) = NULL;
    if (!strcmp(name, "ENTR")) f = press ? on_KeyEntr_pressed : on_KeyEntr_released;
    else if (!strcmp(name, "READOUT")) f = press ? on_KeyReadOut_pressed : on_KeyReadOut_released;
    else if (!strcmp(name, "CLR")) f = press ? on_KeyClr_pressed : on_KeyClr_released;
    else if (!strcmp(name, "HOLD")) f = press ? on_KeyHold_pressed : on_KeyHold_released;
    else if (!strcmp(name, "+")) f = press ? on_KeyPlus_pressed : NULL;
    else if (!strcmp(name, "-")) f = press ? on_KeyMinus_pressed : NULL;
    else if (name[0] >= '0' && name[0] <= '9' && !name[1])
    {
        static void (*digits[10])(GtkWidget *, void *) = {
            on_Key0_pressed, on_Key1_pressed, on_Key2_pressed, on_Key3_pressed,
            on_Key4_pressed, on_Key5_pressed, on_Key6_pressed, on_Key7_pressed,
            on_Key8_pressed, on_Key9_pressed };
        f = press ? digits[name[0] - '0'] : NULL;
    }
    if (!press)
    {   /* releases other than the ones mapped above are no-ops in stock */
        if (!strcmp(name, "+") || !strcmp(name, "-") ||
            (name[0] >= '0' && name[0] <= '9' && !name[1]))
            return;
    }
    if (f)
        f(NULL, NULL);
    else
        printf("ERR bad key %s\n", name);
}

int main(void)
{
    char line[256];
    ServerSocket = 42; /* pretend yaAGS link is up */
    while (fgets(line, sizeof(line), stdin))
    {
        char cmd = line[0], a[32], b2[32];
        long v, w;
        if (cmd == '#' || cmd == '\n')
            continue;
        if (cmd == 'H') { sscanf(line + 1, "%ld", &v); HalfSize = (int)v; }
        else if (cmd == 'R') { sscanf(line + 1, "%ld", &v); RelativePixmaps = (int)v; }
        else if (cmd == 'P') { sscanf(line + 1, "%ld", &v); ShowPackets = (int)v; }
        else if (cmd == 'T') { sscanf(line + 1, "%ld", &v); g_clock = (clock_t)v; }
        else if (cmd == 'K')
        {
            if (2 == sscanf(line + 1, "%31s %31s", a, b2))
                key(a, b2[0] == 'p');
        }
        else if (cmd == 'I')
        {
            if (2 == sscanf(line + 1, "%lo %lo", (unsigned long *)&v, (unsigned long *)&w))
            {
                unsigned char pkt[4];
                FormIoPacketAGS((int)v, (int)w, pkt);
                ActOnIncomingIO(NULL, pkt);
            }
        }
        else
            printf("ERR bad cmd %c\n", cmd);
    }
    printf("DONE\n");
    return 0;
}

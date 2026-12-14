/* uplink_b1_probe.c — stock-oracle differential probe for
 * yaUplinkBlock1 (sw-139, tracker #47 row 'yaUplinkBlock1').
 *
 * Links the PINNED stock yaUplinkBlock1.c VERBATIM (main renamed; ncurses
 * header faked; send/usleep/CallSocket renamed to shims via -D flags).
 * The probe main just invokes the stock main in --batch mode: stdin is the
 * scripted keystroke stream, stock main does its own ASCII->keycode map,
 * echo (putchar), and OutputKeycode() -> the stock ch41 encoding
 * Keycode | ((Keycode^037)<<5) | (Keycode<<10) built with the stock
 * FormIoPacket (linked from yaAGC/agc_utilities.c).
 *
 * Stock OutputKeycode sends 8 bytes of which only [4..8) are initialized
 * (the mask FormIoPacket line is commented out in stock); the shim decodes
 * the trailing 4-byte packet only: `O <ch> <val>` per send.
 *
 * Build: see build.sh.  Run: echo-script on stdin, --batch in argv.
 */
#include <stdio.h>
#include <stddef.h>
#include <sys/types.h>

int ParseIoPacket(unsigned char *Packet, int *Channel, int *Value, int *uBit);
int stock_main(int argc, char **argv);

int Portnum = 19675;

int shim_CallSocket(char *h, unsigned short p) { (void)h; printf("CONNECT %d\n", (int)p); return 42; }
int shim_usleep(unsigned int us) { (void)us; return 0; }
ssize_t shim_send(int fd, const void *buf, size_t len, int fl)
{
    const unsigned char *b = (const unsigned char *)buf;
    (void)fd; (void)fl;
    if (len == 8)
    {
        int ch, val, ub;
        if (0 == ParseIoPacket((unsigned char *)&b[4], &ch, &val, &ub))
            printf("O %04o %06o\n", ch, val);
        else
            printf("O BAD %02x%02x%02x%02x\n", b[4], b[5], b[6], b[7]);
    }
    return (int)len;
}

int main(void)
{
    char *args[] = { (char *)"yaUplinkBlock1", (char *)"--batch", NULL };
    stock_main(2, args);
    printf("DONE\n");
    return 0;
}

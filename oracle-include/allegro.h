/* Fake allegro.h — probe shim so the PINNED stock yaACA.c compiles without
 * the Allegro toolkit installed (Allegro dev headers absent on this
 * machine).  Only the joystick-API surface yaACA.c actually references is
 * declared; the probe .c supplies scripted implementations (same precedent
 * as the fake SDL.h / ncurses.h / gtk/gtk.h). */
#ifndef FAKE_ALLEGRO_H
#define FAKE_ALLEGRO_H

/* Real Allegro 4 pulls these in via allegro/base.h; yaACA.c relies on it. */
#include <errno.h>
#include <sys/types.h>
#include <sys/socket.h>
#include <unistd.h>
#ifndef TRUE
#define TRUE (-1)
#endif
#ifndef FALSE
#define FALSE 0
#endif

#define JOYFLAG_DIGITAL          0x0001
#define JOYFLAG_ANALOGUE         0x0002
#define JOYFLAG_CALIB_DIGITAL    0x0004
#define JOYFLAG_CALIB_ANALOGUE   0x0008
#define JOYFLAG_CALIBRATE        0x0010
#define JOYFLAG_SIGNED           0x0020
#define JOYFLAG_UNSIGNED         0x0040

#define JOY_TYPE_AUTODETECT (-1)

typedef struct JOYSTICK_AXIS_INFO {
    int pos;
    char *name;
    int flags;
    int stick;
    int num_axis;
    struct JOYSTICK_AXIS_INFO *axis;
} JOYSTICK_AXIS_INFO;

typedef struct JOYSTICK_STICK_INFO {
    int flags;
    int num_axis;
    JOYSTICK_AXIS_INFO axis[4];
    char *name;
} JOYSTICK_STICK_INFO;

typedef struct JOYSTICK_BUTTON_INFO {
    int b;
    char *name;
} JOYSTICK_BUTTON_INFO;

typedef struct JOYSTICK_INFO {
    int flags;
    int num_sticks;
    JOYSTICK_STICK_INFO stick[2];
    int num_buttons;
    JOYSTICK_BUTTON_INFO button[4];
} JOYSTICK_INFO;

int allegro_init(void);
void allegro_exit(void);
int install_joystick(int type);
void poll_joystick(void);
extern int num_joysticks;
extern JOYSTICK_INFO joy[2];
char *calibrate_joystick_name(int which);
int calibrate_joystick(int which);

#define END_OF_MAIN()

#endif

/* Fake ncurses.h — probe shim so the PINNED stock yaUplinkBlock1.c compiles
 * without ncurses dev headers (absent on this machine).  Goldens run the
 * --batch code path only, which never touches the screen API; these macros
 * merely let the interactive branch compile. */
#ifndef FAKE_NCURSES_H
#define FAKE_NCURSES_H
typedef struct _WINDOW WINDOW;
#define initscr() ((WINDOW *)0)
#define noecho() ((void)0)
#define endwin() ((void)0)
#define printw(...) ((void)0)
#define getch() (-1)
#endif

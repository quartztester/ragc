/* Fake SDL.h — probe shim so the PINNED stock yaACA3.c compiles without the
 * SDL toolkit installed (SDL dev headers absent on this machine).  Only the
 * joystick-API surface yaACA3.c actually references is declared; the probe
 * .c supplies scripted implementations. */
#ifndef FAKE_SDL_H
#define FAKE_SDL_H
typedef struct SDL_Joystick SDL_Joystick;
#define SDL_INIT_JOYSTICK 0x02u
#define SDL_VERSION_ATLEAST(a, b, c) 1
int SDL_Init(unsigned int flags);
void SDL_Quit(void);
int SDL_NumJoysticks(void);
SDL_Joystick *SDL_JoystickOpen(int index);
void SDL_JoystickClose(SDL_Joystick *joy);
const char *SDL_JoystickNameForIndex(int index);
const char *SDL_JoystickName(int index);
int SDL_JoystickNumAxes(SDL_Joystick *joy);
void SDL_JoystickUpdate(void);
short SDL_JoystickGetAxis(SDL_Joystick *joy, int axis);
#endif

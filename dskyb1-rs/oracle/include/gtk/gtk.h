/* Fake gtk/gtk.h — probe shim so the PINNED stock yaDEDA callbacks.c
 * compiles without GTK2 (gtk+-2.0 absent on this machine; pkg-config
 * GTK2_NO).  Widget identity is irrelevant to the DEDA protocol core:
 * callbacks.c only hands widget pointers to gtk_image_set_from_file, which
 * the probe implements as a display-event capture.  Same trick as
 * dsky-rs/oracle/cfg_oracle.c (typedef void GtkWidget precedent). */
#ifndef FAKE_GTK_GTK_H
#define FAKE_GTK_GTK_H
typedef struct _GtkWidget GtkWidget;
typedef GtkWidget GtkButton;
typedef GtkWidget GtkImage;
typedef GtkWidget GdkEvent;
typedef void *gpointer;
typedef char gchar;
typedef int gboolean;
typedef struct _GdkPixbuf GdkPixbuf;
typedef struct _AtkAction AtkAction;
#define FALSE 0
#define TRUE 1
#define GTK_IMAGE(o) ((GtkImage *)(o))
#define GTK_BUTTON(o) ((GtkButton *)(o))
void gtk_main_quit(void);
void gtk_image_set_from_file(GtkImage *Image, const char *Filename);
#endif

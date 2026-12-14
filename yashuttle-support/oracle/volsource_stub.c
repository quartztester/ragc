/* Link stub: opts.c calls volsource_password_fd() for --tape-password-fd.
 * volsource itself is EVIDENCE-SKIP in this batch (7z subprocess pipe —
 * see NOTES); the stub keeps the stock oracle building without dragging
 * the data pipeline in. The probe's opts cases never assert on it. */
static int g_stub_fd = -1;
void volsource_password_fd(int fd);
void volsource_password_fd(int fd) { g_stub_fd = fd; }
int volsource_password_fd_stub_seen(void); /* unused; silences -Wall unused */
int volsource_password_fd_stub_seen(void) { return g_stub_fd; }

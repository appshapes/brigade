/* Moves the wall clock of the one process it is put into by BRIGADE_CLOCK_AHEAD seconds. The clock that measures waits is left alone. */
#include <stdlib.h>
#include <sys/time.h>
#include <time.h>
static long ahead(void) { const char *s = getenv("BRIGADE_CLOCK_AHEAD"); return s ? atol(s) : 0; }
static int cg(clockid_t c, struct timespec *t) { int r = clock_gettime(c, t); if (!r && c == CLOCK_REALTIME) t->tv_sec += ahead(); return r; }
static int gt(struct timeval *t, void *z) { int r = gettimeofday(t, z); if (!r && t) t->tv_sec += ahead(); return r; }
__attribute__((used, section("__DATA,__interpose"))) static struct { const void *n, *o; } swap[] = {{cg, clock_gettime}, {gt, gettimeofday}};

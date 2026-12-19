// STEADY: the clock of the C programs that measure. On macOS CLOCK_MONOTONIC jumps, also backwards, when the system
// corrects the wall clock over the network (bench/modules/time/NOTES.md): a run that such a moment falls into would get a wrong time.
#include <time.h>
#ifdef __APPLE__
#define STEADY CLOCK_UPTIME_RAW
#else
#define STEADY CLOCK_MONOTONIC
#endif

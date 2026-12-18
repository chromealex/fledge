// C side of the standard module `log` (std/log.fdg): where messages go, the lowest level, the time.
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

// the runtime's checks of capabilities (spec/permissions.md); each stops the program when it is not allowed
void tn_cap_path(const char *path, int32_t how);

static int log_fd = 2, log_min = 1, log_json = 0;
static char log_why[256];

int32_t fdg_log_enabled(int32_t level) { return level >= log_min; }
void fdg_log_set_level(int32_t level) { log_min = level; }
void fdg_log_set_json(int32_t on) { log_json = on; }
int32_t fdg_log_is_json(void) { return log_json; }
const char *fdg_log_why(void) { return log_why; }

// Messages go to this file from now on, added at its end; "" means stderr again.
int32_t fdg_log_to(const char *path) {
    int fd = 2;
    if (*path) {
        tn_cap_path(path, 1);
#ifdef O_BINARY
        fd = open(path, O_WRONLY | O_CREAT | O_APPEND | O_BINARY, 0644); // Windows: no \r before \n
#else
        fd = open(path, O_WRONLY | O_CREAT | O_APPEND, 0644);
#endif
        if (fd < 0) {
            snprintf(log_why, sizeof log_why, "%s", strerror(errno));
            return -1;
        }
    }
    if (log_fd != 2) close(log_fd);
    log_fd = fd;
    return 0;
}

// The time now in UTC, as 2026-12-18T09:30:00.123Z.
static _Thread_local char log_now[32];
const char *fdg_log_time(void) {
    struct timeval tv;
    gettimeofday(&tv, 0);
    time_t s = tv.tv_sec;
    struct tm t;
#ifdef _WIN32
    gmtime_s(&t, &s);
#else
    gmtime_r(&s, &t);
#endif
    snprintf(log_now, sizeof log_now, "%04d-%02d-%02dT%02d:%02d:%02d.%03dZ", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday,
             t.tm_hour, t.tm_min, t.tm_sec, (int)(tv.tv_usec / 1000));
    return log_now;
}

// One whole line in one write, so that lines of several processes do not mix.
void fdg_log_line(const char *s, int64_t n) {
    while (n > 0) {
        ssize_t k = write(log_fd, s, (size_t)n);
        if (k < 0 && errno == EINTR) continue;
        if (k <= 0) return;
        s += k;
        n -= k;
    }
}

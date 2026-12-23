// C side of the standard module `time` (std/time.fdg). A time is milliseconds since 1970-01-01 00:00 UTC; dates use the
// proleptic Gregorian calendar (algorithms of Howard Hinnant) and know no leap seconds.
#ifndef _GNU_SOURCE
#define _GNU_SOURCE // tm_gmtoff, getrandom on Linux
#endif
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <errno.h>
// of the runtime: a handler of http.serve that sleeps lets other requests go on
int32_t tn_can_wait(void);
int32_t tn_wait_fd(int64_t fd, int32_t want, int64_t ms);
int32_t tn_task_sleep(int64_t ms); // in a task: until `cancel` ends it; 0 elsewhere
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>

int64_t fdg_time_now(void) {
    FILETIME f;
    GetSystemTimePreciseAsFileTime(&f); // 100 ns since 1601
    return (int64_t)((((uint64_t)f.dwHighDateTime << 32 | f.dwLowDateTime) - 116444736000000000ULL) / 10000);
}

void fdg_time_sleep(int64_t ms) {
    if (ms > 0 && tn_can_wait()) tn_wait_fd(-1, 0, ms);
    else if (ms > 0 && !tn_task_sleep(ms)) Sleep(ms > 0x7fffffff ? 0x7fffffff : (DWORD)ms);
}
#else
int64_t fdg_time_now(void) {
    struct timespec t;
    clock_gettime(CLOCK_REALTIME, &t);
    return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

void fdg_time_sleep(int64_t ms) {
    if (ms <= 0) return;
    if (tn_can_wait()) { tn_wait_fd(-1, 0, ms); return; }
    if (tn_task_sleep(ms)) return;
    struct timespec t = {(time_t)(ms / 1000), (long)(ms % 1000) * 1000000};
    while (nanosleep(&t, &t) && errno == EINTR) {}
}
#endif

int64_t tn_monotonic(void); // the clock of the runtime, in nanoseconds
int64_t fdg_time_monotonic(void) { return tn_monotonic(); }

static int64_t tm_fdiv(int64_t a, int64_t b) { return a / b - (a % b < 0); }

static int64_t tm_days(int64_t y, int64_t m, int64_t d) {
    y -= m <= 2;
    int64_t era = tm_fdiv(y, 400), yoe = y - era * 400;
    int64_t doy = (153 * (m + (m > 2 ? -3 : 9)) + 2) / 5 + d - 1;
    return era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
}

/* Parts of a date: year, month, day, hour, minute, second, ms, weekday (0 Monday), yearday, offset (minutes). */
typedef struct { int64_t year, month, day, hour, minute, second, ms, weekday, yearday, offset; } tm_date;

/* Minutes east of UTC of the local time zone at time t. */
int64_t fdg_time_offset(int64_t t) {
    time_t s = (time_t)tm_fdiv(t, 1000);
    struct tm x;
#ifdef _WIN32
    if (localtime_s(&x, &s)) return 0;
    return (int64_t)(_mkgmtime(&x) - s) / 60; // the local date read as UTC, minus the time
#else
    if (!localtime_r(&s, &x)) return 0;
    return (int64_t)x.tm_gmtoff / 60;
#endif
}

/* The date of time t seen at offset minutes east of UTC. */
static void tm_split(int64_t t, int64_t offset, tm_date *d) {
    t += offset * 60000;
    int64_t z = tm_fdiv(t, 86400000), ms = t - z * 86400000;
    d->weekday = ((z + 3) % 7 + 7) % 7;
    d->hour = ms / 3600000; d->minute = ms / 60000 % 60; d->second = ms / 1000 % 60; d->ms = ms % 1000;
    int64_t zz = z + 719468, era = tm_fdiv(zz, 146097), doe = zz - era * 146097;
    int64_t yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    int64_t doy = doe - (365 * yoe + yoe / 4 - yoe / 100), mp = (5 * doy + 2) / 153;
    d->day = doy - (153 * mp + 2) / 5 + 1;
    d->month = mp < 10 ? mp + 3 : mp - 9;
    d->year = yoe + era * 400 + (d->month <= 2);
    d->yearday = z - tm_days(d->year, 1, 1) + 1;
    d->offset = offset;
}

/* Time of a UTC date; month and day may be out of range and carry over, as in C's timegm. */
int64_t fdg_time_make(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute, int64_t second) {
    int64_t m0 = month - 1;
    year += tm_fdiv(m0, 12);
    month = m0 - tm_fdiv(m0, 12) * 12 + 1;
    return ((tm_days(year, month, 1) + day - 1) * 86400 + hour * 3600 + minute * 60 + second) * 1000;
}

static const char tm_wd[7][4] = {"Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"};
static const char tm_mo[12][4] = {"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"};

static size_t tm_num(char *o, int64_t v, int width) {
    char b[24];
    int k = 0, neg = v < 0;
    uint64_t u = neg ? -(uint64_t)v : (uint64_t)v;
    do { b[k++] = (char)('0' + u % 10); u /= 10; } while (u);
    while (k < width) b[k++] = '0';
    size_t n = 0;
    if (neg) o[n++] = '-';
    while (k) o[n++] = b[--k];
    return n;
}

/* Text of time t at offset minutes east of UTC into out, which has room for 32 * n bytes. Returns the length. */
static size_t tm_format(int64_t t, int64_t offset, const char *f, size_t n, char *out) {
    tm_date d;
    tm_split(t, offset, &d);
    size_t o = 0;
    for (size_t i = 0; i < n; i++) {
        if (f[i] != '%' || i + 1 == n) { out[o++] = f[i]; continue; }
        switch (f[++i]) {
        case 'Y': o += tm_num(out + o, d.year, 4); break;
        case 'm': o += tm_num(out + o, d.month, 2); break;
        case 'd': o += tm_num(out + o, d.day, 2); break;
        case 'H': o += tm_num(out + o, d.hour, 2); break;
        case 'M': o += tm_num(out + o, d.minute, 2); break;
        case 'S': o += tm_num(out + o, d.second, 2); break;
        case 'f': o += tm_num(out + o, d.ms * 1000, 6); break;
        case 'j': o += tm_num(out + o, d.yearday, 3); break;
        case 'a': memcpy(out + o, tm_wd[d.weekday], 3); o += 3; break;
        case 'b': memcpy(out + o, tm_mo[d.month - 1], 3); o += 3; break;
        case 'z': {
            int64_t a = offset < 0 ? -offset : offset;
            out[o++] = offset < 0 ? '-' : '+';
            o += tm_num(out + o, a / 60, 2);
            o += tm_num(out + o, a % 60, 2);
            break;
        }
        case '%': out[o++] = '%'; break;
        default: out[o++] = '%'; out[o++] = f[i];
        }
    }
    return o;
}

/* Reads 1 to max digits (exactly max if exact) at s[*i]. */
static int tm_read(const char *s, size_t n, size_t *i, int max, int exact, int64_t *v) {
    int k = 0;
    *v = 0;
    while (*i < n && k < max && s[*i] >= '0' && s[*i] <= '9') { *v = *v * 10 + (s[*i] - '0'); (*i)++; k++; }
    return exact ? k == max : k > 0;
}

static int tm_word(const char *s, size_t n, size_t *i, const char (*w)[4], int count, int64_t *v) {
    if (*i + 3 > n) return 0;
    for (int k = 0; k < count; k++)
        if ((s[*i] | 32) == (w[k][0] | 32) && (s[*i + 1] | 32) == w[k][1] && (s[*i + 2] | 32) == w[k][2]) { *v = k; *i += 3; return 1; }
    return 0;
}

/* Parses text s with format f into *t. Returns 0, or 1 if s does not match at *at, 2 if a field there
   is out of range, 3 if f has an unknown % code at *at (a position in f), 4 if s goes on after the end. */
static int tm_parse(const char *s, size_t n, const char *f, size_t m, int64_t *t, int64_t *at) {
    int64_t y = 1970, mo = 1, d = 1, h = 0, mi = 0, sec = 0, ns = 0, off = 0, yday = 0, v, wd;
    size_t i = 0, start = 0;
    for (size_t j = 0; j < m; j++) {
        start = i;
        if (f[j] != '%' || j + 1 == m) {
            if (i >= n || s[i] != f[j]) goto nomatch;
            i++;
            continue;
        }
        int ok = 1;
        switch (f[++j]) {
        case 'Y': ok = tm_read(s, n, &i, 4, 1, &y); if (ok && y < 1) goto range; break;
        case 'm': ok = tm_read(s, n, &i, 2, 0, &mo); if (ok && (mo < 1 || mo > 12)) goto range; break;
        case 'd': ok = tm_read(s, n, &i, 2, 0, &d); if (ok && (d < 1 || d > 31)) goto range; break;
        case 'H': ok = tm_read(s, n, &i, 2, 0, &h); if (ok && h > 23) goto range; break;
        case 'M': ok = tm_read(s, n, &i, 2, 0, &mi); if (ok && mi > 59) goto range; break;
        case 'S': ok = tm_read(s, n, &i, 2, 0, &sec); if (ok && sec > 59) goto range; break;
        case 'j': ok = tm_read(s, n, &i, 3, 0, &yday); if (ok && (yday < 1 || yday > 366)) goto range; break;
        case 'f': {
            size_t a = i;
            ok = tm_read(s, n, &i, 9, 0, &ns);
            for (size_t k = i - a; k < 9; k++) ns *= 10;
            break;
        }
        case 'a': ok = tm_word(s, n, &i, tm_wd, 7, &wd); break;
        case 'b': ok = tm_word(s, n, &i, tm_mo, 12, &v); if (ok) mo = v + 1; break;
        case 'z': {
            if (i < n && (s[i] == 'Z' || s[i] == 'z')) { i++; off = 0; break; }
            int sign = i < n && s[i] == '-' ? -1 : 1;
            if (i >= n || (s[i] != '+' && s[i] != '-')) goto nomatch;
            i++;
            int64_t oh, om;
            if (!tm_read(s, n, &i, 2, 1, &oh)) goto nomatch;
            if (i < n && s[i] == ':') i++;
            if (!tm_read(s, n, &i, 2, 1, &om)) goto nomatch;
            if (oh > 23 || om > 59) goto range;
            off = sign * (oh * 60 + om);
            break;
        }
        case '%': ok = i < n && s[i] == '%'; i += ok; break;
        default: *at = (int64_t)j - 1; return 3;
        }
        if (!ok) goto nomatch;
    }
    if (i < n) { *at = (int64_t)i; return 4; }
    if (yday) {
        int64_t leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        if (yday > 365 + leap) { *at = 0; return 2; }
        mo = 1; d = yday;
    } else {
        static const int len[12] = {31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31};
        if (d > len[mo - 1] || (mo == 2 && d == 29 && !((y % 4 == 0 && y % 100 != 0) || y % 400 == 0))) { *at = 0; return 2; }
    }
    *t = fdg_time_make(y, mo, d, h, mi, sec) + ns / 1000000 - off * 60000;
    return 0;
nomatch:
    *at = (int64_t)start;
    return 1;
range:
    *at = (int64_t)start;
    return 2;
}

/* Text of a duration in milliseconds, as Go prints it: 1h2m3.5s, 2m0s, 250ms, 0s. out has room for 32 bytes. */
static size_t tm_duration(int64_t ms, char *out) {
    size_t o = 0;
    uint64_t u = ms < 0 ? -(uint64_t)ms : (uint64_t)ms;
    if (ms < 0) out[o++] = '-';
    if (u == 0) { memcpy(out, "0s", 2); return 2; }
    if (u < 1000) { o += tm_num(out + o, (int64_t)u, 1); memcpy(out + o, "ms", 2); return o + 2; }
    uint64_t h = u / 3600000, m = u / 60000 % 60, s = u / 1000 % 60, f = u % 1000;
    if (h) { o += tm_num(out + o, (int64_t)h, 1); out[o++] = 'h'; }
    if (h || m) { o += tm_num(out + o, (int64_t)m, 1); out[o++] = 'm'; }
    o += tm_num(out + o, (int64_t)s, 1);
    if (f) {
        out[o++] = '.';
        char b[4];
        tm_num(b, (int64_t)f, 3);
        int k = 3;
        while (b[k - 1] == '0') k--;
        memcpy(out + o, b, (size_t)k); o += (size_t)k;
    }
    out[o++] = 's';
    return o;
}

/* The parts of time t at offset minutes east of UTC, into 10 longs: see tm_date. */
void fdg_time_split(int64_t t, int64_t offset, void *out) { tm_split(t, offset, out); }

static __thread char *tm_buf;
static __thread size_t tm_cap;

const char *fdg_time_format(int64_t t, int64_t offset, const char *f, int64_t n) {
    size_t need = 32 * (size_t)n + 1;
    if (need > tm_cap) {
        free(tm_buf);
        tm_cap = need < 256 ? 256 : need;
        tm_buf = malloc(tm_cap);
        if (!tm_buf) abort();
    }
    tm_buf[tm_format(t, offset, f, (size_t)n, tm_buf)] = 0;
    return tm_buf;
}

/* out: the time, then the position of an error. Returns 0 or the kind of error, as tm_parse. */
int32_t fdg_time_parse(const char *s, int64_t n, const char *f, int64_t m, void *out) {
    int64_t *o = out;
    return tm_parse(s, (size_t)n, f, (size_t)m, &o[0], &o[1]);
}

const char *fdg_time_duration(int64_t ms) {
    static __thread char b[40];
    b[tm_duration(ms, b)] = 0;
    return b;
}

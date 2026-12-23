// Calls of Objective-C methods, as calls.fdg makes them. Usage: calls CASE N    prints: nanoseconds answer
#include <Foundation/Foundation.h>
#include <time.h>

typedef struct {
    uint64_t location, length;
} Range;

@interface BenchTarget : NSObject
- (uint64_t)none;
- (uint64_t)object:(id)a;
- (double)int:(int64_t)i x:(double)x int:(int64_t)j y:(double)y;
- (Range)range;
- (id)same;
@end

void *bench_target(void);

#define LOOP __attribute__((noinline)) static uint64_t

LOOP none(BenchTarget *o, int64_t n) {
    uint64_t t = 0;
    for (int64_t i = 0; i < n; i++) t += [o none];
    return t;
}
LOOP object(BenchTarget *o, int64_t n) {
    uint64_t t = 0;
    for (int64_t i = 0; i < n; i++) t += [o object:o];
    return t;
}
LOOP numbers(BenchTarget *o, int64_t n) {
    double t = 0;
    for (int64_t i = 0; i < n; i++) t += [o int:i + 1 x:0.5 int:i y:2.0];
    return (uint64_t)t;
}
LOOP range(BenchTarget *o, int64_t n) {
    uint64_t t = 0;
    for (int64_t i = 0; i < n; i++) {
        Range r = [o range];
        t += r.location + r.length;
    }
    return t;
}
LOOP same(BenchTarget *o, int64_t n) {
    uint64_t t = 0;
    void *k = (__bridge void *)o;
    for (int64_t i = 0; i < n; i++) {
        id x = [o same];
        if ((__bridge void *)x == k) t += 1;
    }
    return t;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        BenchTarget *o = (__bridge_transfer BenchTarget *)bench_target();
        NSString *c = @(argv[1]);
        int64_t n = atoll(argv[2]);
        uint64_t r = 0, a = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        if ([c isEqual:@"none"]) r = none(o, n);
        else if ([c isEqual:@"object"]) r = object(o, n);
        else if ([c isEqual:@"numbers"]) r = numbers(o, n);
        else if ([c isEqual:@"struct"]) r = range(o, n);
        else if ([c isEqual:@"autoreleased"]) r = same(o, n);
        uint64_t d = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - a;
        printf("%llu %llu\n", d, r);
    }
}

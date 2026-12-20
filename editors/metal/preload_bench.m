// Run with no arguments. Each row is a new process. Timers exclude launch,
// source generation, checks and teardown. Empty cells mean the API does not
// expose that stage (in particular, preload creates its context on the worker).
#import <Foundation/Foundation.h>
#include "runtime.h"
#include <errno.h>
#include <spawn.h>
#include <sys/wait.h>
extern char **environ;

static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6; }

static int sample(int index, int factor, const char *path, const char *directory) {
    char source[256], error[4096] = {0};
    snprintf(source, sizeof source,
        "@compute(4)\n"
        "fn scale(@builtin(global_invocation_id) id: uvec3, values: [float]) {\n"
        "    let i = int(id.x)\n"
        "    if i<4 { values[i] *= %d.0 }\n"
        "}\n", factor);
    float values[] = {1, 2, 3, 4};
    bool async = !strcmp(path, "preload");
    bool plain = !strcmp(path, "plain");
    int expected = plain || !strcmp(path, "fill") ? 1 : 3;
    int status, ok;
    double start, created, ready, beforeRun, done;
    if (async) {
        start = now();
        void *ticket = fdg_metal_preload(source, "scale", directory);
        created = now();
        // One job per process. Fence once off the render thread, then
        // measure what a frame would pay to poll and use the ready ticket.
        fdg_metal_drain();
        ready = now();
        status = fdg_metal_poll(ticket, error, sizeof error);
        beforeRun = now();
        ok = fdg_metal_execute(ticket, values, 4, 4);
        done = now();
        fdg_metal_release(ticket);
        fdg_metal_drain();
    } else {
        start = now();
        void *ctx = fdg_metal_create();
        created = now();
        status = plain ? fdg_metal_prepare(ctx, source, "scale", error, sizeof error)
                       : fdg_metal_prepare_cached(ctx, source, "scale", directory, error, sizeof error);
        ready = beforeRun = now();
        ok = fdg_metal_run(ctx, values, 4, 4);
        done = now();
        fdg_metal_free(ctx);
    }
    for (int i = 0; i < 4; ++i) ok &= values[i] == (i + 1) * factor;
    if (status != expected || !ok) {
        fprintf(stderr, "variant %d %s: expected %d, got %d, GPU output %s: %s\n",
                index, path, expected, status, ok ? "OK" : "failed", error);
        return 1;
    }
    printf("%d,%d,%s,%d,", index, factor, path, status);
    if (async) printf(",,%.6f,%.6f,%.6f,", created - start, ready - start, beforeRun - ready);
    else printf("%.6f,%.6f,,%.6f,,", created - start, ready - created, ready - start);
    printf("%.6f,%.6f,%.6f\n", done - beforeRun, done - ready, done - start);
    return 0;
}

static int child(char *program, char *index, char *factor, char *path, NSURL *directory) {
    char *args[] = {program, "--sample", index, factor, path, (char *)directory.fileSystemRepresentation, NULL};
    pid_t pid;
    int rc = posix_spawn(&pid, program, NULL, NULL, args, environ);
    if (rc) {
        fprintf(stderr, "posix_spawn: %s\n", strerror(rc));
        return 1;
    }
    int status;
    pid_t result;
    do { result = waitpid(pid, &status, 0); } while (result == -1 && errno == EINTR);
    return result != pid || !WIFEXITED(status) || WEXITSTATUS(status) != 0;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc == 6 && !strcmp(argv[1], "--sample"))
            return sample(atoi(argv[2]), atoi(argv[3]), argv[4], argv[5]);
        if (argc != 1) return 1;
        NSFileManager *fm = NSFileManager.defaultManager;
        NSURL *dir = [fm.temporaryDirectory URLByAppendingPathComponent:NSUUID.UUID.UUIDString isDirectory:YES];
        if (![fm createDirectoryAtURL:dir withIntermediateDirectories:NO
                           attributes:@{NSFilePosixPermissions: @0700} error:NULL]) return 1;

        puts("variant,factor,path,status,context_ms,prepare_ms,submit_ms,ready_ms,poll_ms,run_ms,ready_to_result_ms,total_ms");
        fflush(stdout);
        char *paths[] = {"plain", "cached", "preload"};
        int failed = 0;
        // A fresh set per invocation. All four expected outputs are exact in float.
        int base = 1000000 + arc4random_uniform(3000000);
        for (int i = 0; i < 15 && !failed; ++i) {
            char index[16], factor[16];
            snprintf(index, sizeof index, "%d", i + 1);
            snprintf(factor, sizeof factor, "%d", base + i);
            // Populate the archive and warm the driver for the identical
            // source before rotating the three comparison paths.
            failed = child(argv[0], index, factor, "fill", dir);
            for (int j = 0; j < 3 && !failed; ++j)
                failed = child(argv[0], index, factor, paths[(i + j) % 3], dir);
        }
        if (![fm removeItemAtURL:dir error:NULL]) return 1;
        return failed;
    }
}

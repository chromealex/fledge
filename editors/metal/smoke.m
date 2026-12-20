#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include "runtime.h"
#include <spawn.h>
#include <sys/wait.h>
#include <unistd.h>
extern char **environ;

#define CHECK(value) do { if (!(value)) { NSLog(@"failed at line %d: %s", __LINE__, #value); exit(1); } } while (0)

static void checkOutput(void *ctx, int factor) {
    float x[4] = {1, 2, 3, 4};
    CHECK(fdg_metal_run(ctx, x, 4, 4));
    for (int i = 0; i < 4; ++i) CHECK(x[i] == (i + 1) * factor);
}

static NSString *cli(NSString *binary, NSString *file) {
    int ends[2], status;
    CHECK(pipe(ends) == 0);
    posix_spawn_file_actions_t actions;
    CHECK(posix_spawn_file_actions_init(&actions) == 0);
    CHECK(posix_spawn_file_actions_adddup2(&actions, ends[1], STDOUT_FILENO) == 0);
    CHECK(posix_spawn_file_actions_addclose(&actions, ends[0]) == 0);
    CHECK(posix_spawn_file_actions_addclose(&actions, ends[1]) == 0);
    char *args[] = {(char *)binary.fileSystemRepresentation, "shader", (char *)file.fileSystemRepresentation,
                    "--target", "msl", "--entry", "scale", NULL};
    pid_t pid;
    CHECK(posix_spawn(&pid, args[0], &actions, NULL, args, environ) == 0);
    posix_spawn_file_actions_destroy(&actions);
    close(ends[1]);
    NSFileHandle *handle = [[NSFileHandle alloc] initWithFileDescriptor:ends[0]];
    NSData *data = [handle readDataToEndOfFile];
    [handle closeFile];
    CHECK(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
}

static void native(id<MTLDevice> device, NSString *msl) {
    NSError *error = nil;
    id<MTLLibrary> lib = [device newLibraryWithSource:msl options:nil error:&error];
    id<MTLFunction> fn = [lib newFunctionWithName:@"scale"];
    CHECK(fn && [device newComputePipelineStateWithFunction:fn error:&error]);
}

static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6; }

int main(int argc, char **argv) {
    @autoreleasepool {
        CHECK(argc == 1 || argc == 3);
        NSString *file = @"editors/shaders/scale.fdg";
        NSString *src = [NSString stringWithContentsOfFile:file encoding:NSUTF8StringEncoding error:nil];
        CHECK(src);
        void *ctx = fdg_metal_create();
        CHECK(ctx);
        char error[4096];
        double start = now();
        int status = fdg_metal_prepare(ctx, src.UTF8String, "scale", error, sizeof error);
        double first = now() - start;
        if (!status) fprintf(stderr, "%s\n", error);
        CHECK(status == 1);
        checkOutput(ctx, 2);
        CHECK(fdg_metal_prepare(ctx, src.UTF8String, "scale", error, sizeof error) == 2);
        CHECK(!fdg_metal_prepare(ctx, src.UTF8String, "missing", error, sizeof error) && *error);
        CHECK(!fdg_metal_prepare(ctx, "fn {", "scale", error, sizeof error) && *error);
        checkOutput(ctx, 2);
        float x[4] = {0};
        CHECK(!fdg_metal_run(ctx, x, 4, 3));
        NSString *changed = [src stringByReplacingOccurrencesOfString:@"*= 2.0" withString:@"*= 3.0"];
        CHECK(fdg_metal_prepare(ctx, changed.UTF8String, "scale", error, sizeof error) == 1);
        checkOutput(ctx, 3);
        puts("Metal OK: reload, cache, failure recovery, GPU output");
        if (argc == 3) {
            NSString *binary = [NSString stringWithUTF8String:argv[1]];
            NSString *temp = [NSString stringWithUTF8String:argv[2]];
            id<MTLDevice> device = MTLCreateSystemDefaultDevice();
            printf("device=%s first_prepare_ms=%.6f\n", device.name.UTF8String, first);
            puts("round,msl_ms,cli_metal_ms,in_process_ms,reuse_ms");
            // Warm the device's compiler cache for the same source before all three paths.
            for (int i = 0; i <= 15; ++i) @autoreleasepool {
                int factor = i + 4;
                NSString *variant = [src stringByReplacingOccurrencesOfString:@"*= 2.0"
                    withString:[NSString stringWithFormat:@"*= %d.0", factor]];
                CHECK([variant writeToFile:temp atomically:YES encoding:NSUTF8StringEncoding error:nil]);
                NSString *msl = cli(binary, temp);
                native(device, msl);
                const char *code = variant.UTF8String;
                double times[3];
                for (int j = 0; j < 3; j++) {
                    int path = (i + j) % 3;
                    start = now();
                    if (path == 0) native(device, msl);
                    if (path == 1) native(device, cli(binary, temp));
                    if (path == 2) CHECK(fdg_metal_prepare(ctx, code, "scale", error, sizeof error) == 1);
                    times[path] = now() - start;
                }
                checkOutput(ctx, factor);
                start = now();
                for (int j = 0; j < 1000; j++) CHECK(fdg_metal_prepare(ctx, code, "scale", error, sizeof error) == 2);
                double cached = (now() - start) / 1000;
                if (i) printf("%d,%.6f,%.6f,%.6f,%.9f\n", i, times[0], times[1], times[2], cached);
            }
        }
        fdg_metal_free(ctx);
    }
}

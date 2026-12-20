// Run without arguments. Every child has a fresh Metal context and address space.
#import <Foundation/Foundation.h>
#include "runtime.h"
#include <spawn.h>
#include <sys/wait.h>
#include <unistd.h>
extern char **environ;

#define CHECK(expr) do { if (!(expr)) { NSLog(@"failed at line %d: %s", __LINE__, #expr); exit(1); } } while (0)

static NSString *kernel(int factor) {
    return [NSString stringWithFormat:
        @"@compute(4)\nfn scale(@builtin(global_invocation_id) id: uvec3, values: [float]) {\n"
         "    let i = int(id.x)\n    if i<4 { values[i] *= %d.0 }\n}\n"
         "@compute(4)\nfn offset(@builtin(global_invocation_id) id: uvec3, values: [float]) {\n"
         "    let i = int(id.x)\n    if i<4 { values[i] += 5.0 }\n}\n", factor];
}

static void verify(void *ctx, int factor) {
    float x[4] = {1, 2, 3, 4};
    CHECK(fdg_metal_run(ctx, x, 4, 4));
    for (int i = 0; i < 4; ++i) CHECK(x[i] == (factor ? (i + 1) * factor : i + 6));
}

static void fresh(const char *directory, int factor, int expected) {
    void *ctx = fdg_metal_create();
    CHECK(ctx);
    char error[1024];
    const char *entry = factor ? "scale" : "offset";
    NSString *source = kernel(factor ?: 2);
    int status = fdg_metal_prepare_cached(ctx, source.UTF8String, entry, directory, error, sizeof error);
    if (status != expected) NSLog(@"expected %d, got %d: %s", expected, status, error);
    CHECK(status == expected && !*error);
    verify(ctx, factor);
    CHECK(fdg_metal_prepare_cached(ctx, source.UTF8String, entry, directory, error, sizeof error) == 2);
    CHECK(fdg_metal_prepare_cached(ctx, source.UTF8String, "missing", directory, error, sizeof error) == 0 && *error);
    verify(ctx, factor);
    fdg_metal_free(ctx);
}

static void child(char *program, NSURL *dir, int factor, int expected) {
    char f[16], code[16];
    snprintf(f, sizeof f, "%d", factor);
    snprintf(code, sizeof code, "%d", expected);
    char *args[] = {program, (char *)dir.fileSystemRepresentation, f, code, NULL};
    pid_t pid;
    CHECK(posix_spawn(&pid, program, NULL, NULL, args, environ) == 0);
    int status;
    CHECK(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0);
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc == 4) {
            fresh(argv[1], atoi(argv[2]), atoi(argv[3]));
            return 0;
        }
        CHECK(argc == 1);
        NSFileManager *fm = NSFileManager.defaultManager;
        NSURL *root = [fm.temporaryDirectory URLByAppendingPathComponent:NSUUID.UUID.UUIDString isDirectory:YES];
        NSURL *dir = [root URLByAppendingPathComponent:@"cache with spaces" isDirectory:YES];
        child(argv[0], dir, 2, 1);
        child(argv[0], dir, 2, 3);
        NSArray<NSURL *> *files = [fm contentsOfDirectoryAtURL:dir includingPropertiesForKeys:nil options:0 error:NULL];
        CHECK(files.count == 2);
        for (NSURL *part in files) {
            CHECK([@"broken" writeToURL:part atomically:YES encoding:NSUTF8StringEncoding error:NULL]);
            child(argv[0], dir, 2, 1);
            child(argv[0], dir, 2, 3);
            CHECK([fm removeItemAtURL:part error:NULL]);
            child(argv[0], dir, 2, 1);
        }
        child(argv[0], dir, 3, 1);
        child(argv[0], dir, 3, 3);
        child(argv[0], dir, 0, 1);
        child(argv[0], dir, 0, 3);
        child(argv[0], dir, 2, 3);
        CHECK([fm contentsOfDirectoryAtURL:dir includingPropertiesForKeys:nil options:0 error:NULL].count == 6);

        fresh(NULL, 2, 1);
        fresh("", 2, 1);
        fresh("relative-cache-dir", 2, 1);
        NSURL *alias = [root URLByAppendingPathComponent:@"link"];
        CHECK([fm createSymbolicLinkAtURL:alias withDestinationURL:dir error:NULL]);
        fresh(alias.fileSystemRepresentation, 2, 1);
        fresh(files.firstObject.fileSystemRepresentation, 2, 1); // file in place of directory
        void *ctx = fdg_metal_create();
        CHECK(ctx);
        NSString *conservative = [@"// use a dependency\n" stringByAppendingString:kernel(2)];
        for (int i = 0; i < 2; ++i) {
            CHECK(fdg_metal_prepare_cached(ctx, conservative.UTF8String, "scale", dir.fileSystemRepresentation, NULL, 0) == 1);
            verify(ctx, 2);
        }
        fdg_metal_free(ctx);
        CHECK([fm contentsOfDirectoryAtURL:dir includingPropertiesForKeys:nil options:0 error:NULL].count == 6);
        CHECK([fm removeItemAtURL:root error:NULL]);
        puts("Metal archive: fresh-process hits, RAM reuse, source and entry changes, recovery and opt-out passed");
    }
    return 0;
}

#import <Foundation/Foundation.h>
#include "runtime.h"

#define CHECK(value) do { if (!(value)) { NSLog(@"failed at line %d: %s", __LINE__, #value); exit(1); } } while (0)

static void *variant(int factor, const char *directory) {
    char source[256], entry[] = "scale";
    snprintf(source, sizeof source,
        "@compute(4)\n"
        "fn scale(@builtin(global_invocation_id) id: uvec3, values: [float]) {\n"
        "    let i = int(id.x)\n"
        "    if i<4 { values[i] *= %d.0 }\n"
        "}\n", factor);
    void *ticket = fdg_metal_preload(source, entry, directory);
    CHECK(ticket);
    // All caller-owned strings may go away before the compiler starts.
    memset(source, 0, sizeof source);
    memset(entry, 0, sizeof entry);
    return ticket;
}

static void ready(void *ticket, int expected) {
    char error[4096] = "old error";
    int status = fdg_metal_poll(ticket, error, sizeof error);
    if (!status) fprintf(stderr, "%s\n", error);
    CHECK(status == expected && !*error);
}

static void run(void *ticket, float *values, int factor) {
    CHECK(fdg_metal_execute(ticket, values, 4, 4));
    for (int i = 0; i < 4; ++i) CHECK(values[i] == (i + 1) * factor);
}

int main(void) {
    @autoreleasepool {
        CHECK(!fdg_metal_preload(NULL, "scale", NULL));
        CHECK(!fdg_metal_preload("", "scale", NULL));
        CHECK(!fdg_metal_preload("fn {", NULL, NULL));
        CHECK(!fdg_metal_preload("fn {", "", NULL));
        CHECK(!fdg_metal_poll(NULL, NULL, 0));
        fdg_metal_release(NULL);

        void *twice = variant(2, NULL);
        void *invalid = fdg_metal_preload("fn {", "scale", NULL);
        CHECK(invalid);
        void *thrice = variant(3, "");
        CHECK(twice != thrice);
        char error[128] = "old error";
        int initial = fdg_metal_poll(thrice, error, sizeof error);
        CHECK((initial == -1 || initial == 1) && !*error);
        fdg_metal_drain();
        ready(twice, 1);
        ready(thrice, 1);
        float values[] = {1, 2, 3, 4};
        CHECK(!fdg_metal_poll(invalid, error, sizeof error) && *error);
        CHECK(!fdg_metal_poll(invalid, NULL, 0));
        char tiny[] = "xx";
        CHECK(!fdg_metal_poll(invalid, tiny, 1) && !tiny[0] && tiny[1] == 'x');
        CHECK(!fdg_metal_execute(invalid, values, 4, 4));
        CHECK(!fdg_metal_execute(twice, NULL, 4, 4));
        CHECK(!fdg_metal_execute(twice, values, 4, 3));
        run(twice, values, 2);
        run(thrice, values, 6);
        run(twice, values, 12);
        fdg_metal_release(invalid);

        // A caller racing retirement may finish with its own reference or
        // reject the retired ticket. No other variant may take its place.
        dispatch_apply(32, dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^(size_t i) {
            if (i == 16) fdg_metal_release(twice);
            else {
                float v[] = {1, 2, 3, 4};
                int status = fdg_metal_poll(twice, NULL, 0);
                CHECK(status == 0 || status == 1);
                int ok = fdg_metal_execute(twice, v, 4, 4);
                for (int j = 0; j < 4; ++j) CHECK(v[j] == (j + 1) * (ok ? 2 : 1));
            }
        });
        CHECK(!fdg_metal_poll(twice, error, sizeof error) && *error);
        CHECK(!fdg_metal_execute(twice, values, 4, 4));
        fdg_metal_release(twice);
        run(thrice, values, 36);
        fdg_metal_release(thrice);

        for (int i = 0; i < 16; ++i) fdg_metal_release(variant(i + 1, NULL));
        fdg_metal_drain();
        fdg_metal_drain();
        void *later = variant(4, NULL);
        fdg_metal_drain();
        ready(later, 1);
        CHECK(!fdg_metal_execute(twice, values, 4, 4));
        run(later, values, 144);
        fdg_metal_release(later);
        fdg_metal_drain();
        NSFileManager *fm = NSFileManager.defaultManager;
        NSURL *dir = [fm.temporaryDirectory URLByAppendingPathComponent:NSUUID.UUID.UUIDString isDirectory:YES];
        char *path = strdup(dir.fileSystemRepresentation);
        CHECK(path);
        void *first = variant(5, path);
        void *hit = variant(5, path);
        free(path);
        fdg_metal_drain();
        ready(first, 1);
        ready(hit, 3);
        float cached[] = {1, 2, 3, 4};
        run(hit, cached, 5);
        fdg_metal_release(first);
        fdg_metal_release(hit);
        fdg_metal_drain();
        CHECK([fm removeItemAtURL:dir error:NULL]);
        puts("Metal async OK: variant reuse, diagnostics, retirement, drain, archive hit");
    }
}

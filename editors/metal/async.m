#import <Foundation/Foundation.h>
#include "runtime.h"

@interface FledgeMetalVariant : NSObject {
@public
    void *context;
    char *source, *entry, *directory;
    int status;
    char error[4096];
}
@end

@implementation FledgeMetalVariant
- (void)dealloc {
    if (context) fdg_metal_free(context);
    free(source);
    free(entry);
    free(directory);
}
@end

// Tickets are non-recycled IDs, never dereferenced. Lookup takes a strong
// reference before release can retire the ID, even when called concurrently.
static NSMutableDictionary<NSNumber *, FledgeMetalVariant *> *variants;
static dispatch_queue_t compiler;
static uintptr_t nextID = 1;

static void initializeVariants(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        variants = [NSMutableDictionary new];
        compiler = dispatch_queue_create("org.fledge.metal.compiler", DISPATCH_QUEUE_SERIAL);
    });
}

static void compileVariant(void *ticket) {
    @autoreleasepool {
        FledgeMetalVariant *v;
        @synchronized (variants) {
            v = variants[@((uintptr_t)ticket)];
        }
        if (!v) return; // Released while queued.
        v->context = fdg_metal_create();
        int result = v->context ? fdg_metal_prepare_cached(v->context, v->source,
            v->entry, v->directory, v->error, sizeof v->error) : 0;
        free(v->source);
        free(v->entry);
        free(v->directory);
        v->source = v->entry = v->directory = NULL;
        if (!result && !*v->error)
            snprintf(v->error, sizeof v->error, "%s", v->context ? "Metal compilation failed" : "No Metal device");
        // Publish the pipeline and diagnostics together. No compilation or
        // readback runs inside the registry lock.
        @synchronized (variants) {
            v->status = result == 2 ? 1 : result;
        }
    }
}

void *fdg_metal_preload(const char *source, const char *entry, const char *directory) {
    if (!source || !*source || !entry || !*entry) return NULL;
    @autoreleasepool {
        initializeVariants();
        FledgeMetalVariant *v = [FledgeMetalVariant new];
        if (!v) return NULL;
        v->source = strdup(source);
        v->entry = strdup(entry);
        if (directory && *directory) v->directory = strdup(directory);
        if (!v->source || !v->entry || (directory && *directory && !v->directory)) return NULL;
        v->status = -1;
        uintptr_t key;
        @synchronized (variants) {
            if (!nextID) return NULL;
            key = nextID++;
            variants[@(key)] = v;
        }
        dispatch_async_f(compiler, (void *)key, compileVariant);
        return (void *)key;
    }
}

int fdg_metal_poll(void *ticket, char *error, int capacity) {
    @autoreleasepool {
        initializeVariants();
        FledgeMetalVariant *v;
        int status;
        @synchronized (variants) {
            v = variants[@((uintptr_t)ticket)];
            status = v ? v->status : 0;
        }
        if (error && capacity > 0) {
            *error = 0;
            if (!status) snprintf(error, capacity, "%s", v ? v->error : "Invalid Metal ticket");
        }
        return status;
    }
}

int fdg_metal_execute(void *ticket, float *values, int count, int groupSize) {
    @autoreleasepool {
        initializeVariants();
        FledgeMetalVariant *v;
        @synchronized (variants) {
            v = variants[@((uintptr_t)ticket)];
            if (!v || v->status <= 0) return 0;
        }
        @synchronized (v) {
            return fdg_metal_run(v->context, values, count, groupSize);
        }
    }
}

void fdg_metal_release(void *ticket) {
    @autoreleasepool {
        initializeVariants();
        // Keep the last reference through unlock so destruction cannot stall poll.
        __attribute__((objc_precise_lifetime)) FledgeMetalVariant *retired;
        @synchronized (variants) {
            NSNumber *key = @((uintptr_t)ticket);
            retired = variants[key];
            [variants removeObjectForKey:key];
        }
        (void)retired;
    }
}

void fdg_metal_drain(void) {
    @autoreleasepool {
        initializeVariants();
        // Before unload, stop host calls and release tickets first. The serial
        // fence also covers workers that held a reference after release.
        dispatch_sync(compiler, ^{});
    }
}

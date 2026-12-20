#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include "runtime.h"
#include "archive.h"

extern char *fdg_translate(const char *, const char *, bool *);
extern void fdg_release_text(char *);

@interface FledgeMetalKernel : NSObject {
@public
    id<MTLDevice> device;
    id<MTLCommandQueue> queue;
    id<MTLComputePipelineState> pipeline;
    NSData *sourceKey, *entryKey;
}
@end
@implementation FledgeMetalKernel
@end

void *fdg_metal_create(void) {
    @autoreleasepool {
        FledgeMetalKernel *k = [FledgeMetalKernel new];
        k->device = MTLCreateSystemDefaultDevice();
        k->queue = [k->device newCommandQueue];
        if (!k->queue) return NULL;
        return (__bridge_retained void *)k;
    }
}

void fdg_metal_free(void *ctx) {
    @autoreleasepool { (void)CFBridgingRelease(ctx); }
}

static int fail(char *out, int capacity, NSString *message) {
    if (out && capacity > 0) snprintf(out, capacity, "%s", message.UTF8String ?: "Metal error");
    return 0;
}

int fdg_metal_prepare_cached(void *ctx, const char *source, const char *entry, const char *directory,
                             char *error, int capacity) {
    @autoreleasepool {
        if (error && capacity > 0) *error = 0;
        if (!ctx || !source || !entry || !*entry) return fail(error, capacity, @"Missing source, entry or device");
        FledgeMetalKernel *k = (__bridge FledgeMetalKernel *)ctx;
        NSData *bytes = [NSData dataWithBytes:source length:strlen(source)];
        NSData *name = [NSData dataWithBytes:entry length:strlen(entry)];
        if ([bytes isEqualToData:k->sourceKey] && [name isEqualToData:k->entryKey]) return 2;
        NSString *fn = [NSString stringWithUTF8String:entry];
        NSString *src = [NSString stringWithUTF8String:source];
        if (!fn || !src) return fail(error, capacity, @"Expected UTF-8");
        BOOL reusable = selfContained(src);
        NSURL *base = nil;
        if (@available(macOS 11.0, *)) {
            if (reusable) base = cacheBase(k->device, directory, bytes, name);
            id<MTLComputePipelineState> hit = base ? loadArchive(k->device, base, fn) : nil;
            if (hit) {
                k->pipeline = hit;
                k->sourceKey = bytes;
                k->entryKey = name;
                return 3;
            }
        }
        bool ok = false;
        char *text = fdg_translate(source, entry, &ok);
        NSString *msl = text ? [NSString stringWithUTF8String:text] : nil;
        if (text) fdg_release_text(text);
        if (!ok || !msl) return fail(error, capacity, msl);
        NSError *err = nil;
        id<MTLLibrary> lib = [k->device newLibraryWithSource:msl options:nil error:&err];
        if (!lib) return fail(error, capacity, err.localizedDescription);
        id<MTLFunction> f = [lib newFunctionWithName:fn];
        if (!f || f.functionType != MTLFunctionTypeKernel) return fail(error, capacity, @"Missing Metal compute entry");
        id<MTLComputePipelineState> p = [k->device newComputePipelineStateWithFunction:f error:&err];
        if (!p) return fail(error, capacity, err.localizedDescription);
        if (@available(macOS 11.0, *)) {
            if (base) saveArchive(k->device, base, msl, f);
        }
        // Keep the previous working pipeline if a reload fails.
        k->pipeline = p;
        k->sourceKey = reusable ? bytes : nil;
        k->entryKey = reusable ? name : nil;
        return 1;
    }
}

int fdg_metal_prepare(void *ctx, const char *source, const char *entry, char *error, int capacity) {
    return fdg_metal_prepare_cached(ctx, source, entry, NULL, error, capacity);
}

int fdg_metal_run(void *ctx, float *values, int count, int groupSize) {
    @autoreleasepool {
        if (!ctx || !values || count <= 0 || groupSize <= 0 || count % groupSize) return 0;
        FledgeMetalKernel *k = (__bridge FledgeMetalKernel *)ctx;
        if (!k->pipeline || (NSUInteger)groupSize > k->pipeline.maxTotalThreadsPerThreadgroup) return 0;
        NSUInteger size = (NSUInteger)count * sizeof(float);
        if (size > k->device.maxBufferLength) return 0;
        id<MTLBuffer> buf = [k->device newBufferWithBytes:values length:size options:MTLResourceStorageModeShared];
        if (!buf) return 0;
        id<MTLCommandBuffer> cmd = [k->queue commandBuffer];
        id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
        if (!enc) return 0;
        [enc setComputePipelineState:k->pipeline];
        [enc setBuffer:buf offset:0 atIndex:0];
        [enc dispatchThreadgroups:MTLSizeMake(count / groupSize, 1, 1) threadsPerThreadgroup:MTLSizeMake(groupSize, 1, 1)];
        [enc endEncoding];
        [cmd commit];
        [cmd waitUntilCompleted];
        if (cmd.status != MTLCommandBufferStatusCompleted) return 0;
        memcpy(values, buf.contents, size);
        return 1;
    }
}

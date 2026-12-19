// How finely does this GPU blend mip levels? Level 0 is 0, level 1 is 1: a sample at level x gives its weight for x.
#import <Metal/Metal.h>
#import <Foundation/Foundation.h>
int main(void) { @autoreleasepool {
    id<MTLDevice> d = MTLCreateSystemDefaultDevice(); NSError *e = nil;
    id<MTLLibrary> l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal;\nkernel void k(uint i [[thread_position_in_grid]], texture2d<float> t [[texture(0)]], texturecube<float> q [[texture(1)]], device float2 *o [[buffer(0)]]) { constexpr sampler s(filter::linear, mip_filter::linear); o[i] = float2(t.sample(s, float2(0.5), level(i / 64.0)).x, q.sample(s, float3(0.1, 0.1, 1), level(i / 64.0)).x); }" options:nil error:&e];
    if (!l) { printf("%s\n", e.description.UTF8String); return 1; }
    id<MTLComputePipelineState> p = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"k"] error:&e];
    MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float width:4 height:4 mipmapped:YES];
    MTLTextureDescriptor *qd = [MTLTextureDescriptor textureCubeDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float size:4 mipmapped:YES];
    td.storageMode = qd.storageMode = d.hasUnifiedMemory ? MTLStorageModeShared : MTLStorageModeManaged;
    id<MTLTexture> t = [d newTextureWithDescriptor:td], q = [d newTextureWithDescriptor:qd];
    for (int m = 0; m < 3; m++) { float px[64]; for (int i = 0; i < 64; i++) px[i] = m; int n = 4 >> m;
        [t replaceRegion:MTLRegionMake2D(0, 0, n, n) mipmapLevel:m withBytes:px bytesPerRow:n * 16];
        for (int f = 0; f < 6; f++) [q replaceRegion:MTLRegionMake2D(0, 0, n, n) mipmapLevel:m slice:f withBytes:px bytesPerRow:n * 16 bytesPerImage:n * n * 16]; }
    id<MTLBuffer> o = [d newBufferWithLength:65 * 8 options:MTLResourceStorageModeShared];
    id<MTLCommandBuffer> cb = [[d newCommandQueue] commandBuffer]; id<MTLComputeCommandEncoder> en = [cb computeCommandEncoder];
    [en setComputePipelineState:p]; [en setTexture:t atIndex:0]; [en setTexture:q atIndex:1]; [en setBuffer:o offset:0 atIndex:0];
    [en dispatchThreads:MTLSizeMake(65, 1, 1) threadsPerThreadgroup:MTLSizeMake(1, 1, 1)]; [en endEncoding]; [cb commit]; [cb waitUntilCompleted];
    float *r = o.contents, big = 0, bigq = 0; printf("%s error %s\n", d.name.UTF8String, cb.error ? cb.error.description.UTF8String : "none");
    for (int i = 0; i <= 64; i++) { float x = i / 64.0f; printf("%.4f: 2d %.4f cube %.4f\n", x, r[2 * i], r[2 * i + 1]); big = fmaxf(big, fabsf(r[2 * i] - x)); bigq = fmaxf(bigq, fabsf(r[2 * i + 1] - x)); }
    printf("largest error: 2d %.4f cube %.4f\n", big, bigq);
} return 0; }

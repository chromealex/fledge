// The triangle of examples/metal in plain Objective-C, read back in three ways.
#import <Metal/Metal.h>
#import <Foundation/Foundation.h>
static NSString *src = @"#include <metal_stdlib>\nusing namespace metal;\nstruct V { float4 p [[position]]; float4 c; };\n"
"vertex V vs(uint i [[vertex_id]]) { float2 p[3] = { {0,0.8}, {-0.8,-0.8}, {0.8,-0.8} }; float4 c[3] = { {1,0,0,1}, {0,1,0,1}, {0,0,1,1} }; return { float4(p[i],0,1), c[i] }; }\n"
"fragment float4 fs(V v [[stage_in]]) { return v.c; }\n";
static void show(const char *how, MTLCommandBufferStatus st, NSError *e, const uint8_t *px) {
    const uint8_t *c = px + (1 * 64 + 1) * 4, *m = px + (36 * 64 + 32) * 4;
    printf("%-8s status %ld error %s corner %d %d %d %d middle %d %d %d %d: %s\n", how, (long)st, e ? e.description.UTF8String : "none",
        c[2], c[1], c[0], c[3], m[2], m[1], m[0], m[3], c[2] == 26 && c[1] == 26 && c[0] == 51 && m[2] > 40 && m[1] > 40 ? "drawn" : "WRONG");
}
int main(void) { @autoreleasepool {
    id<MTLDevice> d = MTLCreateSystemDefaultDevice();
    if (!d) { printf("no device\n"); return 1; }
    printf("device %s unified %d lowpower %d removable %d mac2 %d\n", d.name.UTF8String, d.hasUnifiedMemory, d.lowPower, d.removable, [d supportsFamily:MTLGPUFamilyMac2]);
    NSError *e = nil;
    id<MTLLibrary> l = [d newLibraryWithSource:src options:nil error:&e];
    if (!l) { printf("library: %s\n", e.description.UTF8String); return 1; }
    MTLRenderPipelineDescriptor *pd = [MTLRenderPipelineDescriptor new];
    pd.vertexFunction = [l newFunctionWithName:@"vs"]; pd.fragmentFunction = [l newFunctionWithName:@"fs"];
    pd.colorAttachments[0].pixelFormat = MTLPixelFormatBGRA8Unorm;
    id<MTLRenderPipelineState> ps = [d newRenderPipelineStateWithDescriptor:pd error:&e];
    if (!ps) { printf("pipeline: %s\n", e.description.UTF8String); return 1; }
    id<MTLCommandQueue> q = [d newCommandQueue];
    const char *names[] = { "shared", "managed", "private" };
    MTLStorageMode modes[] = { MTLStorageModeShared, MTLStorageModeManaged, MTLStorageModePrivate };
    for (int k = 0; k < 3; k++) {
        MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:64 height:64 mipmapped:NO];
        td.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead; td.storageMode = modes[k];
        id<MTLTexture> t = [d newTextureWithDescriptor:td];
        if (!t) { printf("%s: no texture\n", names[k]); continue; }
        MTLRenderPassDescriptor *rp = [MTLRenderPassDescriptor renderPassDescriptor];
        rp.colorAttachments[0].texture = t; rp.colorAttachments[0].loadAction = MTLLoadActionClear;
        rp.colorAttachments[0].clearColor = MTLClearColorMake(0.1, 0.1, 0.2, 1); rp.colorAttachments[0].storeAction = MTLStoreActionStore;
        id<MTLCommandBuffer> cb = [q commandBuffer];
        id<MTLRenderCommandEncoder> en = [cb renderCommandEncoderWithDescriptor:rp];
        [en setRenderPipelineState:ps]; [en drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3]; [en endEncoding];
        id<MTLBuffer> b = [d newBufferWithLength:64 * 64 * 4 options:MTLResourceStorageModeShared];
        if (k) {
            id<MTLBlitCommandEncoder> bl = [cb blitCommandEncoder];
            if (k == 1) [bl synchronizeResource:t];
            else [bl copyFromTexture:t sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(64, 64, 1) toBuffer:b destinationOffset:0 destinationBytesPerRow:256 destinationBytesPerImage:16384];
            [bl endEncoding];
        }
        [cb commit]; [cb waitUntilCompleted];
        static uint8_t px[16384]; memset(px, 7, sizeof px);
        if (k == 2) memcpy(px, b.contents, sizeof px); else [t getBytes:px bytesPerRow:256 fromRegion:MTLRegionMake2D(0, 0, 64, 64) mipmapLevel:0];
        show(names[k], cb.status, cb.error, px);
    }
} return 0; }

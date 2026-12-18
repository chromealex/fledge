// A tiny Metal host for the shader tests and benchmarks.
//
//   metalrun FILE.metal compute ENTRY GX GY GZ  RES...    dispatch GX*GY*GZ invocations (threadgroup size from
//                                                        the "// workgroup size" line above the kernel)
//   metalrun FILE.metal render VS FS W H OUT  RES...      draw 3 vertices into a W x H rgba32float target, write OUT;
//                                                        VS may be NAME@OTHER.metal
//
// RES, in parameter order (Metal counts buffers, textures and samplers apart, as the compiler does):
//   buf:PATH          a buffer with the bytes of PATH; written back to PATH.out after the run
//   tex:W:H:PATH      an rgba32float texture from PATH
//   img:W:H:OUTPATH   a writable rgba32float texture, written to OUTPATH after the run
//   cube:SIZE:LEVELS:PATH  an rgba32float cube texture: for each level the faces +x, -x, +y, -y, +z, -z
//   smp:linear|nearest[:repeat]  a sampler, clamp-to-edge or repeat; it also filters between mip levels
// Options before FILE: --repeat N runs N times and prints the median GPU time in ms (GPU timestamps).
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>

static NSData *readAll(const char *p) {
    NSData *d = [NSData dataWithContentsOfFile:[NSString stringWithUTF8String:p]];
    if (!d) { fprintf(stderr, "metalrun: cannot read %s\n", p); exit(2); }
    return d;
}
static int cmp(const void *a, const void *b) { double x = *(double *)a, y = *(double *)b; return x < y ? -1 : x > y; }

int main(int argc, char **argv) {
    @autoreleasepool {
        int repeat = 1, a = 1;
        if (argc > 2 && !strcmp(argv[1], "--repeat")) { repeat = atoi(argv[2]); a = 3; }
        if (argc - a < 3) { fprintf(stderr, "usage: see metalrun.m\n"); return 2; }
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        NSError *err = nil;
        NSString *src = [NSString stringWithContentsOfFile:[NSString stringWithUTF8String:argv[a]] encoding:NSUTF8StringEncoding error:&err];
        if (!src) { fprintf(stderr, "metalrun: cannot read %s\n", argv[a]); return 2; }
        MTLCompileOptions *opt = [MTLCompileOptions new];
        id<MTLLibrary> lib = [dev newLibraryWithSource:src options:opt error:&err];
        if (!lib) { fprintf(stderr, "metalrun: %s\n", err.localizedDescription.UTF8String); return 1; }
        const char *mode = argv[a + 1];
        int render = !strcmp(mode, "render");
        int r0 = render ? a + 7 : a + 6;
        NSMutableArray *bufs = [NSMutableArray array], *texs = [NSMutableArray array], *smps = [NSMutableArray array];
        NSMutableArray *bufOut = [NSMutableArray array], *imgOut = [NSMutableArray array];
        for (int i = r0; i < argc; i++) {
            char *r = argv[i];
            if (!strncmp(r, "buf:", 4)) {
                NSData *d = readAll(r + 4);
                id<MTLBuffer> b = [dev newBufferWithBytes:d.bytes length:d.length options:MTLResourceStorageModeShared];
                [bufs addObject:b];
                [bufOut addObject:@[ b, [NSString stringWithFormat:@"%s.out", r + 4] ]];
            } else if (!strncmp(r, "tex:", 4) || !strncmp(r, "img:", 4)) {
                int w, h; char path[4096];
                if (sscanf(r + 4, "%d:%d:%4095s", &w, &h, path) != 3) { fprintf(stderr, "metalrun: bad %s\n", r); return 2; }
                MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float width:w height:h mipmapped:NO];
                td.usage = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite;
                td.storageMode = MTLStorageModeShared;
                id<MTLTexture> t = [dev newTextureWithDescriptor:td];
                if (r[0] == 't') {
                    NSData *d = readAll(path);
                    [t replaceRegion:MTLRegionMake2D(0, 0, w, h) mipmapLevel:0 withBytes:d.bytes bytesPerRow:w * 16];
                } else {
                    [imgOut addObject:@[ t, [NSString stringWithUTF8String:path] ]];
                }
                [texs addObject:t];
            } else if (!strncmp(r, "cube:", 5)) {
                int n, levels; char path[4096];
                if (sscanf(r + 5, "%d:%d:%4095s", &n, &levels, path) != 3) { fprintf(stderr, "metalrun: bad %s\n", r); return 2; }
                MTLTextureDescriptor *td = [MTLTextureDescriptor textureCubeDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float size:n mipmapped:levels > 1];
                td.mipmapLevelCount = levels;
                td.usage = MTLTextureUsageShaderRead;
                td.storageMode = MTLStorageModeShared;
                id<MTLTexture> t = [dev newTextureWithDescriptor:td];
                NSData *d = readAll(path);
                const char *p = d.bytes;
                for (int l = 0, m = n; l < levels; l++, m = m > 1 ? m / 2 : 1)
                    for (int f = 0; f < 6; f++, p += (size_t)m * m * 16)
                        [t replaceRegion:MTLRegionMake2D(0, 0, m, m) mipmapLevel:l slice:f withBytes:p bytesPerRow:m * 16 bytesPerImage:(size_t)m * m * 16];
                [texs addObject:t];
            } else if (!strncmp(r, "smp:", 4)) {
                MTLSamplerDescriptor *sd = [MTLSamplerDescriptor new];
                int lin = !strncmp(r + 4, "linear", 6);
                MTLSamplerMinMagFilter f = lin ? MTLSamplerMinMagFilterLinear : MTLSamplerMinMagFilterNearest;
                sd.minFilter = f; sd.magFilter = f;
                sd.mipFilter = lin ? MTLSamplerMipFilterLinear : MTLSamplerMipFilterNearest;
                sd.sAddressMode = sd.tAddressMode = sd.rAddressMode = strstr(r, ":repeat") ? MTLSamplerAddressModeRepeat : MTLSamplerAddressModeClampToEdge;
                [smps addObject:[dev newSamplerStateWithDescriptor:sd]];
            } else { fprintf(stderr, "metalrun: unknown resource %s\n", r); return 2; }
        }
        id<MTLCommandQueue> q = [dev newCommandQueue];
        double *times = calloc(repeat, sizeof(double));
        id<MTLTexture> target = nil;
        int W = 0, H = 0;
        id<MTLComputePipelineState> cps = nil;
        id<MTLRenderPipelineState> rps = nil;
        MTLSize grid = {0}, tg = {1, 1, 1};
        if (!render) {
            id<MTLFunction> f = [lib newFunctionWithName:[NSString stringWithUTF8String:argv[a + 2]]];
            if (!f) { fprintf(stderr, "metalrun: no kernel %s\n", argv[a + 2]); return 2; }
            cps = [dev newComputePipelineStateWithFunction:f error:&err];
            if (!cps) { fprintf(stderr, "metalrun: %s\n", err.localizedDescription.UTF8String); return 1; }
            grid = MTLSizeMake(atoi(argv[a + 3]), atoi(argv[a + 4]), atoi(argv[a + 5]));
            NSString *key = [NSString stringWithFormat:@"kernel void %s(", argv[a + 2]];
            NSRange k = [src rangeOfString:key];
            NSRange line = [src rangeOfString:@"// workgroup size " options:NSBackwardsSearch range:NSMakeRange(0, k.location)];
            if (line.location != NSNotFound) {
                int x, y, z;
                sscanf(src.UTF8String + line.location, "// workgroup size %d %d %d", &x, &y, &z);
                tg = MTLSizeMake(x, y, z);
            }
        } else {
            W = atoi(argv[a + 4]); H = atoi(argv[a + 5]);
            MTLRenderPipelineDescriptor *rd = [MTLRenderPipelineDescriptor new];
            // VS may be NAME@FILE.metal: a vertex function of another file
            NSString *vs = [NSString stringWithUTF8String:argv[a + 2]];
            id<MTLLibrary> vlib = lib;
            NSRange at = [vs rangeOfString:@"@"];
            if (at.location != NSNotFound) {
                NSString *vsrc = [NSString stringWithContentsOfFile:[vs substringFromIndex:at.location + 1] encoding:NSUTF8StringEncoding error:&err];
                vlib = vsrc ? [dev newLibraryWithSource:vsrc options:opt error:&err] : nil;
                if (!vlib) { fprintf(stderr, "metalrun: %s\n", vsrc ? err.localizedDescription.UTF8String : "cannot read the vertex file"); return 1; }
                vs = [vs substringToIndex:at.location];
            }
            rd.vertexFunction = [vlib newFunctionWithName:vs];
            rd.fragmentFunction = [lib newFunctionWithName:[NSString stringWithUTF8String:argv[a + 3]]];
            if (!rd.vertexFunction || !rd.fragmentFunction) { fprintf(stderr, "metalrun: no vertex or fragment function\n"); return 2; }
            rd.colorAttachments[0].pixelFormat = MTLPixelFormatRGBA32Float;
            rps = [dev newRenderPipelineStateWithDescriptor:rd error:&err];
            if (!rps) { fprintf(stderr, "metalrun: %s\n", err.localizedDescription.UTF8String); return 1; }
            MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float width:W height:H mipmapped:NO];
            td.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
            td.storageMode = MTLStorageModeShared;
            target = [dev newTextureWithDescriptor:td];
        }
        for (int it = 0; it < repeat; it++) {
            id<MTLCommandBuffer> cb = [q commandBuffer];
            if (!render) {
                id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
                [e setComputePipelineState:cps];
                for (NSUInteger i = 0; i < bufs.count; i++) [e setBuffer:bufs[i] offset:0 atIndex:i];
                for (NSUInteger i = 0; i < texs.count; i++) [e setTexture:texs[i] atIndex:i];
                for (NSUInteger i = 0; i < smps.count; i++) [e setSamplerState:smps[i] atIndex:i];
                [e dispatchThreads:grid threadsPerThreadgroup:tg];
                [e endEncoding];
            } else {
                MTLRenderPassDescriptor *pd = [MTLRenderPassDescriptor renderPassDescriptor];
                pd.colorAttachments[0].texture = target;
                pd.colorAttachments[0].loadAction = MTLLoadActionClear;
                pd.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0);
                pd.colorAttachments[0].storeAction = MTLStoreActionStore;
                id<MTLRenderCommandEncoder> e = [cb renderCommandEncoderWithDescriptor:pd];
                [e setRenderPipelineState:rps];
                for (NSUInteger i = 0; i < bufs.count; i++) [e setFragmentBuffer:bufs[i] offset:0 atIndex:i];
                for (NSUInteger i = 0; i < texs.count; i++) [e setFragmentTexture:texs[i] atIndex:i];
                for (NSUInteger i = 0; i < smps.count; i++) [e setFragmentSamplerState:smps[i] atIndex:i];
                [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
                [e endEncoding];
            }
            [cb commit];
            [cb waitUntilCompleted];
            if (cb.error) { fprintf(stderr, "metalrun: %s\n", cb.error.localizedDescription.UTF8String); return 1; }
            times[it] = (cb.GPUEndTime - cb.GPUStartTime) * 1e3;
        }
        if (repeat > 1) {
            qsort(times, repeat, sizeof(double), cmp);
            printf("%.4f\n", times[repeat / 2]);
        }
        for (NSArray *b in bufOut) {
            id<MTLBuffer> buf = b[0];
            [[NSData dataWithBytes:buf.contents length:buf.length] writeToFile:b[1] atomically:NO];
        }
        NSMutableArray *outs = [NSMutableArray arrayWithArray:imgOut];
        if (render) [outs addObject:@[ target, [NSString stringWithUTF8String:argv[a + 6]] ]];
        for (NSArray *o in outs) {
            id<MTLTexture> t = o[0];
            NSMutableData *d = [NSMutableData dataWithLength:t.width * t.height * 16];
            [t getBytes:d.mutableBytes bytesPerRow:t.width * 16 fromRegion:MTLRegionMake2D(0, 0, t.width, t.height) mipmapLevel:0];
            [d writeToFile:o[1] atomically:NO];
        }
    }
    return 0;
}

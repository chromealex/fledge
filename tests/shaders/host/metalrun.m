// A tiny Metal host for the shader tests and benchmarks.
//
//   metalrun FILE.metal compute ENTRY GX GY GZ  RES...    dispatch GX*GY*GZ invocations (threadgroup size from
//                                                        the "// workgroup size" line above the kernel)
//   metalrun FILE.metal render VS FS W H OUT  RES...      draw 3 vertices into a W x H rgba32float target, write OUT;
//                                                        VS may be NAME@OTHER.metal; OUT may be OUT0,OUT1,... for
//                                                        several targets
//
// RES, in parameter order (Metal counts buffers, textures and samplers apart, as the compiler does), or at the
// index KIND@N gives (buf@2:PATH):
//   buf:PATH          a buffer with the bytes of PATH; written back to PATH.out after the run
//   tex:W:H:PATH      an rgba32float texture from PATH
//   img:W:H:OUTPATH   a writable rgba32float texture, written to OUTPATH after the run
//   cube:SIZE:LEVELS:PATH  an rgba32float cube texture: for each level the faces +x, -x, +y, -y, +z, -z
//   smp:linear|nearest[:repeat]  a sampler, clamp-to-edge or repeat; it also filters between mip levels
// Options before FILE: --repeat N runs N times and prints the median GPU time in ms (GPU timestamps);
// --r32 makes the render targets r32float (for a fragment shader that writes one float).
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>

static NSData *readAll(const char *p) {
    NSData *d = [NSData dataWithContentsOfFile:[NSString stringWithUTF8String:p]];
    if (!d) { fprintf(stderr, "metalrun: cannot read %s\n", p); exit(2); }
    return d;
}
// A function of the library; one with function constants (Vulkan's specialization constants through
// SPIRV-Cross) gets none, so that their defaults apply.
static id<MTLFunction> fn(id<MTLLibrary> lib, NSString *name) {
    id<MTLFunction> f = [lib newFunctionWithName:name];
    if (f && f.functionConstantsDictionary.count) {
        NSError *e = nil;
        f = [lib newFunctionWithName:name constantValues:[MTLFunctionConstantValues new] error:&e];
    }
    return f;
}
static int cmp(const void *a, const void *b) { double x = *(double *)a, y = *(double *)b; return x < y ? -1 : x > y; }

int main(int argc, char **argv) {
    @autoreleasepool {
        int repeat = 1, a = 1, r32 = 0;
        for (;;) {
            if (argc > a + 1 && !strcmp(argv[a], "--repeat")) { repeat = atoi(argv[a + 1]); a += 2; }
            else if (argc > a && !strcmp(argv[a], "--r32")) { r32 = 1; a += 1; }
            else break;
        }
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
        // the explicit index of each resource of each kind, by its place in its list (-1: none). Not by object:
        // Metal gives the same sampler state for the same descriptor.
        NSMutableArray *bidx = [NSMutableArray array], *tidx = [NSMutableArray array], *sidx = [NSMutableArray array];
        for (int i = r0; i < argc; i++) {
            char rb[4200];
            snprintf(rb, sizeof rb, "%s", argv[i]);
            char *r = rb;
            // KIND@N:...: the index N; the rest as without it
            char *amp = strchr(r, '@'), *colon = strchr(r, ':');
            long idx = -1;
            if (amp && colon && amp < colon) {
                idx = strtol(amp + 1, NULL, 10);
                memmove(amp, colon, strlen(colon) + 1);
            }
            NSUInteger before = bufs.count + texs.count + smps.count;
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
            if (bufs.count + texs.count + smps.count > before)
                [(r[0] == 'b' ? bidx : r[0] == 's' ? sidx : tidx) addObject:@(idx)];
        }
        // the index of each resource: given, or its place among those of its kind
        NSUInteger (^place)(NSArray *, NSUInteger) = ^NSUInteger(NSArray *list, NSUInteger i) {
            NSArray *ix = list == bufs ? bidx : list == smps ? sidx : tidx;
            long n = i < ix.count ? [ix[i] longValue] : -1;
            return n >= 0 ? (NSUInteger)n : i;
        };
        id<MTLCommandQueue> q = [dev newCommandQueue];
        double *times = calloc(repeat, sizeof(double));
        NSMutableArray *targets = [NSMutableArray array];
        NSArray *targetPaths = nil;
        int W = 0, H = 0;
        id<MTLComputePipelineState> cps = nil;
        id<MTLRenderPipelineState> rps = nil;
        MTLSize grid = {0}, tg = {1, 1, 1};
        if (!render) {
            id<MTLFunction> f = fn(lib, [NSString stringWithUTF8String:argv[a + 2]]);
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
            rd.vertexFunction = fn(vlib, vs);
            rd.fragmentFunction = fn(lib, [NSString stringWithUTF8String:argv[a + 3]]);
            if (!rd.vertexFunction || !rd.fragmentFunction) { fprintf(stderr, "metalrun: no vertex or fragment function\n"); return 2; }
            targetPaths = [[NSString stringWithUTF8String:argv[a + 6]] componentsSeparatedByString:@","];
            MTLPixelFormat tf = r32 ? MTLPixelFormatR32Float : MTLPixelFormatRGBA32Float;
            for (NSUInteger k = 0; k < targetPaths.count; k++) rd.colorAttachments[k].pixelFormat = tf;
            rps = [dev newRenderPipelineStateWithDescriptor:rd error:&err];
            if (!rps) { fprintf(stderr, "metalrun: %s\n", err.localizedDescription.UTF8String); return 1; }
            MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:tf width:W height:H mipmapped:NO];
            td.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
            td.storageMode = MTLStorageModeShared;
            for (NSUInteger k = 0; k < targetPaths.count; k++) [targets addObject:[dev newTextureWithDescriptor:td]];
        }
        for (int it = 0; it < repeat; it++) {
            id<MTLCommandBuffer> cb = [q commandBuffer];
            if (!render) {
                id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
                [e setComputePipelineState:cps];
                for (NSUInteger i = 0; i < bufs.count; i++) [e setBuffer:bufs[i] offset:0 atIndex:place(bufs, i)];
                for (NSUInteger i = 0; i < texs.count; i++) [e setTexture:texs[i] atIndex:place(texs, i)];
                for (NSUInteger i = 0; i < smps.count; i++) [e setSamplerState:smps[i] atIndex:place(smps, i)];
                [e dispatchThreads:grid threadsPerThreadgroup:tg];
                [e endEncoding];
            } else {
                MTLRenderPassDescriptor *pd = [MTLRenderPassDescriptor renderPassDescriptor];
                for (NSUInteger k = 0; k < targets.count; k++) {
                    pd.colorAttachments[k].texture = targets[k];
                    pd.colorAttachments[k].loadAction = MTLLoadActionClear;
                    pd.colorAttachments[k].clearColor = MTLClearColorMake(0, 0, 0, 0);
                    pd.colorAttachments[k].storeAction = MTLStoreActionStore;
                }
                id<MTLRenderCommandEncoder> e = [cb renderCommandEncoderWithDescriptor:pd];
                [e setRenderPipelineState:rps];
                for (NSUInteger i = 0; i < bufs.count; i++) [e setFragmentBuffer:bufs[i] offset:0 atIndex:place(bufs, i)];
                for (NSUInteger i = 0; i < texs.count; i++) [e setFragmentTexture:texs[i] atIndex:place(texs, i)];
                for (NSUInteger i = 0; i < smps.count; i++) [e setFragmentSamplerState:smps[i] atIndex:place(smps, i)];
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
        for (NSUInteger k = 0; k < targets.count; k++) [outs addObject:@[ targets[k], targetPaths[k] ]];
        for (NSArray *o in outs) {
            id<MTLTexture> t = o[0];
            NSUInteger px = t.pixelFormat == MTLPixelFormatR32Float ? 4 : 16;
            NSMutableData *d = [NSMutableData dataWithLength:t.width * t.height * px];
            [t getBytes:d.mutableBytes bytesPerRow:t.width * px fromRegion:MTLRegionMake2D(0, 0, t.width, t.height) mipmapLevel:0];
            [d writeToFile:o[1] atomically:NO];
        }
    }
    return 0;
}

// A tiny Metal host for the shader tests and benchmarks.
//
//   metalrun FILE.metal compute ENTRY GX GY GZ  RES...    dispatch GX*GY*GZ invocations (threadgroup size from
//                                                        the "// workgroup size" line above the kernel)
//   metalrun FILE.metal render VS FS W H OUT  RES...      draw 3 vertices into a W x H rgba32float target, write OUT;
//                                                        VS may be NAME@OTHER.metal; OUT may be OUT0,OUT1,... for
//                                                        several targets
//   metalrun FILE.metal mesh MS FS W H OUT GX GY GZ  RES...  the same with the mesh shader MS, GX*GY*GZ workgroups
//                                                        (their size from the "// workgroup size" line)
//
// RES, in parameter order (Metal counts buffers, textures and samplers apart, as the compiler does), or at the
// index KIND@N gives (buf@2:PATH):
//   buf:PATH          a buffer with the bytes of PATH; written back to PATH.out after the run
//   tex:W:H:PATH      an rgba32float texture from PATH
//   mip:W:H:LEVELS:PATH  the same with mip levels, one after the other, each half the size
//   img:W:H:OUTPATH[:FMT]  a writable texture, rgba32float or FMT (r32float, rg32float, rgba16float, rgba8unorm,
//                     rgba8snorm, r32uint, r32sint, rgba32uint, rgba32sint), written to OUTPATH after the run as
//                     4 floats per pixel (lanes a format lacks: 0, 0, 1)
//   arr:W:H:N:PATH    an rgba32float texture2d_array of N layers
//   arrmip:W:H:N:PATH the same, with all smaller mip levels made from these layers
//   tex3:W:H:D:PATH   an rgba32float texture3d
//   depth:W:H:PATH    a depth32float texture, one float per pixel
//   deptharr:W:H:N:PATH  a depth32float texture2d_array
//   smpcmp:linear|nearest  a comparison sampler, less-equal (1 where the reference <= the depth)
//   cube:SIZE:LEVELS:PATH  an rgba32float cube texture: for each level the faces +x, -x, +y, -y, +z, -z
//   smp:linear|nearest[:repeat]  a sampler, clamp-to-edge or repeat; it also filters between mip levels
//   accel:PATH        an instance acceleration structure (a buffer index): one instance, identity transform, mask
//                     0xff, user id 0, of the opaque triangles of PATH (9 floats per triangle)
//   accels:N:PATH     the same with N instances. PATH has for each 12 floats (the columns of its transform), then uint32:
//                     mask, user id, opaque (0: its triangles are candidates), number of triangles; then all triangles
//   table:N           a table of N textures (a buffer index): the next N texture resources are in it, as an argument
//                     buffer of array<texture2d<float>, N> holds them
//   data:PATH         a buffer that no index has, only its address
//   addr:B:OFFSET:D   puts the address of the data buffer D into the buffer B at OFFSET (both count from 0)
//   cmds:N            an argument buffer with an indirect command buffer of N indexed draws, for a kernel that encodes them
//   metalrun --device   prints what the GPU says it can do
// Options before FILE: --then ENTRY@N also dispatches the kernel ENTRY after the first one, with the
// threadgroup counts that buffer N holds (an indirect dispatch: 3 uint32); --repeat N runs N times and prints the median GPU time in ms (GPU timestamps);
// --r32 makes the render targets r32float (for a fragment shader that writes one float); --instances N draws N
// instances of the 3 vertices; --depth draws with a depth buffer that keeps the nearest (less).
// --draws VS:FS:W:H:OUT after the kernel runs the draws it encoded into cmds: into a W x H target, which goes to OUT.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>

// tier 1: entry points with tables of textures are the copies NAME_direct (see table: below)
static int useDirect = 0;
static NSData *readAll(const char *p) {
    NSData *d = [NSData dataWithContentsOfFile:[NSString stringWithUTF8String:p]];
    if (!d) { fprintf(stderr, "metalrun: cannot read %s\n", p); exit(2); }
    return d;
}
// A function of the library; one with function constants (Vulkan's specialization constants through
// SPIRV-Cross) gets none, so that their defaults apply.
static id<MTLFunction> fn(id<MTLLibrary> lib, NSString *name) {
    id<MTLFunction> f = nil;
    if (useDirect) f = [lib newFunctionWithName:[name stringByAppendingString:@"_direct"]];
    if (!f) f = [lib newFunctionWithName:name];
    if (f && f.functionConstantsDictionary.count) {
        NSError *e = nil;
        f = [lib newFunctionWithName:name constantValues:[MTLFunctionConstantValues new] error:&e];
    }
    return f;
}
// Builds an acceleration structure and waits for it.
static void buildAccel(id<MTLDevice> dev, id<MTLAccelerationStructure> as, MTLAccelerationStructureDescriptor *d, MTLAccelerationStructureSizes sz) {
    id<MTLBuffer> scratch = [dev newBufferWithLength:sz.buildScratchBufferSize ?: 16 options:MTLResourceStorageModePrivate];
    id<MTLCommandQueue> q = [dev newCommandQueue];
    id<MTLCommandBuffer> cb = [q commandBuffer];
    id<MTLAccelerationStructureCommandEncoder> e = [cb accelerationStructureCommandEncoder];
    [e buildAccelerationStructure:as descriptor:d scratchBuffer:scratch scratchBufferOffset:0];
    [e endEncoding];
    [cb commit];
    [cb waitUntilCompleted];
}
static int cmp(const void *a, const void *b) { double x = *(double *)a, y = *(double *)b; return x < y ? -1 : x > y; }

int main(int argc, char **argv) {
    @autoreleasepool {
        int repeat = 1, a = 1, r32 = 0, instances = 1, zbuf = 0;
        const char *then = NULL, *draws = NULL;
        for (;;) {
            if (argc > a + 1 && !strcmp(argv[a], "--repeat")) { repeat = atoi(argv[a + 1]); a += 2; }
            else if (argc > a + 1 && !strcmp(argv[a], "--then")) { then = argv[a + 1]; a += 2; }
            else if (argc > a + 1 && !strcmp(argv[a], "--draws")) { draws = argv[a + 1]; a += 2; }
            else if (argc > a && !strcmp(argv[a], "--depth")) { zbuf = 1; a += 1; }
            else if (argc > a && !strcmp(argv[a], "--r32")) { r32 = 1; a += 1; }
            else if (argc > a + 1 && !strcmp(argv[a], "--instances")) { instances = atoi(argv[a + 1]); a += 2; }
            else break;
        }
        if (argc == 2 && !strcmp(argv[1], "--name")) { puts(MTLCreateSystemDefaultDevice().name.UTF8String ?: ""); return 0; }
        if (argc == 2 && !strcmp(argv[1], "--device")) {
            id<MTLDevice> d = MTLCreateSystemDefaultDevice();
            if (!d) { printf("no Metal device\n"); return 0; }
            printf("%s, macOS %s, argument buffers of tier %d, families", d.name.UTF8String, NSProcessInfo.processInfo.operatingSystemVersionString.UTF8String,
                   d.argumentBuffersSupport == MTLArgumentBuffersTier2 ? 2 : 1);
            struct { const char *n; int f; } fs[] = {{"Apple5", 1005}, {"Apple7", 1007}, {"Apple9", 1009}, {"Mac2", 2002}, {"Common3", 3003}, {"Metal3", 5001}};
            for (int k = 0; k < 6; k++) if ([d supportsFamily:(MTLGPUFamily)fs[k].f]) printf(" %s", fs[k].n);
            printf(", ray tracing %d, unified memory %d\n", d.supportsRaytracing, d.hasUnifiedMemory);
            return 0;
        }
        if (argc - a < 3) { fprintf(stderr, "usage: see metalrun.m\n"); return 2; }
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        // textures that the CPU fills or reads: a GPU with its own memory has no shared ones
        MTLStorageMode shared = dev.hasUnifiedMemory ? MTLStorageModeShared : MTLStorageModeManaged;
        NSError *err = nil;
        NSString *src = [NSString stringWithContentsOfFile:[NSString stringWithUTF8String:argv[a]] encoding:NSUTF8StringEncoding error:&err];
        if (!src) { fprintf(stderr, "metalrun: cannot read %s\n", argv[a]); return 2; }
        MTLCompileOptions *opt = [MTLCompileOptions new];
        id<MTLLibrary> lib = [dev newLibraryWithSource:src options:opt error:&err];
        if (!lib) { fprintf(stderr, "metalrun: %s\n", err.localizedDescription.UTF8String); return 1; }
        const char *mode = argv[a + 1];
        int mesh = !strcmp(mode, "mesh");
        int render = !strcmp(mode, "render") || mesh;
        int r0 = mesh ? a + 10 : render ? a + 7 : a + 6;
        // acceleration structures that an instance structure uses: resident during the run
        NSMutableArray *primAS = [NSMutableArray array], *inTable = [NSMutableArray array];
        NSMutableArray *bufs = [NSMutableArray array], *texs = [NSMutableArray array], *smps = [NSMutableArray array];
        NSMutableArray<id<MTLBuffer>> *datas = [NSMutableArray array];
        id<MTLIndirectCommandBuffer> icb = nil;
        NSMutableArray *bufOut = [NSMutableArray array], *imgOut = [NSMutableArray array];
        // the explicit index of each resource of each kind, by its place in its list (-1: none). Not by object:
        // Metal gives the same sampler state for the same descriptor.
        NSMutableArray *bidx = [NSMutableArray array], *tidx = [NSMutableArray array], *sidx = [NSMutableArray array];
        id<MTLBuffer> table = nil;
        int slot = 0, slots = 0, direct = 0;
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
            NSUInteger before = bufs.count + texs.count + smps.count, texsBefore = texs.count;
            if (!strncmp(r, "table:", 6)) {
                slots = atoi(r + 6);
                // tier 2: the host writes the ids of the textures into the argument buffer. Tier 1 (Intel Macs, virtual
                // GPUs) cannot read a table from an argument buffer: the entry point NAME_direct takes it as textures
                // after the other textures (direct), the buffer stays unread
                direct = dev.argumentBuffersSupport < MTLArgumentBuffersTier2 || getenv("METALRUN_DIRECT") != NULL;
                slot = 0;
                table = [dev newBufferWithLength:slots * sizeof(MTLResourceID) options:MTLResourceStorageModeShared];
                [bufs addObject:table];
            } else if (!strncmp(r, "accel:", 6) || !strncmp(r, "accels:", 7)) {
                if (!dev.supportsRaytracing) { printf("SKIP: this GPU has no ray tracing\n"); return 77; }
                struct { float m[12]; uint32_t mask, user, opaque, triangles; } one = {{1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0}, 0xff, 0, 1, 0}, *in = &one;
                int n = 1; char path[4096];
                if (r[5] == ':') snprintf(path, sizeof path, "%s", r + 6);
                else if (sscanf(r + 7, "%d:%4095s", &n, path) != 2 || n < 1) { fprintf(stderr, "metalrun: bad %s\n", r); return 2; }
                NSData *d = readAll(path);
                size_t at = 0;
                if (r[5] == ':') one.triangles = (uint32_t)(d.length / 36);
                else { in = (void *)d.bytes; at = n * sizeof one; }
                id<MTLBuffer> vb = [dev newBufferWithBytes:d.bytes length:d.length options:MTLResourceStorageModeShared];
                id<MTLBuffer> ib = [dev newBufferWithLength:n * sizeof(MTLAccelerationStructureUserIDInstanceDescriptor) options:MTLResourceStorageModeShared];
                MTLAccelerationStructureUserIDInstanceDescriptor *inst = ib.contents;
                NSMutableArray *prims = [NSMutableArray array];
                for (int k = 0; k < n; k++) {
                    if (at + in[k].triangles * 36ul > d.length) { fprintf(stderr, "metalrun: %s is too short\n", path); return 2; }
                    MTLAccelerationStructureTriangleGeometryDescriptor *g = [MTLAccelerationStructureTriangleGeometryDescriptor descriptor];
                    g.vertexBuffer = vb;
                    g.vertexBufferOffset = at;
                    g.vertexStride = 12;
                    g.vertexFormat = MTLAttributeFormatFloat3;
                    g.triangleCount = in[k].triangles;
                    g.opaque = in[k].opaque != 0;
                    at += in[k].triangles * 36ul;
                    MTLPrimitiveAccelerationStructureDescriptor *pd = [MTLPrimitiveAccelerationStructureDescriptor descriptor];
                    pd.geometryDescriptors = @[ g ];
                    MTLAccelerationStructureSizes sz = [dev accelerationStructureSizesWithDescriptor:pd];
                    id<MTLAccelerationStructure> prim = [dev newAccelerationStructureWithSize:sz.accelerationStructureSize];
                    buildAccel(dev, prim, pd, sz);
                    [prims addObject:prim];
                    memcpy(&inst[k].transformationMatrix, in[k].m, sizeof in[k].m);
                    inst[k].options = 0;
                    inst[k].mask = in[k].mask;
                    inst[k].intersectionFunctionTableOffset = 0;
                    inst[k].accelerationStructureIndex = k;
                    inst[k].userID = in[k].user;
                }
                MTLInstanceAccelerationStructureDescriptor *idd = [MTLInstanceAccelerationStructureDescriptor descriptor];
                idd.instancedAccelerationStructures = prims;
                idd.instanceCount = n;
                idd.instanceDescriptorBuffer = ib;
                idd.instanceDescriptorType = MTLAccelerationStructureInstanceDescriptorTypeUserID;
                MTLAccelerationStructureSizes isz = [dev accelerationStructureSizesWithDescriptor:idd];
                id<MTLAccelerationStructure> top = [dev newAccelerationStructureWithSize:isz.accelerationStructureSize];
                buildAccel(dev, top, idd, isz);
                [primAS addObjectsFromArray:prims];
                [bufs addObject:top];
            } else if (!strncmp(r, "buf:", 4)) {
                NSData *d = readAll(r + 4);
                id<MTLBuffer> b = [dev newBufferWithBytes:d.bytes length:d.length options:MTLResourceStorageModeShared];
                [bufs addObject:b];
                [bufOut addObject:@[ b, [NSString stringWithFormat:@"%s.out", r + 4] ]];
            } else if (!strncmp(r, "cmds:", 5)) {
                // a kernel encodes draws on these families only; the virtual GPU of Intel Macs in CI has none
                if (![dev supportsFamily:MTLGPUFamilyMac2] && ![dev supportsFamily:MTLGPUFamilyApple4]) { printf("SKIP: this GPU encodes no draws\n"); return 77; }
                MTLIndirectCommandBufferDescriptor *cd = [MTLIndirectCommandBufferDescriptor new];
                cd.commandTypes = MTLIndirectCommandTypeDrawIndexed;
                cd.inheritPipelineState = YES;
                cd.inheritBuffers = NO;
                cd.maxVertexBufferBindCount = cd.maxFragmentBufferBindCount = 9;
                icb = [dev newIndirectCommandBufferWithDescriptor:cd maxCommandCount:atoi(r + 5) options:MTLResourceStorageModePrivate];
                id<MTLArgumentEncoder> ae = [fn(lib, [NSString stringWithUTF8String:argv[a + 2]]) newArgumentEncoderWithBufferIndex:bufs.count];
                id<MTLBuffer> b = [dev newBufferWithLength:ae.encodedLength options:MTLResourceStorageModeShared];
                [ae setArgumentBuffer:b offset:0];
                [ae setIndirectCommandBuffer:icb atIndex:0];
                [bufs addObject:b];
            } else if (!strncmp(r, "data:", 5)) {
                NSData *d = readAll(r + 5);
                [datas addObject:[dev newBufferWithBytes:d.bytes length:d.length options:MTLResourceStorageModeShared]];
            } else if (!strncmp(r, "addr:", 5)) {
                unsigned b, at, d;
                if (sscanf(r, "addr:%u:%u:%u", &b, &at, &d) != 3 || b >= bufs.count || d >= datas.count) { fprintf(stderr, "metalrun: %s\n", r); return 2; }
                // the shader follows an address where argument buffers of tier 2 are
                if (dev.argumentBuffersSupport < MTLArgumentBuffersTier2) { printf("SKIP: this GPU follows no addresses (argument buffers of tier 1)\n"); return 77; }
                uint64_t address = datas[d].gpuAddress;
                memcpy((char *)((id<MTLBuffer>)bufs[b]).contents + at, &address, 8);
            } else if (!strncmp(r, "arr:", 4) || !strncmp(r, "arrmip:", 7) || !strncmp(r, "tex3:", 5) || !strncmp(r, "depth:", 6) || !strncmp(r, "deptharr:", 9)) {
                int w, h, n = 1; char path[4096];
                int depth = r[0] == 'd', three = r[0] == 't', layered = r[0] == 'a' || !strncmp(r, "deptharr:", 9);
                const char *q = strchr(r, ':') + 1;
                int got = layered || three ? sscanf(q, "%d:%d:%d:%4095s", &w, &h, &n, path) : sscanf(q, "%d:%d:%4095s", &w, &h, path);
                if (got != (layered || three ? 4 : 3)) { fprintf(stderr, "metalrun: bad %s\n", r); return 2; }
                MTLTextureDescriptor *td = [MTLTextureDescriptor new];
                td.textureType = three ? MTLTextureType3D : layered ? MTLTextureType2DArray : MTLTextureType2D;
                td.pixelFormat = depth ? MTLPixelFormatDepth32Float : MTLPixelFormatRGBA32Float;
                td.width = w; td.height = h;
                if (three) td.depth = n; else td.arrayLength = n;
                int mips = !strncmp(r, "arrmip:", 7);
                for (int m = w > h ? w : h; mips && m > 1; m /= 2) td.mipmapLevelCount++;
                td.usage = MTLTextureUsageShaderRead;
                td.storageMode = MTLStorageModePrivate;
                id<MTLTexture> t = [dev newTextureWithDescriptor:td];
                NSData *d = readAll(path);
                size_t px = depth ? 4 : 16;
                id<MTLBuffer> up = [dev newBufferWithBytes:d.bytes length:d.length options:MTLResourceStorageModeShared];
                id<MTLCommandQueue> uq = [dev newCommandQueue];
                id<MTLCommandBuffer> ucb = [uq commandBuffer];
                id<MTLBlitCommandEncoder> bl = [ucb blitCommandEncoder];
                for (int l = 0; l < (three ? 1 : n); l++)
                    [bl copyFromBuffer:up sourceOffset:(size_t)l * w * h * px sourceBytesPerRow:w * px sourceBytesPerImage:(size_t)w * h * px
                            sourceSize:MTLSizeMake(w, h, three ? n : 1) toTexture:t destinationSlice:l destinationLevel:0 destinationOrigin:MTLOriginMake(0, 0, 0)];
                if (mips) [bl generateMipmapsForTexture:t];
                [bl endEncoding];
                [ucb commit];
                [ucb waitUntilCompleted];
                [texs addObject:t];
            } else if (!strncmp(r, "mip:", 4)) {
                int w, h, n; char path[4096];
                if (sscanf(r + 4, "%d:%d:%d:%4095s", &w, &h, &n, path) != 4) { fprintf(stderr, "metalrun: bad %s\n", r); return 2; }
                MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float width:w height:h mipmapped:YES];
                td.mipmapLevelCount = n;
                td.usage = MTLTextureUsageShaderRead;
                td.storageMode = MTLStorageModeShared;
                id<MTLTexture> t = [dev newTextureWithDescriptor:td];
                NSData *d = readAll(path);
                const char *p = d.bytes;
                for (int l = 0; l < n; l++) {
                    [t replaceRegion:MTLRegionMake2D(0, 0, w, h) mipmapLevel:l withBytes:p bytesPerRow:w * 16];
                    p += (size_t)w * h * 16;
                    w = w > 1 ? w / 2 : 1;
                    h = h > 1 ? h / 2 : 1;
                }
                [texs addObject:t];
            } else if (!strncmp(r, "tex:", 4) || !strncmp(r, "img:", 4)) {
                int w, h; char path[4096];
                if (sscanf(r + 4, "%d:%d:%4095s", &w, &h, path) != 3) { fprintf(stderr, "metalrun: bad %s\n", r); return 2; }
                // img:W:H:PATH:FMT
                MTLPixelFormat pf = MTLPixelFormatRGBA32Float;
                char *fm = strrchr(path, ':');
                if (r[0] == 'i' && fm) {
                    *fm++ = 0;
                    const char *names[] = {"r32float", "rg32float", "rgba16float", "rgba8unorm", "rgba8snorm", "r32uint", "r32sint", "rgba32uint", "rgba32sint", "rgba32float"};
                    MTLPixelFormat fs[] = {MTLPixelFormatR32Float, MTLPixelFormatRG32Float, MTLPixelFormatRGBA16Float, MTLPixelFormatRGBA8Unorm, MTLPixelFormatRGBA8Snorm,
                                           MTLPixelFormatR32Uint, MTLPixelFormatR32Sint, MTLPixelFormatRGBA32Uint, MTLPixelFormatRGBA32Sint, MTLPixelFormatRGBA32Float};
                    int k = 0;
                    while (k < 10 && strcmp(names[k], fm)) k++;
                    if (k == 10) { fprintf(stderr, "metalrun: no format %s\n", fm); return 2; }
                    pf = fs[k];
                }
                MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:pf width:w height:h mipmapped:NO];
                td.usage = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite;
                td.storageMode = shared;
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
                td.storageMode = shared;
                id<MTLTexture> t = [dev newTextureWithDescriptor:td];
                NSData *d = readAll(path);
                const char *p = d.bytes;
                for (int l = 0, m = n; l < levels; l++, m = m > 1 ? m / 2 : 1)
                    for (int f = 0; f < 6; f++, p += (size_t)m * m * 16)
                        [t replaceRegion:MTLRegionMake2D(0, 0, m, m) mipmapLevel:l slice:f withBytes:p bytesPerRow:m * 16 bytesPerImage:(size_t)m * m * 16];
                [texs addObject:t];
            } else if (!strncmp(r, "smpcmp:", 7)) {
                MTLSamplerDescriptor *sd = [MTLSamplerDescriptor new];
                MTLSamplerMinMagFilter f = !strncmp(r + 7, "linear", 6) ? MTLSamplerMinMagFilterLinear : MTLSamplerMinMagFilterNearest;
                sd.minFilter = f; sd.magFilter = f;
                sd.compareFunction = MTLCompareFunctionLessEqual;
                sd.sAddressMode = sd.tAddressMode = sd.rAddressMode = MTLSamplerAddressModeClampToEdge;
                [smps addObject:[dev newSamplerStateWithDescriptor:sd]];
            } else if (!strncmp(r, "smp:", 4)) {
                MTLSamplerDescriptor *sd = [MTLSamplerDescriptor new];
                int lin = !strncmp(r + 4, "linear", 6);
                MTLSamplerMinMagFilter f = lin ? MTLSamplerMinMagFilterLinear : MTLSamplerMinMagFilterNearest;
                sd.minFilter = f; sd.magFilter = f;
                sd.mipFilter = lin ? MTLSamplerMipFilterLinear : MTLSamplerMipFilterNearest;
                sd.sAddressMode = sd.tAddressMode = sd.rAddressMode = strstr(r, ":repeat") ? MTLSamplerAddressModeRepeat : MTLSamplerAddressModeClampToEdge;
                [smps addObject:[dev newSamplerStateWithDescriptor:sd]];
            } else { fprintf(stderr, "metalrun: unknown resource %s\n", r); return 2; }
            if (slot < slots && texs.count > texsBefore) {
                if (!direct) ((MTLResourceID *)table.contents)[slot] = ((id<MTLTexture>)texs.lastObject).gpuResourceID;
                slot++;
                [inTable addObject:texs.lastObject];
                [texs removeLastObject];
            }
            if (bufs.count + texs.count + smps.count > before)
                [(r[0] == 'b' || !strncmp(r, "table", 5) || !strncmp(r, "cmds", 4) || r[0] == 'a' && r[1] == 'c' ? bidx : r[0] == 's' ? sidx : tidx) addObject:@(idx)];
        }
        // the index of each resource: given, or its place among those of its kind
        NSUInteger (^place)(NSArray *, NSUInteger) = ^NSUInteger(NSArray *list, NSUInteger i) {
            NSArray *ix = list == bufs ? bidx : list == smps ? sidx : tidx;
            long n = i < ix.count ? [ix[i] longValue] : -1;
            return n >= 0 ? (NSUInteger)n : i;
        };
        useDirect = direct;
        if (direct) printf("tables of textures bound as textures: argument buffers of tier 1\n");
        id<MTLCommandQueue> q = [dev newCommandQueue];
        double *times = calloc(repeat, sizeof(double));
        NSMutableArray *targets = [NSMutableArray array];
        NSArray *targetPaths = nil;
        int W = 0, H = 0;
        id<MTLComputePipelineState> cps = nil, cps2 = nil;
        MTLSize tg2 = {1, 1, 1};
        int thenBuf = 0;
        id<MTLRenderPipelineState> rps = nil;
        MTLSize grid = {0}, tg = {1, 1, 1};
        if (!render) {
            id<MTLFunction> f = fn(lib, [NSString stringWithUTF8String:argv[a + 2]]);
            if (!f) { fprintf(stderr, "metalrun: no kernel %s\n", argv[a + 2]); return 2; }
            cps = [dev newComputePipelineStateWithFunction:f error:&err];
            if (!cps) { fprintf(stderr, "metalrun: %s\n", err.localizedDescription.UTF8String); return 1; }
            grid = MTLSizeMake(atoi(argv[a + 3]), atoi(argv[a + 4]), atoi(argv[a + 5]));
            if (then) {
                char e2[256];
                snprintf(e2, sizeof e2, "%s", then);
                char *at = strchr(e2, '@');
                if (!at) { fprintf(stderr, "metalrun: --then ENTRY@BUFFER\n"); return 2; }
                *at = 0;
                thenBuf = atoi(at + 1);
                id<MTLFunction> f2 = fn(lib, [NSString stringWithUTF8String:e2]);
                if (!f2) { fprintf(stderr, "metalrun: no kernel %s\n", e2); return 2; }
                cps2 = [dev newComputePipelineStateWithFunction:f2 error:&err];
                if (!cps2) { fprintf(stderr, "metalrun: %s\n", err.localizedDescription.UTF8String); return 1; }
                NSRange k2 = [src rangeOfString:[NSString stringWithFormat:@"kernel void %s(", e2]];
                NSRange l2 = [src rangeOfString:@"// workgroup size " options:NSBackwardsSearch range:NSMakeRange(0, k2.location)];
                if (l2.location != NSNotFound) {
                    int x, y, z;
                    sscanf(src.UTF8String + l2.location, "// workgroup size %d %d %d", &x, &y, &z);
                    tg2 = MTLSizeMake(x, y, z);
                }
            }
            NSString *key = [NSString stringWithFormat:@"kernel void %s(", argv[a + 2]];
            NSRange k = [src rangeOfString:key];
            NSRange line = [src rangeOfString:@"// workgroup size " options:NSBackwardsSearch range:NSMakeRange(0, k.location)];
            if (line.location != NSNotFound) {
                int x, y, z;
                sscanf(src.UTF8String + line.location, "// workgroup size %d %d %d", &x, &y, &z);
                tg = MTLSizeMake(x, y, z);
            }
            if (draws) {
                NSArray<NSString *> *d = [[NSString stringWithUTF8String:draws] componentsSeparatedByString:@":"];
                if (d.count < 5 || !icb) { fprintf(stderr, "metalrun: --draws VS:FS:W:H:OUT and cmds:N\n"); return 2; }
                W = d[2].intValue; H = d[3].intValue;
                targetPaths = @[ [[d subarrayWithRange:NSMakeRange(4, d.count - 4)] componentsJoinedByString:@":"] ];
                MTLRenderPipelineDescriptor *rd = [MTLRenderPipelineDescriptor new];
                rd.vertexFunction = fn(lib, d[0]);
                rd.fragmentFunction = fn(lib, d[1]);
                rd.supportIndirectCommandBuffers = YES;
                rd.colorAttachments[0].pixelFormat = MTLPixelFormatRGBA32Float;
                rps = [dev newRenderPipelineStateWithDescriptor:rd error:&err];
                if (!rps) { fprintf(stderr, "metalrun: %s\n", err.localizedDescription.UTF8String); return 1; }
                MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float width:W height:H mipmapped:NO];
                td.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
                td.storageMode = shared;
                [targets addObject:[dev newTextureWithDescriptor:td]];
            }
        } else if (mesh) {
            if (![dev supportsFamily:MTLGPUFamilyMetal3]) { printf("SKIP: this GPU has no mesh shaders\n"); return 77; }
            W = atoi(argv[a + 4]); H = atoi(argv[a + 5]);
            grid = MTLSizeMake(atoi(argv[a + 7]), atoi(argv[a + 8]), atoi(argv[a + 9]));
            NSRange k = [src rangeOfString:[NSString stringWithFormat:@"[[mesh]] void %s(", argv[a + 2]]];
            NSRange line = [src rangeOfString:@"// workgroup size " options:NSBackwardsSearch range:NSMakeRange(0, k.location)];
            if (k.location != NSNotFound && line.location != NSNotFound) {
                int x, y, z;
                sscanf(src.UTF8String + line.location, "// workgroup size %d %d %d", &x, &y, &z);
                tg = MTLSizeMake(x, y, z);
            }
            MTLMeshRenderPipelineDescriptor *md = [MTLMeshRenderPipelineDescriptor new];
            md.meshFunction = fn(lib, [NSString stringWithUTF8String:argv[a + 2]]);
            md.fragmentFunction = fn(lib, [NSString stringWithUTF8String:argv[a + 3]]);
            if (!md.meshFunction || !md.fragmentFunction) { fprintf(stderr, "metalrun: no mesh or fragment function\n"); return 2; }
            targetPaths = [[NSString stringWithUTF8String:argv[a + 6]] componentsSeparatedByString:@","];
            MTLPixelFormat tf = r32 ? MTLPixelFormatR32Float : MTLPixelFormatRGBA32Float;
            for (NSUInteger c = 0; c < targetPaths.count; c++) md.colorAttachments[c].pixelFormat = tf;
            rps = [dev newRenderPipelineStateWithMeshDescriptor:md options:MTLPipelineOptionNone reflection:nil error:&err];
            if (!rps) { fprintf(stderr, "metalrun: %s\n", err.localizedDescription.UTF8String); return 1; }
            MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:tf width:W height:H mipmapped:NO];
            td.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
            td.storageMode = shared;
            for (NSUInteger c = 0; c < targetPaths.count; c++) [targets addObject:[dev newTextureWithDescriptor:td]];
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
            if (zbuf) rd.depthAttachmentPixelFormat = MTLPixelFormatDepth32Float;
            rps = [dev newRenderPipelineStateWithDescriptor:rd error:&err];
            if (!rps) { fprintf(stderr, "metalrun: %s\n", err.localizedDescription.UTF8String); return 1; }
            MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:tf width:W height:H mipmapped:NO];
            td.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
            td.storageMode = shared;
            for (NSUInteger k = 0; k < targetPaths.count; k++) [targets addObject:[dev newTextureWithDescriptor:td]];
        }
        for (int it = 0; it < repeat; it++) {
            id<MTLCommandBuffer> cb = [q commandBuffer];
            if (!render) {
                id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
                [e setComputePipelineState:cps];
                for (id<MTLAccelerationStructure> p in primAS) [e useResource:p usage:MTLResourceUsageRead];
                for (id<MTLTexture> p in inTable) [e useResource:p usage:MTLResourceUsageRead];
                for (id<MTLBuffer> p in datas) [e useResource:p usage:MTLResourceUsageRead];
                for (NSUInteger i = 0; i < bufs.count; i++) {
                    if ([bufs[i] conformsToProtocol:@protocol(MTLAccelerationStructure)]) [e setAccelerationStructure:bufs[i] atBufferIndex:place(bufs, i)];
                    else [e setBuffer:bufs[i] offset:0 atIndex:place(bufs, i)];
                }
                for (NSUInteger i = 0; i < texs.count; i++) [e setTexture:texs[i] atIndex:place(texs, i)];
                if (direct) for (NSUInteger i = 0; i < inTable.count; i++) [e setTexture:inTable[i] atIndex:texs.count + i];
                for (NSUInteger i = 0; i < smps.count; i++) [e setSamplerState:smps[i] atIndex:place(smps, i)];
                if (icb) [e useResource:icb usage:MTLResourceUsageWrite];
                [e dispatchThreads:grid threadsPerThreadgroup:tg];
                if (cps2) {
                    [e setComputePipelineState:cps2];
                    [e dispatchThreadgroupsWithIndirectBuffer:bufs[thenBuf] indirectBufferOffset:0 threadsPerThreadgroup:tg2];
                }
                [e endEncoding];
                if (draws) {
                    MTLRenderPassDescriptor *pd = [MTLRenderPassDescriptor renderPassDescriptor];
                    pd.colorAttachments[0].texture = targets[0];
                    pd.colorAttachments[0].loadAction = MTLLoadActionClear;
                    pd.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0);
                    id<MTLRenderCommandEncoder> d = [cb renderCommandEncoderWithDescriptor:pd];
                    [d setRenderPipelineState:rps];
                    for (id<MTLBuffer> b in bufs) [d useResource:b usage:MTLResourceUsageRead stages:MTLRenderStageVertex | MTLRenderStageFragment];
                    [d executeCommandsInBuffer:icb withRange:NSMakeRange(0, icb.size)];
                    [d endEncoding];
                }
            } else {
                MTLRenderPassDescriptor *pd = [MTLRenderPassDescriptor renderPassDescriptor];
                for (NSUInteger k = 0; k < targets.count; k++) {
                    pd.colorAttachments[k].texture = targets[k];
                    pd.colorAttachments[k].loadAction = MTLLoadActionClear;
                    pd.colorAttachments[k].clearColor = MTLClearColorMake(0, 0, 0, 0);
                    pd.colorAttachments[k].storeAction = MTLStoreActionStore;
                }
                if (zbuf) {
                    MTLTextureDescriptor *zd = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatDepth32Float width:W height:H mipmapped:NO];
                    zd.usage = MTLTextureUsageRenderTarget;
                    zd.storageMode = MTLStorageModePrivate;
                    pd.depthAttachment.texture = [dev newTextureWithDescriptor:zd];
                    pd.depthAttachment.loadAction = MTLLoadActionClear;
                    pd.depthAttachment.clearDepth = 1;
                    pd.depthAttachment.storeAction = MTLStoreActionDontCare;
                }
                id<MTLRenderCommandEncoder> e = [cb renderCommandEncoderWithDescriptor:pd];
                if (zbuf) {
                    MTLDepthStencilDescriptor *ds = [MTLDepthStencilDescriptor new];
                    ds.depthCompareFunction = MTLCompareFunctionLess;
                    ds.depthWriteEnabled = YES;
                    [e setDepthStencilState:[dev newDepthStencilStateWithDescriptor:ds]];
                }
                [e setRenderPipelineState:rps];
                for (id<MTLAccelerationStructure> p in primAS) [e useResource:p usage:MTLResourceUsageRead stages:MTLRenderStageFragment | (mesh ? MTLRenderStageMesh : 0)];
                for (id<MTLTexture> p in inTable) [e useResource:p usage:MTLResourceUsageRead stages:MTLRenderStageVertex | MTLRenderStageFragment];
                for (id<MTLBuffer> p in datas) [e useResource:p usage:MTLResourceUsageRead stages:MTLRenderStageVertex | MTLRenderStageFragment];
                for (NSUInteger i = 0; i < bufs.count; i++) {
                    if ([bufs[i] conformsToProtocol:@protocol(MTLAccelerationStructure)]) {
                        [e setFragmentAccelerationStructure:bufs[i] atBufferIndex:place(bufs, i)];
                        continue;
                    }
                    [e setFragmentBuffer:bufs[i] offset:0 atIndex:place(bufs, i)];
                    if (mesh) [e setMeshBuffer:bufs[i] offset:0 atIndex:place(bufs, i)];
                    else [e setVertexBuffer:bufs[i] offset:0 atIndex:place(bufs, i)];
                }
                for (NSUInteger i = 0; i < texs.count; i++) [e setFragmentTexture:texs[i] atIndex:place(texs, i)];
                if (direct) for (NSUInteger i = 0; i < inTable.count; i++) [e setFragmentTexture:inTable[i] atIndex:texs.count + i];
                for (NSUInteger i = 0; i < smps.count; i++) [e setFragmentSamplerState:smps[i] atIndex:place(smps, i)];
                if (mesh) [e drawMeshThreadgroups:grid threadsPerObjectThreadgroup:MTLSizeMake(1, 1, 1) threadsPerMeshThreadgroup:tg];
                else [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3 instanceCount:instances];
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
        if (shared == MTLStorageModeManaged && outs.count) {
            id<MTLCommandBuffer> cb = [q commandBuffer];
            id<MTLBlitCommandEncoder> e = [cb blitCommandEncoder];
            for (NSArray *o in outs) [e synchronizeResource:o[0]];
            [e endEncoding];
            [cb commit];
            [cb waitUntilCompleted];
            if (cb.error) { fprintf(stderr, "metalrun: %s\n", cb.error.localizedDescription.UTF8String); return 1; }
        }
        for (NSArray *o in outs) {
            id<MTLTexture> t = o[0];
            MTLPixelFormat f = t.pixelFormat;
            int target = [targets containsObject:t];
            // bytes and lanes of a pixel
            NSUInteger px = 16, lanes = 4;
            switch (f) {
                case MTLPixelFormatR32Float: case MTLPixelFormatR32Uint: case MTLPixelFormatR32Sint: px = 4; lanes = 1; break;
                case MTLPixelFormatRG32Float: px = 8; lanes = 2; break;
                case MTLPixelFormatRGBA16Float: px = 8; break;
                case MTLPixelFormatRGBA8Unorm: case MTLPixelFormatRGBA8Snorm: px = 4; break;
                default: break;
            }
            NSUInteger n = t.width * t.height;
            NSMutableData *raw = [NSMutableData dataWithLength:n * px];
            [t getBytes:raw.mutableBytes bytesPerRow:t.width * px fromRegion:MTLRegionMake2D(0, 0, t.width, t.height) mipmapLevel:0];
            if (target || f == MTLPixelFormatRGBA32Float) {
                [raw writeToFile:o[1] atomically:NO];
                continue;
            }
            // as 4 floats per pixel, as the CPU keeps an image
            NSMutableData *d = [NSMutableData dataWithLength:n * 16];
            float *out = d.mutableBytes;
            const unsigned char *b = raw.bytes;
            for (NSUInteger i = 0; i < n; i++) {
                for (NSUInteger l = 0; l < 4; l++) {
                    float v = l == 3 ? 1 : 0;
                    if (l < lanes) {
                        const unsigned char *at = b + i * px;
                        switch (f) {
                            case MTLPixelFormatR32Uint: case MTLPixelFormatRGBA32Uint: v = ((const uint32_t *)at)[l]; break;
                            case MTLPixelFormatR32Sint: case MTLPixelFormatRGBA32Sint: v = ((const int32_t *)at)[l]; break;
                            case MTLPixelFormatRGBA16Float: v = ((const __fp16 *)at)[l]; break;
                            case MTLPixelFormatRGBA8Unorm: v = at[l] / 255.0f; break;
                            case MTLPixelFormatRGBA8Snorm: v = fmaxf(((const int8_t *)at)[l] / 127.0f, -1.0f); break;
                            default: v = ((const float *)at)[l]; break;
                        }
                    }
                    out[i * 4 + l] = v;
                }
            }
            [d writeToFile:o[1] atomically:NO];
        }
    }
    return 0;
}

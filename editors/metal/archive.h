// Private helpers included by runtime.m. Use a trusted, app-owned cache directory.
// Checksums detect damaged or mismatched files; they do not authenticate their author.
#import <CommonCrypto/CommonDigest.h>
#include <dlfcn.h>
#include <mach-o/loader.h>
#include <sys/stat.h>
#include <unistd.h>

#ifndef FDG_BUILD_ID
#define FDG_BUILD_ID "local"
#endif

static bool selfContained(NSString *source) {
    // Conservatively skip dependency directives, even in comments. Also check
    // the translated program in compile.rs before publishing anything.
    return [source rangeOfString:@"\\b(use|import|from|mod|include|link|extern|embed)\\b"
                         options:NSRegularExpressionSearch].location == NSNotFound;
}

static NSData *digest(NSArray<NSData *> *parts) {
    CC_SHA256_CTX hash;
    CC_SHA256_Init(&hash);
    for (NSData *part in parts) {
        uint64_t size = part.length;
        CC_SHA256_Update(&hash, &size, sizeof size);
        if (size > UINT32_MAX) return nil;
        CC_SHA256_Update(&hash, part.bytes, (CC_LONG)size);
    }
    unsigned char bytes[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256_Final(bytes, &hash);
    return [NSData dataWithBytes:bytes length:sizeof bytes];
}

// Identify the actual loaded image even if a local build reused FDG_BUILD_ID.
static NSData *imageID(void) {
    Dl_info info;
    if (!dladdr((const void *)&imageID, &info)) return nil;
    const struct mach_header_64 *header = info.dli_fbase;
    if (!header || header->magic != MH_MAGIC_64) return nil;
    const uint8_t *p = (const uint8_t *)(header + 1);
    for (uint32_t i = 0; i < header->ncmds; ++i) {
        const struct load_command *cmd = (const struct load_command *)p;
        if (cmd->cmd == LC_UUID) {
            const struct uuid_command *uuid = (const struct uuid_command *)p;
            return [NSData dataWithBytes:uuid->uuid length:sizeof uuid->uuid];
        }
        p += cmd->cmdsize;
    }
    return nil;
}

static NSURL *cacheBase(id<MTLDevice> device, const char *directory, NSData *source, NSData *entry) {
    if (!directory || !*directory) return nil;
    NSString *path = [NSString stringWithUTF8String:directory];
    NSData *image = imageID();
    if (!path.isAbsolutePath || !image) return nil;
    NSURL *root = [NSURL fileURLWithPath:path isDirectory:YES];
    NSFileManager *fm = NSFileManager.defaultManager;
    struct stat s;
    if (lstat(root.fileSystemRepresentation, &s) != 0) {
        [fm createDirectoryAtURL:root withIntermediateDirectories:YES
                      attributes:@{NSFilePosixPermissions: @0700} error:NULL];
        if (lstat(root.fileSystemRepresentation, &s) != 0) return nil;
    }
    if (!S_ISDIR(s.st_mode) || s.st_uid != geteuid() || (s.st_mode & 0022)) return nil;
    NSString *identity = [NSString stringWithFormat:@"FledgeMetal/1/%@/%@/%llu/%@", @FDG_BUILD_ID,
        NSProcessInfo.processInfo.operatingSystemVersionString, (unsigned long long)device.registryID, device.name];
    NSData *key = digest(@[image, [identity dataUsingEncoding:NSUTF8StringEncoding], source, entry]);
    if (!key) return nil;
    NSMutableString *stem = [NSMutableString stringWithString:@"fdg-"];
    for (NSUInteger i = 0; i < key.length; ++i) [stem appendFormat:@"%02x", ((const uint8_t *)key.bytes)[i]];
    return [root URLByAppendingPathComponent:stem isDirectory:NO];
}

static NSData *readPart(NSURL *url, off_t limit) {
    struct stat s;
    if (lstat(url.fileSystemRepresentation, &s) || !S_ISREG(s.st_mode) || s.st_uid != geteuid() ||
        (s.st_mode & 0022) || s.st_size <= 0 || s.st_size > limit) return nil;
    return [NSData dataWithContentsOfURL:url];
}

static NSData *pairDigest(NSURL *base, NSData *archive, NSData *msl) {
    return digest(@[[base.lastPathComponent dataUsingEncoding:NSUTF8StringEncoding], archive, msl]);
}

static id<MTLComputePipelineState> loadArchive(id<MTLDevice> device, NSURL *base, NSString *entry)
    API_AVAILABLE(macos(11.0)) {
    NSURL *url = [base URLByAppendingPathExtension:@"metallib"];
    NSData *record = readPart([base URLByAppendingPathExtension:@"msl"], 16 << 20);
    const NSUInteger n = CC_SHA256_DIGEST_LENGTH;
    if (record.length <= n) return nil;
    NSData *archive = readPart(url, 64 << 20);
    if (!archive) return nil;
    NSData *msl = [record subdataWithRange:NSMakeRange(n, record.length - n)];
    if (![[record subdataWithRange:NSMakeRange(0, n)] isEqualToData:pairDigest(base, archive, msl)]) return nil;
    NSString *text = [[NSString alloc] initWithData:msl encoding:NSUTF8StringEncoding];
    if (!text) return nil;
    MTLBinaryArchiveDescriptor *input = [MTLBinaryArchiveDescriptor new];
    input.url = url;
    id<MTLBinaryArchive> binary = [device newBinaryArchiveWithDescriptor:input error:NULL];
    if (!binary) return nil;
    id<MTLLibrary> lib = [device newLibraryWithSource:text options:nil error:NULL];
    id<MTLFunction> fn = [lib newFunctionWithName:entry];
    if (!fn || fn.functionType != MTLFunctionTypeKernel) return nil;
    MTLComputePipelineDescriptor *pipeline = [MTLComputePipelineDescriptor new];
    pipeline.computeFunction = fn;
    pipeline.binaryArchives = @[binary];
    // This flag rules out driver compilation masquerading as a cache hit.
    return [device newComputePipelineStateWithDescriptor:pipeline options:MTLPipelineOptionFailOnBinaryArchiveMiss
                                              reflection:NULL error:NULL];
}

static void saveArchive(id<MTLDevice> device, NSURL *base, NSString *text, id<MTLFunction> fn)
    API_AVAILABLE(macos(11.0)) {
    NSData *msl = [text dataUsingEncoding:NSUTF8StringEncoding];
    if (!msl || msl.length + CC_SHA256_DIGEST_LENGTH > (16 << 20)) return;
    id<MTLBinaryArchive> binary = [device newBinaryArchiveWithDescriptor:[MTLBinaryArchiveDescriptor new] error:NULL];
    MTLComputePipelineDescriptor *pipeline = [MTLComputePipelineDescriptor new];
    pipeline.computeFunction = fn;
    if (![binary addComputePipelineFunctionsWithDescriptor:pipeline error:NULL]) return;
    // Each writer stages on the same filesystem. Publish the checksum last.
    // A racing reader can reject a mixed pair and compile normally.
    NSURL *tmp = [base.URLByDeletingLastPathComponent URLByAppendingPathComponent:NSUUID.UUID.UUIDString isDirectory:YES];
    NSFileManager *fm = NSFileManager.defaultManager;
    if (![fm createDirectoryAtURL:tmp withIntermediateDirectories:NO
                       attributes:@{NSFilePosixPermissions: @0700} error:NULL]) return;
    NSURL *bin = [tmp URLByAppendingPathComponent:@"kernel.metallib"];
    NSURL *meta = [tmp URLByAppendingPathComponent:@"kernel.msl"];
    if ([binary serializeToURL:bin error:NULL] && !chmod(bin.fileSystemRepresentation, 0600)) {
        NSData *bytes = readPart(bin, 64 << 20);
        if (bytes) {
            NSMutableData *record = [pairDigest(base, bytes, msl) mutableCopy];
            [record appendData:msl];
            if ([record writeToURL:meta atomically:NO] && !chmod(meta.fileSystemRepresentation, 0600) &&
                !rename(bin.fileSystemRepresentation, [base URLByAppendingPathExtension:@"metallib"].fileSystemRepresentation)) {
                rename(meta.fileSystemRepresentation, [base URLByAppendingPathExtension:@"msl"].fileSystemRepresentation);
            }
        }
    }
    [fm removeItemAtURL:tmp error:NULL];
}

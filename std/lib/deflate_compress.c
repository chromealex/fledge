// The compressor of libdeflate 1.27 (vendor/libdeflate, MIT): deflate for image.encode_small (std/lib/pngsmall.c)
// and gzip for zip.compress (std/zip.c), 2.3 times as fast as zlib at level 6 and smaller. What it needs besides
// (checksums, memory, processor features) is in std/lib/deflate.c.
// Part of the runtime library only, in its own object: only programs that call those link it.
#include "libdeflate/lib/deflate_compress.c"
#include "libdeflate/lib/gzip_compress.c"

// libdeflate 1.27 (vendor/libdeflate, MIT) for the standard module `image`: its inflate for the PNG reader
// (std/lib/png.c: the whole image data at once, 1.7 times as fast as the system's zlib a row at a time), and what
// its deflate (std/lib/pngsmall.c) needs besides: checksums, memory, processor features.
// Part of the runtime library only, in its own object: only programs that read PNG files or call encode_small link it.
#include "libdeflate/lib/utils.c"
#include "libdeflate/lib/adler32.c"
#include "libdeflate/lib/crc32.c"
#include "libdeflate/lib/deflate_decompress.c"
#include "libdeflate/lib/zlib_decompress.c"
#include "libdeflate/lib/arm/cpu_features.c"
#include "libdeflate/lib/x86/cpu_features.c"

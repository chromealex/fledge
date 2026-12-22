// The inflate of libdeflate 1.27 (vendor/libdeflate, MIT) for the PNG reader of the standard module `image`
// (std/lib/png.c): its whole image data at once, 1.7 times as fast as the system's zlib a row at a time.
// Part of the runtime library only, in its own object: only programs that read PNG files link it.
#include "libdeflate/lib/utils.c"
#include "libdeflate/lib/adler32.c"
#include "libdeflate/lib/deflate_decompress.c"
#include "libdeflate/lib/zlib_decompress.c"
#include "libdeflate/lib/arm/cpu_features.c"
#include "libdeflate/lib/x86/cpu_features.c"

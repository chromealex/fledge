// The vendored stb libraries (vendor/stb, public domain or MIT) for the standard module `image`.
// Part of the runtime library only; std/image.c declares the few functions it calls.
#define STB_IMAGE_IMPLEMENTATION
#define STB_IMAGE_WRITE_IMPLEMENTATION
#define STBI_FAILURE_USERMSG
#include "stb/stb_image.h"
#include "stb/stb_image_write.h"

#!/usr/bin/env python3
"""C that checks the layouts in std/vk.fdg against <vulkan/vulkan.h>: SIZE_S is sizeof(VkS), and the offset in
each setter S_field (_put*(p, OFFSET, v)) or address S_field (_off(p, OFFSET)) is offsetof(VkS, field)."""
import re
import sys

src = open(sys.argv[1]).read()
platform = ("Xlib", "Wayland", "Win32", "Android", "Metal")
out = ["#define VK_ENABLE_BETA_EXTENSIONS", "#include <stddef.h>", "#include <vulkan/vulkan.h>"]
n = 0
for s, size in re.findall(r"^const SIZE_(\w+) = (\d+)$", src, re.M):
    if not any(p in s for p in platform):
        out.append(f'_Static_assert(sizeof(Vk{s}) == {size}, "Vk{s}");')
        n += 1
for s, f, off in re.findall(r"^fn ([A-Z][A-Za-z0-9]*)_(\w+)\(p: ptr[^\n]*\n\t(?:_put(?:8|16|32|64|p|f|d|b)\(p, |return _off\(p, )(\d+)", src, re.M):
    if not any(p in s for p in platform):
        out.append(f'_Static_assert(offsetof(Vk{s}, {f}) == {off}, "Vk{s}.{f}");')
        n += 1
out.append("int main(void) { return 0; }")
print("\n".join(out))
print(f"{n} checks", file=sys.stderr)

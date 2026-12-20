# vk: Vulkan

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

The Vulkan C API, generated from the registry vk.xml (tools/vkgen.py): Vulkan 1.0–1.3 and the
extensions surface, swapchain, debug_utils, portability, xlib/wayland/win32/android/metal surfaces,
acceleration_structure, ray_query, deferred_host_operations, push_descriptor, robustness2. 64-bit only.
The loader is opened at run time (`FLEDGE_VULKAN_LIB` names another one); nothing to link. Not in `--interpret`.

Names drop `vk`/`Vk`/`VK_`: `vk.CreateBuffer`, `vk.FORMAT_R8G8B8A8_UNORM`, `vk.SIZE_Extent2D`.

| Call | Result |
|---|---|
| `open()` | loads the loader and global commands; false without Vulkan |
| `load_instance(i)`, `load_device(d)` | the commands of the instance, then of one device; `loaded("vkCmdX")` |
| `CreateInstance(info, alloc, out)` ... | every command; handles and pointers are `ptr`, uint32 and flags `long`, enums `int`, VkBool32 `bool`, VkResult `int` |
| `arena()`, `alloc(m, n)`, `reset(m)`, `drop(m)` | zeroed C memory for structs, freed together |
| `new_S(m)`, `array_S(m, n)`, `at_S(p, i)` | a struct S (sType set), n of them, item i |
| `S_field(p, v)`, `get_S_field(p)` | set or read a field; `S_field(p)` of a struct or array field is its address |
| `cstr(m, s)`, `cstrs(m, a)`, `u32s`, `f32s`, `ptrs`, `bytes` | Fledge values copied into m |
| `u32_at(p, i)`, `u64_at`, `f32_at`, `ptr_at`, `set_*_at`, `read(p, o, n)`, `write(p, o, b)`, `copy_mem` | memory |
| `null()`, `is_null(p)`, `text(p)`, `check(r)`, `result_name(r)` | a char array as str; `r < 0` as an error |
| `surface_extensions(kind)`, `create_surface(inst, kind, display, handle)` | for `window.native(w)` |
| `set_debug_callback(info, f)` | a messenger calls `f(severity, types, data) -> bool`; make f in a function that outlives the messenger |

pNext chains: `S_pNext(a, b)`. An out handle: `let h = vk.alloc(m, 8)`, then `vk.ptr_at(h, 0)`.
SPIR-V: `fledge shader f.fdg --target spirv` (y points up in the source, as in WGSL, and the SPIR-V flips it: give a viewport of positive height). Example: tests/vk/triangle.fdg (offscreen draw + compute).
A window: `window.open_gpu`, `create_surface` (Metal, Xlib, Wayland, Win32); swapchain: examples/vk/swapchain.fdg.

```
use vk
fn main() {
	if !vk.open() { return }
	let m = vk.arena()
	let ci = vk.new_InstanceCreateInfo(m)
	let out = vk.alloc(m, 8)
	if vk.CreateInstance(ci, vk.null(), out) != vk.SUCCESS { return }
	let inst = vk.ptr_at(out, 0)
	vk.load_instance(inst)
	vk.DestroyInstance(inst, vk.null())
	vk.drop(m)
}
```

Undefined: wrong pointers, a struct of another type, device commands of a second device after `load_device`.

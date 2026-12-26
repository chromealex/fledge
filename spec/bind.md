# COM and Win32 bindings

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

For experimental native plugins generated from an interface, see `fledge spec interfaces`
and `fledge bind adapter.fdg --plugin api.fdg Transform`.

`fledge bind` writes Fledge bindings for Windows APIs from Microsoft's metadata, Windows.Win32.winmd as
Microsoft's crate windows-bindgen carries it (the source of windows-rs). Nothing in the language changes: the bindings are a Fledge file of
structs, constants and wrapper functions, and a C file of one small function per COM method or DLL function.
Runtime support is the standard module `com` (`fledge spec com`).

```sh
# tools/winmd.sh is in the repository: https://github.com/chromealex/fledge/tree/main/tools
bash tools/winmd.sh                    # downloads the metadata once (9 MB), prints its path
fledge bind gfx.fdg --winmd PATH ID3D12Device D3D12CreateDevice "D3D12_*"
```

Names are COM interfaces, structs, enums, DLL functions and constants, or prefixes ending in `*`. The generator
adds what they use: structs of their parameters and fields, enums (as constants), the interfaces they take
(type, iid, base casts; their methods only when the interface is named too). `--impl IFoo` lets Fledge
implement IFoo. Example: examples/d3d12 (triangle and compute on Direct3D 12, `bind.sh` regenerates).
Generated files may be committed (as examples/d3d12 and tests/com do).

Licence: tools/winmd.sh takes the metadata from windows-bindgen 0.66.0 on crates.io, which is MIT OR Apache-2.0,
copyright Microsoft Corporation (text: vendor/windows-bindgen). Files generated from it say so in their first
lines; keep those lines, and the licence text with them, when you pass the files on. From any other .winmd the
generator names only the file: its licence is for you to check. The NuGet package
Microsoft.Windows.SDK.Win32Metadata has newer metadata, but under the Windows SDK licence terms, which you
must accept; Fledge does not use it.

## Mapping

| Windows | Fledge |
|---|---|
| `IFoo *` | `struct IFoo { raw: ptr }`; `IFoo?` where the parameter is optional |
| method `IFoo::Bar` (own and inherited) | `IFoo_Bar(obj, args)`; vtable slot of the declaring interface |
| a second method with the same name (C++ overload) | `IFoo_Bar2`, a third `IFoo_Bar3`, in the order of the vtable |
| `HRESULT` result | `T!` or `-> !`: an error "IFoo_Bar: 0x887A0005 DXGI_ERROR_DEVICE_REMOVED"; `com.code(e)` gives the number |
| last `[out]` parameter of one value | the result |
| `REFIID riid, void **ppv` | `kind: com.Kind[T]`, result `T`: pass `IFoo_kind()` |
| `const T *p` with a count parameter | `p: [T]`; the count is `len(p)` |
| `const T *p` (one struct), struct by value | `p: T` (`T?` if optional), copied to C memory for the call |
| struct | Fledge struct with the same field names; `new_T()` zeros, `write_T(p, v)`, `read_T(p)` |
| union | enum `U` with a variant `U_member(T)` per member |
| `T x[8]` in a struct | `[T]`; `WCHAR x[N]` is `str` |
| `T *p` field counted by another field | `[T]`; the count field is set from it when it is not empty |
| `IFoo *` field | `IFoo?` |
| `PCSTR`, `PCWSTR` | `str` (UTF-8, converted to UTF-16 for wide); as a result a copy, "" for null |
| enum, `#define` constants | `const NAME = value` |
| GUID | `com.GUID`; iid of an interface: `IFoo_iid()` |
| other pointers, `void *`, function pointers | `ptr` |
| `UINT`, `DWORD` | `long` as a parameter, `u32` in a struct; `UINT64` `u64`; `INT`, `BOOL`, enums `int` |

## Ownership

COM objects count their references; Fledge memory is freed by regions and has no destructors (spec/memory.md),
so references are explicit. Each object a binding returns holds one reference that the program owns:
`IFoo_Release(x)` once when done; `IFoo_AddRef(x)` for every further owner. Objects reached through fields or
returned by methods without an out parameter are borrowed. `com.live()` counts the references the program
holds, so a test can end with `assert com.live() == 0`.

## Implementing an interface

`--impl IFoo` writes `struct IFoo_impl` with one function field per method (inherited ones too, IUnknown
excepted) and `IFoo_new(impl) -> IFoo`. Each function gets the object as `ptr`, then the C arguments: pointers as
`ptr`, `UINT`/`DWORD` as `long`, smaller integers as `int`, structs by value as a `ptr` to them; it returns the
HRESULT as `int`. QueryInterface (the interface, its bases, IUnknown), AddRef and Release are done in C; the object
is freed at its last Release. Function values reach C as `extern fn` gives them (spec/modules/c.md), so this needs
compiled code: `fledge run`, `fledge build`, not `--interpret`.

## Limits

- Windows x64 conventions (structs by value as Windows passes them, struct results of methods through a hidden
  pointer). The vtable calls themselves work everywhere, which tests/com.sh uses on Linux and macOS.
- Wrappers marshal structs field by field into scratch memory (`com.mark`/`reset`): cheap next to a GPU call,
  but not free for very hot paths. Bitfields stay one integer field. Delegates are `ptr`.
- Out arrays, `[in, out]` pointers and second out parameters stay `ptr`: use `com.scratch` and `com.get_*`.
- A missing DLL function stops the program at its first call with FDG1032; `com.has(dll, name)` checks first.

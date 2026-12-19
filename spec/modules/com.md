# com: COM objects and Win32 bindings

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

For Windows APIs (Direct3D 12, DXGI, WIC, audio) through bindings that `fledge bind` writes from Microsoft's
metadata (Windows.Win32.winmd, which tools/winmd.sh fetches), as windows-rs does. Spec of the generator: `fledge spec bind`.

```
fledge bind gfx.fdg --winmd Windows.Win32.winmd ID3D12Device D3D12CreateDevice "D3D12_*"   # gfx.fdg + gfx.c
```

In the bindings: a struct per C struct (`new_X()` gives one with zeros; `write_X(p, v)`, `read_X(p)`), a constant per enum
member, `IFoo { raw: ptr }` per interface with `IFoo_Method(obj, args)` per method (also the inherited ones),
`IFoo_kind()`, `IFoo_iid()`, `IFoo_as_IBase(obj)`. An HRESULT result becomes `T!` (`-> !` without a value); arrays
with a count parameter are `[T]`; an out parameter is the result; `riid, ppv` is `kind: com.Kind[T]`.

| Call | Result |
|---|---|
| `release(p)`, `add_ref(p)` | IUnknown Release/AddRef of a `.raw`; the new count |
| `query(p, kind)` | QueryInterface: `T!`, a new reference |
| `live()` | references the program holds: + each object returned to it, − each release |
| `scope()`, `own(s, x.raw)`, `release_all(s)` | release many objects at once, newest first |
| `has(dll, name)` | whether a DLL has a function (false off Windows) |
| `guid(s)`, `guid_text(g)` | `GUID` from/to "6102dee4-af59-4b09-b999-b44d73f09b24" |
| `error(hr, what, name)`, `code(err)` | error text of an HRESULT; the HRESULT back from it |
| `put_i32(p, off, v)`, `get_u64(p, off)`, ... | numbers in C memory: i8 u8 i16 u16 i32 u32 i64 u64 f32 f64 ptr guid |
| `mark()`, `scratch(n)`, `reset(m)` | zeroed C memory for one call, freed by `reset` |
| `cstr(s)`, `wide(s)`, `text(p)`, `text16(p)` | zero-terminated char/UTF-16 copies in scratch; back to str |
| `alloc(n)`, `free(p)`, `offset(p, n)`, `null()`, `is_null(p)` | C memory |

Every object a binding returns holds one reference: call `IFoo_Release(x)` once when done, `IFoo_AddRef` for a
second owner. Tests can `assert com.live() == 0`.

```fledge
use gfx
use com

fn main() {
	if let dev = gfx.D3D12CreateDevice(none, gfx.D3D_FEATURE_LEVEL_11_0, gfx.ID3D12Device_kind()) {
		let q = gfx.new_D3D12_COMMAND_QUEUE_DESC()
		q.Type = gfx.D3D12_COMMAND_LIST_TYPE_DIRECT
		if let queue = gfx.ID3D12Device_CreateCommandQueue(dev, q, gfx.ID3D12CommandQueue_kind()) {
			gfx.ID3D12CommandQueue_Release(queue)
		}
		gfx.ID3D12Device_Release(dev)
	} else e {
		print(e) // "D3D12CreateDevice: 0x887A0004 DXGI_ERROR_UNSUPPORTED"
	}
}
```

Implementing an interface in Fledge: `fledge bind ... --impl IFoo` adds `IFoo_impl` (a struct of functions that
take the object as `ptr`, then the C arguments) and `IFoo_new(impl)`. Only for Windows x64 C conventions.

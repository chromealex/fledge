// The C interface from Swift, which reads geo.h itself through a module map; prints want.txt.
import Geo

precondition(geo_abi_version() == 1)

// a copy: what Fledge gives lives until the next call on this thread
func text(_ s: fl_str) -> String {
    return String(decoding: UnsafeRawBufferPointer(start: s.ptr, count: Int(s.len)), as: UTF8.self)
}

func hello(_ name: String) -> fl_str {
    return name.withCString { greet(fl_cstr($0)) }
}

func error() -> String {
    guard let e = geo_error() else { return "" }
    return String(cString: e)
}

func has(_ s: String, _ part: String) -> Bool { // without Foundation
    let a = Array(s.utf8), b = Array(part.utf8)
    return a.count >= b.count && (0...(a.count - b.count)).contains { Array(a[$0..<($0 + b.count)]) == b }
}

print("numbers: \(add(20, 22)) \(mul_long(3_000_000_000, 2)) \(mix(1, 2.5, 1, true))")
let g = text(hello("Жук"))
print("text: \(g) \(g.utf8.count - 2)")
var b = Body()
b.mass = 4
b.id = 3
b.shape = 2
let h = heavier(b, b)
print("struct: \(h.id) \(h.mass) \(h.shape)")
var ps = [Vec3(x: 1, y: 2, z: 3), Vec3(x: 4, y: 5, z: 6)]
ps.withUnsafeMutableBufferPointer { scale_all(fl_arr_Vec3(ptr: $0.baseAddress, len: 2), 0.5) }
print("array: \(Int(ps[1].x)) \(ps[1].y) \(Int(ps[1].z))")
var out: Int32 = 0
var st = "17".withCString { parse_pos(fl_cstr($0), &out) }
print("value: \(st) \(out)")
st = "oops".withCString { parse_pos(fl_cstr($0), &out) }
print("error: \(st) \(error())")
_ = item(fl_arr_int(ptr: nil, len: 0), 0)
print("runtime error: \(has(error(), "\"FDG1001\"") ? "FDG1001" : "none")")
var total: Int32 = 0
let r = withUnsafeMutablePointer(to: &total) { p in
    apply(fl_fn_int__int(fn: { ctx, x in
        ctx!.assumingMemoryBound(to: Int32.self).pointee += x
        return x + 1
    }, ctx: UnsafeMutableRawPointer(p)), 10)
}
print("callback: \(r) total \(total)")
let a = adder(100)
print("function: \(a.fn(a.ctx, 1))")
let x = hello("a")
geo_keep() // x stays until geo_thread_end
let y = hello("b")
print("kept: \(text(x)) \(text(y))")
var n: Int64 = 0
for _ in 0..<500 {
    n += evens(200_000).len
    geo_keep()
    geo_thread_end()
}
print("freed: \(n)")

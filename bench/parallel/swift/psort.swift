// psort: parallel merge sort (async let halves and merges, sort() leaves); sum and five samples.

let n = Int(CommandLine.arguments[1])!
let leaf = 1 << 16, serialMerge = 1 << 15
typealias Buf = UnsafeMutableBufferPointer<Int32>

func fmix32(_ v: UInt32) -> UInt32 {
    var x = v
    x ^= x >> 16; x = x &* 0x85EBCA6B; x ^= x >> 13; x = x &* 0xC2B2AE35; x ^= x >> 16
    return x
}

// sorts a[lo..<hi]; the result lands in b if toB, else in a (b is scratch)
func sort(_ a: Buf, _ b: Buf, _ lo: Int, _ hi: Int, _ toB: Bool) async {
    if hi - lo <= leaf {
        var part = Buf(rebasing: a[lo..<hi])
        part.sort()
        if toB { _ = Buf(rebasing: b[lo..<hi]).update(fromContentsOf: part) }
        return
    }
    let mid = lo + (hi - lo) / 2
    async let left: Void = sort(a, b, lo, mid, !toB)
    await sort(a, b, mid, hi, !toB)
    await left
    if toB { await merge(a, lo, mid, a, mid, hi, b, lo) } else { await merge(b, lo, mid, b, mid, hi, a, lo) }
}

// merges x[xl..<xh] and y[yl..<yh] into dst from at, splitting the larger run in parallel
func merge(_ x: Buf, _ xl: Int, _ xh: Int, _ y: Buf, _ yl: Int, _ yh: Int, _ dst: Buf, _ at: Int) async {
    if xh - xl < yh - yl { return await merge(y, yl, yh, x, xl, xh, dst, at) }
    if xh - xl + yh - yl <= serialMerge {
        var i = xl, j = yl, o = at
        while i < xh && j < yh {
            if y[j] < x[i] { dst[o] = y[j]; j += 1 } else { dst[o] = x[i]; i += 1 }
            o += 1
        }
        while i < xh { dst[o] = x[i]; i += 1; o += 1 }
        while j < yh { dst[o] = y[j]; j += 1; o += 1 }
        return
    }
    let xm = xl + (xh - xl) / 2
    var lo = yl, hi = yh
    while lo < hi { let m = lo + (hi - lo) / 2; if y[m] < x[xm] { lo = m + 1 } else { hi = m } }
    let ym = lo, am = at + (xm - xl) + (ym - yl)
    dst[am] = x[xm]
    async let left: Void = merge(x, xl, xm, y, yl, ym, dst, at)
    await merge(x, xm + 1, xh, y, ym, yh, dst, am + 1)
    await left
}

nonisolated(unsafe) let a = Buf.allocate(capacity: n)
nonisolated(unsafe) let b = Buf.allocate(capacity: n)
for i in 0..<n { a[i] = Int32(fmix32(UInt32(i)) >> 1) }
await sort(a, b, 0, n, false)
let sum = a.reduce(0) { $0 + Int($1) }
print("\(sum) \(a[0]) \(a[n / 4]) \(a[n / 2]) \(a[3 * n / 4]) \(a[n - 1])")

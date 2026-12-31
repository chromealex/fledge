// The three forms on a GPU from MSL written by hand, without Fledge: what the virtual GPU of an Intel guest gives.
import Metal
let d = MTLCreateSystemDefaultDevice()!
let src = """
#include <metal_stdlib>
using namespace metal;
kernel void t(device const int* xs [[buffer(0)]], device long* o [[buffer(1)]], uint i [[thread_position_in_grid]]) {
  int k = xs[i]; device long* p = o + i * 16;
  long q = long(k);
  p[0] = q << 63; p[1] = abs(q << 63); p[2] = abs(long(k | 1) << 63) - 1;
  long z = q << 63; p[3] = z < 0 ? -z : z;
  uint n = 0u;
  for (uint j = 1u, e = uint((k & 7) - 3); j < e; j++) { if (j < 9u) { n += j; } else { break; } }
  p[4] = long(n);
  n = 0u;
  for (uint j = 1u, e = uint((k & 7) - 3); j < e && j < 9u; j++) { n += j; }
  p[5] = long(n);
  n = 0u;
  for (uint j = 1u, e = uint((k & 7) - 3); j < e; j++) { if (j >= 9u) { break; } n += j; }
  p[6] = long(n);
  int c = k & 1;
  float3 v = float3(k & 7, 2, 3); v[c] = 9.0;
  float3x3 m = float3x3(float3(1, k & 7, 0), float3(k & 7, 1, 0.5), float3(0.25, 0, k & 7));
  p[7] = long((m * float3(1, 2, 3)).y * 4.0);
  m[c] = v; p[8] = long((m * float3(1, 2, 3)).y * 4.0);
  m[1][c] += 0.5; p[9] = long((m * float3(1, 2, 3)).y * 4.0);
  p[10] = long(m[0].y * 4.0); p[11] = long(m[1].y * 4.0); p[12] = long(m[2].y * 4.0); p[13] = long(m[1].x * 4.0);
  p[14] = 0; p[15] = 0;
}
"""
let xs: [Int32] = [7, -3, 0, 1, -1000, 6, 2147483647, 4]
let p = try d.makeComputePipelineState(function: d.makeLibrary(source: src, options: nil).makeFunction(name: "t")!)
let a = d.makeBuffer(bytes: xs, length: 32)!, b = d.makeBuffer(length: 8 * 16 * 8)!
let c = d.makeCommandQueue()!.makeCommandBuffer()!, e = c.makeComputeCommandEncoder()!
e.setComputePipelineState(p); e.setBuffer(a, offset: 0, index: 0); e.setBuffer(b, offset: 0, index: 1)
e.dispatchThreadgroups(MTLSize(width: 8, height: 1, depth: 1), threadsPerThreadgroup: MTLSize(width: 1, height: 1, depth: 1))
e.endEncoding(); c.commit(); c.waitUntilCompleted()
let o = b.contents().bindMemory(to: Int64.self, capacity: 128)
print("HAND", d.name)
for i in 0..<8 { print("HAND", xs[i], (0..<14).map { String(o[i * 16 + $0]) }.joined(separator: " ")) }

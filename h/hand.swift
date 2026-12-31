// A column of a matrix from a buffer written by a variable index, and forms that a virtual GPU may do right.
import Metal
let d = MTLCreateSystemDefaultDevice()!
let src = """
#include <metal_stdlib>
using namespace metal;
kernel void t(device const int* xs [[buffer(0)]], device long* o [[buffer(1)]], const device float3x3* ms [[buffer(2)]], const device float3* vs [[buffer(3)]], uint i [[thread_position_in_grid]]) {
  int k = xs[i]; device long* p = o + i * 16;
  float3 v = vs[i]; v[k % 3] = 9.0f;
  float3x3 m = ms[i]; m[k % 3] = v; m[1][k % 3] = m[1][k % 3] + 0.5f; p[0] = long((m * float3(1.0f, 2.0f, 3.0f)).y * 4);
  m = ms[i]; m[k % 3] = v; p[1] = long((m * float3(1.0f, 2.0f, 3.0f)).y * 4);
  m = ms[i]; m[1][k % 3] = m[1][k % 3] + 0.5f; p[2] = long((m * float3(1.0f, 2.0f, 3.0f)).y * 4);
  m = ms[i]; m[k % 3] = v; m[1][0] = m[1][0] + 0.5f; p[3] = long((m * float3(1.0f, 2.0f, 3.0f)).y * 4);
  m = ms[i]; m[k % 3] = v; m[1][1] = m[1][1] + 0.5f; p[4] = long((m * float3(1.0f, 2.0f, 3.0f)).y * 4);
  m = ms[i]; m[k % 3] = v; m[2][k % 3] = m[2][k % 3] + 0.5f; p[5] = long((m * float3(1.0f, 2.0f, 3.0f)).y * 4);
  m = ms[i]; m[k % 3] = v; m[0][k % 3] = m[0][k % 3] + 0.5f; p[6] = long((m * float3(1.0f, 2.0f, 3.0f)).y * 4);
  m = ms[i]; m[1] = v; m[1][k % 3] = m[1][k % 3] + 0.5f; p[7] = long((m * float3(1.0f, 2.0f, 3.0f)).y * 4);
  uint n = 0u;
  for (uint j = 0u, e = uint((k & 7) - 3); j < e; j++) { if (j < 9u) { n = n + j; } else { break; } }
  p[8] = long(n); n = 0u;
  for (uint j = 1u, e = uint((k & 7) - 3); j < e; j++) { if (j < 2u) { n = n + j; } else { break; } }
  p[9] = long(n); n = 0u;
  for (uint j = 1u, e = uint((k & 7) - 3); j < e; j++) { if (j < 3u) { n = n + j; } else { break; } }
  p[10] = long(n); n = 0u;
  for (uint j = 1u, e = uint((k & 7) - 4); j < e; j++) { if (j < 2u) { n = n + j; } else { break; } }
  p[11] = long(n);
  long q = long(k); p[12] = abs(q << 62); p[13] = abs(q << 61);
}
"""
let xs: [Int32] = [1, 2, 3, 4, 5, 6, 7, 0]
var vs: [Float] = [], ms: [Float] = []
for i in 0..<8 { let f = Float(i); vs += [f, 8 - f, f * 0.5 + 1, 0]; ms += [1, f, 0, 0, f, 1, 0.5, 0, 0.25, 0, f, 0] }
let p = try d.makeComputePipelineState(function: d.makeLibrary(source: src, options: nil).makeFunction(name: "t")!)
let bs = [d.makeBuffer(bytes: xs, length: 32)!, d.makeBuffer(length: 8 * 16 * 8)!, d.makeBuffer(bytes: ms, length: ms.count * 4)!, d.makeBuffer(bytes: vs, length: vs.count * 4)!]
let c = d.makeCommandQueue()!.makeCommandBuffer()!, e = c.makeComputeCommandEncoder()!
e.setComputePipelineState(p); for (i, b) in bs.enumerated() { e.setBuffer(b, offset: 0, index: i) }
e.dispatchThreadgroups(MTLSize(width: 8, height: 1, depth: 1), threadsPerThreadgroup: MTLSize(width: 1, height: 1, depth: 1))
e.endEncoding(); c.commit(); c.waitUntilCompleted()
let o = bs[1].contents().bindMemory(to: Int64.self, capacity: 128)
print("HAND", d.name)
for i in 0..<8 { print("HAND", xs[i], (0..<14).map { String(o[i * 16 + $0]) }.joined(separator: " ")) }

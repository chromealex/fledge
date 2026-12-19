// pmap: out[i] = floor(sqrt(i)) filled by THREADS child tasks of a task group, then summed by THREADS tasks.
import Foundation

let threads = Int(ProcessInfo.processInfo.environment["THREADS"] ?? "") ?? 28
let n = Int(CommandLine.arguments[1])!

nonisolated(unsafe) let out = UnsafeMutableBufferPointer<UInt32>.allocate(capacity: n)
defer { out.deallocate() }

func bounds(_ t: Int) -> Range<Int> { n * t / threads..<n * (t + 1) / threads }

await withTaskGroup(of: Void.self) { group in
    for t in 0..<threads {
        group.addTask { for i in bounds(t) { out[i] = UInt32(Double(i).squareRoot()) } }
    }
}
let total = await withTaskGroup(of: Int.self) { group in
    for t in 0..<threads {
        group.addTask { bounds(t).reduce(0) { $0 + Int(out[$1]) } }
    }
    return await group.reduce(0, +)
}
print(total)

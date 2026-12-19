// psum: sum of the Collatz steps of 1..n; a task group of chunks with at most THREADS child tasks running.
import Foundation

let threads = Int(ProcessInfo.processInfo.environment["THREADS"] ?? "") ?? 28
let n = Int(CommandLine.arguments[1])!
let chunk = 16384

func steps(_ start: Int) -> Int {
    var x = start, s = 0
    while x != 1 {
        x = x % 2 == 0 ? x / 2 : 3 * x + 1
        s += 1
    }
    return s
}

func chunkSum(_ lo: Int) -> Int {
    var s = 0
    for i in lo..<min(lo + chunk, n + 1) { s += steps(i) }
    return s
}

let total = await withTaskGroup(of: Int.self) { group in
    var next = 1, total = 0
    while next <= n && next < 1 + threads * chunk {
        let lo = next
        group.addTask { chunkSum(lo) }
        next += chunk
    }
    for await s in group {
        total += s
        if next <= n {
            let lo = next
            group.addTask { chunkSum(lo) }
            next += chunk
        }
    }
    return total
}
print(total)

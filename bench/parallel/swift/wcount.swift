// wcount: words of a file counted by THREADS child tasks with per-task [String: Int] maps, merged pairwise in parallel.
import Foundation

let threads = Int(ProcessInfo.processInfo.environment["THREADS"] ?? "") ?? 28
let data = [UInt8](FileManager.default.contents(atPath: CommandLine.arguments[1])!)

func isSpace(_ b: UInt8) -> Bool { b == 32 || (b >= 9 && b <= 13) }

func countChunk(_ data: [UInt8], _ lo: Int, _ hi: Int) -> (Int, [String: Int]) {
    data.withUnsafeBufferPointer { buf in
        var counts: [String: Int] = [:]
        var words = 0, i = lo
        while true {
            while i < hi && isSpace(buf[i]) { i += 1 }
            if i >= hi { break }
            let start = i
            while i < hi && !isSpace(buf[i]) { i += 1 }
            counts[String(decoding: UnsafeBufferPointer(rebasing: buf[start..<i]), as: UTF8.self), default: 0] += 1
            words += 1
        }
        return (words, counts)
    }
}

// chunk bounds moved forward to the next whitespace so that no word is split
var bounds = [0]
for t in 1..<threads {
    var b = max(bounds[t - 1], data.count * t / threads)
    while b < data.count && !isSpace(data[b]) { b += 1 }
    bounds.append(b)
}
bounds.append(data.count)

var parts = await withTaskGroup(of: (Int, [String: Int]).self) { group in
    for t in 0..<threads { group.addTask { [bounds] in countChunk(data, bounds[t], bounds[t + 1]) } }
    return await group.reduce(into: []) { $0.append($1) }
}
// merged pairwise in parallel, halving the number of maps each round
while parts.count > 1 {
    let round = parts
    parts = await withTaskGroup(of: (Int, [String: Int]).self) { group in
        for i in stride(from: 0, to: round.count - 1, by: 2) {
            group.addTask {
                var (words, counts) = round[i]
                counts.merge(round[i + 1].1, uniquingKeysWith: +)
                return (words + round[i + 1].0, counts)
            }
        }
        var next = round.count % 2 == 1 ? [round[round.count - 1]] : []
        for await merged in group { next.append(merged) }
        return next
    }
}
let (words, total) = parts[0]
let top = total.sorted { $0.value != $1.value ? $0.value > $1.value : $0.key < $1.key }
print("words \(words) distinct \(total.count)")
for (w, c) in top.prefix(10) { print("\(w) \(c)") }

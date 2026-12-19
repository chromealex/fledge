// pipe: producer -> bounded channel (1024) -> THREADS worker tasks (mix) -> bounded channel (1024) -> collector.
// The standard library has no bounded channel (AsyncStream's .bufferingOldest drops values instead of making the
// sender wait), so this is a small one: a ring buffer under a Mutex, with continuations for waiting tasks.
import Foundation
import Synchronization

let threads = Int(ProcessInfo.processInfo.environment["THREADS"] ?? "") ?? 28
let n = Int(CommandLine.arguments[1])!

final class Channel<T: Sendable>: Sendable {
    enum Got { case value(T?, CheckedContinuation<Void, Never>?), wait }
    enum Offer { case handed(CheckedContinuation<T?, Never>), stored, full }

    struct State {
        var ring: [T?]
        var head = 0, count = 0
        var closed = false
        var senders: [(T, CheckedContinuation<Void, Never>)] = []
        var receivers: [CheckedContinuation<T?, Never>] = []

        mutating func push(_ v: T) { ring[(head + count) % ring.count] = v; count += 1 }
        mutating func pop() -> T {
            let v = ring[head]!
            head = (head + 1) % ring.count; count -= 1
            return v
        }
        // hand v to a waiting receiver, or store it if there is room
        mutating func offer(_ v: T) -> Offer {
            if !receivers.isEmpty { return .handed(receivers.removeFirst()) }
            if count < ring.count { push(v); return .stored }
            return .full
        }
        // a value (and a waiting sender whose value moved into the ring), the end, or nothing yet
        mutating func take() -> Got {
            if count > 0 {
                let v = pop()
                if senders.isEmpty { return .value(v, nil) }
                let (sv, sc) = senders.removeFirst()
                push(sv)
                return .value(v, sc)
            }
            return closed ? .value(nil, nil) : .wait
        }
    }
    let state: Mutex<State>

    init(capacity: Int) { state = Mutex(State(ring: Array(repeating: nil, count: capacity))) }

    func send(_ v: T) async {
        switch state.withLock({ $0.offer(v) }) {
        case .handed(let r): r.resume(returning: v)
        case .stored: return
        case .full:
            await withCheckedContinuation { c in
                switch state.withLock({ s -> Offer in
                    let o = s.offer(v)
                    if case .full = o { s.senders.append((v, c)) }
                    return o
                }) {
                case .handed(let r): r.resume(returning: v); c.resume()
                case .stored: c.resume()
                case .full: break
                }
            }
        }
    }

    func receive() async -> T? {
        if case .value(let v, let sender) = state.withLock({ $0.take() }) {
            sender?.resume()
            return v
        }
        return await withCheckedContinuation { c in
            switch state.withLock({ s -> Got in
                let g = s.take()
                if case .wait = g { s.receivers.append(c) }
                return g
            }) {
            case .value(let v, let sender): sender?.resume(); c.resume(returning: v)
            case .wait: break
            }
        }
    }

    func close() {
        let waiting = state.withLock { s in
            s.closed = true
            defer { s.receivers = [] }
            return s.receivers
        }
        for r in waiting { r.resume(returning: nil) }
    }
}

func mix(_ x: UInt32) -> UInt32 {
    var h = x
    for _ in 0..<100 { h = h &* 1664525 &+ 1013904223 }
    return h
}

// nonisolated, so that the collector runs on the cooperative pool and not on the main thread
func pipeline() async -> Int {
    let input = Channel<UInt32>(capacity: 1024)
    let output = Channel<UInt32>(capacity: 1024)
    return await withTaskGroup(of: Void.self) { group in
        group.addTask {
            for i in 0..<n { await input.send(UInt32(i)) }
            input.close()
        }
        for _ in 0..<threads {
            group.addTask {
                while let x = await input.receive() { await output.send(mix(x)) }
            }
        }
        var total = 0
        for _ in 0..<n { total += Int(await output.receive()!) }
        return total
    }
}

print(await pipeline())

// Task planner: tasks with priorities and dependencies; schedules them in order and reports problems.
enum Priority: Int, Comparable {
    case low = 1, normal = 2, high = 3
    static func < (a: Priority, b: Priority) -> Bool { a.rawValue < b.rawValue }
    var label: String {
        switch self {
        case .low: return "low"
        case .normal: return "normal"
        case .high: return "high"
        }
    }
}

enum PlanError: Error {
    case unknownTask(String)
    case cycle([String])
}

struct Task {
    let id: String
    let title: String
    let priority: Priority
    let hours: Int
    var after: [String] = []
}

struct Planner {
    private(set) var tasks: [String: Task] = [:]
    private var order: [String] = []

    mutating func add(_ t: Task) {
        tasks[t.id] = t
        order.append(t.id)
    }

    func find(_ id: String) -> Task? {
        return tasks[id]
    }

    func schedule() throws -> [Task] {
        var done: [String] = []
        var visiting: [String] = []
        func visit(_ id: String) throws {
            if done.contains(id) { return }
            guard let t = find(id) else { throw PlanError.unknownTask(id) }
            if visiting.contains(id) { throw PlanError.cycle(visiting + [id]) }
            visiting.append(id)
            for dep in t.after.sorted() { try visit(dep) }
            visiting.removeLast()
            done.append(id)
        }
        let roots = order.sorted { a, b in
            let ta = tasks[a]!, tb = tasks[b]!
            return ta.priority != tb.priority ? ta.priority > tb.priority : a < b
        }
        for id in roots { try visit(id) }
        return done.map { tasks[$0]! }
    }
}

func report(_ p: Planner) {
    do {
        let plan = try p.schedule()
        var clock = 9
        for t in plan {
            let end = clock + t.hours
            print("\(clock):00-\(end):00 \(t.id) \(t.title) [\(t.priority.label)]")
            clock = end
        }
        let total = plan.reduce(0) { $0 + $1.hours }
        let urgent = plan.filter { $0.priority == .high }.map { $0.id }
        print("total \(total)h, high: \(urgent.joined(separator: ", "))")
    } catch PlanError.unknownTask(let id) {
        print("error: unknown task \(id)")
    } catch PlanError.cycle(let path) {
        print("error: cycle \(path.joined(separator: " -> "))")
    } catch {
        print("error: \(error)")
    }
}

var p = Planner()
p.add(Task(id: "T1", title: "write spec", priority: .high, hours: 2))
p.add(Task(id: "T2", title: "build parser", priority: .normal, hours: 3, after: ["T1"]))
p.add(Task(id: "T3", title: "tests", priority: .high, hours: 1, after: ["T2"]))
p.add(Task(id: "T4", title: "docs", priority: .low, hours: 1, after: ["T1"]))
p.add(Task(id: "T5", title: "release", priority: .normal, hours: 1, after: ["T3", "T4"]))
report(p)

if let t = p.find("T9") {
    print("found \(t.title)")
} else {
    print("no task T9")
}
let longest = p.tasks.values.max { $0.hours < $1.hours }
print("longest: \(longest?.title ?? "none")")

var q = p
q.add(Task(id: "T6", title: "deploy", priority: .high, hours: 1, after: ["T7"]))
report(q)
var r = p
r.add(Task(id: "T7", title: "review", priority: .low, hours: 1, after: ["T8"]))
r.add(Task(id: "T8", title: "fix", priority: .low, hours: 1, after: ["T7"]))
report(r)

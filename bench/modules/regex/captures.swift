// Sums a group over 5xx lines (Swift Regex).
import Foundation

let text = try String(contentsOfFile: CommandLine.arguments[1] + "/log.txt", encoding: .utf8)
var count = 0
var total = 0
for m in text.matches(of: #/status=5\d\d took=(\d+)ms/#) {
    count += 1
    total += Int(m.1)!
}
print(count, total)

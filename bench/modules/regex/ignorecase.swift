// Counts (?i)timeout|refused (Swift Regex).
import Foundation

let text = try String(contentsOfFile: CommandLine.arguments[1] + "/log.txt", encoding: .utf8)
print(text.matches(of: #/timeout|refused/#.ignoresCase()).count)

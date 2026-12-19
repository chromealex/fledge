// Counts IPv4 addresses with \b (Swift Regex; simple word boundaries, as in the other languages).
import Foundation

let text = try String(contentsOfFile: CommandLine.arguments[1] + "/log.txt", encoding: .utf8)
let re = #/\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b/#.wordBoundaryKind(.simple)
print(text.matches(of: re).count)

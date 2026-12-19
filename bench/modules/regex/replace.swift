// Masks e-mail addresses (Swift Regex).
import Foundation

let text = try String(contentsOfFile: CommandLine.arguments[1] + "/log.txt", encoding: .utf8)
print(text.replacing(#/\w+@example\.com/#, with: "<email>").utf8.count)

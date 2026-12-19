// Downloads URL N times with URLSession and prints the bytes. Usage: download URL N
import Foundation

let url = URL(string: CommandLine.arguments[1])!
var total = 0
for _ in 0..<Int(CommandLine.arguments[2])! {
    let (data, _) = try await URLSession.shared.data(from: url)
    total += data.count
}
print(total)

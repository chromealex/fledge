// Parses 10 MB of JSON into values (Foundation JSONSerialization); prints the number of users, the sum of their ages and the number of tags.
import Foundation

let data = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]).appendingPathComponent("data.json"))
let users = try JSONSerialization.jsonObject(with: data) as! [[String: Any]]
var ages = 0
var tags = 0
for u in users {
    ages += u["age"] as! Int
    tags += (u["tags"] as! [Any]).count
}
print(users.count, ages, tags)

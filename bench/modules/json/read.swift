// Reads 10 MB of JSON straight into structs (Foundation JSONDecoder, Codable); prints the number of users, the sum of their ages and the number of tags.
import Foundation

struct Address: Codable {
    let city: String
    let zip: String
    let line: String
}

struct User: Codable {
    let id: Int64
    let name: String
    let email: String
    let age: Int32
    let score: Double
    let active: Bool
    let tags: [String]
    let address: Address
    let note: String?
}

let data = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]).appendingPathComponent("data.json"))
let users = try JSONDecoder().decode([User].self, from: data)
print(users.count, users.reduce(0) { $0 + Int64($1.age) }, users.reduce(0) { $0 + $1.tags.count })

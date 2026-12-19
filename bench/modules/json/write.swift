// Reads 10 MB of JSON into structs and writes them back as compact JSON (Foundation JSONDecoder/JSONEncoder, Codable); prints its size in bytes.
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

    enum CodingKeys: CodingKey { case id, name, email, age, score, active, tags, address, note }

    func encode(to encoder: Encoder) throws {  // writes "note": null like the others; the synthesised one leaves it out
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encode(name, forKey: .name)
        try c.encode(email, forKey: .email)
        try c.encode(age, forKey: .age)
        try c.encode(score, forKey: .score)
        try c.encode(active, forKey: .active)
        try c.encode(tags, forKey: .tags)
        try c.encode(address, forKey: .address)
        try c.encode(note, forKey: .note)
    }
}

let data = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]).appendingPathComponent("data.json"))
let users = try JSONDecoder().decode([User].self, from: data)
print(try JSONEncoder().encode(users).count)

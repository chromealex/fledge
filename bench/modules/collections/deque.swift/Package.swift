// swift-tools-version:5.9
// Apple's swift-collections: the standard library has no deque
import PackageDescription

let package = Package(
    name: "deque",
    dependencies: [.package(url: "https://github.com/apple/swift-collections", from: "1.1.0")],
    targets: [
        .executableTarget(name: "deque", dependencies: [.product(name: "DequeModule", package: "swift-collections")],
                          path: ".", sources: ["main.swift"]),
    ]
)

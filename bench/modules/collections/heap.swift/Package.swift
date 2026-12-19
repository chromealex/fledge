// swift-tools-version:5.9
// Apple's swift-collections: the standard library has no heap
import PackageDescription

let package = Package(
    name: "heap",
    dependencies: [.package(url: "https://github.com/apple/swift-collections", from: "1.1.0")],
    targets: [
        .executableTarget(name: "heap", dependencies: [.product(name: "HeapModule", package: "swift-collections")],
                          path: ".", sources: ["main.swift"]),
    ]
)

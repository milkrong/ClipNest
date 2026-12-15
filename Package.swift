// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "ClipNest",
    platforms: [.macOS("15.4")],
    targets: [
        .executableTarget(name: "ClipNest"),
        .testTarget(name: "ClipNestTests", dependencies: ["ClipNest"])
    ]
)

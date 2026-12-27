// swift-tools-version: 6.2
import PackageDescription

// The core is Rust: scripts/build-core.sh makes build/lib/libmega.a first
// (scripts/build-app.sh does everything).
let package = Package(
    name: "MacMega",
    platforms: [.macOS(.v26)],
    products: [
        .executable(name: "macmega-mcp", targets: ["macmega-mcp"]),
        .executable(name: "MacMega", targets: ["MacMega"]),
    ],
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", from: "2.6.0"),
    ],
    targets: [
        .systemLibrary(name: "CMega", path: "ffi/include"),
        .target(name: "MegaKit", dependencies: ["CMega"], path: "Apps/MegaKit",
                linkerSettings: [.unsafeFlags(["-L\(Context.packageDirectory)/build/lib"])]),
        .target(name: "MegaAgent", dependencies: ["MegaKit"], path: "Tools/MegaAgent"),
        .executableTarget(name: "macmega-mcp", dependencies: ["MegaAgent"], path: "Tools/macmega-mcp"),
        .executableTarget(
            name: "MacMega",
            dependencies: ["MegaKit", "MegaAgent", .product(name: "Sparkle", package: "Sparkle")],
            path: "Apps/MacMega",
            exclude: ["Info.plist", "Resources"],
            // Sparkle.framework is embedded in Contents/Frameworks.
            linkerSettings: [.unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"])]
        ),
        .testTarget(name: "MegaAgentTests", dependencies: ["MegaAgent"], path: "Tests/MegaAgentTests"),
    ],
    swiftLanguageModes: [.v5]
)

// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "TMIgnore",
    platforms: [
        .macOS(.v13)
    ],
    products: [
        .executable(name: "TMIgnore", targets: ["TMIgnore"])
    ],
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", from: "2.10.1"),
    ],
    targets: [
        .executableTarget(
            name: "TMIgnore",
            dependencies: [
                .product(name: "Sparkle", package: "Sparkle"),
            ],
            path: "Sources/TMIgnore",
            exclude: [
                "Resources",
            ],
            linkerSettings: [
                .unsafeFlags([
                    "-Xlinker", "-sectcreate", "-Xlinker", "__TEXT", "-Xlinker", "__info_plist", "-Xlinker", "Sources/TMIgnore/Resources/Info.plist",
                    // Sparkle.framework is embedded in Contents/Frameworks
                    "-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks",
                ])
            ]
        ),
    ]
)

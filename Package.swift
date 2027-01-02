// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Lorica",
    products: [.library(name: "LoricaPreferences", targets: ["LoricaPreferences"])],
    targets: [
        .target(name: "LoricaPreferences", path: "sdk/swift"),
        .testTarget(name: "LoricaPreferencesTests", dependencies: ["LoricaPreferences"], path: "sdk/swift-tests"),
    ]
)

// swift-tools-version:6.0
import PackageDescription

let package = Package(
    name: "DomoTech",
    platforms: [.macOS(.v14)],
    targets: [
        // Les trois fonctions C du moteur Rust (mac/moteur), compilé d'abord par build.sh
        .target(name: "CMoteur"),
        .executableTarget(
            name: "DomoTech",
            dependencies: ["CMoteur"],
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [
                .unsafeFlags(["-Lbuild/lib"]),
                .linkedLibrary("domotech_moteur"),
                .linkedFramework("Security"), .linkedFramework("CoreFoundation"), .linkedFramework("SystemConfiguration"), .linkedFramework("IOKit"),
            ]
        ),
    ]
)

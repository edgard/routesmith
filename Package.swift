// swift-tools-version: 5.9
import Foundation
import PackageDescription

// CodeQL needs a build target for each standalone macOS test program.
// Keep the probes in place for the CI jobs that compile them individually.
let probes = "crates/desktop/bench"
let directory = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent(probes)
let files = try FileManager.default.contentsOfDirectory(atPath: directory.path)
    .filter { !$0.hasPrefix(".") }

let package = Package(
    name: "RoutesmithChecks",
    platforms: [.macOS("26.0")],
    targets: ["capture", "close", "visible-window"].map { name in
        let source = name + ".swift"
        return .executableTarget(
            name: name,
            path: probes,
            exclude: files.filter { $0 != source },
            sources: [source]
        )
    }
)

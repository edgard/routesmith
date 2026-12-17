// swift-tools-version: 5.9
import Foundation
import PackageDescription

// CodeQL needs a build target for each standalone macOS test program.
// Keep the probes in place for the CI jobs that compile them individually.
let directory = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let files = try FileManager.default.contentsOfDirectory(atPath: directory.path)
    .filter { !$0.hasPrefix(".") }

let package = Package(
    name: "RoutesmithChecks",
    platforms: [.macOS(.v14)],
    targets: ["mac-accessibility", "visible-window"].map { name in
        let source = name + ".swift"
        return .executableTarget(
            name: name,
            path: ".",
            exclude: files.filter { $0 != source },
            sources: [source]
        )
    }
)

// Exercise the WebKit accessibility tree of a fresh offline preview. Only a
// disposable hosted runner may activate VoiceOver or use its Copy Last Phrase
// shortcut. Never read or log other applications' text or clipboard contents.
import AppKit
import ApplicationServices

struct Failure: Error {
    let reason: String
    init(_ reason: String) { self.reason = reason }
}

func read(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, key as CFString, &value) == .success else { return nil }
    return value
}

func poll(_ seconds: TimeInterval, _ ready: () -> Bool) -> Bool {
    let until = Date().addingTimeInterval(seconds)
    repeat {
        if ready() { return true }
        RunLoop.current.run(until: Date().addingTimeInterval(0.15))
    } while Date() < until
    return false
}

func find(_ element: AXUIElement, _ name: String, depth: Int = 0) -> AXUIElement? {
    if depth > 30 { return nil }
    let role = read(element, "AXRole") as? String ?? ""
    if ["AXButton", "AXCheckBox", "AXRadioButton", "AXTab"].contains(role),
       read(element, "AXEnabled") as? Bool != false {
        for key in ["AXTitle", "AXDescription"] {
            if let value = read(element, key) as? String,
               value.trimmingCharacters(in: .whitespacesAndNewlines) == name { return element }
        }
    }
    for child in read(element, "AXChildren") as? [AXUIElement] ?? [] {
        if let match = find(child, name, depth: depth + 1) { return match }
    }
    return nil
}

func inWindows(_ root: AXUIElement, _ name: String) -> AXUIElement? {
    for window in read(root, "AXWindows") as? [AXUIElement] ?? [] {
        if let match = find(window, name) { return match }
    }
    return nil
}

let hosted: Bool = {
    let env = ProcessInfo.processInfo.environment
    return env["GITHUB_ACTIONS"] == "true" && env["RUNNER_OS"] == "macOS"
        && env["ROUTESMITH_SMOKE_HOST"] == "github-hosted"
        && NSUserName() == "runner"
        && ((env["GITHUB_REF"] == "refs/heads/codex-desktop-verification" && env["GITHUB_EVENT_NAME"] == "push")
            || (env["GITHUB_REF"] == "refs/heads/master" && env["GITHUB_EVENT_NAME"] == "workflow_dispatch"))
}()

// Only fixed VoiceOver shortcuts. No other global input is sent.
func shortcut(_ key: CGKeyCode, _ flags: CGEventFlags) throws {
    guard hosted, CGPreflightPostEventAccess() else { throw Failure("No hosted key access") }
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: nil, virtualKey: key, keyDown: down)
        else { throw Failure("Could not create VoiceOver key") }
        event.flags = flags
        event.post(tap: .cghidEventTap)
        if down { Thread.sleep(forTimeInterval: 0.08) }
    }
}

func readers() -> [NSRunningApplication] {
    NSWorkspace.shared.runningApplications.filter {
        $0.bundleIdentifier == "com.apple.VoiceOver"
            || $0.executableURL?.path == "/System/Library/CoreServices/VoiceOver.app/Contents/MacOS/VoiceOver"
    }
}

func voiceOver() -> Bool { NSWorkspace.shared.isVoiceOverEnabled || !readers().isEmpty }

struct ReaderUnavailable: Error {}

func startReader() throws {
    guard hosted, !voiceOver() else { throw Failure("Expected a fresh hosted desktop") }
    // On macOS 15 the launcher can exit after handing off to the reader.
    // Do not wait for the launcher to report isFinishedLaunching.
    let starter = URL(fileURLWithPath: "/System/Library/CoreServices/VoiceOver.app/Contents/MacOS/VoiceOverStarter")
    if FileManager.default.isExecutableFile(atPath: starter.path) {
        let process = Process()
        process.executableURL = starter
        try process.run()
        print("Requested VoiceOver through its system starter.")
    } else {
        var error: NSDictionary?
        let activate = NSAppleScript(source: """
            with timeout of 10 seconds
                tell application "VoiceOver" to activate
            end timeout
            """)
        _ = activate?.executeAndReturnError(&error)
        print("Requested VoiceOver activation. Error code", error?["NSAppleScriptErrorNumber"] ?? 0)
    }
    var started: Date?
    let ready = poll(30) {
        let training = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.VoiceOverTraining")
        for app in training + readers() {
            let root = AXUIElementCreateApplication(app.processIdentifier)
            if let start = inWindows(root, "Use VoiceOver") {
                AXUIElementPerformAction(start, kAXPressAction as CFString)
                started = nil
                return false
            }
        }
        guard voiceOver() else { started = nil; return false }
        if started == nil { started = Date() }
        return started.map { Date().timeIntervalSince($0) >= 6 } ?? false
    }
    guard ready else {
        print("No stable VoiceOver session. Workspace enabled:", NSWorkspace.shared.isVoiceOverEnabled,
              "reader processes:", readers().count)
        throw ReaderUnavailable()
    }
    print("VoiceOver active. Requiring spoken labels in the preview.")
}

// Prefer the system's Copy Last Phrase command. Some hosted images
// expose the VoiceOver commander but have no working clipboard shortcut.
let vo: CGEventFlags = [.maskControl, .maskAlternate, .maskSecondaryFn]
enum ReaderOutput { case clipboard, commander }

// Use only existing scripting permissions on the hosted image. Ask the
// system script runner to compare the label in place, without sending
// speech text to stdout or inserting a label into the script source.
func commander(_ app: NSRunningApplication, expected: String? = nil) -> Bool {
    guard hosted, app.isActive, voiceOver() else { return false }
    let task = Process()
    task.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
    task.arguments = ["-e", """
        on run argv
            set wanted to item 1 of argv
            with timeout of 4 seconds
                tell application "VoiceOver"
                    with transaction
                        if wanted is "" then
                            tell commander to perform command "describe window"
                        else
                            tell commander to perform command "describe item with keyboard focus"
                        end if
                    end transaction
                    repeat 10 times
                        delay 0.2
                        with transaction
                            set spoken to content of last phrase
                        end transaction
                        if spoken is not missing value and spoken is not "" then
                            if wanted is "" or spoken contains wanted then return true
                        end if
                    end repeat
                end tell
            end timeout
            error "No matching announcement"
        end run
        """, expected ?? ""]
    task.standardOutput = FileHandle.nullDevice
    task.standardError = FileHandle.nullDevice
    do { try task.run() } catch { return false }
    guard poll(8, { !task.isRunning }) else {
        task.terminate()
        return false
    }
    return task.terminationStatus == 0 && app.isActive && voiceOver()
}

func copiedPhrase(_ app: NSRunningApplication, matches expected: String? = nil) throws -> Bool? {
    guard hosted, app.isActive, voiceOver() else { return nil }
    let board = NSPasteboard.general
    let reset = board.clearContents()
    defer { board.clearContents() }
    try shortcut(8, [.maskControl, .maskAlternate, .maskShift]) // VO-Shift-C.
    guard poll(2, { board.changeCount != reset }), app.isActive, voiceOver(),
          let value = board.string(forType: .string), !value.isEmpty else { return nil }
    return expected.map { value.localizedCaseInsensitiveContains($0) } ?? true
}

func checkReaderOutput(_ app: NSRunningApplication) throws -> ReaderOutput {
    // Check the channel with a window summary before any control tests.
    // Never log its contents, or count this as an app announcement.
    for _ in 0..<2 {
        guard hosted, voiceOver(), app.isActive else { break }
        try shortcut(120, vo) // VO-F2.
        RunLoop.current.run(until: Date().addingTimeInterval(1.5))
        if try copiedPhrase(app) == true {
            print("Confirmed VoiceOver can report the hosted window.")
            return .clipboard
        }
    }
    if commander(app) {
        print("Confirmed VoiceOver commander can report the hosted window.")
        return .commander
    }
    print("VoiceOver window summary unavailable. Reader active:", voiceOver(), "preview active:", app.isActive)
    throw ReaderUnavailable()
}

func confirmPhrase(_ app: NSRunningApplication, _ expected: String, via output: ReaderOutput) throws {
    // Report keyboard focus. If a freshly loaded document is still being
    // announced, move the VoiceOver cursor to that focus and ask again.
    for attempt in 0...1 {
        guard hosted, app.isActive, voiceOver() else { throw Failure("Lost the hosted preview or VoiceOver") }
        if attempt == 1 {
            try shortcut(118, vo.union(.maskShift)) // VO-Shift-F4.
            RunLoop.current.run(until: Date().addingTimeInterval(0.6))
        }
        let matched: Bool
        switch output {
        case .commander:
            matched = commander(app, expected: expected)
        case .clipboard:
            try shortcut(118, vo) // VO-F4.
            RunLoop.current.run(until: Date().addingTimeInterval(1.2))
            matched = try copiedPhrase(app, matches: expected) == true
        }
        if matched {
            print("VoiceOver confirmed " + expected)
            return
        }
        print("VoiceOver did not match", expected, "reader active:", voiceOver(), "preview active:", app.isActive)
    }
    throw Failure("VoiceOver did not confirm " + expected)
}

func exercise(_ executable: URL, speech: Bool) throws {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: dir) }
    let child = Process()
    child.executableURL = executable
    child.environment = [
        "HOME": dir.path, "CFFIXED_USER_HOME": dir.path, "TMPDIR": dir.path + "/",
        "LANG": "en_US.UTF-8", "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
        "HTTP_PROXY": "http://127.0.0.1:9", "HTTPS_PROXY": "http://127.0.0.1:9",
        "NO_PROXY": "localhost,127.0.0.1", "ROUTESMITH_READER_TEXT": "150",
    ]
    let preset = speech ? nil : ProcessInfo.processInfo.environment["ROUTESMITH_READER_SIZE"]
    if let preset { child.environment?["ROUTESMITH_READER_SIZE"] = preset }
    try child.run()
    defer {
        if child.isRunning { child.terminate() }
        child.waitUntilExit()
    }
    let root = AXUIElementCreateApplication(child.processIdentifier)
    var application: NSRunningApplication?
    guard poll(20, {
        application = NSRunningApplication(processIdentifier: child.processIdentifier)
        return application != nil && inWindows(root, "Open offline library") != nil
    }), let app = application else { throw Failure("No offline WebKit preview appeared") }
    if let preset {
        guard poll(5, {
            guard let window = (read(root, "AXWindows") as? [AXUIElement])?.first,
                  let value = read(window, "AXSize"), CFGetTypeID(value) == AXValueGetTypeID()
            else { return false }
            var size = CGSize.zero
            guard AXValueGetValue(value as! AXValue, .cgSize, &size) else { return false }
            return "\(Int(size.width))x\(Int(size.height))" == preset
        }) else { throw Failure("Decorated preview did not reach the requested size") }
        print("Verified native Mac overlay size " + preset)
    }

    var started = false
    defer {
        if started && hosted {
            for reader in readers() { reader.terminate() }
        }
    }
    if speech {
        guard hosted, !voiceOver() else { throw Failure("Expected a fresh hosted desktop") }
        started = true
        try startReader()
    }
    app.activate(options: [.activateAllWindows])
    if speech && !poll(2, { app.isActive }) {
        AXUIElementSetAttributeValue(root, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
        guard poll(6, { app.isActive }) else { throw Failure("Offline app not active") }
    }
    let output = speech ? try checkReaderOutput(app) : nil
    func control(_ name: String) throws -> AXUIElement {
        var match: AXUIElement?
        guard poll(10, {
            match = inWindows(root, name)
            return match != nil
        }), let found = match else { throw Failure("Missing accessible control " + name) }
        return found
    }
    func press(_ name: String, spoken: String? = nil) throws {
        let button = try control(name)
        if let expected = spoken {
            guard AXUIElementSetAttributeValue(button, kAXFocusedAttribute as CFString, kCFBooleanTrue) == .success,
                  poll(5, { read(button, "AXFocused") as? Bool == true }) else {
                throw Failure("Could not focus " + name)
            }
            if let output { try confirmPhrase(app, expected, via: output) }
        }
        guard AXUIElementPerformAction(button, kAXPressAction as CFString) == .success
        else { throw Failure("Failed to activate " + name) }
        print("Activated " + name)
        Thread.sleep(forTimeInterval: 0.3)
    }
    func navigate(_ name: String) throws {
        if inWindows(root, "Menu") != nil { try press("Menu") }
        try press(name, spoken: name)
    }
    try press("Open offline library")
    _ = try control("View River meadows Road cycling · Tyniec")
    try press("Grid", spoken: "Grid")
    try press("Map", spoken: "Map")
    try press("Show only River meadows")
    try press("Show all")
    try press("List", spoken: "List")
    try navigate("Settings")
    try press("Automation", spoken: "Automation")
    try press("How it works")
    try press("Done")
    try navigate("Full Auto")
    _ = try control("Run Full Auto")
    try navigate("Library")
    try press("Analyze routes…", spoken: "Analyze routes")
    try press("Preview suggestions")
    try press("Review 8 routes")
    _ = try control("Apply 3 edits")
    try press("Title", spoken: "Title")
    _ = try control("Apply 2 edits")
    try press("Compare copies")
    try press("Keep both for now")
    try navigate("Duplicates 1")
    try press("Review deletion…")
    _ = try control("Delete older copy")
    guard read(try control("Cancel"), "AXFocused") as? Bool == true else {
        throw Failure("Destructive confirmation did not focus Cancel")
    }
    try press("Cancel", spoken: "Cancel")
    try press("Back")
    try press("Apply 2 edits", spoken: "Apply")
    _ = try control("Cancel")
    try press("Apply 2 edits")
    try press("View history")
    try press("Restore changes…", spoken: "Restore changes")
    try press("Preview restore")
    try press("Restore changes")
    try press("View history")
    try press("Close")
    print("Verified native WebKit navigation, draft, safe cancellation, offline save and restore")
}

do {
    let args = CommandLine.arguments
    // Deliver workspace notifications to this command-line test process.
    if hosted { _ = NSApplication.shared }
    if hosted && args == [args[0], "--preflight"] {
        guard AXIsProcessTrusted(), CGPreflightPostEventAccess(), !voiceOver() else {
            print("This runner lacks a fresh session with permitted accessibility and keyboard access.")
            exit(78)
        }
        print("Hosted runner permits the VoiceOver walkthrough.")
        exit(0)
    }
    let speech = args.count == 3 && args[1] == "--hosted-voiceover"
    guard args.count == 3, (speech && hosted) || args[1] == "--tree",
          URL(fileURLWithPath: args[2]).lastPathComponent == "routesmith-desktop"
    else { throw Failure("Expected a synthetic preview and an explicit verification mode") }
    guard AXIsProcessTrusted(), !speech || (CGPreflightPostEventAccess() && !voiceOver()) else {
        print("Unavailable macOS Accessibility or hosted keyboard permission. No settings changed.")
        exit(78)
    }
    try exercise(URL(fileURLWithPath: args[2]), speech: speech)
} catch is ReaderUnavailable {
    exit(78)
} catch {
    print("Mac accessibility check failed: " + String(describing: error))
    exit(1)
}

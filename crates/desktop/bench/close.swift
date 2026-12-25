// Target only the verified executable in an isolated test directory.
import AppKit
import ApplicationServices

func require(_ ok: Bool, _ why: String) {
    if !ok { print("UNVERIFIED", why); exit(1) }
}

func read(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
    var value: CFTypeRef?
    AXUIElementCopyAttributeValue(element, key as CFString, &value)
    return value
}

func find(_ element: AXUIElement, _ label: String) -> AXUIElement? {
    for key in ["AXTitle", "AXDescription"] {
        if read(element, key) as? String == label { return element }
    }
    let children = read(element, "AXChildren") as? [AXUIElement] ?? []
    // The provider sheet overlays Connections, which has its own Advanced button.
    for child in label == "Advanced" ? Array(children.reversed()) : children {
        if let match = find(child, label) { return match }
    }
    return nil
}

func waitFor(_ label: String, enabled: Bool? = nil) -> AXUIElement {
    let deadline = Date().addingTimeInterval(15)
    repeat {
        if let window = (read(root, "AXWindows") as? [AXUIElement])?.first,
           let element = find(window, label),
           enabled == nil || read(element, "AXEnabled") as? Bool == enabled { return element }
        Thread.sleep(forTimeInterval: 0.05)
    } while Date() < deadline
    print("UNVERIFIED missing", label)
    exit(1)
}

func key(_ code: CGKeyCode, _ flags: CGEventFlags = []) {
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
        event.flags = flags
        event.postToPid(pid)
    }
}

let args = CommandLine.arguments
require(AXIsProcessTrusted() && CGPreflightPostEventAccess(), "Event access unavailable")
let pid = pid_t(args[1])!
let expected = URL(fileURLWithPath: args[2]).resolvingSymlinksInPath()
let root = AXUIElementCreateApplication(pid)
if ["vault", "street-map"].contains(args[3]) {
    _ = waitFor("All routes, 9")
    let running = NSRunningApplication(processIdentifier: pid)
    require(expected.lastPathComponent == "routesmith-native"
            && running?.executableURL?.resolvingSymlinksInPath() == expected
            && expected.path.hasPrefix(FileManager.default.temporaryDirectory.resolvingSymlinksInPath().path + "/"),
            "Unexpected native executable")
    func press(_ label: String) {
        let control = waitFor(label)
        require(read(control, "AXEnabled") as? Bool == true, label)
        _ = AXUIElementPerformAction(control, "AXScrollToVisible" as CFString)
        Thread.sleep(forTimeInterval: 0.2)
        let visible = waitFor(label)
        require(AXUIElementSetAttributeValue(visible, "AXFocused" as CFString, true as CFBoolean)
                == .success, "Cannot focus " + label)
        Thread.sleep(forTimeInterval: 0.1)
        require(read(visible, "AXFocused") as? Bool == true, "Focus " + label)
        key(49)
        Thread.sleep(forTimeInterval: 0.25)
    }
    if args[3] == "street-map" {
        press("Map")
        _ = waitFor("Map unavailable · Tracks only")
        press("Turn off street map")
        _ = waitFor("Show street map", enabled: true)
        _ = waitFor("Track only")
        press("Expand map")
        _ = waitFor("Collapse map")
        _ = waitFor("Track only")
        press("Show street map")
        _ = waitFor("Map unavailable · Tracks only")
        press("Collapse map")
        _ = waitFor("Expand map")
        _ = waitFor("Map unavailable · Tracks only")
        press("Turn off street map")
        _ = waitFor("Show street map", enabled: true)
        _ = waitFor("Track only")
        print("Verified map header and expanded fallback, shared opt-out and return")
        exit(0)
    }
    let action = args[4]
    if action == "restricted-session" {
        press("Refresh")
        _ = waitFor("Keychain access required for Komoot. Open Settings → Connections and choose Check for Komoot.")
        press("Manage Komoot")
        _ = waitFor("Check", enabled: true)
        press("Close")
        print("Restricted credential returned to Connections without a system prompt")
        exit(0)
    }
    press("Settings")
    press("Connections")
    switch action {
    case "missing-session":
        press("Manage")
        press("Check")
        _ = waitFor("Komoot credential not set")
        print("Missing session distinguished from restricted access")
        exit(0)
    case "unavailable":
        press("Configure")
        press("Check")
        _ = waitFor("AI · Secure storage is unavailable. Unlock your system keychain and try again.")
        print("Unavailable vault reported")
        exit(0)
    case "save":
        for (page, button, submit) in [("Configure", "Edit provider", "Save settings"),
                                       ("Configure", "Analyst and pricing", "Save overrides"),
                                       ("Advanced", "Service addresses", "Allow and save"),
                                       ("Connect", "Connect NextGIS", "Save credential")] {
            press(page)
            if page == "Configure" {
                press("Advanced")
                _ = waitFor("Hide advanced")
            }
            press(button)
            _ = waitFor(submit)
            press("Cancel")
            print("Inspected and cancelled", button)
        }
        press("Advanced")
        if read(waitFor("Share private points"), "AXEnabled") as? Bool == true {
            press("Share private points")
            _ = waitFor("Allow private points")
            require(read(waitFor("Cancel"), "AXFocused") as? Bool == true, "Consent starts on Cancel")
            key(53)
        } else {
            press("Done")
        }
        press("Connect")
        press("Check")
        _ = waitFor("NextGIS credential not set")
        press("Close")
        press("Configure")
        press("Set API key")
        _ = waitFor("Save credential")
        Thread.sleep(forTimeInterval: 0.3)
        for code: CGKeyCode in [17, 14, 1, 17] { key(code) }
        Thread.sleep(forTimeInterval: 0.25)
        press("Save credential")
    case "read", "absent":
        press("Configure")
        if action == "read" {
            press("Set API key")
            press("Save credential")
            press("Configure")
        }
        press("Check")
    case "remove":
        press("Configure")
        press("Remove")
        _ = waitFor("Remove")
        require(read(waitFor("Cancel"), "AXFocused") as? Bool == true, "Removal starts on Cancel")
        press("Remove")
    default:
        exit(1)
    }
    _ = waitFor(action == "save" || action == "read" ? "AI credential saved" : "AI credential not set")
    if action == "read" {
        press("Close")
        press("View history")
        _ = waitFor("Review changes to your Komoot routes and restore earlier values.")
        print("Verified request history")
    }
    print("Verified credential operation", action)
    exit(0)
}
if ["minimize", "raised"].contains(args[3]) {
    let running = NSRunningApplication(processIdentifier: pid)
    require(expected.lastPathComponent == "routesmith-native"
            && running?.executableURL?.resolvingSymlinksInPath() == expected
            && expected.path.hasPrefix(FileManager.default.temporaryDirectory.resolvingSymlinksInPath().path + "/"),
            "Unexpected native executable")
    let minimize = args[3] == "minimize"
    let windows = read(root, "AXWindows") as! [AXUIElement]
    require(windows.count == 1, "Expected one original window")
    let window = windows[0]
    if minimize {
        require(AXUIElementSetAttributeValue(window, "AXMinimized" as CFString,
                true as CFBoolean) == .success, "Minimize")
    }
    for _ in 0..<80 {
        if read(window, "AXMinimized") as? Bool == minimize &&
           (minimize || read(root, "AXFrontmost") as? Bool == true) { exit(0) }
        Thread.sleep(forTimeInterval: 0.05)
    }
    require(false, "Unexpected window state")
}
if args[3] == "observe" {
    _ = waitFor(args[4])
    let running = NSRunningApplication(processIdentifier: pid)
    require(running?.executableURL?.resolvingSymlinksInPath() == expected, "Unexpected executable")
    if args.count == 7 {
        let control = waitFor(args[5])
        require(AXUIElementPerformAction(control, "AXPress" as CFString) == .success, "Update favorite")
        _ = waitFor(args[6])
    }
    print("Found", args[4])
    exit(0)
}
let refresh = waitFor("Refresh")
let app = NSRunningApplication(processIdentifier: pid)
require(app?.bundleIdentifier == "org.routesmith.desktop.gpui-preview" &&
        app?.executableURL?.resolvingSymlinksInPath() == expected, "Preview identity")
if args[3] == "events" {
    let win = (read(root, "AXWindows") as! [AXUIElement])[0]
    func origin(_ element: AXUIElement) -> CGPoint {
        var point = CGPoint.zero
        let value = read(element, "AXPosition") as! AXValue
        require(AXValueGetValue(value, .cgPoint, &point), "Window position")
        return point
    }
    let initial = origin(win)
    var destination = CGPoint(x: initial.x + 12, y: initial.y + 8)
    require(AXUIElementSetAttributeValue(win, "AXPosition" as CFString,
                AXValueCreate(.cgPoint, &destination)!) == .success, "Move Preview")
    Thread.sleep(forTimeInterval: 0.3)
    require(origin(win) != initial, "Window did not move")
    for value in [true, false] {
        require(AXUIElementSetAttributeValue(win, "AXMinimized" as CFString,
                    value as CFBoolean) == .success, "Minimize")
        Thread.sleep(forTimeInterval: 0.6)
        require(read(win, "AXMinimized") as? Bool == value, "Window minimized state")
    }
    print("Moved, minimized and restored Preview")
    _ = app?.activate(options: [])
    _ = AXUIElementPerformAction(win, "AXRaise" as CFString)
    Thread.sleep(forTimeInterval: 0.3)
    key(44)
    Thread.sleep(forTimeInterval: 0.15)
    key(14, .maskAlternate)
    Thread.sleep(forTimeInterval: 0.15)
    key(14)
    Thread.sleep(forTimeInterval: 0.3)
    let input = waitFor("Search routes")
    require(read(input, "AXValue") as? String == "é", "Dead key composition")
    key(53)
    let row = waitFor("Select Route 0003")
    let at = origin(row)
    let pointer = CGPoint(x: at.x + 130, y: at.y + 10)
    func previewOwns(_ point: CGPoint) -> Bool {
        var element: AXUIElement?
        var owner: pid_t = 0
        guard AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(),
              Float(point.x), Float(point.y), &element) == .success, let element else { return false }
        return AXUIElementGetPid(element, &owner) == .success && owner == pid
    }
    var previous = at.y
    for (phase, momentum) in [(1,0),(2,0),(4,0),(0,1),(0,2),(0,3)] {
        let wheel = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1,
                            wheel1: -48, wheel2: 0, wheel3: 0)!
        wheel.location = pointer
        wheel.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
        wheel.setIntegerValueField(.scrollWheelEventScrollPhase, value: Int64(phase))
        wheel.setIntegerValueField(.scrollWheelEventMomentumPhase, value: Int64(momentum))
        require(previewOwns(pointer), "Scroll target is not the preview")
        wheel.post(tap: .cgSessionEventTap)
        Thread.sleep(forTimeInterval: 0.1)
        if momentum != 3 {
            let y = origin(waitFor("Select Route 0003")).y
            print("scroll", phase, "momentum", momentum, "offset", previous - y)
            require(y < previous, "Scroll phase did not advance")
            previous = y
        }
    }
    require(origin(win) == destination, "Scroll moved the window")
    print("Dead key, Escape and phased scroll with momentum passed")
} else if args[3] == "search" {
    _ = waitFor("Favorite Lakeside gravel")
    for code: CGKeyCode in [44, 3, 31, 15] { // "/for"
        key(code)
        Thread.sleep(forTimeInterval: 0.125)
    }
    let input = waitFor("Search routes")
    require(read(input, "AXValue") as? String == "for", "Search text")
} else if args[3] == "refresh" {
    require(AXUIElementPerformAction(refresh, "AXPress" as CFString) == .success, "Refresh")
    _ = waitFor("Refresh", enabled: false)
} else {
    _ = waitFor("All routes, 9")
    let counts = "9 routes   ·   426.3 km   ·   4,092 m ascent · "
    _ = waitFor(counts + "0 selected")
    let select = waitFor("Select all matching routes")
    require(AXUIElementPerformAction(select, "AXPress" as CFString) == .success, "Select all")
    _ = waitFor(counts + "9 selected")
    let clear = waitFor("Clear selection")
    require(AXUIElementPerformAction(clear, "AXPress" as CFString) == .success, "Clear selection")
    _ = waitFor(counts + "0 selected")
    print("Combined matching and selected status 9/0 -> 9/9 -> 9/0")
}

let started = ProcessInfo.processInfo.systemUptime
if args[4] == "close" {
    let window = (read(root, "AXWindows") as! [AXUIElement])[0]
    let button = read(window, "AXCloseButton") as! AXUIElement
    require(AXUIElementPerformAction(button, "AXPress" as CFString) == .success, "Close")
} else {
    key(args[4] == "quit" ? 12 : 13, .maskCommand)
}
while app?.isTerminated == false && ProcessInfo.processInfo.systemUptime - started < 3 {
    RunLoop.current.run(until: Date().addingTimeInterval(0.01))
}
require(app?.isTerminated == true, "Preview did not exit")
print(args[3], args[4], "exit_ms", Int((ProcessInfo.processInfo.systemUptime - started) * 1000))

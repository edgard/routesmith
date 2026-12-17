import CoreGraphics
import Foundation

// Only inspect the test process's visible window geometry. No screenshots,
// window titles or Accessibility permissions are needed.
let pid = Int32(CommandLine.arguments[1])!
func hasWindow() -> Bool {
    let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                          kCGNullWindowID) as? [[String: Any]] ?? []
    return list.contains { window in
        guard window[kCGWindowOwnerPID as String] as? Int32 == pid,
              window[kCGWindowLayer as String] as? Int == 0,
              let bounds = window[kCGWindowBounds as String] as? [String: NSNumber],
              let width = bounds["Width"], let height = bounds["Height"] else { return false }
        return width.intValue >= 760 && height.intValue >= 560
    }
}
for _ in 0..<120 {
    if hasWindow() {
        Thread.sleep(forTimeInterval: 2)
        if hasWindow() { exit(0) }
    }
    Thread.sleep(forTimeInterval: 0.25)
}
print("No stable Routesmith window appeared")
exit(1)

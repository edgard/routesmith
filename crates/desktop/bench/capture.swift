// Terminal-only probe for the synthetic preview. Read just the marker strip
// from one window. No screenshots, audio, cursor or other applications.
import CoreGraphics
import Foundation
import ScreenCaptureKit

private func emit(_ line: String) {
    FileHandle.standardOutput.write(Data(("P2 " + line + "\n").utf8))
}

private func fail(_ message: String) -> Never {
    emit("ERROR " + message)
    exit(1)
}

// SCStreamFrameInfo.displayTime is WindowServer's mach_absolute_time at
// presentation. Calibrate once against epoch milliseconds, never callback time.
private struct Clock {
    let ticks: UInt64
    let epoch: Double
    let msPerTick: Double

    init() {
        var info = mach_timebase_info_data_t()
        mach_timebase_info(&info)
        msPerTick = Double(info.numer) / Double(info.denom) / 1e6
        let before = mach_absolute_time()
        epoch = Date().timeIntervalSince1970 * 1000
        ticks = before + (mach_absolute_time() - before) / 2
    }

    func milliseconds(_ timestamp: UInt64) -> Double {
        epoch + (Double(timestamp) - Double(ticks)) * msPerTick
    }
}

private func marker(_ image: CVPixelBuffer) -> Int? {
    guard CVPixelBufferLockBaseAddress(image, .readOnly) == kCVReturnSuccess else {
        fail("Could not read the marker buffer")
    }
    defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
    guard let base = CVPixelBufferGetBaseAddress(image) else { fail("Missing marker buffer") }
    let width = CVPixelBufferGetWidth(image)
    let stride = CVPixelBufferGetBytesPerRow(image)
    let cell = width * 8 / 1440
    guard width == 1440, CVPixelBufferGetHeight(image) >= 890 else { fail("Unexpected buffer dimensions") }
    // Sample the centre of each 8-point square on a scanline containing
    // both sentinel colours. Reject any partial or ambiguous code.
    scan: for y in 778..<890 {
        let row = base.advanced(by: y * stride).assumingMemoryBound(to: UInt8.self)
        let x = 400 + cell / 2
        let left = row + 4 * x
        guard left[0] > 180, left[1] < 145, left[2] > 180 else { continue }
        let right = row + 4 * (x + 15 * cell)
        guard right[0] > 180, right[1] > 180, right[2] < 145 else { continue }
        var code = 0
        for bit in 0..<14 {
            let pixel = row + 4 * (x + (bit + 1) * cell)
            if min(pixel[0], pixel[1], pixel[2]) > 180 {
                code |= 1 << bit
            } else if max(pixel[0], pixel[1], pixel[2]) >= 75 {
                continue scan
            }
        }
        return code
    }
    return nil
}

private final class Reader: NSObject, SCStreamOutput, SCStreamDelegate {
    private let clock = Clock()
    var frames = 0
    var complete = 0

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer,
                of type: SCStreamOutputType) {
        guard type == .screen, sample.isValid,
              let info = (CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]])?.first,
              let status = info[.status] as? Int,
              status == SCFrameStatus.complete.rawValue else { return }
        guard let time = info[.displayTime] as? UInt64, time > 0,
              let image = sample.imageBuffer else { fail("Missing display time or pixel buffer") }
        complete += 1
        if let value = marker(image) {
            frames += 1
            emit("FRAME \(clock.milliseconds(time)) \(value)")
        }
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        // A disappearing window may precede the process exit by a few ms.
        DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(500)) {
            fail("Capture stopped: \(error.localizedDescription)")
        }
    }
}

@main
private struct Capture {
    static func main() async {
        guard let session = CGSessionCopyCurrentDictionary() as? [String: Any],
              session["kCGSSessionOnConsoleKey"] as? Bool == true,
              session["CGSSessionScreenIsLocked"] as? Bool != true
            else { fail("Mac session locked or unavailable") }
        let option = CommandLine.arguments.last
        if option != "--display" && !CGPreflightScreenCaptureAccess() {
            fail("Screen capture access unavailable")
        }
        if option == "--preflight" || option == "--display" {
            guard let mode = CGDisplayCopyDisplayMode(CGMainDisplayID()),
                  mode.refreshRate.isFinite, mode.refreshRate > 0,
                  mode.width >= 1440, mode.height >= 940,
                  (mode.pixelWidth == mode.width || mode.pixelWidth == 2 * mode.width),
                  mode.pixelHeight * mode.width == mode.pixelWidth * mode.height
                else { fail("Unverified display rate, size or scale") }
            print(mode.refreshRate, mode.pixelWidth / mode.width)
            return
        }
        guard CommandLine.arguments.count == 2, let pid = pid_t(CommandLine.arguments[1]), pid > 0
            else { fail("Expected the synthetic preview PID") }
        do {
            let deadline = Date().addingTimeInterval(30)
            while kill(pid, 0) == 0 && Date() < deadline {
                let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
                if let window = content.windows.first(where: {
                    $0.owningApplication?.processID == pid && $0.windowLayer == 0 &&
                    abs($0.frame.width - 1440) <= 1 && (939...990).contains($0.frame.height)
                }) {
                    let centre = CGPoint(x: window.frame.midX, y: window.frame.midY)
                    guard let display = content.displays.first(where: { $0.frame.contains(centre) }),
                          let mode = CGDisplayCopyDisplayMode(display.displayID)
                        else { fail("No display for preview") }
                    try await capture(window, pid: pid, hz: mode.refreshRate)
                    return
                }
                try await Task.sleep(for: .milliseconds(100))
            }
            fail("Preview main window unavailable")
        } catch { fail(error.localizedDescription) }
    }

    static func capture(_ window: SCWindow, pid: pid_t, hz: Double) async throws {
        let filter = SCContentFilter(desktopIndependentWindow: window)
        let scale = CGFloat(filter.pointPixelScale)
        let config = SCStreamConfiguration()
        config.minimumFrameInterval = .zero // native cadence, no display setting changes
        config.showsCursor = false
        config.capturesAudio = false
        config.ignoreShadowsSingleWindow = true
        if #available(macOS 14.2, *) { config.includeChildWindows = false }
        config.pixelFormat = kCVPixelFormatType_32BGRA
        config.colorSpaceName = CGColorSpace.sRGB
        config.width = 1440
        config.height = Int(window.frame.height.rounded())
        let reader = Reader()
        let queue = DispatchQueue(label: "preview.frames", qos: .userInteractive)
        let stream = SCStream(filter: filter, configuration: config, delegate: reader)
        try stream.addStreamOutput(reader, type: .screen, sampleHandlerQueue: queue)
        try await stream.startCapture()
        emit("DISPLAY \(hz) \(scale)")
        let exit = DispatchSource.makeProcessSource(identifier: pid, eventMask: .exit, queue: queue)
        await withCheckedContinuation { done in
            exit.setEventHandler { done.resume() }
            exit.resume()
        }
        exit.cancel()
        try? await stream.stopCapture()
        guard queue.sync(execute: { reader.frames > 0 }) else { fail("No marker in \(reader.complete) complete frames") }
    }
}

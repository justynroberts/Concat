// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts
//
// What the person sees while FinCut records, and what the picker shows
// before: thumbnails of everything that can be recorded, a control bar with
// the time and the key that stops, and the camera as a bubble. The bar and
// the bubble are this process's windows, and the capture leaves this
// process's windows out (CaptureSession), so neither is in the recording.

import AVFoundation
import AppKit
import Foundation
import ScreenCaptureKit

// MARK: - Thumbnails

/// A small picture of every display and window `list` offers, written as
/// PNGs into a folder, named by `prefix` so a refresh never reuses a name.
enum Thumbnails {
    static func write(dir: String, prefix: String, width: Int) async -> [String: String] {
        guard let content = try? await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true) else {
            return [:]
        }
        try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        var written: [String: String] = [:]

        func save(_ image: CGImage, _ key: String) {
            let path = "\(dir)/\(prefix)-\(key).png"
            let rep = NSBitmapImageRep(cgImage: image)
            if let data = rep.representation(using: .png, properties: [:]),
               (try? data.write(to: URL(fileURLWithPath: path))) != nil {
                written[key] = path
            }
        }

        func shoot(_ filter: SCContentFilter, aspect: CGFloat, _ key: String) async {
            let config = SCStreamConfiguration()
            config.width = width
            config.height = max(1, Int(CGFloat(width) / max(aspect, 0.1)))
            config.showsCursor = false
            if let image = try? await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config) {
                save(image, key)
            }
        }

        let own = content.windows.filter { $0.owningApplication?.processID == getpid() }
        for display in content.displays {
            let filter = SCContentFilter(display: display, excludingWindows: own)
            await shoot(filter, aspect: CGFloat(display.width) / CGFloat(max(display.height, 1)), "display-\(display.displayID)")
        }
        var count = 0
        for window in content.windows where count < 24 {
            guard window.frame.width > 120, window.frame.height > 120,
                  let app = window.owningApplication,
                  app.bundleIdentifier != "com.apple.dock",
                  app.bundleIdentifier != "com.apple.WindowManager",
                  window.windowLayer == 0 else { continue }
            count += 1
            let filter = SCContentFilter(desktopIndependentWindow: window)
            await shoot(filter, aspect: window.frame.width / max(window.frame.height, 1), "window-\(window.windowID)")
        }
        return written
    }
}

// MARK: - The parent app

/// FinCut, which started this process: out of the way while it records,
/// and back in front when it stops.
enum Parent {
    static var app: NSRunningApplication? { NSRunningApplication(processIdentifier: getppid()) }
    static func hide() { app?.hide() }
    static func bringBack() {
        app?.unhide()
        app?.activate(options: [])
    }
}

// MARK: - Panels

/// A window of this process that floats over everything, never takes the
/// keyboard from what is being recorded, and is on every Space.
private func floatingPanel(_ frame: NSRect) -> NSPanel {
    let panel = NSPanel(
        contentRect: frame, styleMask: [.borderless, .nonactivatingPanel],
        backing: .buffered, defer: false)
    panel.isOpaque = false
    panel.backgroundColor = .clear
    panel.hasShadow = true
    panel.level = .statusBar
    panel.isMovableByWindowBackground = true
    panel.hidesOnDeactivate = false
    panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
    return panel
}

private func screen(for displayID: CGDirectDisplayID?) -> NSScreen? {
    NSScreen.screens.first {
        ($0.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value == displayID
    } ?? NSScreen.main ?? NSScreen.screens.first
}

private final class StopButton: NSButton {
    var onPress: (() -> Void)?
    override func mouseDown(with event: NSEvent) { onPress?() }
}

/// The bar at the top of the screen: a red dot, the time, the key that
/// stops, and Stop.
final class ControlBar {
    private let panel: NSPanel
    private let clock = NSTextField(labelWithString: "0:00")
    private var timer: Timer?
    private var began = Date()

    init(displayID: CGDirectDisplayID?, onStop: @escaping () -> Void) {
        let size = NSSize(width: 330, height: 46)
        let screen = screen(for: displayID)
        let area = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let frame = NSRect(
            x: area.midX - size.width / 2, y: area.maxY - size.height - 14,
            width: size.width, height: size.height)
        panel = floatingPanel(frame)

        let plate = NSVisualEffectView(frame: NSRect(origin: .zero, size: size))
        plate.material = .hudWindow
        plate.blendingMode = .behindWindow
        plate.state = .active
        plate.wantsLayer = true
        plate.layer?.cornerRadius = size.height / 2
        plate.layer?.masksToBounds = true

        let dot = NSView(frame: NSRect(x: 18, y: (size.height - 12) / 2, width: 12, height: 12))
        dot.wantsLayer = true
        dot.layer?.backgroundColor = NSColor.systemRed.cgColor
        dot.layer?.cornerRadius = 6
        let pulse = CABasicAnimation(keyPath: "opacity")
        pulse.fromValue = 1
        pulse.toValue = 0.25
        pulse.duration = 0.8
        pulse.autoreverses = true
        pulse.repeatCount = .infinity
        dot.layer?.add(pulse, forKey: "pulse")

        clock.font = .monospacedDigitSystemFont(ofSize: 16, weight: .semibold)
        clock.textColor = .white
        clock.frame = NSRect(x: 40, y: 13, width: 60, height: 20)

        let hint = NSTextField(labelWithString: "⌘⇧2 to stop")
        hint.font = .systemFont(ofSize: 13, weight: .medium)
        hint.textColor = NSColor.white.withAlphaComponent(0.7)
        hint.frame = NSRect(x: 104, y: 14, width: 110, height: 18)

        let stop = StopButton(frame: NSRect(x: size.width - 104, y: 8, width: 90, height: 30))
        stop.title = "Stop"
        stop.bezelStyle = .regularSquare
        stop.isBordered = false
        stop.wantsLayer = true
        stop.layer?.backgroundColor = NSColor.systemRed.cgColor
        stop.layer?.cornerRadius = 15
        stop.attributedTitle = NSAttributedString(
            string: "■  Stop",
            attributes: [.foregroundColor: NSColor.white, .font: NSFont.systemFont(ofSize: 13, weight: .semibold)])
        stop.onPress = onStop

        for view in [dot, clock, hint, stop] as [NSView] { plate.addSubview(view) }
        panel.contentView = plate
    }

    func show() {
        panel.orderFrontRegardless()
    }

    /// The clock runs from the first frame, not from the bar's arrival.
    func startClock() {
        began = Date()
        timer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
            guard let self else { return }
            let seconds = Int(Date().timeIntervalSince(self.began))
            self.clock.stringValue = String(format: "%d:%02d", seconds / 60, seconds % 60)
        }
    }

    func close() {
        timer?.invalidate()
        panel.orderOut(nil)
    }
}

/// The camera as a round bubble in the corner, live, to frame yourself by.
/// Draggable. The camera's own recording is what reaches the take.
final class CameraBubble {
    private let panel: NSPanel

    init(session: AVCaptureSession, displayID: CGDirectDisplayID?) {
        let side: CGFloat = 190
        let area = screen(for: displayID)?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        panel = floatingPanel(NSRect(x: area.minX + 28, y: area.minY + 28, width: side, height: side))

        let view = NSView(frame: NSRect(x: 0, y: 0, width: side, height: side))
        view.wantsLayer = true
        view.layer?.cornerRadius = side / 2
        view.layer?.masksToBounds = true
        view.layer?.borderWidth = 3
        view.layer?.borderColor = NSColor.white.withAlphaComponent(0.85).cgColor
        let preview = AVCaptureVideoPreviewLayer(session: session)
        preview.videoGravity = .resizeAspectFill
        preview.frame = view.bounds
        // Mirrored, as a person expects to see themselves; the recording
        // is not.
        if let connection = preview.connection, connection.isVideoMirroringSupported {
            connection.automaticallyAdjustsVideoMirroring = false
            connection.isVideoMirrored = true
        }
        view.layer?.addSublayer(preview)
        panel.contentView = view
    }

    func show() { panel.orderFrontRegardless() }
    func close() { panel.orderOut(nil) }
}

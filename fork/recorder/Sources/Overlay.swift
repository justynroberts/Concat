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

/// A pill-shaped button in the bar.
private final class BarButton: NSButton {
    var onPress: (() -> Void)?
    override func mouseDown(with event: NSEvent) { onPress?() }

    convenience init(_ title: String, primary: Bool, width: CGFloat, onPress: @escaping () -> Void) {
        self.init(frame: NSRect(x: 0, y: 0, width: width, height: 30))
        self.onPress = onPress
        isBordered = false
        wantsLayer = true
        layer?.cornerRadius = 15
        layer?.backgroundColor = primary ? NSColor.systemRed.cgColor : NSColor.white.withAlphaComponent(0.12).cgColor
        attributedTitle = NSAttributedString(
            string: title,
            attributes: [.foregroundColor: NSColor.white, .font: NSFont.systemFont(ofSize: 13, weight: .semibold)])
    }
}

/// DemoDog's control bar, natively. Two faces of one bar:
///
/// - **Ready**: "Arrange your screen, then start." with Start and Back.
///   Nothing is recorded yet; the person puts their windows where they want
///   them first.
/// - **Recording**: the red dot, the time, the camera as it is recorded,
///   Stop, Discard, and the key that stops from anywhere.
///
/// The camera's view is in the bar in both faces, so it can be framed
/// while getting ready.
final class ControlBar {
    private let panel: NSPanel
    private let plate: NSVisualEffectView
    private let clock = NSTextField(labelWithString: "00:00")
    private let readyText = NSTextField(labelWithString: "Arrange your screen, then start.")
    private let hint = NSTextField(labelWithString: "⌘⇧2")
    private let dot = NSView()
    private var cam: NSView?
    private var readyButtons: [NSView] = []
    private var runButtons: [NSView] = []
    private var timer: Timer?
    private var began = Date()
    private let height: CGFloat

    init(
        displayID: CGDirectDisplayID?, camera: AVCaptureSession?,
        onStart: @escaping () -> Void, onBack: @escaping () -> Void,
        onStop: @escaping () -> Void, onDiscard: @escaping () -> Void
    ) {
        height = camera == nil ? 54 : 88
        let width: CGFloat = camera == nil ? 480 : 600
        let area = screen(for: displayID)?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        panel = floatingPanel(NSRect(x: area.midX - width / 2, y: area.minY + 40, width: width, height: height))

        plate = NSVisualEffectView(frame: NSRect(x: 0, y: 0, width: width, height: height))
        plate.material = .hudWindow
        plate.blendingMode = .behindWindow
        plate.state = .active
        plate.wantsLayer = true
        plate.layer?.cornerRadius = 18
        plate.layer?.masksToBounds = true
        plate.layer?.borderWidth = 1
        plate.layer?.borderColor = NSColor.white.withAlphaComponent(0.14).cgColor

        var x: CGFloat = 16
        let mid = height / 2

        dot.frame = NSRect(x: x, y: mid - 7, width: 14, height: 14)
        dot.wantsLayer = true
        dot.layer?.cornerRadius = 7
        dot.layer?.backgroundColor = NSColor.systemRed.cgColor
        dot.layer?.borderWidth = 2
        dot.layer?.borderColor = NSColor.white.withAlphaComponent(0.25).cgColor
        x += 14 + 12

        clock.font = .monospacedDigitSystemFont(ofSize: 17, weight: .semibold)
        clock.textColor = .white
        clock.frame = NSRect(x: x, y: mid - 11, width: 78, height: 22)
        readyText.font = .systemFont(ofSize: 13, weight: .medium)
        readyText.textColor = NSColor.white.withAlphaComponent(0.7)
        readyText.frame = NSRect(x: x, y: mid - 9, width: 224, height: 18)

        // The camera, round, mirrored as a person expects to see themselves.
        if let camera {
            let side: CGFloat = 64
            let view = NSView(frame: NSRect(x: x + 232, y: mid - side / 2, width: side, height: side))
            view.wantsLayer = true
            view.layer?.cornerRadius = side / 2
            view.layer?.masksToBounds = true
            view.layer?.borderWidth = 1
            view.layer?.borderColor = NSColor.white.withAlphaComponent(0.25).cgColor
            view.layer?.backgroundColor = NSColor.white.withAlphaComponent(0.06).cgColor
            let preview = AVCaptureVideoPreviewLayer(session: camera)
            preview.videoGravity = .resizeAspectFill
            preview.frame = view.bounds
            if let connection = preview.connection, connection.isVideoMirroringSupported {
                connection.automaticallyAdjustsVideoMirroring = false
                connection.isVideoMirrored = true
            }
            view.layer?.addSublayer(preview)
            cam = view
        }

        // Right-aligned controls for each face.
        let start = BarButton("Start", primary: true, width: 78, onPress: onStart)
        let back = BarButton("Back", primary: false, width: 66, onPress: onBack)
        let stop = BarButton("■  Stop", primary: true, width: 84, onPress: onStop)
        let discard = BarButton("Discard", primary: false, width: 78, onPress: onDiscard)
        hint.font = .systemFont(ofSize: 11, weight: .medium)
        hint.textColor = NSColor.white.withAlphaComponent(0.55)
        hint.sizeToFit()

        var right = width - 16
        func place(_ view: NSView) {
            right -= view.frame.width
            view.frame.origin = NSPoint(x: right, y: mid - view.frame.height / 2)
            right -= 8
        }
        place(back)
        place(start)
        readyButtons = [start, back]
        right = width - 16
        place(hint)
        place(discard)
        place(stop)
        runButtons = [stop, discard, hint]

        for view in [dot, clock, readyText] + readyButtons + runButtons { plate.addSubview(view) }
        if let cam { plate.addSubview(cam) }
        panel.contentView = plate
        setReady(true)
    }

    private func setReady(_ ready: Bool) {
        readyText.isHidden = !ready
        clock.isHidden = ready
        for view in readyButtons { view.isHidden = !ready }
        for view in runButtons { view.isHidden = ready }
        dot.layer?.removeAllAnimations()
        if !ready {
            let pulse = CABasicAnimation(keyPath: "opacity")
            pulse.fromValue = 1
            pulse.toValue = 0.3
            pulse.duration = 0.8
            pulse.autoreverses = true
            pulse.repeatCount = .infinity
            dot.layer?.add(pulse, forKey: "pulse")
        }
    }

    func show() { panel.orderFrontRegardless() }

    /// Off the screen for the countdown: nothing but the count is over the
    /// screen as it goes.
    func hide() { panel.orderOut(nil) }

    /// The recording face, with the clock from the first frame.
    func recording() {
        setReady(false)
        panel.orderFrontRegardless()
        began = Date()
        timer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
            guard let self else { return }
            let seconds = Int(Date().timeIntervalSince(self.began))
            self.clock.stringValue = String(format: "%02d:%02d", seconds / 60, seconds % 60)
        }
    }

    func close() {
        timer?.invalidate()
        panel.orderOut(nil)
    }
}

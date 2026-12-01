// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts
//
// What FinCut's recorder has that DemoDog's helper left to its app: the
// camera and the microphone, the countdown over the screen about to be
// recorded, and the shortcut that ends a recording from anywhere.

import AVFoundation
import AppKit
import Foundation

// MARK: - Devices

/// The cameras and microphones a recording can use.
enum DeviceLister {
    static func cameras() -> [AVCaptureDevice] {
        AVCaptureDevice.DiscoverySession(
            deviceTypes: [.builtInWideAngleCamera, .external, .continuityCamera],
            mediaType: .video, position: .unspecified
        ).devices
    }

    static func microphones() -> [AVCaptureDevice] {
        AVCaptureDevice.DiscoverySession(
            deviceTypes: [.microphone, .external],
            mediaType: .audio, position: .unspecified
        ).devices
    }

    static func run() {
        let entry: (AVCaptureDevice) -> [String: Any] = { ["id": $0.uniqueID, "name": $0.localizedName] }
        emit([
            "event": "devices",
            "cameras": cameras().map(entry),
            "microphones": microphones().map(entry),
            "cameraAllowed": AVCaptureDevice.authorizationStatus(for: .video) == .authorized,
            "microphoneAllowed": AVCaptureDevice.authorizationStatus(for: .audio) == .authorized,
        ])
        exit(0)
    }
}

// MARK: - Camera and microphone

/// Records a camera, a microphone, or both into `camera.mov` beside the
/// screen's movie, and says in `camera.json` when on the wall clock its
/// first sample was: the one thing that lines it up with the screen.
final class CameraRecorder: NSObject, AVCaptureFileOutputRecordingDelegate {
    let session = AVCaptureSession()
    private let output = AVCaptureMovieFileOutput()
    private let dir: String
    private(set) var hasVideo = false
    private var hasAudio = false
    private var finished: (() -> Void)?

    init(dir: String) {
        self.dir = dir
    }

    /// Asks for what is needed, once, and waits for the answer.
    private static func allowed(_ type: AVMediaType) -> Bool {
        switch AVCaptureDevice.authorizationStatus(for: type) {
        case .authorized: return true
        case .notDetermined:
            let wait = DispatchSemaphore(value: 0)
            var granted = false
            AVCaptureDevice.requestAccess(for: type) { granted = $0; wait.signal() }
            wait.wait()
            return granted
        default: return false
        }
    }

    private static func pick(_ devices: [AVCaptureDevice], _ wanted: String, _ type: AVMediaType) -> AVCaptureDevice? {
        if wanted == "default" { return AVCaptureDevice.default(for: type) ?? devices.first }
        return devices.first { $0.uniqueID == wanted || $0.localizedName == wanted }
    }

    /// Sets up and runs the devices, so the bubble can show the camera
    /// before anything is recorded. Returns false, having said why, when
    /// neither a camera nor a microphone could be had.
    func prepare(camera: String?, microphone: String?) -> Bool {
        session.beginConfiguration()
        session.sessionPreset = .high
        if let camera, Self.allowed(.video),
           let device = Self.pick(DeviceLister.cameras(), camera, .video),
           let input = try? AVCaptureDeviceInput(device: device), session.canAddInput(input) {
            session.addInput(input)
            hasVideo = true
        } else if camera != nil {
            emit(["event": "note", "message": "the camera is not available, or not allowed"])
        }
        if let microphone, Self.allowed(.audio),
           let device = Self.pick(DeviceLister.microphones(), microphone, .audio),
           let input = try? AVCaptureDeviceInput(device: device), session.canAddInput(input) {
            session.addInput(input)
            hasAudio = true
        } else if microphone != nil {
            emit(["event": "note", "message": "the microphone is not available, or not allowed"])
        }
        guard hasVideo || hasAudio, session.canAddOutput(output) else {
            session.commitConfiguration()
            return false
        }
        session.addOutput(output)
        session.commitConfiguration()
        watch()
        session.startRunning()
        return true
    }

    /// A camera that errors or is taken by another app stops sending
    /// frames, and the bubble froze on the last one with nothing said.
    /// Start it again after an error; say so when it is interrupted, and
    /// pick up again when the interruption ends.
    private func watch() {
        let centre = NotificationCenter.default
        centre.addObserver(forName: AVCaptureSession.runtimeErrorNotification, object: session, queue: .main) { [weak self] note in
            guard let self else { return }
            let error = note.userInfo?[AVCaptureSessionErrorKey] as? NSError
            emit(["event": "note", "message": "the camera stopped (\(error?.localizedDescription ?? "unknown")); restarting it"])
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
                if !self.session.isRunning { self.session.startRunning() }
            }
        }
        centre.addObserver(forName: AVCaptureSession.wasInterruptedNotification, object: session, queue: .main) { _ in
            emit(["event": "note", "message": "the camera is in use by another app"])
        }
        centre.addObserver(forName: AVCaptureSession.interruptionEndedNotification, object: session, queue: .main) { [weak self] _ in
            guard let self else { return }
            if !self.session.isRunning { self.session.startRunning() }
        }
    }

    /// Starts writing `camera.mov`; `began` runs once the movie has really
    /// started, which is most of a second after it is asked for.
    func record(began: @escaping () -> Void) {
        self.began = began
        output.startRecording(to: URL(fileURLWithPath: dir + "/camera.mov"), recordingDelegate: self)
    }

    func fileOutput(_ output: AVCaptureFileOutput, didStartRecordingTo fileURL: URL, from connections: [AVCaptureConnection]) {
        writeJSON([
            "file": "camera.mov",
            "startWallClock": Date().timeIntervalSince1970,
            "startHost": hostSeconds(),
            "video": hasVideo,
            "audio": hasAudio,
        ], to: dir + "/camera.json")
        let began = self.began
        self.began = nil
        DispatchQueue.main.async { began?() }
    }

    func fileOutput(_ output: AVCaptureFileOutput, didFinishRecordingTo outputFileURL: URL, from connections: [AVCaptureConnection], error: Error?) {
        session.stopRunning()
        finished?()
        finished = nil
    }

    private var began: (() -> Void)?

    /// Ends the movie and waits until its file is whole.
    func stop() async {
        guard output.isRecording else { return }
        await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
            finished = { done.resume() }
            output.stopRecording()
        }
    }
}

// MARK: - Countdown

/// Three, two, one, over the screen about to be recorded, then nothing:
/// the window is gone before the first frame is asked for.
enum Countdown {
    static func run(seconds: Int, displayID: CGDirectDisplayID?, then: @escaping () -> Void) {
        guard seconds > 0 else { then(); return }
        let screen = NSScreen.screens.first {
            ($0.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value == displayID
        } ?? NSScreen.main ?? NSScreen.screens.first
        guard let screen else { then(); return }

        let side: CGFloat = 260
        let frame = NSRect(
            x: screen.frame.midX - side / 2, y: screen.frame.midY - side / 2, width: side, height: side)
        let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.isOpaque = false
        window.backgroundColor = .clear
        window.level = .screenSaver
        window.ignoresMouseEvents = true
        window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]

        let plate = NSVisualEffectView(frame: NSRect(x: 0, y: 0, width: side, height: side))
        plate.material = .hudWindow
        plate.blendingMode = .behindWindow
        plate.state = .active
        plate.wantsLayer = true
        plate.layer?.cornerRadius = side / 2
        plate.layer?.masksToBounds = true

        let digit = NSTextField(labelWithString: "\(seconds)")
        digit.font = .monospacedDigitSystemFont(ofSize: 150, weight: .bold)
        digit.textColor = .white
        digit.alignment = .center
        digit.frame = NSRect(x: 0, y: (side - 180) / 2, width: side, height: 180)
        plate.addSubview(digit)
        window.contentView = plate
        window.orderFrontRegardless()

        var left = seconds
        emit(["event": "countdown", "n": left])
        Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { timer in
            left -= 1
            if left <= 0 {
                timer.invalidate()
                window.orderOut(nil)
                // One turn of the loop, so the window is off the screen
                // before a frame of it can be captured.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.12) { then() }
                return
            }
            emit(["event": "countdown", "n": left])
            digit.stringValue = "\(left)"
        }
    }
}

// MARK: - Stop from anywhere

/// Command-Shift-2 ends the recording, wherever the keyboard is. Needs
/// Accessibility; without it the key is simply not heard, and Stop in
/// FinCut's window is how a recording ends.
enum StopKey {
    private static var monitor: Any?

    static func install(_ stop: @escaping () -> Void) {
        monitor = NSEvent.addGlobalMonitorForEvents(matching: .keyDown) { event in
            let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
            if mods == [.command, .shift], event.keyCode == 19 { stop() }
        }
    }
}

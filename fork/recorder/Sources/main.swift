// MIT License - Copyright (c) fintonlabs.com
//
// fincut-recorder — FinCut's screen capture, as a helper beside the app.
// DemoDog's recorder (github.com/justynroberts/demodog, native/Sources),
// less its speech commands: FinCut hears and translates in its own engine.
//
//   fincut-recorder list
//   fincut-recorder permissions [--request]
//   fincut-recorder devices
//   fincut-recorder focus --window <id>
//   fincut-recorder record --out <dir> [--display <id> | --window <id>]
//                          [--fps 60] [--cursor 0] [--audio 1] [--keys 0]
//                          [--max-width 3840] [--exclude-pids 1,2]
//                          [--camera <id|default>] [--mic <id|default>]
//                          [--countdown 3]
//
// Speaks JSON on stdout, one object per line. `record` runs until it reads
// "stop" on stdin or receives SIGINT/SIGTERM, then finalises the movie and
// writes meta.json alongside events.jsonl: a take.

import Foundation
import AppKit

let argv = Array(CommandLine.arguments.dropFirst())
let args = Args(argv)
let command = args.positional.first ?? "help"

// A CLI that uses AppKit still needs an initialised NSApplication for global
// event monitors and NSCursor to work. `.prohibited` keeps it off the Dock.
//
// Except with a countdown: a process that cannot come forward cannot put a
// window up, and the countdown is one. An accessory has no Dock icon either.
let app = NSApplication.shared
app.setActivationPolicy(command == "record" && (args.int("countdown") ?? 0) > 0 ? .accessory : .prohibited)

/// One-shot commands talk to `replayd`, which can wedge. A process that hangs
/// there keeps a capture connection open and poisons every later attempt to
/// start a stream, so never let one linger.
func startWatchdog(seconds: Double, label: String) {
    let timer = DispatchSource.makeTimerSource(queue: .global())
    timer.schedule(deadline: .now() + seconds)
    timer.setEventHandler {
        emit(["event": "error", "code": "timeout", "message": "\(label) timed out"])
        exit(3)
    }
    timer.resume()
    signalWatchdogs.append(timer)
}

switch command {
case "list":
    startWatchdog(seconds: 8, label: "list")
    Task { await SourceLister.run() }
    RunLoop.main.run()

case "devices":
    DeviceLister.run()

case "focus":
    startWatchdog(seconds: 8, label: "focus")
    Task { await WindowFocus.run(windowID: CGWindowID(args.int("window") ?? 0)) }
    RunLoop.main.run()

case "permissions":
    startWatchdog(seconds: 8, label: "permissions")
    Permissions.check(requesting: args.bool("request", default: false))

case "record":
    guard let outputDir = args.string("out") else {
        fail("--out <dir> is required")
    }

    let options = CaptureSession.Options(
        outputDir: outputDir,
        fps: args.int("fps") ?? 60,
        // Default OFF. The whole point is to re-draw the cursor ourselves.
        showsCursor: args.bool("cursor", default: false),
        captureSystemAudio: args.bool("audio", default: true),
        trackKeys: args.bool("keys", default: false),
        displayID: args.int("display").map { CGDirectDisplayID($0) },
        windowID: args.int("window").map { CGWindowID($0) },
        expectApp: args.string("expect-app"),
        cropRect: nil,
        maxPixelWidth: args.int("max-width"),
        excludePids: (args.string("exclude-pids") ?? "")
            .split(separator: ",")
            .compactMap { pid_t($0) }
    )

    let session = CaptureSession(options: options)

    // A camera, a microphone, or both, into a movie of their own beside the
    // screen's. Ended first, so its file is whole before the take is.
    var camera: CameraRecorder?
    var stopping = false
    func stopAll() {
        guard !stopping else { return }
        stopping = true
        Task {
            await camera?.stop()
            await session.finish()
        }
    }

    // Signals are delivered on a dispatch source rather than a C handler so we
    // can run the async teardown that flushes the movie header.
    for sig in [SIGINT, SIGTERM] {
        signal(sig, SIG_IGN)
        let source = DispatchSource.makeSignalSource(signal: sig, queue: .main)
        source.setEventHandler { stopAll() }
        source.resume()
        signalSources.append(source)
    }

    // "stop" on stdin is the primary control channel; a closed stdin means
    // the app went away, and a stray recorder must not keep the capture grant.
    DispatchQueue.global(qos: .utility).async {
        while let line = readLine(strippingNewline: true) {
            if line == "stop" || line == "quit" {
                DispatchQueue.main.async { stopAll() }
                return
            }
        }
        DispatchQueue.main.async { stopAll() }
    }
    StopKey.install { DispatchQueue.main.async { stopAll() } }

    Countdown.run(seconds: args.int("countdown") ?? 0, displayID: options.displayID) {
        if args.string("camera") != nil || args.string("mic") != nil {
            let recorder = CameraRecorder(dir: outputDir)
            try? FileManager.default.createDirectory(atPath: outputDir, withIntermediateDirectories: true)
            if recorder.start(camera: args.string("camera"), microphone: args.string("mic")) {
                camera = recorder
            }
        }
        Task { await session.start() }
    }
    RunLoop.main.run()

default:
    emit([
        "event": "help",
        "commands": ["list", "devices", "permissions", "focus", "record"],
        "usage": "fincut-recorder record --out <dir> [--display <id>|--window <id>] [--fps 60] [--cursor 0] [--audio 1] [--keys 0]",
    ])
    exit(command == "help" ? 0 : 1)
}

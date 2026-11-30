// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts

//! Recording the screen: the helper that does it, and one recording at a
//! time.
//!
//! The capture itself is not in this process. `fincut-recorder`
//! (`fork/recorder`, DemoDog's recorder) is a small program beside the
//! app's own that speaks JSON lines: asked to `record`, it writes a take -
//! a `screen.mp4` with no pointer in it, the pointer and the clicks in
//! `events.jsonl`, and the picture's geometry in `meta.json` - until it is
//! told `stop` on its standard input, or that input closes. So a recording
//! cannot outlive the app that began it, and what the screen-capture
//! frameworks do when they wedge is the helper's to die of, not the
//! editor's.
//!
//! macOS asks the person for Screen Recording once, for the app the
//! helper was started by. Until it is given, [`Recording::start`] fails
//! with the helper's own words.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use serde_json::Value;

/// The helper's file name.
const HELPER: &str = "fincut-recorder";
/// How long the helper has to say a recording began, or ended.
const PATIENCE: Duration = Duration::from_secs(20);

/// Where the helper is: `FINCUT_RECORDER` when it names a file, or the
/// file beside this program.
pub fn recorder() -> Result<PathBuf, String> {
    if let Some(named) = std::env::var_os("FINCUT_RECORDER").map(PathBuf::from)
        && named.is_file()
    {
        return Ok(named);
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(HELPER)));
    match beside {
        Some(path) if path.is_file() => Ok(path),
        _ => Err(format!(
            "this build has no screen recorder: {HELPER} is not beside the app, and FINCUT_RECORDER names no file"
        )),
    }
}

/// The first line of the helper's output that is the event asked for; an
/// `error` event is the error.
fn event_in(output: &str, wanted: &str) -> Result<Value, String> {
    for line in output.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        match event.get("event").and_then(Value::as_str) {
            Some(name) if name == wanted => return Ok(event),
            Some("error") => return Err(said(&event)),
            _ => {}
        }
    }
    Err(format!("the recorder did not answer ({wanted})"))
}

fn said(event: &Value) -> String {
    event
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("the recorder failed")
        .to_owned()
}

fn run(arguments: &[&str], wanted: &str) -> Result<Value, String> {
    let output = Command::new(recorder()?)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("the recorder did not start: {error}"))?;
    event_in(&String::from_utf8_lossy(&output.stdout), wanted)
}

/// A picture of each display and window, written into `dir` and named
/// `prefix-display-<id>.png` or `prefix-window-<id>.png`: the paths, by
/// `display-<id>` or `window-<id>`.
pub fn thumbnails(dir: &Path, prefix: &str) -> Result<Value, String> {
    let dir = dir.to_string_lossy();
    run(
        &[
            "thumbs", "--dir", &dir, "--prefix", prefix, "--width", "360",
        ],
        "thumbs",
    )
    .map(|said| said["thumbs"].clone())
}

/// What can be recorded: the displays and the windows, as the helper
/// lists them.
pub fn sources() -> Result<Value, String> {
    run(&["list"], "sources")
}

/// The cameras and microphones a recording can use, and whether each kind
/// has been allowed.
pub fn devices() -> Result<Value, String> {
    run(&["devices"], "devices")
}

/// Whether Screen Recording has been given, asking for it when `request`.
pub fn permissions(request: bool) -> Result<Value, String> {
    if request {
        run(&["permissions", "--request", "1"], "permissions")
    } else {
        run(&["permissions"], "permissions")
    }
}

/// What to record, and how.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// A display's id; the main display when neither this nor a window is
    /// given.
    pub display: Option<u32>,
    /// A window's id, in place of a display.
    pub window: Option<u32>,
    /// Frames a second; 60 when absent.
    pub fps: Option<u32>,
    /// Whether the system's sound is recorded; it is when absent.
    pub audio: Option<bool>,
    /// The widest the picture is kept, in pixels; its own width when absent.
    pub max_width: Option<u32>,
    /// Processes whose windows are left out of the picture: the editor's own.
    pub exclude: Vec<u32>,
    /// A camera recorded beside the screen, by its id or "default".
    pub camera: Option<String>,
    /// A microphone recorded with it, by its id or "default".
    pub microphone: Option<String>,
    /// Seconds counted down over the screen before the first frame.
    pub countdown: Option<u32>,
}

/// A recording that is running.
pub struct Recording {
    child: Child,
    stdin: Option<ChildStdin>,
    events: Receiver<Value>,
    folder: PathBuf,
    /// What the helper said when it stopped, heard before anyone asked.
    ended: Option<Value>,
}

impl Recording {
    /// Starts a recording into `folder`, which is made. Returns once the
    /// helper says it is ready - its bar up, waiting for Start - or, with
    /// no bar, that the first frame is on its way.
    pub fn start(folder: &Path, options: &Options) -> Result<(Recording, Value), String> {
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("could not make {}: {error}", folder.display()))?;
        let mut command = Command::new(recorder()?);
        command.arg("record").arg("--out").arg(folder);
        {
            let mut number = |flag: &str, value: Option<u32>| {
                if let Some(value) = value {
                    command.arg(flag).arg(value.to_string());
                }
            };
            number("--display", options.display);
            number("--window", options.window);
            number("--fps", options.fps);
            number("--max-width", options.max_width);
            number("--countdown", options.countdown);
        }
        if let Some(camera) = &options.camera {
            command.arg("--camera").arg(camera);
        }
        if let Some(microphone) = &options.microphone {
            command.arg("--mic").arg(microphone);
        }
        if let Some(audio) = options.audio {
            command.arg("--audio").arg(if audio { "1" } else { "0" });
        }
        if !options.exclude.is_empty() {
            let pids: Vec<String> = options.exclude.iter().map(u32::to_string).collect();
            command.arg("--exclude-pids").arg(pids.join(","));
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("the recorder did not start: {error}"))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().ok_or("the recorder has no output")?;
        let (sender, events) = channel();
        std::thread::Builder::new()
            .name("fincut recorder output".to_owned())
            .spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if let Ok(event) = serde_json::from_str::<Value>(line.trim())
                        && sender.send(event).is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(|error| format!("could not listen to the recorder: {error}"))?;
        let mut recording = Recording {
            child,
            stdin,
            events,
            folder: folder.to_owned(),
            ended: None,
        };
        match recording.wait_for("ready|started") {
            Ok(started) => {
                log::info!("capture: recording into {}", folder.display());
                Ok((recording, started))
            }
            Err(error) => {
                recording.kill();
                Err(error)
            }
        }
    }

    /// The folder the take is being written into.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Whether the recording has ended on its own - its Stop pressed, or
    /// its key - without waiting. Called often; costs nothing.
    pub fn ended(&mut self) -> bool {
        if self.ended.is_some() {
            return true;
        }
        while let Ok(event) = self.events.try_recv() {
            // Stopped (a take), cancelled (Back, before anything was
            // recorded) or discarded (the take thrown away).
            if matches!(
                event.get("event").and_then(Value::as_str),
                Some("stopped" | "cancelled" | "discarded")
            ) {
                self.ended = Some(event);
                return true;
            }
        }
        false
    }

    fn wait_for(&mut self, wanted: &str) -> Result<Value, String> {
        loop {
            match self.events.recv_timeout(PATIENCE) {
                Ok(event) => match event.get("event").and_then(Value::as_str) {
                    Some(name) if wanted.split('|').any(|one| one == name) => return Ok(event),
                    Some("error") => return Err(said(&event)),
                    _ => {}
                },
                Err(RecvTimeoutError::Timeout) => {
                    return Err(format!(
                        "the recorder said nothing for {} s",
                        PATIENCE.as_secs()
                    ));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("the recorder stopped without a word".to_owned());
                }
            }
        }
    }

    fn kill(&mut self) {
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Stops the recording and waits for the take to be whole: the movie
    /// finalised and `meta.json` written. Returns what the helper said of it.
    pub fn stop(mut self) -> Result<Value, String> {
        if let Some(ended) = self.ended.take() {
            self.stdin = None;
            let _ = self.child.wait();
            log::info!(
                "capture: stopped from the recorder, {}",
                self.folder.display()
            );
            return Ok(ended);
        }
        if let Some(mut stdin) = self.stdin.take() {
            let _ = stdin.write_all(b"stop\n");
            let _ = stdin.flush();
        }
        let stopped = self.wait_for("stopped|cancelled|discarded");
        let _ = self.child.wait();
        if stopped.is_err() {
            self.kill();
        }
        log::info!("capture: stopped, {}", self.folder.display());
        stopped
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // A recording nobody stopped is ended rather than left holding the
        // screen: closing its input is the helper's cue to finish.
        self.stdin = None;
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helpers_answer_is_the_event_asked_for_or_its_error() {
        let listed =
            "{\"event\":\"note\"}\nnot json\n{\"event\":\"sources\",\"displays\":[{\"id\":1}]}\n";
        assert_eq!(event_in(listed, "sources").unwrap()["displays"][0]["id"], 1);
        let refused = "{\"event\":\"error\",\"code\":\"permission\",\"message\":\"Screen Recording is off\"}\n";
        assert_eq!(
            event_in(refused, "sources").unwrap_err(),
            "Screen Recording is off"
        );
        assert!(
            event_in("", "sources")
                .unwrap_err()
                .contains("did not answer")
        );
    }
}

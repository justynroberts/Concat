// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts

//! Recording the screen, and a take laid out on a timeline.
//!
//! The capture is `concat-host`'s (a helper process, one recording at a
//! time) and the plan is `concat-take`'s (where the camera and the pointer
//! are at every instant). What is here is the join: a take becomes edit
//! commands, the same ones any caller sends, so what lands on the timeline
//! is ordinary clips and keys and every one of them can be undone.

use std::path::{Path, PathBuf};

use concat_host::capture::{self, Options, Recording};
use serde_json::{Value, json};

use crate::message::ApiError;
use crate::{Api, Command, EditorView};

/// The pointer's picture: an arrow whose tip is the picture's centre,
/// since a clip is placed by its centre.
const POINTER: &[u8] = include_bytes!("pointer.png");
/// Keys are applied this many to an edit, so no one edit is unbounded.
const KEYS_AN_EDIT: usize = 400;
/// The ring at a click: its colour, how long it shows, and its width at
/// no zoom as a share of the frame's height.
const RING: (&str, f64, f64) = ("#ffb340", 0.45, 0.05);

fn command(value: Value) -> Result<Command, ApiError> {
    serde_json::from_value(value)
        .map_err(|error| ApiError::failed(format!("a take's edit did not read: {error}")))
}

/// A folder for a take nobody named a place for: under Movies, by the time.
fn default_folder() -> Result<PathBuf, ApiError> {
    let home = std::env::home_dir().ok_or_else(|| ApiError::failed("there is no home folder"))?;
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    Ok(home
        .join("Movies")
        .join("FinCut")
        .join("takes")
        .join(format!("take-{seconds}")))
}

impl Api {
    /// [`crate::Request::CaptureSources`].
    pub fn capture_sources(&self) -> Result<Value, ApiError> {
        let mut sources = capture::sources().map_err(ApiError::failed)?;
        // Whether recording is allowed is part of what can be recorded.
        if let (Some(fields), Ok(allowed)) = (sources.as_object_mut(), capture::permissions(false))
        {
            fields.insert(
                "screenRecording".to_owned(),
                allowed["screenRecording"].clone(),
            );
            fields.insert("recording".to_owned(), json!(self.recording.is_some()));
        }
        // And what can be recorded beside it.
        if let (Some(fields), Ok(devices)) = (sources.as_object_mut(), capture::devices()) {
            for name in [
                "cameras",
                "microphones",
                "cameraAllowed",
                "microphoneAllowed",
            ] {
                fields.insert(name.to_owned(), devices[name].clone());
            }
        }
        Ok(sources)
    }

    /// [`crate::Request::CaptureStart`].
    pub fn capture_start(
        &mut self,
        output: Option<String>,
        options: Options,
    ) -> Result<Value, ApiError> {
        if self.recording.is_some() {
            return Err(ApiError::new(
                crate::ErrorCode::Busy,
                "a recording is already running: stop it first",
            ));
        }
        let folder = match output {
            Some(named) => PathBuf::from(named),
            None => default_folder()?,
        };
        self.writable(&folder.to_string_lossy())?;
        let (recording, mut started) =
            Recording::start(&folder, &options).map_err(ApiError::failed)?;
        self.recording = Some(recording);
        started["take"] = json!(folder.to_string_lossy());
        Ok(started)
    }

    /// [`crate::Request::CaptureStop`].
    pub fn capture_stop(&mut self) -> Result<Value, ApiError> {
        let recording = self
            .recording
            .take()
            .ok_or_else(|| ApiError::invalid("no recording is running"))?;
        let folder = recording.folder().to_owned();
        let mut stopped = recording.stop().map_err(ApiError::failed)?;
        stopped["take"] = json!(folder.to_string_lossy());
        Ok(stopped)
    }

    /// The id the last edit made, or a failure naming what should have
    /// been made.
    fn made(view: &EditorView, what: &str) -> Result<String, ApiError> {
        view.created_id
            .clone()
            .ok_or_else(|| ApiError::failed(format!("the take's {what} was not made")))
    }

    /// [`crate::Request::TakeImport`].
    pub fn import_take(&mut self, path: &str, take: &str) -> Result<EditorView, ApiError> {
        let folder = Path::new(take);
        let screen = folder.join("screen.mp4");
        if !screen.is_file() {
            return Err(ApiError::invalid(format!(
                "{take} is not a take: it has no screen.mp4"
            )));
        }

        // The frame the take is planned for is the open timeline's.
        let before = serde_json::to_value(crate::view_of(self.session(path)?, None))
            .map_err(|error| ApiError::failed(format!("the project did not encode: {error}")))?;
        let showing = before
            .pointer("/project/view/showing")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let frame = |side: &str| {
            before
                .pointer(&format!("/project/sequences/{showing}/frame/{side}"))
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
        };
        let (Some(width), Some(height)) = (frame("width"), frame("height")) else {
            return Err(ApiError::failed("the project's timeline has no frame"));
        };
        let plan = concat_take::plan(folder, width, height).map_err(ApiError::invalid)?;

        // The screen, from the timeline's start.
        let media = Self::made(&self.import(path, &screen.to_string_lossy())?, "screen")?;
        let placed = self.apply(
            path,
            command(json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": 0.0 }))?,
        )?;
        let screen_clip = Self::made(&placed, "screen clip")?;

        // The pointer: a picture kept with the project, on a lane of its
        // own above the screen, for as long as the take runs.
        let kept = Path::new(self.session(path)?.path()).join("media");
        std::fs::create_dir_all(&kept)
            .and_then(|()| std::fs::write(kept.join("pointer.png"), POINTER))
            .map_err(|error| {
                ApiError::failed(format!("could not keep the pointer's picture: {error}"))
            })?;
        let pointer_media = Self::made(
            &self.import(path, &kept.join("pointer.png").to_string_lossy())?,
            "pointer",
        )?;
        let pointer_clip = Self::made(
            &self.apply(
                path,
                command(
                    json!({ "op": "addClipAtFirstFree", "mediaId": pointer_media, "start": 0.0 }),
                )?,
            )?,
            "pointer clip",
        )?;
        let moved = self.apply(
            path,
            command(json!({
                "op": "moveClipsToNewTrack",
                "moves": [{ "clipId": pointer_clip, "start": 0.0 }],
            }))?,
        )?;
        let have = serde_json::to_value(&moved)
            .ok()
            .and_then(|view| {
                view.pointer(&format!("/project/items/{pointer_clip}/len"))
                    .and_then(Value::as_f64)
            })
            .map_or(plan.duration, |ticks| ticks / 705_600_000.0);
        if (have - plan.duration).abs() > 0.01 {
            self.apply(
                path,
                command(json!({
                    "op": "trimClip", "clipId": pointer_clip, "edge": "end",
                    "delta": plan.duration - have, "ripple": false,
                }))?,
            )?;
        }
        self.apply(
            path,
            command(json!({ "op": "updateClip", "clipId": pointer_clip, "patch": { "name": "Pointer" } }))?,
        )?;

        // Every key, a few hundred to an edit.
        let series: [(&str, &str, &[concat_take::Key]); 7] = [
            (&screen_clip, "scale", &plan.screen_scale),
            (&screen_clip, "offsetX", &plan.screen_x),
            (&screen_clip, "offsetY", &plan.screen_y),
            (&pointer_clip, "offsetX", &plan.pointer_x),
            (&pointer_clip, "offsetY", &plan.pointer_y),
            (&pointer_clip, "scale", &plan.pointer_scale),
            (&pointer_clip, "opacity", &plan.pointer_opacity),
        ];
        let mut keys = Vec::new();
        for (clip, property, values) in series {
            for &(at, value) in values {
                keys.push(json!({
                    "op": "setClipKey", "clipId": clip, "property": property,
                    "at": at, "value": value, "ease": [0.0, 0.0, 1.0, 1.0],
                }));
            }
        }
        let mut last = moved;
        for batch in keys.chunks(KEYS_AN_EDIT) {
            last = self.apply(path, command(json!({ "op": "batch", "commands": batch }))?)?;
        }

        // The camera, when one was recorded: a round picture in the corner,
        // from the instant its first sample was. A microphone alone is the
        // same file with no picture, and lands as sound.
        let camera = folder.join("camera.mov");
        if camera.is_file() {
            let read = |file: &str| {
                std::fs::read_to_string(folder.join(file))
                    .ok()
                    .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                    .unwrap_or(Value::Null)
            };
            let (about, meta) = (read("camera.json"), read("meta.json"));
            let offset = match (about["startHost"].as_f64(), meta["firstFrameHost"].as_f64()) {
                (Some(began), Some(first)) => (began - first).max(0.0),
                _ => 0.0,
            };
            let media = Self::made(&self.import(path, &camera.to_string_lossy())?, "camera")?;
            let clip = Self::made(
                &self.apply(
                    path,
                    command(
                        json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": offset }),
                    )?,
                )?,
                "camera clip",
            )?;
            if about["video"].as_bool().unwrap_or(false) {
                // Over the screen, whatever lane was free.
                self.apply(
                    path,
                    command(json!({
                        "op": "moveClipsToNewTrack",
                        "moves": [{ "clipId": clip, "start": offset }],
                    }))?,
                )?;
                last = self.apply(
                    path,
                    command(json!({ "op": "batch", "commands": [
                        { "op": "setClipTransform", "clipId": clip, "scale": 0.3, "offsetX": -0.39, "offsetY": 0.32 },
                        { "op": "updateClip", "clipId": clip, "patch": { "name": "Camera" } },
                    ] }))?,
                )?;
                // Round, if the mask is taken; a rectangle in the corner is
                // still a camera in the corner.
                let round = command(
                    json!({ "op": "updateClip", "clipId": clip, "patch": { "masks": [{
                    "source": { "kind": "shape", "shape": "circle", "width": 1.0, "height": 1.0, "roundness": 0.0 },
                    "mode": "add", "x": 0.0, "y": 0.0, "rotation": 0.0, "scale": 1.0,
                    "feather": 0.0, "expand": 0.0, "opacity": 1.0, "invert": false,
                }] } }),
                );
                if let Ok(round) = round
                    && let Ok(view) = self.apply(path, round)
                {
                    last = view;
                }
            }
        }

        // A ring at each click, where the click lands in the frame then.
        let (colour, seconds, size) = RING;
        for ring in &plan.rings {
            let start = ring.time.min((plan.duration - seconds).max(0.0));
            let made = self.apply(
                path,
                command(json!({
                    "op": "addShapeClip", "start": start, "duration": seconds, "name": "Click",
                    "above": true,
                    "style": {
                        "kind": "circle", "width": size * ring.zoom, "fill": "",
                        "stroke": colour, "strokeWidth": 0.006,
                    },
                }))?,
            )?;
            let clip = Self::made(&made, "click ring")?;
            last = self.apply(
                path,
                command(json!({ "op": "batch", "commands": [
                    { "op": "setClipTransform", "clipId": clip, "offsetX": ring.x, "offsetY": ring.y },
                    { "op": "updateClip", "clipId": clip, "patch": { "motion": {
                        "in": { "kind": "pop", "seconds": 0.18 },
                        "out": { "kind": "fade", "seconds": 0.25 },
                    } } },
                ] }))?,
            )?;
        }
        Ok(last)
    }
}

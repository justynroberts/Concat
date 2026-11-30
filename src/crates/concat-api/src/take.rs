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

        // The screen, from the timeline's start.
        let media = Self::made(&self.import(path, &screen.to_string_lossy())?, "screen")?;
        let placed = self.apply(
            path,
            command(json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": 0.0 }))?,
        )?;
        let screen_clip = Self::made(&placed, "screen clip")?;

        self.apply(
            path,
            command(
                json!({ "op": "updateClip", "clipId": screen_clip, "patch": { "name": "Screen" } }),
            )?,
        )?;

        // The camera, when one was recorded: from the instant its first
        // sample was. A microphone alone is the same file with no picture,
        // and lands as sound.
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
                self.apply(
                    path,
                    command(json!({ "op": "moveClipsToNewTrack", "moves": [{ "clipId": clip, "start": offset }] }))?,
                )?;
                self.apply(
                    path,
                    command(json!({ "op": "updateClip", "clipId": clip, "patch": { "name": "Camera" } }))?,
                )?;
            }
        }

        // Then the look - zooms, pointer, rings, frame, background, camera -
        // from the style, kept beside the project so it can be changed.
        let file = crate::style::TakeFile {
            take: take.to_owned(),
            style: crate::style::TakeStyle::default(),
        };
        let mut editor = ApiEditor { api: self, path };
        crate::style::restyle(&mut editor, folder, &file.style).map_err(ApiError::failed)?;
        let project = crate::style::Editor::folder(&editor);
        crate::style::write(&project, &file).map_err(ApiError::failed)?;
        let last = crate::view_of(self.session(path)?, None);
        Ok(last)
    }
}

/// The API's open project as a [`crate::style::Editor`].
struct ApiEditor<'a> {
    api: &'a mut Api,
    path: &'a str,
}

impl crate::style::Editor for ApiEditor<'_> {
    fn model(&self) -> concat_doc::model::Model {
        self.api
            .session(self.path)
            .map(|session| (*session.document()).clone())
            .unwrap_or_default()
    }

    fn folder(&self) -> PathBuf {
        self.api
            .session(self.path)
            .map(|session| PathBuf::from(session.path()))
            .unwrap_or_default()
    }

    fn apply(&mut self, wire: Value) -> Result<Option<String>, String> {
        let view = self
            .api
            .apply(self.path, command(wire).map_err(|error| error.message)?)
            .map_err(|error| error.message)?;
        Ok(view.created_id)
    }

    fn import(&mut self, file: &Path) -> Result<String, String> {
        let view = self
            .api
            .import(self.path, &file.to_string_lossy())
            .map_err(|error| error.message)?;
        view.created_id
            .ok_or_else(|| "the file was not added".to_owned())
    }
}

impl Api {
    /// [`crate::Request::TakeAnnotate`].
    pub fn take_annotate(
        &mut self,
        path: &str,
        kind: &str,
        at: f64,
    ) -> Result<EditorView, ApiError> {
        let mut editor = ApiEditor { api: self, path };
        let made = crate::style::annotate(&mut editor, kind, at).map_err(ApiError::invalid)?;
        let mut view = crate::view_of(self.session(path)?, None);
        view.created_id = made;
        Ok(view)
    }

    /// [`crate::Request::TakeStyle`]: the recording laid out again in a
    /// new style, kept for next time. Without a style, the one it has.
    pub fn take_style(
        &mut self,
        path: &str,
        style: Option<crate::style::TakeStyle>,
    ) -> Result<EditorView, ApiError> {
        let folder = PathBuf::from(self.session(path)?.path());
        let mut file = crate::style::read(&folder)
            .or_else(|| crate::style::infer(&self.session(path).ok()?.document()))
            .ok_or_else(|| ApiError::invalid("this project was not made from a recording"))?;
        if let Some(style) = style {
            file.style = style;
        }
        let take = PathBuf::from(&file.take);
        let mut editor = ApiEditor { api: self, path };
        crate::style::restyle(&mut editor, &take, &file.style).map_err(ApiError::failed)?;
        crate::style::write(&folder, &file).map_err(ApiError::failed)?;
        Ok(crate::view_of(self.session(path)?, None))
    }
}

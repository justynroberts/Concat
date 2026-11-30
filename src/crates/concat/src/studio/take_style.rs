// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts
//! A recording's look, laid out on the open project: the window's side of
//! `concat_api::style`, which does the work for the window and the API alike.

use std::path::{Path, PathBuf};

use concat_api::style::{self, Editor, TakeStyle};
use serde_json::Value;

use super::*;

/// The open project as something wire commands are applied to, every
/// change folded into one undo step.
struct Window<'a> {
    studio: &'a mut Studio,
}

impl Editor for Window<'_> {
    fn model(&self) -> concat_doc::model::Model {
        self.studio.committed().clone()
    }

    fn folder(&self) -> PathBuf {
        self.studio
            .session
            .as_ref()
            .map(|session| PathBuf::from(session.path()))
            .unwrap_or_default()
    }

    fn apply(&mut self, wire: Value) -> Result<Option<String>, String> {
        let command: concat_api::Command = serde_json::from_value(wire)
            .map_err(|error| format!("a style's edit did not read: {error}"))?;
        let model = self.model();
        let command = concat_api::wire::to_doc(&model, &command)?;
        Ok(self
            .studio
            .apply_within("Recording style", command)
            .map(|id| id.to_string()))
    }

    fn import(&mut self, file: &Path) -> Result<String, String> {
        let media = concat_host::media::probe(&file.to_string_lossy())?.to_new_media();
        self.studio
            .apply_within("Recording style", Command::AddMedia { media })
            .map(|id| id.to_string())
            .ok_or_else(|| format!("{} was not added", file.display()))
    }
}

impl Studio {
    /// The take this project was made from, and its style: `None` for a
    /// project that is not a recording.
    pub fn take_file(&self) -> Option<style::TakeFile> {
        let session = self.session.as_ref()?;
        style::read(Path::new(session.path())).or_else(|| style::infer(self.committed()))
    }

    /// Lays the recording out again in `look`, as one undo step, and keeps
    /// the look for next time.
    pub fn restyle_take(&mut self, look: TakeStyle) -> Result<(), String> {
        let mut file = self
            .take_file()
            .ok_or("this project was not made from a recording")?;
        file.style = look;
        style::restyle(&mut Window { studio: self }, &mut file)?;
        self.flush_commit();
        let folder = self
            .session
            .as_ref()
            .map(|session| PathBuf::from(session.path()))
            .unwrap_or_default();
        style::write(&folder, &file)
    }

    /// A recording added to the open project, after what it holds, and
    /// every recording laid out again in the project's style: one undo step.
    pub fn append_take(&mut self, take: &Path) -> Result<(), String> {
        style::append(&mut Window { studio: self }, take)?;
        self.flush_commit();
        Ok(())
    }

    /// One of DemoDog's annotations at the playhead, selected so it can be
    /// moved and sized in the preview at once.
    pub fn annotate_take(&mut self, kind: &str) -> Result<(), String> {
        let at = f64::from(self.playhead);
        style::annotate(&mut Window { studio: self }, kind, at)?;
        self.flush_commit();
        Ok(())
    }

    /// The clip whose sound a recording's captions are heard from: the
    /// camera's, which carries the microphone, or else the screen's.
    pub fn take_voice_clip(&self) -> Option<String> {
        let model = self.committed();
        let named = |wanted: &[&str]| {
            model
                .items
                .iter()
                .find(|(_, item)| wanted.contains(&item.name.as_str()))
                .map(|(id, _)| id.to_string())
        };
        named(&["Camera"]).or_else(|| named(&["Screen", "screen.mp4"]))
    }
}

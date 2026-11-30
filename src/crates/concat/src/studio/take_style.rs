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

/// The specialist lanes: what a recording's own clips are called, and the
/// background under it. A lane holding one of these holds only that kind.
const SPECIALIST: [&str; 6] = ["Screen", "Camera", "Pointer", "Click", "Zoom", "Background"];

/// A specialist clip's kind and number: "Camera 2" is ("Camera", 2).
pub(crate) fn recording_kind(name: &str) -> Option<(&'static str, u32)> {
    if name == "screen.mp4" {
        return Some(("Screen", 1));
    }
    SPECIALIST.iter().find_map(|kind| {
        if name == *kind {
            return Some((*kind, 1));
        }
        let number = name.strip_prefix(kind)?.strip_prefix(' ')?.parse::<u32>().ok()?;
        Some((*kind, number))
    })
}

/// What a lane is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LaneKind {
    /// Nothing on it: anything may go there.
    Empty,
    /// Titles, footage, shapes, effects: anything that is not specialist.
    General,
    /// One kind of a recording's clips, or the background.
    Special(&'static str),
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

    /// Every clip of the recording `id` is part of, when it is one of a
    /// recording's own (its screen, camera, pointer, rings or zooms): those
    /// of the same recording that lie over the same stretch of its screen,
    /// so a pasted copy is a recording of its own. `None` for any other clip.
    pub fn recording_group(&self, id: &str) -> Option<Vec<String>> {
        let model = self.committed();
        let family = |name: &str| recording_kind(name).filter(|(kind, _)| *kind != "Background");
        let (_, pressed) = model.items.iter().find(|(each, _)| each.to_string() == id)?;
        let (_, number) = family(&pressed.name)?;
        let span = |item: &Item| (doc_view::start_s(item), doc_view::start_s(item) + doc_view::len_s(item));
        let (pressed_start, pressed_end) = span(pressed);
        // The screen clip it goes with: the one of its number it overlaps
        // most, or lies nearest.
        let screens: Vec<(f64, f64)> = model
            .items
            .iter()
            .filter(|(_, item)| family(&item.name) == Some(("Screen", number)))
            .map(|(_, item)| span(item))
            .collect();
        let overlap = |(start, end): (f64, f64)| end.min(pressed_end) - start.max(pressed_start);
        let distance = |(start, end): (f64, f64)| ((start + end) - (pressed_start + pressed_end)).abs();
        let (from, to) = screens
            .iter()
            .copied()
            .filter(|each| overlap(*each) > 0.0)
            .max_by(|a, b| overlap(*a).total_cmp(&overlap(*b)))
            .or_else(|| screens.iter().copied().min_by(|a, b| distance(*a).total_cmp(&distance(*b))))
            .unwrap_or((pressed_start, pressed_end));
        let group: Vec<String> = model
            .items
            .iter()
            .filter(|(_, item)| family(&item.name).is_some_and(|(_, each)| each == number))
            .filter(|(_, item)| {
                let (start, end) = span(item);
                end > from + 0.01 && start < to - 0.01
            })
            .map(|(each, _)| each.to_string())
            .collect();
        (group.len() > 1).then_some(group)
    }

    /// What `lane` is for, by what is on it, leaving out the clips in
    /// `ignoring` (those being moved).
    pub(crate) fn lane_kind(&self, lane: LaneId, ignoring: &[ItemId]) -> LaneKind {
        let mut kind = match self.lane_types.get(&lane.to_string()).map(String::as_str) {
            Some("General") | None => LaneKind::Empty,
            Some(given) => match SPECIALIST.iter().find(|kind| **kind == given) {
                Some(kind) => LaneKind::Special(kind),
                None => LaneKind::Empty,
            },
        };
        if self.lane_types.get(&lane.to_string()).is_some_and(|given| given == "General") {
            kind = LaneKind::General;
        }
        if let LaneKind::Special(_) = kind {
            return kind;
        }
        for (id, item) in doc_view::on_lane(self.committed(), lane) {
            if ignoring.contains(&id) {
                continue;
            }
            match recording_kind(&item.name) {
                Some((special, _)) => return LaneKind::Special(special),
                None => kind = LaneKind::General,
            }
        }
        kind
    }

    /// Whether a clip called `name` may go on `lane`: specialist clips on
    /// their own kind's lane or an empty one, everything else on a general
    /// lane or an empty one.
    pub(crate) fn lane_accepts(&self, lane: LaneId, name: &str, ignoring: &[ItemId]) -> bool {
        let wanted = recording_kind(name).map(|(kind, _)| kind);
        match self.lane_kind(lane, ignoring) {
            LaneKind::Empty => true,
            LaneKind::General => wanted.is_none(),
            LaneKind::Special(kind) => wanted == Some(kind),
        }
    }

    /// The lanes.json beside the open project, read: what its lanes were made for.
    pub(crate) fn load_lane_types(&mut self) {
        self.lane_types = self
            .session
            .as_ref()
            .and_then(|session| std::fs::read_to_string(Path::new(session.path()).join("lanes.json")).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
    }

    fn save_lane_types(&self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let path = Path::new(session.path()).join("lanes.json");
        match serde_json::to_string_pretty(&self.lane_types) {
            Ok(text) => {
                if let Err(error) = std::fs::write(&path, text) {
                    log::warn!("lanes: could not write {}: {error}", path.display());
                }
            }
            Err(error) => log::warn!("lanes: {error}"),
        }
    }

    /// A new lane made for one kind: 0 general at the top, 1 general at the
    /// bottom, then Screen, Camera, Pointer, Click, Zoom and Background (at
    /// the bottom, under everything).
    pub fn add_typed_lane(&mut self, kind: i32) {
        let named = match kind {
            2 => "Screen",
            3 => "Camera",
            4 => "Pointer",
            5 => "Click",
            6 => "Zoom",
            7 => "Background",
            _ => "General",
        };
        let bottom = kind == 1 || kind == 7;
        let before: std::collections::HashSet<String> = doc_view::lanes(self.committed())
            .iter()
            .map(|lane| lane.to_string())
            .collect();
        self.apply(Command::AddTrack { bottom });
        let made = doc_view::lanes(self.committed())
            .iter()
            .map(|lane| lane.to_string())
            .find(|lane| !before.contains(lane));
        if let Some(lane) = made {
            self.lane_types.insert(lane.clone(), named.to_owned());
            // Opened, so it can be dropped on at once.
            self.lanes.lane_view.entry(lane).or_default().collapsed = false;
            self.save_lane_types();
        }
    }
}

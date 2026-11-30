// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts

//! A recording's look: DemoDog's panel, as edits on a FinCut timeline.
//!
//! A project made from a take keeps the take's folder and its style in
//! `take.json`. Changing the style lays the take out again on the clips it
//! already has: the screen keeps its place and its trims, and its keys and
//! its frame are drawn afresh; the pointer and the click rings are made
//! again; the camera is moved and shaped. Everything else on the timeline
//! is left alone.
//!
//! The same code serves the window and the API: each gives an [`Editor`],
//! the open project as something wire commands can be applied to.

use std::path::{Path, PathBuf};

use concat_doc::model::{Entry, Model};
use concat_take::{CursorSettings, Layout, ZoomSettings};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A project's recordings and their look, as `take.json` keeps them.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TakeFile {
    /// The first recording's folder: all a project with one recording,
    /// written before there could be more, has.
    pub take: String,
    /// Every recording, in the order they were added.
    pub takes: Vec<TakeEntry>,
    /// How they look.
    pub style: TakeStyle,
}

/// One recording in a project.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TakeEntry {
    /// Its folder.
    pub folder: String,
    /// Where on the timeline it starts, in seconds.
    pub at: f64,
    /// The zoom choices (on, amount, pace) its Zoom clips were made for.
    /// While they still hold, those clips are the zooms, moved, trimmed or
    /// deleted as someone left them; a different choice plans them afresh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zooms: Option<[usize; 3]>,
}

impl TakeFile {
    /// Every recording: the list, or the one a file from before the list
    /// names, from the start.
    pub fn entries(&self) -> Vec<TakeEntry> {
        if self.takes.is_empty() && !self.take.is_empty() {
            vec![TakeEntry {
                folder: self.take.clone(),
                at: 0.0,
                zooms: None,
            }]
        } else {
            self.takes.clone()
        }
    }
}

/// What the `index`th recording's clips are called after their kind: the
/// first's plainly, the rest by number - "Screen", "Screen 2".
fn suffix(index: usize) -> String {
    if index == 0 {
        String::new()
    } else {
        format!(" {}", index + 1)
    }
}

/// Every choice on the recording's style sheet, each an index into the
/// options the sheet shows for it.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TakeStyle {
    /// [`BACKGROUNDS`].
    pub background: usize,
    /// None, small, medium, large.
    pub padding: usize,
    /// Square, soft, round.
    pub corners: usize,
    /// Off, on.
    pub zoom: usize,
    /// Subtle, normal, strong.
    pub zoom_amount: usize,
    /// Calm, normal, lively.
    pub zoom_pace: usize,
    /// Small, normal, large, huge.
    pub cursor_size: usize,
    /// Dark, light.
    pub cursor_style: usize,
    /// None, some, lots.
    pub cursor_smoothing: usize,
    /// Off, on.
    pub click_rings: usize,
    /// Off, on.
    pub hide_still: usize,
    /// Off, on.
    pub camera: usize,
    /// Circle, rounded, square.
    pub camera_shape: usize,
    /// Bottom left, bottom right, top left, top right.
    pub camera_corner: usize,
    /// Small, medium, large.
    pub camera_size: usize,
    /// How far in the camera's picture is seen: 1x, 1.3x, 1.6x.
    pub camera_zoom: usize,
    /// Which part of the camera's picture the shape is centred on, across:
    /// left, centre, right.
    pub camera_frame_x: usize,
    /// And down: up, centre, down.
    pub camera_frame_y: usize,
}

impl Default for TakeStyle {
    fn default() -> Self {
        TakeStyle {
            background: 3,
            padding: 2,
            corners: 1,
            zoom: 1,
            zoom_amount: 1,
            zoom_pace: 1,
            cursor_size: 1,
            cursor_style: 0,
            cursor_smoothing: 1,
            click_rings: 1,
            hide_still: 1,
            camera: 1,
            camera_shape: 0,
            camera_corner: 0,
            camera_size: 1,
            camera_zoom: 0,
            camera_frame_x: 1,
            camera_frame_y: 1,
        }
    }
}

/// The backgrounds, by name: none (black), the screen itself blurred, a
/// colour, and gradients.
pub const BACKGROUNDS: [&str; 8] = [
    "Black", "Blur", "Midnight", "Dusk", "Ocean", "Aurora", "Violet", "Ember",
];

/// The gradients' pictures, by their place in [`BACKGROUNDS`].
fn gradient(index: usize) -> Option<(&'static str, &'static [u8])> {
    Some(match index {
        3 => ("dusk", include_bytes!("backgrounds/dusk.png")),
        4 => ("ocean", include_bytes!("backgrounds/ocean.png")),
        5 => ("aurora", include_bytes!("backgrounds/aurora.png")),
        6 => ("violet", include_bytes!("backgrounds/violet.png")),
        7 => ("ember", include_bytes!("backgrounds/ember.png")),
        _ => return None,
    })
}

/// The pointer's pictures: an arrow whose tip is the picture's centre.
const POINTER_DARK: &[u8] = include_bytes!("pointer.png");
const POINTER_LIGHT: &[u8] = include_bytes!("pointer-light.png");
/// The focus: the frame dimmed, with a clear hole in its middle.
const FOCUS: &[u8] = include_bytes!("focus.png");

/// What the style is laid out on: the open project.
pub trait Editor {
    /// The document as it stands.
    fn model(&self) -> Model;
    /// The project's folder.
    fn folder(&self) -> PathBuf;
    /// Applies one wire command; the id it made, if it made one.
    fn apply(&mut self, command: Value) -> Result<Option<String>, String>;
    /// Adds a file to the bin; its media id.
    fn import(&mut self, file: &Path) -> Result<String, String>;
}

/// Reads `take.json` from a project's folder: what makes a project a
/// recording.
pub fn read(project: &Path) -> Option<TakeFile> {
    let text = std::fs::read_to_string(project.join("take.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// The take a project was made from when it has no `take.json`: a
/// recording made before styles were kept. Its screen's file sits in the
/// take's folder, beside the events and the geometry.
pub fn infer(model: &Model) -> Option<TakeFile> {
    model.media.iter().find_map(|(_, media)| {
        let file = Path::new(&media.path);
        let folder = file.parent()?;
        (file.file_name()? == "screen.mp4"
            && folder.join("events.jsonl").is_file()
            && folder.join("meta.json").is_file())
        .then(|| TakeFile {
            take: folder.to_string_lossy().into_owned(),
            takes: Vec::new(),
            style: TakeStyle::default(),
        })
    })
}

/// Writes `take.json` into a project's folder.
pub fn write(project: &Path, file: &TakeFile) -> Result<(), String> {
    let text = serde_json::to_string_pretty(file).map_err(|error| error.to_string())?;
    std::fs::write(project.join("take.json"), text)
        .map_err(|error| format!("could not keep the recording's style: {error}"))
}

/// The timeline a style is laid on: its id and its frame.
struct Timeline {
    id: Option<String>,
    frame: (u32, u32),
}

fn timeline(model: &Model) -> Timeline {
    let mut found = Timeline {
        id: model.view.showing.map(|id| id.to_string()),
        frame: (1920, 1080),
    };
    if let Some(showing) = model.view.showing
        && let Some(sequence) = model.sequences.get(showing)
    {
        found.frame = (sequence.frame.width.get(), sequence.frame.height.get());
    }
    found
}

/// The clips called `name`.
fn named(model: &Model, name: &str) -> Vec<String> {
    model
        .items
        .iter()
        .filter(|(_, item)| item.name == name)
        .map(|(id, _)| id.to_string())
        .collect()
}

/// The lane a clip of the family `kind` is on: "Click", "Click 2" and so on.
fn family_lane(model: &Model, kind: &str) -> Option<String> {
    model
        .items
        .iter()
        .find(|(_, item)| {
            item.name == kind
                || item
                    .name
                    .strip_prefix(kind)
                    .and_then(|rest| rest.strip_prefix(' '))
                    .is_some_and(|number| number.parse::<u32>().is_ok())
        })
        .map(|(_, item)| item.lane.to_string())
}

/// Where each clip called `name` lies, in seconds: its id, start and end.
fn spans(model: &Model, name: &str) -> Vec<(String, f64, f64)> {
    let mut found: Vec<_> = model
        .items
        .iter()
        .filter(|(_, item)| item.name == name)
        .map(|(id, item)| {
            (
                id.to_string(),
                item.start.display_seconds(),
                (item.start + item.len).display_seconds(),
            )
        })
        .collect();
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    found
}

/// A clip on the lane of the family `kind`, or on a lane of its own above
/// everything for the family's first. Its id.
fn add_marked(
    editor: &mut dyn Editor,
    kind: &str,
    start: f64,
    duration: f64,
    name: &str,
    style: Value,
) -> Result<Option<String>, String> {
    let lane = kind_lane(editor, kind);
    let made = editor.apply(json!({ "op": "addShapeClip", "start": start, "duration": duration,
        "name": name, "trackId": lane, "above": lane.is_none(), "style": style }))?;
    if let (Some(clip), None) = (&made, &lane) {
        editor.apply(json!({ "op": "moveClipsToNewTrack", "moves": [{ "clipId": clip, "start": start }] }))?;
    }
    Ok(made)
}

/// The specialist kinds: a recording's own clips and the background.
const SPECIAL: [&str; 6] = ["Screen", "Camera", "Pointer", "Click", "Zoom", "Background"];

fn is_special(name: &str) -> bool {
    name == "screen.mp4"
        || SPECIAL.iter().any(|kind| {
            name == *kind
                || name
                    .strip_prefix(kind)
                    .and_then(|rest| rest.strip_prefix(' '))
                    .is_some_and(|number| number.parse::<u32>().is_ok())
        })
}

/// What the project's lanes were made for, from lanes.json beside it:
/// lane id to kind ("Camera", "Zoom", "General"...).
fn typed_lanes(editor: &dyn Editor) -> std::collections::HashMap<String, String> {
    std::fs::read_to_string(editor.folder().join("lanes.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// The lane for clips of `kind`: the one such a clip is on, or an empty lane
/// made for that kind.
fn kind_lane(editor: &dyn Editor, kind: &str) -> Option<String> {
    let model = editor.model();
    family_lane(&model, kind).or_else(|| {
        typed_lanes(editor)
            .into_iter()
            .find(|(lane, given)| given == kind && model.lanes.iter().any(|(id, _)| id.to_string() == *lane))
            .map(|(lane, _)| lane)
    })
}

/// Whether `clip` shares its lane with a specialist clip.
fn on_special_lane(model: &Model, clip: &str) -> bool {
    let Some((_, item)) = model.items.iter().find(|(id, _)| id.to_string() == clip) else {
        return false;
    };
    let lane = item.lane;
    model
        .items
        .iter()
        .any(|(id, other)| id.to_string() != clip && other.lane == lane && is_special(&other.name))
}

/// The lane the clip called `name` is on.
fn lane_of(model: &Model, name: &str) -> Option<String> {
    model
        .items
        .iter()
        .find(|(_, item)| item.name == name)
        .map(|(_, item)| item.lane.to_string())
}

/// Where the open timeline's last clip ends, in seconds.
fn end_of(model: &Model) -> f64 {
    let Some(showing) = model.view.showing else {
        return 0.0;
    };
    model
        .items
        .iter()
        .filter(|(_, item)| {
            model
                .lanes
                .get(item.lane)
                .is_some_and(|lane| lane.sequence == showing)
        })
        .map(|(_, item)| (item.start + item.len).display_seconds())
        .fold(0.0, f64::max)
}

/// A clip of `media` at `at` seconds: on the lane the clip called `beside`
/// is on when there is one, the first free lane otherwise. Its id.
fn place(
    editor: &mut dyn Editor,
    media: &str,
    at: f64,
    beside: Option<String>,
) -> Result<Option<String>, String> {
    match beside {
        Some(lane) => editor.apply(json!({ "op": "addClip", "mediaId": media, "trackId": lane,
                                           "start": at, "ripple": false })),
        None => editor.apply(json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": at })),
    }
}

fn rename(editor: &mut dyn Editor, clip: &str, name: &str) -> Result<(), String> {
    editor
        .apply(json!({ "op": "updateClip", "clipId": clip, "patch": { "name": name } }))
        .map(|_| ())
}

/// Adds the recording in `folder` to the project, after everything on its
/// timeline (or at the start of an empty one), on the lanes the project's
/// first recording is on, and lays every recording out again in the
/// project's style. The project's first recording makes it one.
pub fn append(editor: &mut dyn Editor, folder: &Path) -> Result<(), String> {
    let screen = folder.join("screen.mp4");
    if !screen.is_file() {
        return Err(format!(
            "{} is not a take: it has no screen.mp4",
            folder.display()
        ));
    }
    let project = editor.folder();
    let model = editor.model();
    let mut file = read(&project).or_else(|| infer(&model)).unwrap_or_default();
    let mut entries = file.entries();
    let index = entries.len();
    let at = if index == 0 { 0.0 } else { end_of(&model) };
    let tag = suffix(index);

    // The screen, on the first recording's screen lane.
    let first_screen = lane_of(&model, "Screen").or_else(|| lane_of(&model, "screen.mp4"));
    let media = editor.import(&screen)?;
    let clip =
        place(editor, &media, at, first_screen)?.ok_or("the recording's screen was not placed")?;
    rename(editor, &clip, &format!("Screen{tag}"))?;

    // The camera, from the instant its first sample was, above the screen.
    let camera = folder.join("camera.mov");
    if camera.is_file() {
        let about = |name: &str| {
            std::fs::read_to_string(folder.join(name))
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .unwrap_or(Value::Null)
        };
        let (said, meta) = (about("camera.json"), about("meta.json"));
        // How far the camera's movie began after the screen's first frame:
        // positive when it started late (it lies later on the timeline),
        // negative when it ran ahead (its opening is cut off).
        let gap = match (said["startHost"].as_f64(), meta["firstFrameHost"].as_f64()) {
            (Some(began), Some(first)) => began - first,
            _ => 0.0,
        };
        let (offset, lead) = (gap.max(0.0), (-gap).max(0.0));
        let pictured = said["video"].as_bool().unwrap_or(false);
        let media = editor.import(&camera)?;
        let first_camera = lane_of(&editor.model(), "Camera");
        let lane_given = first_camera.is_some();
        if let Some(clip) = place(editor, &media, at + offset, first_camera)? {
            if lead > 0.01 {
                editor.apply(json!({ "op": "trimClip", "clipId": clip, "edge": "start",
                                     "delta": lead, "ripple": false }))?;
                editor.apply(json!({ "op": "moveClips",
                                     "moves": [{ "clipId": clip, "start": at + offset }] }))?;
            }
            if pictured {
                if !lane_given {
                    editor.apply(json!({ "op": "moveClipsToNewTrack",
                                         "moves": [{ "clipId": clip, "start": at + offset }] }))?;
                }
                rename(editor, &clip, &format!("Camera{tag}"))?;
            }
        }
    }

    entries.push(TakeEntry {
        folder: folder.to_string_lossy().into_owned(),
        at,
        zooms: None,
    });
    if file.take.is_empty() {
        file.take = entries[0].folder.clone();
    }
    file.takes = entries;
    restyle(editor, &mut file)?;
    write(&project, &file)
}

/// The zoom shots the Zoom clips at `spans` say, each taking its target
/// from the planned shot it overlaps most, or lies nearest: a clip moved
/// or trimmed keeps what it zooms on, and one added by hand borrows it.
fn shots_of(
    spans: &[(String, f64, f64)],
    at: f64,
    duration: f64,
    planned: &[concat_take::Segment],
    zoom: &ZoomSettings,
    source: (f64, f64),
) -> Vec<concat_take::Segment> {
    let mut shots: Vec<concat_take::Segment> = spans
        .iter()
        .filter_map(|(_, start, end)| {
            let (start, end) = ((start - at).max(0.0), (end - at).min(duration));
            if end - start < 0.1 {
                return None;
            }
            let overlap = |shot: &concat_take::Segment| end.min(shot.end) - start.max(shot.start);
            let middle = (start + end) / 2.0;
            let distance = |shot: &concat_take::Segment| ((shot.start + shot.end) / 2.0 - middle).abs();
            let like = planned
                .iter()
                .filter(|shot| overlap(shot) > 0.0)
                .max_by(|a, b| overlap(a).total_cmp(&overlap(b)))
                .or_else(|| planned.iter().min_by(|a, b| distance(a).total_cmp(&distance(b))))
                .copied()
                .unwrap_or(concat_take::Segment {
                    start,
                    end,
                    ease_in: zoom.ease_in,
                    ease_out: zoom.ease_out,
                    scale: zoom.max_scale,
                    x: source.0 / 2.0,
                    y: source.1 / 2.0,
                    follow: zoom.follow,
                });
            let half = (end - start) / 2.0;
            Some(concat_take::Segment {
                start,
                end,
                ease_in: like.ease_in.min(half),
                ease_out: like.ease_out.min(half),
                ..like
            })
        })
        .collect();
    shots.sort_by(|a, b| a.start.total_cmp(&b.start));
    shots
}

fn first_mask(model: &Model, clip: &str) -> Option<String> {
    let (_, item) = model.items.iter().find(|(id, _)| id.to_string() == clip)?;
    item.masks
        .iter()
        .filter_map(Entry::known)
        .map(|mask| mask.id.to_string())
        .next()
}

fn settings(style: &TakeStyle) -> (ZoomSettings, CursorSettings, Layout) {
    let mut zoom = ZoomSettings::default();
    if style.zoom == 0 {
        zoom.triggers.clicks = false;
        zoom.triggers.scrolls = false;
        zoom.triggers.keys = false;
        zoom.triggers.app_switches = false;
        zoom.triggers.dwell = false;
    }
    zoom.max_scale = [1.6, 2.1, 2.8][style.zoom_amount.min(2)];
    let (merge, bridge, longest) =
        [(2.6, 2.2, 9.0), (1.8, 1.4, 7.0), (1.2, 0.8, 5.0)][style.zoom_pace.min(2)];
    zoom.merge_gap = merge;
    zoom.bridge_gap = bridge;
    zoom.max_shot = longest;
    let cursor = CursorSettings {
        smoothing: [0.0, 0.62, 0.9][style.cursor_smoothing.min(2)],
        click_anchoring: true,
        idle_hide: if style.hide_still == 1 { 3.0 } else { 0.0 },
    };
    let layout = Layout {
        fill: [1.0, 0.92, 0.84, 0.76][style.padding.min(3)],
        pointer: [0.75, 1.0, 1.35, 1.75][style.cursor_size.min(3)],
    };
    (zoom, cursor, layout)
}

/// Keeps a picture in the project's folder under `name`, and adds it to
/// the bin once.
fn kept(editor: &mut dyn Editor, name: &str, bytes: &[u8]) -> Result<String, String> {
    let folder = editor.folder().join("media");
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("could not make {}: {error}", folder.display()))?;
    let path = folder.join(name);
    if !path.is_file() {
        std::fs::write(&path, bytes)
            .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    }
    let model = editor.model();
    let held = model
        .media
        .iter()
        .find(|(_, media)| Path::new(&media.path) == path)
        .map(|(id, _)| id.to_string());
    match held {
        Some(id) => Ok(id),
        None => editor.import(&path),
    }
}

fn keys(clip: &str, property: &str, values: &[concat_take::Key]) -> Vec<Value> {
    values
        .iter()
        .map(|&(at, value)| {
            json!({ "op": "setClipKey", "clipId": clip, "property": property,
                    "at": at, "value": value, "ease": [0.0, 0.0, 1.0, 1.0] })
        })
        .collect()
}

fn batch(editor: &mut dyn Editor, commands: Vec<Value>) -> Result<(), String> {
    for chunk in commands.chunks(400) {
        editor.apply(json!({ "op": "batch", "commands": chunk }))?;
    }
    Ok(())
}

/// DemoDog's annotations, by name.
pub const ANNOTATIONS: [&str; 5] = ["arrow", "box", "highlight", "focus", "hide"];

/// One of DemoDog's annotations at `at` seconds, for three seconds, in the
/// middle of the frame, to be moved and sized in the preview: an arrow, a
/// box round something, a highlighter's stripe, a focus that dims all but
/// one area, or a solid box over something that should not be seen. Its clip.
pub fn annotate(editor: &mut dyn Editor, kind: &str, at: f64) -> Result<Option<String>, String> {
    let at = at.max(0.0);
    let shape = |name: &str, style: Value| json!({ "op": "addShapeClip", "start": at, "duration": 3.0, "name": name, "above": true, "style": style });
    let made = match kind {
        "arrow" => editor.apply(shape(
            "Arrow",
            json!({
            "kind": "arrow", "width": 0.28, "stroke": "#ff3b45", "strokeWidth": 0.014, "fill": "",
            "endHead": "arrow" }),
        ))?,
        "box" => editor.apply(shape(
            "Box",
            json!({
            "kind": "square", "width": 0.42, "height": 0.24, "fill": "", "stroke": "#ffb340",
            "strokeWidth": 0.008, "cornerRadius": 0.06 }),
        ))?,
        "highlight" => editor.apply(shape(
            "Highlight",
            json!({
            "kind": "square", "width": 0.5, "height": 0.07, "fill": "#ffe03a66", "stroke": "",
            "cornerRadius": 0.2 }),
        ))?,
        "focus" => {
            // The frame dimmed with a clear hole in the middle: a picture
            // three frames wide, so moving it moves the hole and scaling it
            // sizes the hole, and the dimming still reaches every edge.
            let picture = kept(editor, "focus.png", FOCUS)?;
            let made = editor
                .apply(json!({ "op": "addClipAtFirstFree", "mediaId": picture, "start": at }))?;
            if let Some(clip) = &made {
                editor.apply(json!({ "op": "moveClipsToNewTrack", "moves": [{ "clipId": clip, "start": at }] }))?;
                editor.apply(json!({ "op": "trimClip", "clipId": clip, "edge": "end", "delta": 3.0 - 5.0, "ripple": false }))?;
                editor.apply(json!({ "op": "batch", "commands": [
                    { "op": "setClipTransform", "clipId": clip, "scale": 3.0 },
                    { "op": "updateClip", "clipId": clip, "patch": { "name": "Focus" } },
                ] }))?;
            }
            made
        }
        "hide" | "blur" => editor.apply(shape(
            "Hide",
            json!({
            // Over what should not be seen: an address, a key, a name.
            "kind": "square", "width": 0.42, "height": 0.08, "fill": "#24262c",
            "stroke": "#ffffff26", "strokeWidth": 0.003, "cornerRadius": 0.3 }),
        ))?,
        other => {
            return Err(format!(
                "{other:?} is no annotation: one of {}",
                ANNOTATIONS.join(", ")
            ));
        }
    };
    // On a general lane: never among a recording's own or the background.
    if let Some(clip) = &made
        && on_special_lane(&editor.model(), clip)
    {
        editor.apply(json!({ "op": "moveClipsToNewTrack", "moves": [{ "clipId": clip, "start": at }] }))?;
    }
    if let Some(clip) = &made {
        editor.apply(
            json!({ "op": "updateClip", "clipId": clip, "patch": { "motion": {
            "in": { "kind": if kind == "focus" { "fade" } else { "pop" }, "seconds": 0.3 },
            "out": { "kind": "fade", "seconds": 0.3 } } } }),
        )?;
    }
    Ok(made)
}

/// The background as a clip under everything, as long as the timeline: a
/// solid colour, or one of the pictures scaled to cover the frame. Blur and
/// none have no clip.
fn background_clip(editor: &mut dyn Editor, style: &TakeStyle, frame: (u32, u32)) -> Result<(), String> {
    let length = end_of(&editor.model());
    if length <= 0.0 || style.background < 2 {
        return Ok(());
    }
    let lane = kind_lane(editor, "Background");
    let made = if style.background == 2 {
        editor.apply(json!({ "op": "addShapeClip", "start": 0.0, "duration": length,
            "name": "Background", "trackId": lane, "above": false,
            "style": { "kind": "square", "width": 1.0, "height": 1.0, "fill": "#0b0d11", "stroke": "" } }))?
    } else {
        let Some((name, bytes)) = gradient(style.background) else {
            return Ok(());
        };
        let media = kept(editor, &format!("background-{name}.png"), bytes)?;
        let made = match &lane {
            Some(lane) => editor.apply(json!({ "op": "addClip", "mediaId": media, "trackId": lane,
                                               "start": 0.0, "ripple": false }))?,
            None => editor.apply(json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": 0.0 }))?,
        };
        if let Some(clip) = &made {
            let have = editor
                .model()
                .items
                .iter()
                .find(|(id, _)| id.to_string() == *clip)
                .map(|(_, item)| concat_doc::TickDur::from(item.len).display_seconds());
            if let Some(have) = have
                && (have - length).abs() > 0.01
            {
                editor.apply(json!({ "op": "trimClip", "clipId": clip, "edge": "end",
                                     "delta": length - have, "ripple": false }))?;
            }
            // A picture is fitted inside the frame; covering it needs the
            // ratio between the two ways of fitting.
            let (width, height) = png_size(bytes).unwrap_or((1920, 1080));
            let (fw, fh) = (f64::from(frame.0.max(1)), f64::from(frame.1.max(1)));
            let (pw, ph) = (f64::from(width.max(1)), f64::from(height.max(1)));
            let cover = (fw / pw).max(fh / ph) / (fw / pw).min(fh / ph);
            editor.apply(json!({ "op": "setClipTransform", "clipId": clip, "scale": cover * 1.01 }))?;
        }
        made
    };
    if let Some(clip) = &made {
        editor.apply(json!({ "op": "updateClip", "clipId": clip, "patch": { "name": "Background" } }))?;
        if lane.is_none() {
            editor.apply(json!({ "op": "moveClipsToNewTrack", "bottom": true,
                                 "moves": [{ "clipId": clip, "start": 0.0 }] }))?;
        }
    }
    Ok(())
}

/// Moves every clip of the kind `kind` onto that kind's first lane, where
/// there is room for it; one that would overlap stays where it is.
fn gather(editor: &mut dyn Editor, kind: &str) {
    let model = editor.model();
    let Some(lane) = family_lane(&model, kind) else {
        return;
    };
    let strays: Vec<(String, f64)> = model
        .items
        .iter()
        .filter(|(_, item)| item.lane.to_string() != lane)
        .filter(|(_, item)| {
            item.name == kind
                || item
                    .name
                    .strip_prefix(kind)
                    .and_then(|rest| rest.strip_prefix(' '))
                    .is_some_and(|number| number.parse::<u32>().is_ok())
        })
        .map(|(id, item)| (id.to_string(), item.start.display_seconds()))
        .collect();
    for (clip, start) in strays {
        let moved = editor.apply(json!({ "op": "moveClips",
            "moves": [{ "clipId": clip, "start": start, "trackId": lane }] }));
        if let Err(error) = moved {
            let _ = (clip, error); // it stays where it is
        }
    }
}

/// A PNG's width and height, from its header.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let word = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    Some((word(16)?, word(20)?))
}

/// Lays every recording in the project out again in its style. The clips
/// a style manages are found by name: each recording's screen, pointer,
/// click rings and camera.
pub fn restyle(editor: &mut dyn Editor, file: &mut TakeFile) -> Result<(), String> {
    if file.takes.is_empty() {
        file.takes = file.entries();
    }
    let style = file.style;
    let style = &style;
    let place_in = timeline(&editor.model());

    // The background, behind everything: a blur of the footage is the
    // timeline's own; a colour or a picture is a clip on a lane of its own
    // at the bottom, made again below once the recordings are laid out.
    if let Some(timeline) = &place_in.id {
        let background = if style.background == 1 {
            json!({ "kind": "blur", "amount": 0.8 })
        } else {
            json!({ "kind": "none" })
        };
        editor.apply(json!({ "op": "setTimelineBackground", "timelineId": timeline, "background": background }))?;
    }
    let old = named(&editor.model(), "Background");
    if !old.is_empty() {
        editor.apply(json!({ "op": "removeClips", "clipIds": old, "ripple": false }))?;
    }

    // Every pointer and ring goes, to be made again.
    let entries = file.entries();
    let model = editor.model();
    let mut old = Vec::new();
    for index in 0..entries.len().max(1) {
        let tag = suffix(index);
        old.extend(named(&model, &format!("Pointer{tag}")));
        old.extend(named(&model, &format!("Click{tag}")));
    }
    if !old.is_empty() {
        editor.apply(json!({ "op": "removeClips", "clipIds": old, "ripple": false }))?;
    }

    for (index, entry) in file.takes.iter_mut().enumerate() {
        lay_out(editor, index, entry, style, place_in.frame)?;
    }
    background_clip(editor, style, place_in.frame)?;

    // Each specialist kind on one lane: clips of a kind left on lanes of
    // their own by an earlier build, or by hand, join the first.
    for kind in ["Screen", "Camera", "Pointer", "Click", "Zoom"] {
        gather(editor, kind);
    }

    // No lane left empty: a new project's own lanes, and those the pointer
    // and the rings were on before they were made again.
    let model = editor.model();
    if let Some(showing) = model.view.showing {
        let held: std::collections::BTreeSet<String> = model
            .items
            .iter()
            .map(|(_, item)| item.lane.to_string())
            .collect();
        let typed = typed_lanes(editor);
        let empty: Vec<String> = model
            .lanes
            .iter()
            .filter(|(id, lane)| lane.sequence == showing && !held.contains(&id.to_string()))
            .filter(|(id, _)| !typed.contains_key(&id.to_string()))
            .map(|(id, _)| id.to_string())
            .collect();
        for lane in empty {
            editor.apply(json!({ "op": "removeTrack", "trackId": lane }))?;
        }
    }
    Ok(())
}

/// A clip of a recording on the timeline: where it lies, and how far into
/// the recording the part it shows begins, in seconds.
struct Placed {
    id: String,
    start: f64,
    end: f64,
    offset: f64,
}

fn placed(model: &Model, name: &str) -> Vec<Placed> {
    let mut found: Vec<Placed> = model
        .items
        .iter()
        .filter(|(_, item)| item.name == name)
        .map(|(id, item)| Placed {
            id: id.to_string(),
            start: item.start.display_seconds(),
            end: (item.start + item.len).display_seconds(),
            offset: item.offset.display_seconds(),
        })
        .collect();
    found.sort_by(|a, b| a.start.total_cmp(&b.start));
    found
}

/// A plan's keys, at shares of the whole recording `duration` long, as
/// shares of the part of it a clip shows: `length` seconds from `from`.
fn window(values: &[concat_take::Key], duration: f64, from: f64, length: f64) -> Vec<concat_take::Key> {
    if values.is_empty() || length <= 0.0 {
        return Vec::new();
    }
    let value_at = |time: f64| {
        let share = time / duration;
        let after = values.iter().position(|&(at, _)| at >= share);
        match after {
            None => values[values.len() - 1].1,
            Some(0) => values[0].1,
            Some(next) => {
                let (a, b) = (values[next - 1], values[next]);
                let span = (b.0 - a.0).max(1e-9);
                a.1 + (b.1 - a.1) * (share - a.0) / span
            }
        }
    };
    let mut out = vec![(0.0, value_at(from))];
    for &(share, value) in values {
        let time = share * duration;
        if time > from && time < from + length {
            out.push(((time - from) / length, value));
        }
    }
    out.push((1.0, value_at(from + length)));
    out
}

/// One recording laid out: every clip of its screen on the timeline (a
/// copy pasted is laid out as the original is), with its pointer, rings
/// and zooms, and its camera placed. A recording whose screen has been
/// deleted from the timeline is passed over.
fn lay_out(
    editor: &mut dyn Editor,
    index: usize,
    entry: &mut TakeEntry,
    style: &TakeStyle,
    frame: (u32, u32),
) -> Result<(), String> {
    let take = PathBuf::from(&entry.folder);
    let tag = suffix(index);
    let model = editor.model();
    let mut screens = placed(&model, &format!("Screen{tag}"));
    if index == 0 {
        screens.extend(placed(&model, "screen.mp4"));
    }
    let Some(first) = screens.first() else {
        return if index == 0 {
            Err("this project has no screen clip to style".to_owned())
        } else {
            Ok(())
        };
    };
    entry.at = first.start - first.offset;
    let (meta, input) = concat_take::read(&take)?;
    let (zoom, cursor, layout) = settings(style);
    let source = (f64::from(meta.width), f64::from(meta.height));
    let planned = concat_take::segments(&input, &zoom, source, meta.duration);

    // The zooms: the Zoom clips as they were left, while the choices they
    // were made for hold; otherwise planned afresh and their clips made again.
    let wanted = [style.zoom, style.zoom_amount, style.zoom_pace];
    let zoom_name = format!("Zoom{tag}");
    let fresh = entry.zooms != Some(wanted);
    if fresh {
        let old: Vec<String> = named(&editor.model(), &zoom_name);
        if !old.is_empty() {
            editor.apply(json!({ "op": "removeClips", "clipIds": old, "ripple": false }))?;
        }
    }
    let (pointer_name, pointer_bytes) = if style.cursor_style == 1 {
        ("pointer-light.png", POINTER_LIGHT)
    } else {
        ("pointer.png", POINTER_DARK)
    };
    let picture = kept(editor, pointer_name, pointer_bytes)?;

    for screen in &screens {
        // Where the recording's first instant lies, and the part shown.
        let at = screen.start - screen.offset;
        let (from, length) = (screen.offset, screen.end - screen.start);
        let shots = if fresh {
            None
        } else {
            let mine: Vec<(String, f64, f64)> = spans(&editor.model(), &zoom_name)
                .into_iter()
                .filter(|(_, start, end)| *end > screen.start && *start < screen.end)
                .collect();
            Some(shots_of(&mine, at, meta.duration, &planned, &zoom, source))
        };
        let plan = concat_take::plan_shots(
            &meta, &input, &zoom, &cursor, &layout, frame.0, frame.1, shots,
        );
        let windowed = |values: &[concat_take::Key]| window(values, plan.duration, from, length);

        // The screen: its keys drawn again, and the frame it is seen through.
        let mut commands = Vec::new();
        for property in ["scale", "offsetX", "offsetY"] {
            commands.push(json!({ "op": "clearClipKeys", "clipId": screen.id, "property": property }));
        }
        commands.extend(keys(&screen.id, "scale", &windowed(&plan.screen_scale)));
        commands.extend(keys(&screen.id, "offsetX", &windowed(&plan.screen_x)));
        commands.extend(keys(&screen.id, "offsetY", &windowed(&plan.screen_y)));
        batch(editor, commands)?;

        let roundness = [0.0, 0.035, 0.08][style.corners.min(2)];
        editor.apply(json!({ "op": "updateClip", "clipId": screen.id, "patch": { "masks": [{
            "name": "Frame",
            "source": { "kind": "shape", "shape": "rectangle",
                        "width": plan.frame_size.0, "height": plan.frame_size.1, "roundness": roundness },
            "mode": "add", "x": 0.0, "y": 0.0, "rotation": 0.0, "scale": 1.0,
            "feather": 0.0, "expand": 0.0, "opacity": 1.0, "invert": false,
        }] } }))?;
        if let Some(mask) = first_mask(&editor.model(), &screen.id) {
            let mut commands = Vec::new();
            for (number, values) in [
                ("x", &plan.frame_x),
                ("y", &plan.frame_y),
                ("scale", &plan.frame_scale),
            ] {
                for (key_at, value) in windowed(values) {
                    commands.push(
                        json!({ "op": "setMaskKey", "clipId": screen.id, "maskId": mask,
                        "number": number, "at": key_at, "value": value, "ease": [0.0, 0.0, 1.0, 1.0] }),
                    );
                }
            }
            batch(editor, commands)?;
        }

        if fresh {
            let mut free = screen.start;
            for shot in &plan.segments {
                let start = (at + shot.start).max(free);
                let end = (at + shot.end).min(screen.end);
                if end - start < 0.1 {
                    continue;
                }
                add_marked(editor, "Zoom", start, end - start, &zoom_name, json!({
                    "kind": "square", "width": 0.001, "height": 0.001, "fill": "", "stroke": "" }))?;
                free = end;
            }
        }

        // The pointer, over the part of the screen shown, on the pointer
        // lane, or a lane of its own above everything for the first.
        let lane = lane_of(&editor.model(), "Pointer")
            .or_else(|| kind_lane(editor, "Pointer"));
        let lane_given = lane.is_some();
        if let Some(pointer) = place(editor, &picture, screen.start, lane)? {
            if !lane_given {
                editor.apply(json!({ "op": "moveClipsToNewTrack", "moves": [{ "clipId": pointer, "start": screen.start }] }))?;
            }
            let have = editor
                .model()
                .items
                .iter()
                .find(|(id, _)| id.to_string() == pointer)
                .map(|(_, item)| concat_doc::TickDur::from(item.len).display_seconds());
            if let Some(have) = have
                && (have - length).abs() > 0.01
            {
                editor.apply(json!({ "op": "trimClip", "clipId": pointer, "edge": "end",
                                     "delta": length - have, "ripple": false }))?;
            }
            let mut commands = vec![
                json!({ "op": "updateClip", "clipId": pointer, "patch": { "name": format!("Pointer{tag}") } }),
            ];
            commands.extend(keys(&pointer, "offsetX", &windowed(&plan.pointer_x)));
            commands.extend(keys(&pointer, "offsetY", &windowed(&plan.pointer_y)));
            commands.extend(keys(&pointer, "scale", &windowed(&plan.pointer_scale)));
            commands.extend(keys(&pointer, "opacity", &windowed(&plan.pointer_opacity)));
            batch(editor, commands)?;
        }

        if style.click_rings == 1 {
            // Each ring until the next click at most, so they share one lane.
            let starts: Vec<f64> = plan
                .rings
                .iter()
                .map(|ring| at + ring.time.min((plan.duration - 0.45).max(0.0)))
                .collect();
            for (number, ring) in plan.rings.iter().enumerate() {
                let start = starts[number];
                if start < screen.start || start >= screen.end {
                    continue;
                }
                let next = starts.get(number + 1).copied().unwrap_or(f64::MAX);
                let duration = (next - start).min(0.45).min(screen.end - start);
                if duration < 0.08 {
                    continue;
                }
                let made = add_marked(editor, "Click", start, duration, &format!("Click{tag}"), json!({
                    "kind": "circle", "width": 0.05 * ring.zoom, "fill": "",
                    "stroke": "#ffb340", "strokeWidth": 0.006 }))?;
                if let Some(clip) = made {
                    editor.apply(json!({ "op": "batch", "commands": [
                        { "op": "setClipTransform", "clipId": clip, "offsetX": ring.x, "offsetY": ring.y },
                        { "op": "updateClip", "clipId": clip, "patch": { "motion": {
                            "in": { "kind": "pop", "seconds": 0.18 }, "out": { "kind": "fade", "seconds": 0.25 } } } },
                    ] }))?;
                }
            }
        }
    }
    if fresh {
        entry.zooms = Some(wanted);
    }

    // The camera: its corner, its size, its shape and what part of the
    // camera's picture it shows, or hidden.
    for camera in &named(&editor.model(), &format!("Camera{tag}")) {
        let (frame_w, frame_h) = (f64::from(frame.0), f64::from(frame.1));
        let picture = concat_host::media::probe(&take.join("camera.mov").to_string_lossy())
            .ok()
            .and_then(|probed| probed.video)
            .map_or((1280.0, 720.0), |video| {
                (f64::from(video.width), f64::from(video.height))
            });
        let size = [0.22, 0.3, 0.4][style.camera_size.min(2)];
        let zoom = [1.0, 1.3, 1.6][style.camera_zoom.min(2)];
        // The fitted picture, as shares of the frame.
        let fit = (frame_w / picture.0).min(frame_h / picture.1);
        let (picture_w, picture_h) = (picture.0 * fit / frame_w, picture.1 * fit / frame_h);
        // The shape is a square of the picture's shorter side over `zoom`:
        // on screen, `size` of that side whatever the zoom.
        let side = picture.0.min(picture.1) * fit * size;
        let (share_w, share_h) = (side / frame_w, side / frame_h);
        // What part of the picture: the shape's centre in the picture, as
        // shares of its width and height from its middle, kept far enough
        // in that the shape stays on the picture.
        let reach_x = (0.5 - picture.0.min(picture.1) / zoom / picture.0 / 2.0).max(0.0);
        let reach_y = (0.5 - picture.0.min(picture.1) / zoom / picture.1 / 2.0).max(0.0);
        let frame_x = [-reach_x, 0.0, reach_x][style.camera_frame_x.min(2)];
        let frame_y = [-reach_y, 0.0, reach_y][style.camera_frame_y.min(2)];
        // Where the shape sits: in its corner, all of it inside the frame.
        let margin = 0.03;
        let right = style.camera_corner == 1 || style.camera_corner == 3;
        let top = style.camera_corner >= 2;
        let at_x = (0.5 - margin - share_w / 2.0) * if right { 1.0 } else { -1.0 };
        let at_y =
            (0.5 - margin * frame_w / frame_h - share_h / 2.0) * if top { -1.0 } else { 1.0 };
        // The clip moves so that the part of the picture chosen lands there.
        let scale = size * zoom;
        let offset_x = at_x - frame_x * picture_w * scale;
        let offset_y = at_y - frame_y * picture_h * scale;
        let (shape, roundness) = match style.camera_shape {
            0 => ("circle", 0.0),
            1 => ("rectangle", 0.3),
            _ => ("rectangle", 0.0),
        };
        editor.apply(json!({ "op": "batch", "commands": [
            { "op": "setClipTransform", "clipId": camera, "scale": scale, "offsetX": offset_x, "offsetY": offset_y },
            { "op": "updateClip", "clipId": camera, "patch": {
                "opacity": if style.camera == 1 { 1.0 } else { 0.0 },
                "masks": [{
                    "name": "Shape",
                    "source": { "kind": "shape", "shape": shape, "width": 1.0 / zoom, "height": 1.0 / zoom, "roundness": roundness },
                    "mode": "add", "x": frame_x, "y": frame_y, "rotation": 0.0, "scale": 1.0,
                    "feather": 0.0, "expand": 0.0, "opacity": 1.0, "invert": false,
                }],
            } },
        ] }))?;
    }
    Ok(())
}

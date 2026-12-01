// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! The launch screen's sheet: a new project's name, place, shape, size
//! and rate, the verb that opens one that already exists, and the project
//! grid's own two verbs.

use std::path::{Path, PathBuf};

use concat_host::projects;

use crate::i18n::{t, tf};
use crate::platform;
use crate::studio::{
    ASPECTS, RATES, SIZES, Studio, custom_frame, custom_rate, fps_of, frame_size, home_folder,
};
use crate::ui::StartData;

/// Everything that can happen to the launch screen's sheet.
#[derive(Clone, Debug)]
pub enum StartMsg {
    /// Put up the sheet a new project is described on.
    Compose,
    /// Take it down, keeping what was typed for next time.
    Dismiss,
    NameEdited(String),
    LocationEdited(String),
    /// The frame's shape: 16:9, 9:16, 1:1, 4:3.
    AspectChanged(i32),
    /// The frame's size, as the short edge: 720p, 1080p, 4K.
    SizeChanged(i32),
    RateChanged(i32),
    /// The custom frame's sides and rate, as typed.
    CustomWidth(f32),
    CustomHeight(f32),
    CustomFps(f32),
    /// What shows where no picture covers the frame, `[r, g, b, a]`.
    CanvasChanged([u8; 4]),
    DismissError,
    /// Pick where the project folder goes.
    Browse,
    /// The folder the picker answered with.
    FolderChosen(String),
    Create,
    /// Open a project that already exists, picked from disk.
    Open,
    /// The folder the Open picker answered with.
    OpenChosen(PathBuf),
    /// Make a project of a CapCut draft, picked from CapCut's drafts.
    ImportCapcut,
    /// Record screen was pressed: put up the sheet a recording is set up
    /// on, or end the recording that is running and open it as a project.
    Record,
    /// One choice on the recording sheet: which, and the index chosen.
    RecordChoose(String, usize),
    /// Start recording, as the sheet describes.
    RecordGo,
    /// The recording sheet was dismissed.
    RecordCancel,
    /// Style was pressed: the recording's style sheet goes up.
    StyleOpen,
    /// One choice on the style sheet changed: which, and to what.
    StyleChoose(usize, usize),
    /// The style sheet was dismissed.
    StyleClose,
    /// An annotation, from the style sheet: "arrow", "box", "highlight",
    /// "focus" or "hide", at the playhead.
    StyleAnnotate(String),
    /// Captions, from the style sheet: FinCut's captions sheet on the
    /// recording's voice.
    StyleCaptions,
    /// A beat of the clock that watches a recording: one that ended itself
    /// is opened as a project.
    RecordPoll,
    /// Fresh thumbnails for the sheet: their paths by source, or nothing.
    RecordThumbs(u64, Option<serde_json::Value>),
    OpenRecent(String),
    ForgetRecent(String),
    /// Show a project's folder in the file manager.
    RevealRecent(String),
    /// Move a project's folder to the Trash, once the person says so.
    DeleteRecent(String),
    /// What the projects' search field holds now.
    SearchEdited(String),
    /// How the projects are ordered: [`SORT_RECENT`] or [`SORT_NAME`].
    Sort(i32),
    /// One of the learn-and-community cards, or the version line, by the
    /// name [`link`] knows it by.
    Link(String),
    /// Files or folders dropped on the launch screen: a project folder
    /// opens, and anything else starts a new project to go into.
    Dropped(Vec<PathBuf>),
}

/// The projects in the order they were last opened, newest first.
pub const SORT_RECENT: i32 = 0;
/// The projects by name, A to Z.
pub const SORT_NAME: i32 = 1;

/// The recents the grid shows: those whose name or folder holds every
/// word of the query, ignoring case, newest first or by name. A missing
/// folder is found and sorted like any other.
pub fn shown<'a>(
    recents: &'a [projects::Recent],
    query: &str,
    sort: i32,
) -> Vec<&'a projects::Recent> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut shown: Vec<&projects::Recent> = recents
        .iter()
        .filter(|recent| {
            let name = recent.info.name.to_lowercase();
            let path = recent.info.path.to_lowercase();
            words
                .iter()
                .all(|word| name.contains(word.as_str()) || path.contains(word.as_str()))
        })
        .collect();
    if sort == SORT_NAME {
        shown.sort_by_cached_key(|recent| recent.info.name.to_lowercase());
    }
    shown
}

/// The official site, which the guides and the developer docs are pages of.
const SITE: &str = "https://concat.standalones.org";
/// Concat's home on the web: its library and its forum.
const HOME: &str = "https://concatapp.com/";
/// The repository: the code, the issues, the releases.
pub const REPOSITORY: &str = "https://github.com/justynroberts/Concat";

/// Where each of the launch screen's links goes, by the name the screen
/// sends. One table, so a moved page is one line here. Every address is a
/// page of the website's own content - src/content/guides in its
/// repository - or the repository's, and None for a name nobody sends.
/// "shortcuts" is not here: it opens Settings, not a page.
pub fn link(name: &str) -> Option<String> {
    Some(match name {
        // FinCut's own guide: the fork's README.
        "guides" => format!("{REPOSITORY}#readme"),
        // The fork's own issues: a problem with FinCut is not Concat's to hear.
        "report" => format!("{REPOSITORY}/issues/new"),
        "github" => REPOSITORY.to_owned(),
        // The gradient card: Concat's home on the web.
        "website" => HOME.to_owned(),
        // The invite the README carries.
        "discord" => "https://discord.gg/DVuPfpXfqP".to_owned(),
        // The notes for the release this build is, under the tag the
        // release workflow pushes.
        "release-notes" => format!("{REPOSITORY}/releases"),
        _ => return None,
    })
}

/// One thing the screen recorder can record.
#[derive(Clone, Debug)]
pub struct RecordSource {
    /// A window, not a display.
    pub window: bool,
    /// Its id, as the recorder names it.
    pub id: u32,
    /// What the sheet calls it.
    pub title: String,
    /// Its picture, once one has come.
    pub thumb: Option<slint::Image>,
}

/// The sheet a recording is set up on: what can be recorded, and what is
/// chosen. The choices stay for the next recording.
#[derive(Clone, Debug)]
pub struct RecordSheet {
    /// The sheet is up.
    pub open: bool,
    /// The displays, then the windows.
    pub sources: Vec<RecordSource>,
    /// Which of them.
    pub source: usize,
    /// The cameras: id and name.
    pub cameras: Vec<(String, String)>,
    /// 0 is none; otherwise one more than the camera's place.
    pub camera: usize,
    /// The microphones: id and name.
    pub microphones: Vec<(String, String)>,
    /// 0 is none; otherwise one more than the microphone's place.
    pub microphone: usize,
    /// 0 is 30 frames a second, 1 is 60.
    pub rate: usize,
    /// 0 is none, 1 is three seconds.
    pub countdown: usize,
    /// 0 is off, 1 records the system's sound.
    pub audio: usize,
    /// Which refresh of the thumbnails is current; one from before is
    /// dropped when it comes.
    pub round: u64,
}

impl Default for RecordSheet {
    fn default() -> Self {
        RecordSheet {
            open: false,
            sources: Vec::new(),
            source: 0,
            cameras: Vec::new(),
            camera: 0,
            microphones: Vec::new(),
            microphone: 0,
            rate: 1,
            countdown: 1,
            audio: 1,
            round: 0,
        }
    }
}

/// A style's choices as the sheet lists them, in its order.
pub(crate) fn style_values(style: &concat_api::style::TakeStyle) -> Vec<usize> {
    vec![
        style.background,
        style.padding,
        style.corners,
        style.zoom,
        style.zoom_amount,
        style.zoom_pace,
        style.cursor_size,
        style.cursor_style,
        style.cursor_smoothing,
        style.click_rings,
        style.hide_still,
        style.camera,
        style.camera_shape,
        style.camera_corner,
        style.camera_size,
        style.camera_zoom,
        style.camera_frame_x,
        style.camera_frame_y,
    ]
}

/// The sheet's choices as a style.
fn style_of(values: &[usize]) -> concat_api::style::TakeStyle {
    let at = |index: usize| values.get(index).copied().unwrap_or(0);
    concat_api::style::TakeStyle {
        background: at(0),
        padding: at(1),
        corners: at(2),
        zoom: at(3),
        zoom_amount: at(4),
        zoom_pace: at(5),
        cursor_size: at(6),
        cursor_style: at(7),
        cursor_smoothing: at(8),
        click_rings: at(9),
        hide_still: at(10),
        camera: at(11),
        camera_shape: at(12),
        camera_corner: at(13),
        camera_size: at(14),
        camera_zoom: at(15),
        camera_frame_x: at(16),
        camera_frame_y: at(17),
    }
}

/// Words as the model a Slint list reads.
fn names(words: impl Iterator<Item = String>) -> slint::ModelRc<slint::SharedString> {
    let words: Vec<slint::SharedString> = words.map(Into::into).collect();
    slint::ModelRc::from(std::rc::Rc::new(slint::VecModel::from(words)))
}

/// [`names`], but the same model for as long as the words are the same.
/// The record sheet is published again every time its thumbnails refresh;
/// a new list under a dropdown closed it, or undid the pick, before the
/// pick could land - the microphone could not be chosen.
fn stable_names(
    slot: &'static str,
    words: impl Iterator<Item = String>,
) -> slint::ModelRc<slint::SharedString> {
    thread_local! {
        static KEPT: std::cell::RefCell<
            std::collections::HashMap<&'static str, (Vec<String>, slint::ModelRc<slint::SharedString>)>,
        > = std::cell::RefCell::new(std::collections::HashMap::new());
    }
    let words: Vec<String> = words.collect();
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some((was, model)) = kept.get(slot)
            && *was == words
        {
            return model.clone();
        }
        let model = names(words.iter().cloned());
        kept.insert(slot, (words, model.clone()));
        model
    })
}

/// The sheet on the launch screen.
pub struct StartPane {
    /// The sheet is up. Down again once the project it describes opens,
    /// and not before: a create that fails keeps the form, and its notice,
    /// on screen.
    pub composing: bool,
    pub name: String,
    pub location: String,
    /// Index into [`ASPECTS`].
    pub aspect: usize,
    /// Index into [`SIZES`], or one past its end for a custom frame.
    pub size: usize,
    /// Index into [`RATES`], or one past its end for a custom rate.
    pub rate: usize,
    /// The custom frame, even on both sides; seeded from the preset that
    /// was picked when Custom was, so the fields start from a real frame.
    pub custom_size: (u32, u32),
    /// The custom rate, as an exact fraction.
    pub custom_rate: (i64, i64),
    /// What shows where no picture covers the frame (#456): black, as
    /// every project before it had.
    pub canvas: [u8; 4],
    pub busy: bool,
    pub error: String,
    /// The projects' search, as typed; empty shows them all.
    pub query: String,
    /// [`SORT_RECENT`] or [`SORT_NAME`].
    pub sort: i32,
    /// Media dropped on the launch screen, waiting for the project the
    /// sheet is about to make: imported into it once it opens, and let go
    /// if the sheet is put down instead.
    pub dropped: Vec<PathBuf>,
    /// The recorder is beside the app: this build can record the screen.
    pub can_record: bool,
    /// The screen recording that is running, if one is.
    pub recording: Option<concat_host::capture::Recording>,
    /// The sheet a recording is set up on.
    pub record: RecordSheet,
    /// The recording's style sheet is up.
    pub style_open: bool,
    /// Its choices, in [`style_values`]'s order.
    pub style: Vec<usize>,
}

impl Default for StartPane {
    fn default() -> Self {
        Self {
            composing: false,
            name: untitled(),
            location: default_location(),
            aspect: 0,
            // 1080p, not the first of the three. The size everything else
            // in the app assumes, and the one a phone and a desk agree on.
            size: 1,
            rate: 3,
            custom_size: (1920, 1080),
            custom_rate: (30, 1),
            canvas: [0, 0, 0, 255],
            busy: false,
            error: String::new(),
            query: String::new(),
            sort: SORT_RECENT,
            dropped: Vec::new(),
            can_record: concat_host::capture::recorder().is_ok(),
            recording: None,
            style_open: false,
            style: style_values(&concat_api::style::TakeStyle::default()),
            record: RecordSheet::default(),
        }
    }
}

/// Where a new project goes unless told otherwise; see [`location_on`].
fn default_location() -> String {
    location_on(dirs::desktop_dir(), home_folder)
}

/// Where a new project goes: a Concat folder on the desktop. The desktop
/// the system names, not `~/Desktop`: on Windows OneDrive often moves it,
/// and on Linux it is called what the desktop's language calls it.
fn location_on(desktop: Option<PathBuf>, home: impl Fn(&str) -> String) -> String {
    desktop
        .map(|desktop| desktop.join("FinCut").to_string_lossy().into_owned())
        .unwrap_or_else(|| home("Desktop/FinCut"))
}

/// What an unnamed project is called, in the interface's language: the name
/// this sheet suggests, the folder it makes, and what the title bar shows
/// until the project is named.
fn untitled() -> String {
    t("common.untitledProject")
}

/// Whether `name` is one this sheet made up rather than one somebody
/// typed: "Untitled project", or that with a number after it.
fn is_untitled(name: &str) -> bool {
    let untitled = untitled();
    let name = name.trim();
    name.is_empty()
        || name == untitled.as_str()
        || name
            .strip_prefix(untitled.as_str())
            .and_then(|rest| rest.strip_prefix(' '))
            .is_some_and(|number| number.parse::<u32>().is_ok_and(|n| n >= 2))
}

/// The first of "Untitled project", "Untitled project 2", ... whose folder
/// is not `taken`. A second new project in the same place used to be
/// refused as "already exists" until it was renamed by hand.
/// https://github.com/jub0t/Concat/issues/151
fn first_free_untitled(taken: impl Fn(&str) -> bool) -> String {
    let untitled = untitled();
    std::iter::once(untitled.clone())
        .chain((2..).map(|n| format!("{untitled} {n}")))
        .find(|name| !taken(&projects::folder_name(name)))
        .expect("the numbers do not run out")
}

impl StartPane {
    /// Applies one message. The studio is the rest of the window; while
    /// this runs the studio's copy of the pane is a blank it must not read.
    pub fn update(&mut self, msg: StartMsg, studio: &mut Studio) {
        match msg {
            StartMsg::Compose => {
                self.composing = true;
                // A name somebody typed is kept for next time; one this
                // sheet made up moves on past the folders already there.
                if is_untitled(&self.name) {
                    self.name = self.free_untitled();
                }
            }
            StartMsg::Dismiss => {
                self.composing = false;
                // The notice belongs to the attempt it reported on, not to
                // the next time the sheet comes up; and so do the files
                // dropped to start it.
                self.error.clear();
                self.dropped.clear();
            }
            StartMsg::NameEdited(name) => self.name = name,
            StartMsg::LocationEdited(path) => self.location = path,
            StartMsg::AspectChanged(index) => {
                self.aspect = (index.max(0) as usize).min(ASPECTS.len() - 1);
            }
            StartMsg::SizeChanged(index) => {
                let index = (index.max(0) as usize).min(SIZES.len());
                if index == SIZES.len() && !self.custom_frame() {
                    self.custom_size = self.frame();
                }
                self.size = index;
            }
            StartMsg::RateChanged(index) => {
                let index = (index.max(0) as usize).min(RATES.len());
                if index == RATES.len() && !self.custom_rate_on() {
                    self.custom_rate = self.rate();
                }
                self.rate = index;
            }
            StartMsg::CustomWidth(width) => {
                self.custom_size = custom_frame(width, self.custom_size.1 as f32);
            }
            StartMsg::CustomHeight(height) => {
                self.custom_size = custom_frame(self.custom_size.0 as f32, height);
            }
            StartMsg::CustomFps(fps) => self.custom_rate = custom_rate(f64::from(fps)),
            StartMsg::CanvasChanged(canvas) => self.canvas = canvas,
            StartMsg::DismissError => self.error.clear(),
            // The picker runs with the studio unborrowed and answers as a
            // message of its own; see `host::after_dialog`.
            StartMsg::Browse => {
                let title = t("start.whereShouldProjectFolder");
                let current = self.location.clone();
                crate::host::after_dialog(
                    move || platform::pick_folder(&title, &current),
                    |studio, _, _, folder| {
                        studio.handle(crate::panes::Msg::Start(StartMsg::FolderChosen(
                            folder.to_string_lossy().into_owned(),
                        )));
                    },
                );
            }
            StartMsg::FolderChosen(folder) => self.location = folder,
            StartMsg::Create => self.create(studio),
            StartMsg::Open => self.open(),
            StartMsg::OpenChosen(folder) => Self::open_chosen(&folder, &self.location, studio),
            StartMsg::Record => self.record(studio),
            StartMsg::RecordChoose(what, index) => match what.as_str() {
                "source" => self.record.source = index,
                "camera" => self.record.camera = index,
                "mic" => self.record.microphone = index,
                "rate" => self.record.rate = index,
                "countdown" => self.record.countdown = index,
                "audio" => self.record.audio = index,
                _ => {}
            },
            StartMsg::RecordGo => self.record_go(studio),
            StartMsg::StyleOpen => {
                if let Some(file) = studio.take_file() {
                    self.style = style_values(&file.style);
                    self.style_open = true;
                }
            }
            StartMsg::StyleChoose(field, value) => {
                // The project's own style, whichever page the choice came
                // from: the sheet, or the library's Style page.
                if let Some(file) = studio.take_file() {
                    self.style = style_values(&file.style);
                }
                if field < self.style.len() && self.style[field] != value {
                    self.style[field] = value;
                    if let Err(error) = studio.restyle_take(style_of(&self.style)) {
                        studio.notify(&error, true);
                    }
                }
            }
            StartMsg::StyleClose => self.style_open = false,
            StartMsg::StyleAnnotate(kind) => {
                // The sheet steps aside so the annotation can be placed.
                self.style_open = false;
                if let Err(error) = studio.annotate_take(&kind) {
                    studio.notify(&error, true);
                }
            }
            StartMsg::StyleCaptions => {
                self.style_open = false;
                if let Some(clip) = studio.take_voice_clip() {
                    studio.handle(crate::panes::Msg::Captions(
                        crate::panes::captions::CaptionsMsg::OpenOnClip(clip),
                    ));
                }
            }
            StartMsg::RecordCancel => self.record.open = false,
            StartMsg::RecordPoll => {
                if self
                    .recording
                    .as_mut()
                    .is_some_and(|recording| recording.ended())
                {
                    self.record(studio);
                }
            }
            StartMsg::RecordThumbs(round, paths) => {
                if round == self.record.round {
                    if let Some(paths) = paths {
                        for source in &mut self.record.sources {
                            let key = format!(
                                "{}-{}",
                                if source.window { "window" } else { "display" },
                                source.id
                            );
                            if let Some(path) = paths[&key].as_str() {
                                source.thumb = slint::Image::load_from_path(Path::new(path)).ok();
                            }
                        }
                        Self::sweep_thumbs(round);
                    }
                    // While the sheet is up, the pictures stay live.
                    if self.record.open {
                        self.fetch_thumbs(1500);
                    }
                }
            }
            StartMsg::ImportCapcut => {
                let title = t("start.importCapcut");
                let drafts = concat_host::capcut::drafts_folder()
                    .map(|folder| folder.to_string_lossy().into_owned())
                    .unwrap_or_default();
                crate::host::after_dialog(
                    move || platform::pick_folder(&title, &drafts),
                    |studio, _, _, folder| {
                        studio.handle(crate::panes::Msg::Start(StartMsg::OpenChosen(folder)));
                    },
                );
            }
            // Both of the grid's verbs report through the toast, as Open
            // does: the sheet is down while a card is pressed, and a notice
            // inside it would go unseen.
            StartMsg::OpenRecent(path) => {
                // A folder that has gone says so in words, not as the
                // manifest file it could not read.
                if !projects::is_project(Path::new(&path)) {
                    studio.notify(&tf("start.folderMissing", &[&path]), true);
                    studio.recents = projects::recents(&studio.host.dirs.config);
                    return;
                }
                if let Err(error) = studio.open_project_at(&path) {
                    studio.notify(&error, true);
                }
            }
            StartMsg::ForgetRecent(path) => {
                if let Err(error) = projects::forget(&studio.host.dirs.config, &path) {
                    studio.notify(&error, true);
                }
                studio.recents = projects::recents(&studio.host.dirs.config);
            }
            StartMsg::DeleteRecent(path) => {
                let name = Path::new(&path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.clone());
                if !platform::confirm(
                    &tf("start.deleteConfirm", &[&name]),
                    &t("start.deleteConfirmNote"),
                    &t("start.moveToTrash"),
                ) {
                    return;
                }
                match platform::trash(&path) {
                    Ok(()) => {
                        let _ = projects::forget(&studio.host.dirs.config, &path);
                        studio.notify(&tf("start.deleted", &[&name]), false);
                    }
                    Err(error) => studio.notify(&error, true),
                }
                studio.recents = projects::recents(&studio.host.dirs.config);
            }
            StartMsg::RevealRecent(path) => {
                if let Err(error) = platform::reveal(&path) {
                    studio.notify(&error, true);
                }
            }
            StartMsg::SearchEdited(query) => self.query = query,
            StartMsg::Sort(sort) => {
                self.sort = if sort == SORT_NAME {
                    SORT_NAME
                } else {
                    SORT_RECENT
                };
            }
            StartMsg::Link(name) => {
                if name == "shortcuts" {
                    use crate::panes::settings::{SHORTCUTS_PAGE, SettingsMsg};
                    studio.handle(crate::panes::Msg::Settings(SettingsMsg::Open));
                    studio.handle(crate::panes::Msg::Settings(SettingsMsg::PageChanged(
                        SHORTCUTS_PAGE,
                    )));
                    return;
                }
                let Some(url) = link(&name) else {
                    log::warn!(
                        "start: the launch screen asked for a link called {name:?}, which there is none of; nothing opened"
                    );
                    return;
                };
                if let Err(error) = platform::open_link(&url) {
                    studio.notify(&tf("start.couldNotOpenLink", &[&url, &error]), true);
                }
            }
            StartMsg::Dropped(paths) => self.dropped_on(paths, studio),
        }
    }

    /// Files or folders dropped on the launch screen. A project folder
    /// among them opens, the first if there are several, as Open would;
    /// anything else is media, and puts up the new-project sheet with the
    /// files waiting to go into the project it makes.
    fn dropped_on(&mut self, paths: Vec<PathBuf>, studio: &mut Studio) {
        if self.busy {
            return;
        }
        if let Some(folder) = paths
            .iter()
            .find(|path| projects::is_project(path) || concat_host::capcut::is_draft(path))
        {
            self.dropped.clear();
            self.composing = false;
            Self::open_chosen(folder, &self.location, studio);
            return;
        }
        let media: Vec<PathBuf> = paths.into_iter().filter(|path| path.is_file()).collect();
        if media.is_empty() {
            studio.notify(&t("start.dropNothingToOpen"), true);
            return;
        }
        // A second drop while the sheet is up adds to the first.
        for path in media {
            if !self.dropped.contains(&path) {
                self.dropped.push(path);
            }
        }
        if !self.composing {
            self.update(StartMsg::Compose, studio);
        }
    }

    /// Makes the project the sheet describes and opens it. The sheet comes
    /// down with the project open behind it; a failure leaves it up, with
    /// the reason in its notice.
    fn create(&mut self, studio: &mut Studio) {
        let name = self.name.trim().to_owned();
        let name = if name.is_empty() {
            self.free_untitled()
        } else {
            name
        };
        let (width, height) = self.frame();
        let (num, den) = self.rate();
        if self.location.trim().is_empty() {
            self.error = t("start.chooseWhereProjectFolder");
            return;
        }
        let opened = projects::create(&self.location, &name, width, height, num, den, self.canvas)
            .inspect_err(|error| {
                log::error!(
                    "project: making {name} failed: {error}; the new-project sheet stays up"
                );
            })
            .and_then(|info| studio.open_project(info));
        self.busy = false;
        match opened {
            Ok(()) => {
                studio.prefs.last_project_location = Some(self.location.clone());
                studio.prefs.save(&studio.host.dirs);
                self.composing = false;
                self.error.clear();
                // What was dropped to start it goes in, the way an import
                // does: probed on a worker, with its own notice.
                let dropped = std::mem::take(&mut self.dropped);
                if !dropped.is_empty() {
                    studio.handle(crate::panes::Msg::Media(
                        crate::panes::media_bin::MediaMsg::Import(dropped),
                    ));
                }
            }
            Err(error) => self.error = error,
        }
    }

    /// Opens a project folder that already exists.
    ///
    /// The folder is checked before it is read, so picking the wrong one
    /// says which folder and what was wrong with it rather than reporting a
    /// missing file by its path — which is what `projects::open` has to say
    /// about a folder that was never a project in the first place.
    ///
    /// This is also what File › Open project does, from the menu bar of a
    /// window that already has a project in it. That is why it reports
    /// through the toast rather than through the sheet's notice: the sheet
    /// is down when this is pressed, and half the presses of this never see
    /// the launch screen at all.
    ///
    /// The picker runs with the studio unborrowed, as Browse's does, and
    /// the folder comes back as [`StartMsg::OpenChosen`]; see
    /// `host::after_dialog`.
    fn open(&self) {
        let title = t("start.openAProject");
        let current = self.location.clone();
        crate::host::after_dialog(
            move || platform::pick_folder(&title, &current),
            |studio, _, _, folder| {
                studio.handle(crate::panes::Msg::Start(StartMsg::OpenChosen(folder)));
            },
        );
    }

    /// The folder Open was answered with: checked, then opened. A CapCut
    /// draft is made a project of first, under `location` - where a new
    /// project goes - and the draft itself is left as it was (#477).
    fn open_chosen(folder: &Path, location: &str, studio: &mut Studio) {
        let path = folder.to_string_lossy().into_owned();
        if !projects::is_project(folder) && concat_host::capcut::is_draft(folder) {
            Self::import_capcut(folder, location, studio);
            return;
        }
        if !projects::is_project(folder) {
            studio.notify(&tf("start.notConcatProjectFolder", &[&path]), true);
            return;
        }
        if let Err(error) = studio.open_project_at(&path) {
            studio.notify(&error, true);
        }
    }

    /// Makes a project of the CapCut draft in `folder` and opens it, saying
    /// how much of it came across: what did not is named in the log.
    fn import_capcut(folder: &Path, location: &str, studio: &mut Studio) {
        let imported = concat_host::capcut::import(folder, location);
        match imported {
            Ok(import) => {
                let left = import.notes.len();
                if let Err(error) = studio.open_project(import.project) {
                    studio.notify(&error, true);
                    return;
                }
                let said = if left == 0 {
                    t("start.capcutImported")
                } else {
                    tf("start.capcutImportedSome", &[&left])
                };
                studio.notify(&said, false);
            }
            Err(error) => {
                log::error!(
                    "project: making a project of the draft {} failed: {error}; nothing was made",
                    folder.display()
                );
                studio.notify(&tf("start.capcutImportFailed", &[&error]), true);
            }
        }
    }

    /// Record screen. With a recording running, this is its Stop: the take
    /// becomes a project beside the others and opens, zooms and pointer
    /// already on the timeline. With none, the sheet goes up, its lists read
    /// from the recorder as it does.
    fn record(&mut self, studio: &mut Studio) {
        let Some(recording) = self.recording.take() else {
            self.record_open(studio);
            return;
        };
        let take = recording.folder().to_owned();
        let location = if self.location.trim().is_empty() {
            default_location()
        } else {
            self.location.clone()
        };
        let ended = match recording.stop() {
            Ok(ended) => ended,
            Err(error) => {
                studio.notify(&tf("start.recordingFailed", &[&error]), true);
                return;
            }
        };
        // Back before Start, or Discard: nothing to open.
        match ended["event"].as_str() {
            Some("cancelled") => return,
            Some("discarded") => {
                studio.notify(&t("record.discarded"), false);
                return;
            }
            _ => {}
        }
        // A project open in the window: the recording joins it, after what
        // it holds. Otherwise it is a project of its own.
        if studio.session.is_some() && !studio.on_start {
            match studio.append_take(&take) {
                Ok(()) => {
                    let seconds = ended["duration"].as_f64().unwrap_or(0.0).round();
                    studio.notify(&tf("start.recordingAppended", &[&seconds]), false);
                }
                Err(error) => {
                    log::error!(
                        "capture: {} was not added to the project: {error}",
                        take.display()
                    );
                    studio.notify(&tf("start.recordingFailed", &[&error]), true);
                }
            }
            return;
        }
        let made = Self::project_of_take(&take, &location).map(|path| (path, ended));
        match made {
            Ok((path, stopped)) => {
                if let Err(error) = studio.open_project_at(&path) {
                    studio.notify(&error, true);
                    return;
                }
                let seconds = stopped["duration"].as_f64().unwrap_or(0.0).round();
                studio.notify(&tf("start.recordingImported", &[&seconds]), false);
            }
            Err(error) => {
                log::error!(
                    "capture: {} did not become a project: {error}",
                    take.display()
                );
                studio.notify(&tf("start.recordingFailed", &[&error]), true);
            }
        }
    }

    /// Reads what can be recorded and puts the sheet up. Without leave to
    /// record the screen the sheet would only fail at Start, so that is
    /// said here, where it can be put right.
    fn record_open(&mut self, studio: &mut Studio) {
        use concat_host::capture;
        let allowed = capture::permissions(true)
            .ok()
            .and_then(|said| said["screenRecording"].as_bool())
            .unwrap_or(false);
        if !allowed {
            studio.notify(&t("record.notAllowed"), true);
            return;
        }
        let listed = match capture::sources() {
            Ok(listed) => listed,
            Err(error) => {
                studio.notify(&tf("start.recordingFailed", &[&error]), true);
                return;
            }
        };
        let text = |value: &serde_json::Value, key: &str| {
            value[key].as_str().unwrap_or_default().trim().to_owned()
        };
        let id =
            |value: &serde_json::Value| value["id"].as_u64().and_then(|id| u32::try_from(id).ok());
        let mut sources = Vec::new();
        for display in listed["displays"].as_array().into_iter().flatten() {
            if let Some(id) = id(display) {
                sources.push(RecordSource {
                    window: false,
                    id,
                    title: tf("record.display", &[&text(display, "name")]),
                    thumb: None,
                });
            }
        }
        for window in listed["windows"].as_array().into_iter().flatten() {
            let (app, title) = (text(window, "app"), text(window, "title"));
            // FinCut's own windows are left out of every picture.
            if window["pid"].as_u64() == Some(u64::from(std::process::id())) || app.is_empty() {
                continue;
            }
            let Some(id) = id(window) else { continue };
            let named = if title.is_empty() || title == app {
                app
            } else {
                format!("{app} - {title}")
            };
            let named: String = named.chars().take(64).collect();
            sources.push(RecordSource {
                window: true,
                id,
                title: tf("record.window", &[&named]),
                thumb: None,
            });
        }
        if sources.is_empty() {
            studio.notify(&t("record.noSources"), true);
            return;
        }
        let devices = capture::devices().unwrap_or(serde_json::Value::Null);
        let named = |key: &str| -> Vec<(String, String)> {
            devices[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(|device| (text(device, "id"), text(device, "name")))
                .collect()
        };
        self.record.cameras = named("cameras");
        self.record.microphones = named("microphones");
        self.record.sources = sources;
        // What was chosen last time, where it is still there.
        self.record.source = self.record.source.min(self.record.sources.len() - 1);
        self.record.camera = self.record.camera.min(self.record.cameras.len());
        self.record.microphone = self.record.microphone.min(self.record.microphones.len());
        self.record.open = true;
        self.fetch_thumbs(0);
    }

    /// Where the sheet's thumbnails are written.
    fn thumbs_dir() -> PathBuf {
        std::env::temp_dir().join("fincut-thumbs")
    }

    /// Asks the recorder for fresh thumbnails, after `delay_ms`, as a new
    /// round: each round's files have names of their own, since a picture
    /// read from a path is kept by that path.
    fn fetch_thumbs(&mut self, delay_ms: u64) {
        self.record.round += 1;
        let round = self.record.round;
        crate::host::spawn_long(
            move || {
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                concat_host::capture::thumbnails(&Self::thumbs_dir(), &format!("r{round}")).ok()
            },
            move |studio, _, _, paths| {
                studio.handle(crate::panes::Msg::Start(StartMsg::RecordThumbs(
                    round, paths,
                )));
            },
        );
    }

    /// Removes the thumbnails of rounds before `round`.
    fn sweep_thumbs(round: u64) {
        let keep = format!("r{round}-");
        if let Ok(entries) = std::fs::read_dir(Self::thumbs_dir()) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('r') && !name.starts_with(&keep) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }

    /// Start, on the sheet: the countdown runs over the screen being
    /// recorded, and the recording begins when it ends. This window is left
    /// out of the picture.
    fn record_go(&mut self, studio: &mut Studio) {
        use concat_host::capture::{Options, Recording};
        let Some(source) = self.record.sources.get(self.record.source) else {
            return;
        };
        let device = |list: &[(String, String)], chosen: usize| {
            chosen
                .checked_sub(1)
                .and_then(|index| list.get(index))
                .map(|(id, _)| id.clone())
        };
        let options = Options {
            display: (!source.window).then_some(source.id),
            window: source.window.then_some(source.id),
            fps: Some(if self.record.rate == 1 { 60 } else { 30 }),
            audio: Some(self.record.audio == 1),
            max_width: None,
            exclude: vec![std::process::id()],
            camera: device(&self.record.cameras, self.record.camera),
            microphone: device(&self.record.microphones, self.record.microphone),
            countdown: (self.record.countdown == 1).then_some(3),
        };
        self.record.open = false;
        match Recording::start(&Self::take_folder(), &options) {
            Ok((recording, _)) => self.recording = Some(recording),
            Err(error) => {
                log::error!("capture: the recording did not start: {error}");
                studio.notify(&tf("start.recordingFailed", &[&error]), true);
            }
        }
    }

    /// Where a take is kept: beside the app's other large state, by the time.
    fn take_folder() -> PathBuf {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let movies = dirs::video_dir()
            .or_else(|| dirs::home_dir().map(|home| home.join("Movies")))
            .unwrap_or_else(std::env::temp_dir);
        movies
            .join("FinCut")
            .join("takes")
            .join(format!("take-{seconds}"))
    }

    /// A new project under `location` holding `take`, laid out and saved.
    /// Made through the API, whose `take.import` is the one place a take
    /// becomes an edit; the window then opens the folder like any other.
    fn project_of_take(take: &Path, location: &str) -> Result<String, String> {
        use concat_api::{Api, Request, Response};
        std::fs::create_dir_all(location)
            .map_err(|error| format!("could not make {location}: {error}"))?;
        let name = (1..)
            .map(|n| {
                if n == 1 {
                    "Recording".to_owned()
                } else {
                    format!("Recording {n}")
                }
            })
            .find(|name| !Path::new(location).join(name).exists())
            .unwrap_or_else(|| "Recording".to_owned());
        let path = Path::new(location)
            .join(&name)
            .to_string_lossy()
            .into_owned();
        let mut api = Api::new(std::sync::Arc::new(|_| {}))?;
        let mut ask = |request: Request| match api.dispatch(request) {
            Response::Result(_) => Ok(()),
            Response::Error(error) => Err(error.message),
        };
        ask(Request::ProjectCreate {
            location: location.to_owned(),
            name,
            video: None,
        })?;
        ask(Request::TakeImport {
            path: path.clone(),
            take: take.to_string_lossy().into_owned(),
        })?;
        ask(Request::ProjectSave {
            path: path.clone(),
            name: None,
        })?;
        ask(Request::ProjectClose {
            path: path.clone(),
            save: false,
        })?;
        Ok(path)
    }

    /// The first untitled name with no folder of that name where the sheet
    /// says the project goes. Any folder counts, not only a project: a new
    /// project is not made inside something that is already there.
    fn free_untitled(&self) -> String {
        let location = self.location.trim();
        if location.is_empty() {
            return untitled();
        }
        first_free_untitled(|folder| Path::new(location).join(folder).exists())
    }

    /// Whether the frame is typed rather than picked.
    fn custom_frame(&self) -> bool {
        self.size >= SIZES.len()
    }

    /// Whether the rate is typed rather than picked.
    fn custom_rate_on(&self) -> bool {
        self.rate >= RATES.len()
    }

    /// The frame the sheet describes: the typed one, or the shape at the
    /// size.
    fn frame(&self) -> (u32, u32) {
        if self.custom_frame() {
            self.custom_size
        } else {
            frame_size(self.aspect, self.size)
        }
    }

    /// The rate the sheet describes, as an exact fraction.
    fn rate(&self) -> (i64, i64) {
        if self.custom_rate_on() {
            self.custom_rate
        } else {
            let (_, num, den) = RATES[self.rate];
            (num, den)
        }
    }

    /// The sheet as Slint shows it.
    pub fn data(&self) -> StartData {
        let (width, height) = self.frame();
        let (num, den) = self.rate();
        StartData {
            composing: self.composing,
            can_record: self.can_record,
            recording: self.recording.is_some(),
            record_sheet: self.record.open,
            style_open: self.style_open,
            style_available: false,
            style_values: slint::ModelRc::from(std::rc::Rc::new(slint::VecModel::from(
                self.style
                    .iter()
                    .map(|&value| value as i32)
                    .collect::<Vec<i32>>(),
            ))),
            record_sources: names(
                self.record
                    .sources
                    .iter()
                    .map(|source| source.title.clone()),
            ),
            record_thumbs: slint::ModelRc::from(std::rc::Rc::new(slint::VecModel::from(
                self.record
                    .sources
                    .iter()
                    .map(|source| crate::ui::RecordThumb {
                        title: source.title.as_str().into(),
                        image: source.thumb.clone().unwrap_or_default(),
                        window: source.window,
                    })
                    .collect::<Vec<_>>(),
            ))),
            record_source: self.record.source as i32,
            record_cameras: stable_names(
                "cameras",
                std::iter::once(t("record.none"))
                    .chain(self.record.cameras.iter().map(|(_, name)| name.clone())),
            ),
            record_camera: self.record.camera as i32,
            record_mics: stable_names(
                "mics",
                std::iter::once(t("record.none"))
                    .chain(self.record.microphones.iter().map(|(_, name)| name.clone())),
            ),
            record_mic: self.record.microphone as i32,
            record_rate: self.record.rate as i32,
            record_countdown: self.record.countdown as i32,
            record_audio: self.record.audio as i32,
            name: self.name.as_str().into(),
            location: self.location.as_str().into(),
            aspect: self.aspect as i32,
            size: self.size as i32,
            rate: self.rate as i32,
            size_readout: format!("{width} x {height}").into(),
            canvas: slint::Color::from_argb_u8(
                self.canvas[3],
                self.canvas[0],
                self.canvas[1],
                self.canvas[2],
            ),
            custom_width: width as f32,
            custom_height: height as f32,
            custom_fps: fps_of(num, den) as f32,
            frame_aspect: width as f32 / height.max(1) as f32,
            rate_readout: format!("{num}/{den} fps").into(),
            rate_options: slint::ModelRc::from(std::rc::Rc::new(slint::VecModel::from(
                RATES
                    .iter()
                    .map(|(label, _, _)| slint::SharedString::from(format!("{label} fps")))
                    .chain(std::iter::once(t("common.custom").into()))
                    .collect::<Vec<_>>(),
            ))),
            busy: self.busy,
            error: self.error.as_str().into(),
            dropped: self.dropped.len() as i32,
            query: self.query.as_str().into(),
            sort: self.sort,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// New projects go on the desktop the system names, or under the home
    /// folder's Desktop when it names none.
    #[test]
    fn new_projects_go_on_the_desktop() {
        let home = |name: &str| format!("/home/{name}");
        assert_eq!(
            PathBuf::from(location_on(Some(PathBuf::from("/desk")), home)),
            Path::new("/desk").join("FinCut")
        );
        assert_eq!(location_on(None, home), "/home/Desktop/FinCut");
    }

    /// The next untitled name skips every folder already there, and starts
    /// over at the plain name once that is free again.
    #[test]
    fn a_second_untitled_project_gets_a_name_of_its_own() {
        // The name is the interface's, so the test holds English while it
        // reads it: another test may choose a language at any moment.
        let _english = crate::i18n::language_lock();
        assert_eq!(first_free_untitled(|_| false), "Untitled project");
        let taken = ["Untitled project", "Untitled project 2"];
        assert_eq!(
            first_free_untitled(|folder| taken.contains(&folder)),
            "Untitled project 3"
        );
        let taken = ["Untitled project 2"];
        assert_eq!(
            first_free_untitled(|folder| taken.contains(&folder)),
            "Untitled project"
        );
    }

    /// The search finds by every word, in the name or the folder, and the
    /// sort by name ignores case; the list's own order is the recent one.
    #[test]
    fn the_projects_search_and_sort() {
        let recent = |name: &str, path: &str| projects::Recent {
            info: projects::ProjectInfo {
                canvas: [0, 0, 0, 255],
                path: path.into(),
                name: name.into(),
                width: 1920,
                height: 1080,
                rate_num: 30,
                rate_den: 1,
                opened_at: 0,
            },
            present: true,
            edited_at: None,
        };
        let list = [
            recent("beach vlog", "/v/summer/beach"),
            recent("Podcast 12", "/v/pods/12"),
            recent("Apple ad", "/v/clients/apple"),
        ];
        let names = |shown: Vec<&projects::Recent>| -> Vec<String> {
            shown
                .iter()
                .map(|recent| recent.info.name.clone())
                .collect()
        };
        assert_eq!(
            names(shown(&list, "", SORT_RECENT)),
            ["beach vlog", "Podcast 12", "Apple ad"]
        );
        assert_eq!(
            names(shown(&list, "", SORT_NAME)),
            ["Apple ad", "beach vlog", "Podcast 12"]
        );
        assert_eq!(names(shown(&list, "SUMMER", SORT_RECENT)), ["beach vlog"]);
        assert_eq!(names(shown(&list, "pod 12", SORT_RECENT)), ["Podcast 12"]);
        assert!(shown(&list, "nothing", SORT_RECENT).is_empty());
    }

    /// Every link the launch screen sends goes somewhere, and the release
    /// notes are this build's tag.
    #[test]
    fn every_link_has_an_address() {
        for name in [
            "guides",
            "report",
            "github",
            "discord",
            "website",
            "release-notes",
        ] {
            assert!(
                link(name).is_some_and(|url| url.starts_with("https://")),
                "{name}"
            );
        }
        assert_eq!(
            link("release-notes").unwrap(),
            format!("{REPOSITORY}/releases")
        );
        assert_eq!(link("nowhere"), None);
    }

    /// Only a name the sheet made up is replaced; a typed one is kept.
    #[test]
    fn only_a_made_up_name_moves_on() {
        let _english = crate::i18n::language_lock();
        for name in [
            "",
            "  ",
            "Untitled project",
            "Untitled project 2",
            "Untitled project 41",
        ] {
            assert!(is_untitled(name), "{name:?}");
        }
        for name in [
            "My film",
            "Untitled project 1",
            "Untitled project two",
            "Untitled projects",
            "Untitled project 2 final",
        ] {
            assert!(!is_untitled(name), "{name:?}");
        }
    }

    /// Composing again after a project was made in the same place offers
    /// the next free name, not the one that would be refused.
    #[test]
    fn compose_offers_a_name_that_is_free_in_the_location() {
        let _english = crate::i18n::language_lock();
        let root = std::env::temp_dir().join(format!("concat-untitled-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Untitled project")).unwrap();
        let pane = StartPane {
            location: root.to_string_lossy().into_owned(),
            ..StartPane::default()
        };
        assert_eq!(pane.free_untitled(), "Untitled project 2");
        let _ = std::fs::remove_dir_all(&root);
    }
}

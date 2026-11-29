// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts

//! The recorder's event log as typed tracks on the take's own clock.
//!
//! Every event carries `h`, a reading of the host's monotonic clock;
//! `meta.firstFrameHost` is the same clock at the first video frame, and
//! the difference is seconds into the picture.

use std::path::Path;

use serde_json::Value;

/// What `meta.json` says of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meta {
    /// The picture's width in pixels: the space every event is in.
    pub width: u32,
    /// Its height.
    pub height: u32,
    /// Its length in seconds.
    pub duration: f64,
    /// The host clock at its first frame.
    pub first_frame_host: f64,
}

/// A click.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    /// Seconds into the take.
    pub t: f64,
    /// Across, in picture pixels.
    pub x: f64,
    /// Down.
    pub y: f64,
    /// Which button; 0 is the primary.
    pub button: i64,
}

/// A window brought to the front, with its rectangle when it was known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppSwitch {
    /// Seconds into the take.
    pub t: f64,
    /// The window: x, y, width, height.
    pub rect: Option<(f64, f64, f64, f64)>,
}

/// Everything the person did, in time order.
#[derive(Clone, Debug, Default)]
pub struct Input {
    /// Pointer samples: time, x, y.
    pub moves: Vec<(f64, f64, f64)>,
    /// Clicks.
    pub clicks: Vec<Click>,
    /// Button changes: time, down, button.
    pub presses: Vec<(f64, bool, i64)>,
    /// Scroll events: time, x, y.
    pub scrolls: Vec<(f64, f64, f64)>,
    /// Key presses, by time.
    pub keys: Vec<f64>,
    /// Windows brought forward.
    pub apps: Vec<AppSwitch>,
}

impl Input {
    /// Where the pointer was at `t`: between the two samples either side.
    pub fn position_at(&self, t: f64) -> Option<(f64, f64)> {
        let moves = &self.moves;
        let first = moves.first()?;
        if t <= first.0 {
            return Some((first.1, first.2));
        }
        let last = moves[moves.len() - 1];
        if t >= last.0 {
            return Some((last.1, last.2));
        }
        let hi = moves.partition_point(|sample| sample.0 <= t);
        let (a, b) = (moves[hi - 1], moves[hi]);
        let span = b.0 - a.0;
        let f = if span > 0.0 { (t - a.0) / span } else { 0.0 };
        Some((a.1 + (b.1 - a.1) * f, a.2 + (b.2 - a.2) * f))
    }
}

/// Reads `meta.json` and `events.jsonl` from a take's folder.
pub fn read(folder: &Path) -> Result<(Meta, Input), String> {
    let meta = std::fs::read_to_string(folder.join("meta.json"))
        .map_err(|error| format!("{} is not a take: no meta.json ({error})", folder.display()))?;
    let events = std::fs::read_to_string(folder.join("events.jsonl")).unwrap_or_default();
    parse(&meta, &events)
}

/// The same from the two files' text.
pub fn parse(meta: &str, events: &str) -> Result<(Meta, Input), String> {
    let value: Value = serde_json::from_str(meta)
        .map_err(|error| format!("the take's meta.json does not read: {error}"))?;
    let number = |pointer: &str| value.pointer(pointer).and_then(Value::as_f64);
    let meta = Meta {
        width: number("/capture/width").ok_or("the take's meta.json has no capture width")? as u32,
        height: number("/capture/height").ok_or("the take's meta.json has no capture height")?
            as u32,
        duration: number("/duration").ok_or("the take's meta.json has no duration")?,
        first_frame_host: number("/firstFrameHost").unwrap_or(0.0),
    };
    if meta.width == 0 || meta.height == 0 {
        return Err("the take's picture has no size".to_owned());
    }

    let mut input = Input::default();
    for line in events.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let Some(host) = event.get("h").and_then(Value::as_f64) else {
            continue;
        };
        let t = host - meta.first_frame_host;
        let field = |name: &str| event.get(name).and_then(Value::as_f64);
        let button = event.get("b").and_then(Value::as_i64).unwrap_or(0);
        match event.get("k").and_then(Value::as_str).unwrap_or_default() {
            "m" => {
                if let (Some(x), Some(y)) = (field("x"), field("y")) {
                    input.moves.push((t, x, y));
                }
            }
            kind @ ("down" | "up") => input.presses.push((t, kind == "down", button)),
            "click" => {
                if let (Some(x), Some(y)) = (field("x"), field("y")) {
                    input.clicks.push(Click { t, x, y, button });
                }
            }
            "scroll" => {
                if let (Some(x), Some(y)) = (field("x"), field("y")) {
                    input.scrolls.push((t, x, y));
                }
            }
            "key" => input.keys.push(t),
            "app" => {
                let rect = match (field("x"), field("y"), field("w"), field("h_px")) {
                    (Some(x), Some(y), Some(w), Some(h)) if w > 0.0 && h > 0.0 => {
                        Some((x, y, w, h))
                    }
                    _ => None,
                };
                input.apps.push(AppSwitch { t, rect });
            }
            _ => {}
        }
    }
    input.moves.sort_by(|a, b| a.0.total_cmp(&b.0));
    input.clicks.sort_by(|a, b| a.t.total_cmp(&b.t));
    input.presses.sort_by(|a, b| a.0.total_cmp(&b.0));
    input.scrolls.sort_by(|a, b| a.0.total_cmp(&b.0));
    input.keys.sort_by(f64::total_cmp);
    input.apps.sort_by(|a, b| a.t.total_cmp(&b.t));

    // The button poll is the reliable click source: a press the monitor
    // never reported as a click becomes one, where the pointer was.
    for &(t, down, button) in &input.presses.clone() {
        if !down {
            continue;
        }
        let heard = input
            .clicks
            .iter()
            .any(|click| (click.t - t).abs() < 0.08 && click.button == button);
        if !heard && let Some((x, y)) = input.position_at(t) {
            input.clicks.push(Click { t, x, y, button });
        }
    }
    input.clicks.sort_by(|a, b| a.t.total_cmp(&b.t));
    Ok((meta, input))
}

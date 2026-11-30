// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts

//! A take: a screen recording with no pointer in it, and beside it what
//! the person did while it ran.
//!
//! The recorder (`fork/recorder`) writes three files into a folder -
//! `screen.mp4`, `events.jsonl` and `meta.json` - and this crate reads
//! the last two and says what an edit of the first should be: where the
//! camera is at every instant ([`Camera`]), where the pointer is
//! ([`CursorTrack`]), and both as keys on a timeline ([`plan`]).
//!
//! The picture has no pointer on purpose. One burned into the pixels
//! cannot be smoothed, resized or hidden; one drawn afterwards from the
//! recorded samples can be all three, and it is what the zoom follows.
//!
//! The planning is DemoDog's (github.com/justynroberts/demodog, MIT:
//! `autozoom.ts`, `camera.ts`, `cursorTrack.ts`, `input.ts`), carried
//! over function for function, with its reasons:
//!
//! - **Moments cluster in space as well as time.** Two clicks a second
//!   apart in opposite corners are two shots; as one, their box is too
//!   wide to be a zoom at all, and the shot is dropped.
//! - **Overlapping shots are trimmed, never averaged**, and short gaps
//!   between shots are bridged: pulling out for a moment and punching
//!   back in is what "zooming too much" is.
//! - **The pointer's filter runs both ways.** A filter that only looks
//!   back lags, and a pointer that trails its own clicks looks broken.
//!   Run again from the end, the lag cancels; possible only because
//!   this is done afterwards.
//!
//! Everything here is a pure function of the take and a time. Nothing
//! is drawn and nothing is written.

use std::path::Path;

mod camera;
mod cursor;
mod input;
mod zoom;

pub use camera::Camera;
pub use cursor::{CursorSettings, CursorTrack};
pub use input::{Click, Input, Meta, read};
pub use zoom::{Segment, Triggers, ZoomSettings, segments};

/// One key on a clip: where along the clip (`0..=1`), and the value.
pub type Key = (f64, f64);

/// A click as it lands in the frame: when, where (as offsets from the
/// frame's centre, in shares of its width and height) and how far in the
/// camera was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    /// Seconds into the take.
    pub time: f64,
    /// Across, from the centre.
    pub x: f64,
    /// Down, from the centre.
    pub y: f64,
    /// The camera's magnification then.
    pub zoom: f64,
}

/// A take as keys on a timeline whose frame is `width` by `height`.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// The take's length in seconds.
    pub duration: f64,
    /// The zoom shots the keys were drawn from.
    pub segments: Vec<Segment>,
    /// The screen clip's scale, over its fitted size.
    pub screen_scale: Vec<Key>,
    /// The screen clip's offset across, in shares of the frame.
    pub screen_x: Vec<Key>,
    /// The screen clip's offset down.
    pub screen_y: Vec<Key>,
    /// The pointer clip's offset across.
    pub pointer_x: Vec<Key>,
    /// The pointer clip's offset down.
    pub pointer_y: Vec<Key>,
    /// The pointer clip's scale: it grows a little with the zoom.
    pub pointer_scale: Vec<Key>,
    /// The pointer clip's opacity: it goes when the hand is still.
    pub pointer_opacity: Vec<Key>,
    /// The clicks.
    pub rings: Vec<Ring>,
    /// The frame the picture is seen through, as a mask on the screen clip
    /// in the clip's own terms: its size as shares of the picture's shorter
    /// side, unscaled...
    pub frame_size: (f64, f64),
    /// ...and keyed: where its centre is, as shares of the picture's width
    /// and height from its middle, and its scale. The frame stays where it
    /// is on screen while the picture zooms behind it, as DemoDog's does.
    pub frame_x: Vec<Key>,
    /// See [`Plan::frame_x`].
    pub frame_y: Vec<Key>,
    /// See [`Plan::frame_x`].
    pub frame_scale: Vec<Key>,
}

/// How the take is laid out in the frame, beyond where the camera looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The share of the frame the picture fills; less leaves a border of
    /// background round it. 1 is edge to edge.
    pub fill: f64,
    /// The pointer's size, as a multiple of its usual.
    pub pointer: f64,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            fill: 1.0,
            pointer: 1.0,
        }
    }
}

/// The pointer clip's scale at no zoom, over a square picture fitted to
/// the frame.
const POINTER_SCALE: f64 = 0.085;
/// Keys are sampled this often and then thinned.
const STEP: f64 = 1.0 / 30.0;

/// Plans the take in `folder` for a frame of `width` by `height`.
pub fn plan(folder: &Path, width: u32, height: u32) -> Result<Plan, String> {
    let (meta, input) = read(folder)?;
    Ok(plan_of(
        &meta,
        &input,
        &ZoomSettings::default(),
        &CursorSettings::default(),
        width,
        height,
    ))
}

/// Plans a take already read, with the settings given.
pub fn plan_of(
    meta: &Meta,
    input: &Input,
    zoom: &ZoomSettings,
    cursor: &CursorSettings,
    width: u32,
    height: u32,
) -> Plan {
    plan_laid(meta, input, zoom, cursor, &Layout::default(), width, height)
}

/// [`plan_of`], laid out as `layout` says.
pub fn plan_laid(
    meta: &Meta,
    input: &Input,
    zoom: &ZoomSettings,
    cursor: &CursorSettings,
    layout: &Layout,
    width: u32,
    height: u32,
) -> Plan {
    plan_shots(meta, input, zoom, cursor, layout, width, height, None)
}

/// [`plan_laid`] through the zoom `shots` given, when they are, rather
/// than those the input calls for: zooms someone has moved, trimmed or
/// deleted by hand.
#[allow(clippy::too_many_arguments)]
pub fn plan_shots(
    meta: &Meta,
    input: &Input,
    zoom: &ZoomSettings,
    cursor: &CursorSettings,
    layout: &Layout,
    width: u32,
    height: u32,
    shots: Option<Vec<Segment>>,
) -> Plan {
    let pad = layout.fill.clamp(0.3, 1.0);
    let source = (f64::from(meta.width), f64::from(meta.height));
    let (frame_w, frame_h) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let duration = meta.duration.max(0.001);
    let track = CursorTrack::new(input, duration, cursor);
    let shots = shots.unwrap_or_else(|| segments(input, zoom, source, duration));
    let camera = Camera::new(
        &shots,
        zoom.smoothing,
        Some(&track),
        source,
        frame_w / frame_h,
    );
    let (base_x, base_y, base_w, base_h) = camera.base();

    // A clip's scale is over its fitted size. Filling the frame is what
    // makes the base viewport the whole of it, and a zoom multiplies that.
    let fit = (frame_w / source.0).min(frame_h / source.1);
    let fill = (frame_w / (source.0 * fit)).max(frame_h / (source.1 * fit));

    let shorter = source.0.min(source.1);
    let mut plan = Plan {
        duration,
        frame_size: (base_w / shorter, base_h / shorter),
        ..Plan::default()
    };
    let count = (duration / STEP).floor() as usize;
    let times = (0..=count).map(|i| i as f64 * STEP).chain([duration]);
    for time in times {
        let ((vx, vy, vw, vh), magnification) = camera.at(time);
        let at = time / duration;
        // The viewport's centre, as a share of the base viewport from its
        // middle: the screen moves the other way to bring it to centre.
        let u = (vx + vw / 2.0 - base_x) / base_w - 0.5;
        let v = (vy + vh / 2.0 - base_y) / base_h - 0.5;
        plan.screen_scale.push((at, fill * magnification * pad));
        plan.screen_x.push((at, -u * magnification * pad));
        plan.screen_y.push((at, -v * magnification * pad));
        plan.frame_x.push((at, (vx + vw / 2.0) / source.0 - 0.5));
        plan.frame_y.push((at, (vy + vh / 2.0) / source.1 - 0.5));
        plan.frame_scale.push((at, 1.0 / magnification));
        let (px, py, opacity) = track.at(time);
        plan.pointer_x.push((at, ((px - vx) / vw - 0.5) * pad));
        plan.pointer_y.push((at, ((py - vy) / vh - 0.5) * pad));
        plan.pointer_scale.push((
            at,
            POINTER_SCALE * layout.pointer * pad * (1.0 + (magnification - 1.0) * 0.6),
        ));
        plan.pointer_opacity.push((at, opacity));
    }
    plan.screen_scale = thin(&plan.screen_scale, 0.002);
    plan.screen_x = thin(&plan.screen_x, 0.0008);
    plan.screen_y = thin(&plan.screen_y, 0.0008);
    plan.pointer_x = thin(&plan.pointer_x, 0.0008);
    plan.pointer_y = thin(&plan.pointer_y, 0.0008);
    plan.pointer_scale = thin(&plan.pointer_scale, 0.002);
    plan.pointer_opacity = thin(&plan.pointer_opacity, 0.01);
    plan.frame_x = thin(&plan.frame_x, 0.0005);
    plan.frame_y = thin(&plan.frame_y, 0.0005);
    plan.frame_scale = thin(&plan.frame_scale, 0.001);

    for click in &input.clicks {
        if click.t < 0.0 || click.t > duration {
            continue;
        }
        let ((vx, vy, vw, vh), magnification) = camera.at(click.t);
        plan.rings.push(Ring {
            time: click.t,
            x: ((click.x - vx) / vw - 0.5) * pad,
            y: ((click.y - vy) / vh - 0.5) * pad,
            zoom: magnification * pad,
        });
    }
    plan.segments = shots;
    plan
}

/// Drops the samples a straight line between their neighbours already
/// says, so a held shot is two keys and a move is as many as it bends.
pub fn thin(keys: &[Key], tolerance: f64) -> Vec<Key> {
    if keys.len() < 3 {
        return keys.to_vec();
    }
    let mut out = vec![keys[0]];
    for i in 1..keys.len() - 1 {
        let (a_at, a_value) = out[out.len() - 1];
        let (at, value) = keys[i];
        let (b_at, b_value) = keys[i + 1];
        let span = b_at - a_at;
        let line = if span > 0.0 {
            a_value + (b_value - a_value) * (at - a_at) / span
        } else {
            a_value
        };
        if (value - line).abs() > tolerance {
            out.push(keys[i]);
        }
    }
    out.push(keys[keys.len() - 1]);
    out
}

#[cfg(test)]
mod tests;

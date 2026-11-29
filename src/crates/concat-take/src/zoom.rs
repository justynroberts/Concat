// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts

//! Zoom shots from what the person did: moments of interest, clustered
//! into shots, each framed around what it holds, then joined so the
//! camera does not bounce.

use crate::input::Input;

/// What starts a shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triggers {
    /// A click.
    pub clicks: bool,
    /// The start of a scroll.
    pub scrolls: bool,
    /// Typing.
    pub keys: bool,
    /// A window brought forward.
    pub app_switches: bool,
    /// The pointer arriving somewhere and stopping.
    pub dwell: bool,
}

/// How the camera behaves. The defaults are DemoDog's, tuned on real takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomSettings {
    /// The closest a shot goes.
    pub max_scale: f64,
    /// Below this a framing is not a zoom, and makes no shot.
    pub min_scale: f64,
    /// Seconds a shot starts before its first moment.
    pub lead: f64,
    /// Seconds it holds after its last.
    pub hold: f64,
    /// Moments this close in time may share a shot.
    pub merge_gap: f64,
    /// Shots this close are joined rather than released between.
    pub bridge_gap: f64,
    /// Seconds at the start held wide: the establishing frame.
    pub opening_hold: f64,
    /// A shot this long may release, however close the next is.
    pub max_shot: f64,
    /// Seconds to move in.
    pub ease_in: f64,
    /// Seconds to move out.
    pub ease_out: f64,
    /// How far the framing follows the pointer while in, `0..=1`.
    pub follow: f64,
    /// The spread, in seconds, of the smoothing over time.
    pub smoothing: f64,
    /// What starts a shot.
    pub triggers: Triggers,
}

impl Default for ZoomSettings {
    fn default() -> Self {
        ZoomSettings {
            max_scale: 2.1,
            min_scale: 1.25,
            lead: 0.55,
            hold: 1.4,
            merge_gap: 1.8,
            bridge_gap: 1.4,
            opening_hold: 1.5,
            max_shot: 7.0,
            ease_in: 1.25,
            ease_out: 1.1,
            follow: 0.42,
            smoothing: 0.16,
            triggers: Triggers {
                clicks: true,
                scrolls: true,
                keys: false,
                app_switches: true,
                dwell: true,
            },
        }
    }
}

/// One zoom shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    /// When it starts moving in, in seconds.
    pub start: f64,
    /// When it has moved out.
    pub end: f64,
    /// Seconds to move in.
    pub ease_in: f64,
    /// Seconds to move out.
    pub ease_out: f64,
    /// Its magnification.
    pub scale: f64,
    /// What it is centred on, across, in picture pixels.
    pub x: f64,
    /// And down.
    pub y: f64,
    /// How far it follows the pointer.
    pub follow: f64,
}

struct Moment {
    t: f64,
    x: f64,
    y: f64,
    weight: f64,
    rect: Option<(f64, f64, f64, f64)>,
}

type Bounds = (f64, f64, f64, f64);

/// The shots of a take `duration` seconds long, in a picture of `source`.
pub fn segments(
    input: &Input,
    s: &ZoomSettings,
    source: (f64, f64),
    duration: f64,
) -> Vec<Segment> {
    let moments = moments(input, s, source, duration);
    let mut shots = Vec::new();
    for group in cluster(&moments, s.merge_gap, source, s.min_scale) {
        let mut bounds = None;
        let (mut cx, mut cy, mut weight) = (0.0, 0.0, 0.0);
        for moment in group {
            bounds = Some(extend(bounds, moment));
            cx += moment.x * moment.weight;
            cy += moment.y * moment.weight;
            weight += moment.weight;
        }
        let (Some(bounds), Some(first), Some(last)) = (bounds, group.first(), group.last()) else {
            continue;
        };
        let scale = fit_scale(bounds, source).clamp(s.min_scale, s.max_scale);
        if scale < s.min_scale + 0.001 {
            continue;
        }
        // The opening is held wide: a shot that begins at 0 denies the
        // establishing frame, and reads as being zoomed throughout.
        let start = s.opening_hold.max(first.t - s.lead);
        let end = duration.min(last.t + s.hold);
        if end - start < 0.5 {
            continue;
        }
        let weight = if weight > 0.0 { weight } else { 1.0 };
        shots.push(Segment {
            start,
            end,
            ease_in: s.ease_in,
            ease_out: s.ease_out,
            scale,
            x: cx / weight,
            y: cy / weight,
            follow: s.follow,
        });
    }
    stitch(shots, s.bridge_gap, s.max_shot, source)
}

fn moments(input: &Input, s: &ZoomSettings, source: (f64, f64), duration: f64) -> Vec<Moment> {
    let mut out = Vec::new();
    let plain = |t, x, y, weight| Moment {
        t,
        x,
        y,
        weight,
        rect: None,
    };
    if s.triggers.clicks {
        for click in &input.clicks {
            if click.t >= 0.0 && click.t <= duration {
                out.push(plain(click.t, click.x, click.y, 1.0));
            }
        }
    }
    if s.triggers.scrolls {
        // A scroll fires dozens of events; only the start of each burst
        // is a moment.
        let mut last = f64::NEG_INFINITY;
        for &(t, x, y) in &input.scrolls {
            if t - last > 0.9 {
                out.push(plain(t, x, y, 0.55));
            }
            last = t;
        }
    }
    if s.triggers.keys {
        let mut last = f64::NEG_INFINITY;
        for &t in &input.keys {
            if t - last > 0.8
                && let Some((x, y)) = input.position_at(t)
            {
                out.push(plain(t, x, y, 0.5));
            }
            last = t;
        }
    }
    if s.triggers.app_switches {
        for app in &input.apps {
            let Some((x, y, w, h)) = app.rect else {
                continue;
            };
            if app.t < 0.4 || app.t > duration {
                continue;
            }
            // Clipped to the picture: a window off the screen would drag
            // the framing outside it.
            let (x1, y1) = (x.max(0.0), y.max(0.0));
            let (x2, y2) = ((x + w).min(source.0), (y + h).min(source.1));
            if x2 <= x1 || y2 <= y1 || x2 - x1 < source.0 * 0.12 {
                continue;
            }
            out.push(Moment {
                t: app.t,
                x: x1 + (x2 - x1) / 2.0,
                y: y1 + (y2 - y1) / 2.0,
                weight: 0.75,
                rect: Some((x1, y1, x2 - x1, y2 - y1)),
            });
        }
    }
    if s.triggers.dwell {
        out.extend(dwell(input));
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

/// A fast move that ends in a stop is the person arriving somewhere,
/// usually just before they read or click. Catching it lets the zoom lead
/// the action rather than chase it.
fn dwell(input: &Input) -> Vec<Moment> {
    let moves = &input.moves;
    let mut out = Vec::new();
    if moves.len() < 8 {
        return out;
    }
    // A cooldown matters more than the thresholds: without one a slow
    // sweep across the screen is a moment every stride.
    let mut last_emit = f64::NEG_INFINITY;
    for i in 0..moves.len() {
        let m = moves[i];
        if m.0 - last_emit < 2.0 {
            continue;
        }
        let mut travelled = 0.0;
        let mut j = i;
        while j > 0 && m.0 - moves[j - 1].0 < 0.5 {
            travelled += (moves[j].1 - moves[j - 1].1).hypot(moves[j].2 - moves[j - 1].2);
            j -= 1;
        }
        if travelled < 300.0 {
            continue;
        }
        let mut moved: f64 = 0.0;
        let mut k = i + 1;
        while k < moves.len() && moves[k].0 - m.0 < 0.45 {
            moved = moved.max((moves[k].1 - m.1).hypot(moves[k].2 - m.2));
            k += 1;
        }
        // A real pause after it, not the end of the samples.
        if k >= moves.len() || moved > 20.0 {
            continue;
        }
        out.push(Moment {
            t: m.0,
            x: m.1,
            y: m.2,
            weight: 0.45,
            rect: None,
        });
        last_emit = m.0;
    }
    out
}

fn extend(bounds: Option<Bounds>, moment: &Moment) -> Bounds {
    let (x, y, w, h) = moment.rect.unwrap_or((moment.x, moment.y, 0.0, 0.0));
    let b = bounds.unwrap_or((
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ));
    (b.0.min(x), b.1.min(y), b.2.max(x + w), b.3.max(y + h))
}

/// The magnification that frames these bounds with room around them: a
/// zoom cropped hard to the click loses what makes the action readable.
fn fit_scale(bounds: Bounds, source: (f64, f64)) -> f64 {
    let margin = source.0 * 0.15;
    let span_w = bounds.2 - bounds.0 + margin * 2.0;
    let span_h = bounds.3 - bounds.1 + margin * 2.0;
    (source.0 / span_w).min(source.1 / span_h)
}

fn cluster(moments: &[Moment], gap: f64, source: (f64, f64), min_scale: f64) -> Vec<&[Moment]> {
    let mut groups = Vec::new();
    let mut from = 0;
    let mut bounds: Option<Bounds> = None;
    for (i, moment) in moments.iter().enumerate() {
        if i == from {
            bounds = Some(extend(None, moment));
            continue;
        }
        let widened = extend(bounds, moment);
        let apart = moment.t - moments[i - 1].t > gap;
        if apart || fit_scale(widened, source) < min_scale {
            groups.push(&moments[from..i]);
            from = i;
            bounds = Some(extend(None, moment));
        } else {
            bounds = Some(widened);
        }
    }
    if from < moments.len() {
        groups.push(&moments[from..]);
    }
    groups
}

/// Whether two shots look at roughly the same thing, judged against the
/// viewport they are framed at: 300 pixels apart is one shot at 1.3x and
/// two at 3x.
fn same_area(a: &Segment, b: &Segment, source: (f64, f64)) -> bool {
    let scale = a.scale.min(b.scale);
    (a.x - b.x).abs() < source.0 / scale * 0.3 && (a.y - b.y).abs() < source.1 / scale * 0.3
}

fn stitch(shots: Vec<Segment>, bridge_gap: f64, max_shot: f64, source: (f64, f64)) -> Vec<Segment> {
    const MIN_LENGTH: f64 = 1.2;
    const MIN_OVERLAP: f64 = 0.35;
    let mut out: Vec<Segment> = Vec::new();
    for mut shot in shots {
        if let Some(prev) = out.last_mut() {
            let gap = shot.start - prev.end;
            // A shot that has run long enough may release, however close
            // the next is: otherwise a session in one corner is one zoom.
            let can_extend = prev.end - prev.start < max_shot;
            if can_extend && gap < bridge_gap && same_area(prev, &shot, source) {
                // One continuous shot: hold it and let the anchor drift.
                let (prev_span, next_span) = (prev.end - prev.start, shot.end - shot.start);
                let w = prev_span / (prev_span + next_span);
                prev.x = prev.x * w + shot.x * (1.0 - w);
                prev.y = prev.y * w + shot.y * (1.0 - w);
                prev.scale = prev.scale.min(shot.scale);
                prev.end = prev.end.max(shot.end);
                continue;
            }
            if can_extend && gap < bridge_gap {
                // Elsewhere, but too close to release: pan. The ramps are
                // given one length and one start, so their weights sum to
                // one throughout and nothing pulses in the middle.
                let overlap = MIN_OVERLAP.max(
                    prev.ease_out
                        .min(shot.ease_in)
                        .min((prev.end - prev.start) / 2.0),
                );
                prev.end = shot.start + overlap;
                prev.ease_out = overlap;
                shot.ease_in = overlap;
            } else if gap < 0.0 {
                prev.end = (prev.start + MIN_LENGTH).max(shot.start + MIN_OVERLAP);
            }
            let span = prev.end - prev.start;
            prev.ease_out = prev.ease_out.min(span / 2.0);
            prev.ease_in = prev.ease_in.min(span / 2.0);
        }
        if shot.end - shot.start >= MIN_LENGTH {
            out.push(shot);
        }
    }
    out
}

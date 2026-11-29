// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts

//! The camera: for any instant, the part of the picture that fills the
//! frame.
//!
//! Shots add through their envelopes, so overlapping ones hand over
//! rather than cut, and the result is run through a short Gaussian window
//! over time, which takes out the kink where one envelope meets the next
//! without the lag a filter that only looks back would bring. All of it
//! is a function of the time asked for and nothing else.

use crate::cursor::CursorTrack;
use crate::zoom::Segment;

/// A rectangle in picture pixels: x, y, width, height.
pub type Rect = (f64, f64, f64, f64);

/// The camera over a take.
pub struct Camera<'a> {
    segments: &'a [Segment],
    track: Option<&'a CursorTrack>,
    base: Rect,
    taps: Vec<(f64, f64)>,
}

/// Smootherstep: no speed and no acceleration at either end.
fn ease(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn envelope(segment: &Segment, t: f64) -> f64 {
    if t <= segment.start || t >= segment.end {
        return 0.0;
    }
    let half = (segment.end - segment.start) / 2.0;
    let ease_in = segment.ease_in.min(half);
    let ease_out = segment.ease_out.min(half);
    if ease_in > 0.0 && t < segment.start + ease_in {
        return ease((t - segment.start) / ease_in);
    }
    if ease_out > 0.0 && t > segment.end - ease_out {
        return ease((segment.end - t) / ease_out);
    }
    1.0
}

impl<'a> Camera<'a> {
    /// The camera of `segments` over a picture of `source`, for a frame of
    /// `aspect` (width over height).
    pub fn new(
        segments: &'a [Segment],
        smoothing: f64,
        track: Option<&'a CursorTrack>,
        source: (f64, f64),
        aspect: f64,
    ) -> Camera<'a> {
        // The largest rectangle of the frame's shape inside the picture:
        // at no zoom, this is what the frame shows.
        let base = if aspect > source.0 / source.1 {
            let h = source.0 / aspect;
            (0.0, (source.1 - h) / 2.0, source.0, h)
        } else {
            let w = source.1 * aspect;
            ((source.0 - w) / 2.0, 0.0, w, source.1)
        };
        let taps = if smoothing <= 0.001 {
            vec![(0.0, 1.0)]
        } else {
            let span = smoothing * 2.0;
            (0..9)
                .map(|i| {
                    let offset = -span + 2.0 * span * f64::from(i) / 8.0;
                    (
                        offset,
                        (-(offset * offset) / (2.0 * smoothing * smoothing)).exp(),
                    )
                })
                .collect()
        };
        Camera {
            segments,
            track,
            base,
            taps,
        }
    }

    /// What the frame shows at no zoom.
    pub fn base(&self) -> Rect {
        self.base
    }

    /// Where the camera wants to be at exactly `t`: centre and scale.
    fn target(&self, t: f64) -> (f64, f64, f64) {
        let (bx, by, bw, bh) = self.base;
        let (mut weight, mut cx, mut cy, mut scale) = (0.0, 0.0, 0.0, 0.0);
        for segment in self.segments {
            let w = envelope(segment, t);
            if w <= 0.0 {
                continue;
            }
            let (mut px, mut py) = (segment.x, segment.y);
            // The pointer is followed while in, so the action does not
            // wander out of a tight shot; the anchor still holds it.
            if segment.follow > 0.0
                && let Some(track) = self.track
            {
                let (ux, uy, _) = track.at(t);
                px += (ux - px) * segment.follow;
                py += (uy - py) * segment.follow;
            }
            cx += px * w;
            cy += py * w;
            scale += segment.scale * w;
            weight += w;
        }
        let (rest_x, rest_y) = (bx + bw / 2.0, by + bh / 2.0);
        if weight <= 0.0 {
            return (rest_x, rest_y, 1.0);
        }
        // Overlapping envelopes can pass one: normalised, not over-zoomed.
        let norm = weight.min(1.0);
        (
            rest_x + (cx / weight - rest_x) * norm,
            rest_y + (cy / weight - rest_y) * norm,
            1.0 + (scale / weight - 1.0) * norm,
        )
    }

    /// The viewport at `t`, and its magnification.
    pub fn at(&self, t: f64) -> (Rect, f64) {
        let (mut cx, mut cy, mut scale, mut total) = (0.0, 0.0, 0.0, 0.0);
        for &(offset, weight) in &self.taps {
            let (tx, ty, ts) = self.target((t + offset).max(0.0));
            cx += tx * weight;
            cy += ty * weight;
            scale += ts * weight;
            total += weight;
        }
        let (cx, cy, scale) = (cx / total, cy / total, scale / total);
        let (bx, by, bw, bh) = self.base;
        let (w, h) = (bw / scale, bh / scale);
        // Never past the recorded pixels: a zoom that slid off the edge
        // would show what is behind the picture.
        let x = cx.clamp(bx + w / 2.0, bx + bw - w / 2.0) - w / 2.0;
        let y = cy.clamp(by + h / 2.0, by + bh - h / 2.0) - h / 2.0;
        ((x, y, w, h), scale)
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts

//! The pointer, redrawn: its samples resampled evenly and smoothed with a
//! 1€ filter run forwards and then backwards, so it neither jitters nor
//! trails behind its own clicks.

use crate::input::Input;

/// Samples a second of the smoothed track.
const RATE: f64 = 240.0;

/// How the pointer is treated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CursorSettings {
    /// How much its path is smoothed, `0..=1`.
    pub smoothing: f64,
    /// Whether it is pulled back onto the true point at each click.
    pub click_anchoring: bool,
    /// Seconds of stillness before it fades; 0 never fades it.
    pub idle_hide: f64,
}

impl Default for CursorSettings {
    fn default() -> Self {
        CursorSettings {
            smoothing: 0.62,
            click_anchoring: true,
            idle_hide: 3.0,
        }
    }
}

struct OneEuro {
    min_cutoff: f64,
    beta: f64,
    value: f64,
    rate: f64,
    started: bool,
}

impl OneEuro {
    fn new(min_cutoff: f64, beta: f64) -> OneEuro {
        OneEuro {
            min_cutoff,
            beta,
            value: 0.0,
            rate: 0.0,
            started: false,
        }
    }

    fn alpha(cutoff: f64, dt: f64) -> f64 {
        let tau = 1.0 / (2.0 * std::f64::consts::PI * cutoff);
        1.0 / (1.0 + tau / dt)
    }

    fn filter(&mut self, x: f64, dt: f64) -> f64 {
        if !self.started {
            self.started = true;
            self.value = x;
            self.rate = 0.0;
            return x;
        }
        let rate = (x - self.value) / dt;
        self.rate += OneEuro::alpha(1.0, dt) * (rate - self.rate);
        let cutoff = self.min_cutoff + self.beta * self.rate.abs();
        self.value += OneEuro::alpha(cutoff, dt) * (x - self.value);
        self.value
    }
}

/// The pointer's smoothed path and opacity over a take.
pub struct CursorTrack {
    xs: Vec<f64>,
    ys: Vec<f64>,
    opacity: Vec<f64>,
    duration: f64,
}

impl CursorTrack {
    /// The track of `input` over `duration` seconds.
    pub fn new(input: &Input, duration: f64, settings: &CursorSettings) -> CursorTrack {
        let duration = duration.max(0.001);
        let count = ((duration * RATE).ceil() as usize + 1).max(2);
        let raw: Vec<(f64, f64)> = (0..count)
            .map(|i| input.position_at(i as f64 / RATE).unwrap_or((0.0, 0.0)))
            .collect();

        let s = settings.smoothing.clamp(0.0, 1.0);
        let min_cutoff = 120.0 * 0.005_f64.powf(s);
        let beta = 0.02 * (1.0 - 0.7 * s);
        let dt = 1.0 / RATE;

        let (mut fx, mut fy) = (
            OneEuro::new(min_cutoff, beta),
            OneEuro::new(min_cutoff, beta),
        );
        let mut xs: Vec<f64> = raw.iter().map(|p| fx.filter(p.0, dt)).collect();
        let mut ys: Vec<f64> = raw.iter().map(|p| fy.filter(p.1, dt)).collect();
        // And backwards: the second pass cancels the first one's lag.
        let (mut bx, mut by) = (
            OneEuro::new(min_cutoff, beta),
            OneEuro::new(min_cutoff, beta),
        );
        for i in (0..count).rev() {
            xs[i] = bx.filter(xs[i], dt);
            ys[i] = by.filter(ys[i], dt);
        }

        if settings.click_anchoring {
            let span = (0.14 * RATE).round() as i64;
            for click in &input.clicks {
                let centre = (click.t * RATE).round() as i64;
                for i in centre - span..=centre + span {
                    if i < 0 || i as usize >= count {
                        continue;
                    }
                    let distance = (i - centre).abs() as f64 / span as f64;
                    let w = 0.5 * (1.0 + (std::f64::consts::PI * distance).cos());
                    let at = i as usize;
                    xs[at] += (raw[at].0 - xs[at]) * w;
                    ys[at] += (raw[at].1 - ys[at]) * w;
                }
            }
        }

        let mut opacity = vec![1.0; count];
        if settings.idle_hide > 0.0 {
            let idle = (settings.idle_hide * RATE).round() as usize;
            let fade = ((0.4 * RATE).round() as usize).max(1);
            let clicks: std::collections::BTreeSet<usize> = input
                .clicks
                .iter()
                .filter(|click| click.t >= 0.0)
                .map(|click| (click.t * RATE).round() as usize)
                .collect();
            let mut still = 0usize;
            for i in 1..count {
                let moved = (raw[i].0 - raw[i - 1].0).hypot(raw[i].1 - raw[i - 1].1);
                still = if moved >= 0.4 || clicks.contains(&i) {
                    0
                } else {
                    still + 1
                };
                if still > idle {
                    opacity[i] = (1.0 - (still - idle) as f64 / fade as f64).max(0.0);
                }
            }
        }

        CursorTrack {
            xs,
            ys,
            opacity,
            duration,
        }
    }

    /// The pointer at `t`: x, y in picture pixels, and its opacity.
    pub fn at(&self, t: f64) -> (f64, f64, f64) {
        let f = t.clamp(0.0, self.duration) * RATE;
        let last = self.xs.len() - 1;
        let i = (f.floor() as usize).min(last);
        let j = (i + 1).min(last);
        let frac = f - i as f64;
        let mix = |values: &[f64]| values[i] + (values[j] - values[i]) * frac;
        (mix(&self.xs), mix(&self.ys), mix(&self.opacity))
    }
}

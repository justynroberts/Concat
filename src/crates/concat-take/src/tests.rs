// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts

//! The planner against its reference. `fixture/` is a small made-up take
//! and what the Python port of DemoDog's planner (fork/video/take_import.py,
//! itself checked against DemoDog's own render) says of it: the shots, and
//! the camera and the pointer at a handful of instants.

use super::*;
use serde_json::Value;

const META: &str = include_str!("fixture/meta.json");
const EVENTS: &str = include_str!("fixture/events.jsonl");
const EXPECTED: &str = include_str!("fixture/expected.json");

fn close(a: f64, b: f64, tolerance: f64, what: &str) {
    assert!((a - b).abs() <= tolerance, "{what}: {a} is not {b}");
}

fn numbers(row: &Value) -> Vec<f64> {
    row.as_array()
        .expect("a row")
        .iter()
        .map(|n| n.as_f64().expect("a number"))
        .collect()
}

#[test]
fn the_planner_agrees_with_its_reference() {
    let (meta, input) = input::parse(META, EVENTS).expect("reads");
    let expected: Value = serde_json::from_str(EXPECTED).expect("reads");
    let source = (f64::from(meta.width), f64::from(meta.height));
    let zoom = ZoomSettings::default();

    // A press the monitor never reported as a click is one all the same.
    assert_eq!(
        input.clicks.len() as u64,
        expected["clicks"].as_u64().unwrap()
    );

    let shots = segments(&input, &zoom, source, meta.duration);
    let want = expected["segments"].as_array().unwrap();
    assert_eq!(shots.len(), want.len(), "shots");
    for (shot, row) in shots.iter().zip(want) {
        let row = numbers(row);
        let got = [
            shot.start,
            shot.end,
            shot.scale,
            shot.x,
            shot.y,
            shot.ease_in,
            shot.ease_out,
        ];
        for (a, b) in got.iter().zip(&row) {
            close(*a, *b, 1e-4, "a shot");
        }
    }

    let track = CursorTrack::new(&input, meta.duration, &CursorSettings::default());
    for row in expected["cursor"].as_array().unwrap() {
        let row = numbers(row);
        let (x, y, opacity) = track.at(row[0]);
        close(x, row[1], 0.01, "the pointer's x");
        close(y, row[2], 0.01, "the pointer's y");
        close(opacity, row[3], 0.001, "the pointer's opacity");
    }

    let camera = Camera::new(&shots, zoom.smoothing, Some(&track), source, 16.0 / 9.0);
    for row in expected["camera"].as_array().unwrap() {
        let row = numbers(row);
        let ((x, y, w, h), scale) = camera.at(row[0]);
        close(x, row[1], 0.02, "the viewport's x");
        close(y, row[2], 0.02, "the viewport's y");
        close(w, row[3], 0.02, "the viewport's width");
        close(h, row[4], 0.02, "the viewport's height");
        close(scale, row[5], 1e-4, "the magnification");
    }
}

#[test]
fn a_plan_holds_wide_at_the_start_and_lands_its_clicks_in_the_frame() {
    let (meta, input) = input::parse(META, EVENTS).expect("reads");
    let plan = plan_of(
        &meta,
        &input,
        &ZoomSettings::default(),
        &CursorSettings::default(),
        1920,
        1080,
    );
    // 2880 by 1800 in a 16:9 frame: filled, the fitted picture is scaled
    // up by 1920 / 1728, and nothing is zoomed for the opening.
    close(plan.screen_scale[0].1, 1920.0 / 1728.0, 1e-6, "the opening");
    close(plan.screen_x[0].1, 0.0, 1e-9, "the opening's x");
    assert!(!plan.segments.is_empty());
    assert_eq!(plan.rings.len(), input.clicks.len());
    for ring in &plan.rings {
        assert!(
            ring.x.abs() <= 0.5 && ring.y.abs() <= 0.5,
            "{ring:?} is in the frame"
        );
    }
    // Thinned: a twelve-second take is hundreds of samples and far fewer keys.
    assert!(plan.screen_scale.len() < 200, "{}", plan.screen_scale.len());
    let keys = [&plan.screen_x, &plan.pointer_x, &plan.pointer_opacity];
    for series in keys {
        assert!(
            series.windows(2).all(|pair| pair[0].0 <= pair[1].0),
            "in time order"
        );
        assert!(series.first().unwrap().0 == 0.0 && (series.last().unwrap().0 - 1.0).abs() < 1e-9);
    }
}

#[test]
fn thinning_keeps_the_ends_and_the_bends() {
    let flat: Vec<Key> = (0..50).map(|i| (f64::from(i) / 49.0, 1.0)).collect();
    assert_eq!(thin(&flat, 0.001).len(), 2);
    let bent: Vec<Key> = (0..50)
        .map(|i| (f64::from(i) / 49.0, if i < 25 { 0.0 } else { 1.0 }))
        .collect();
    assert!(thin(&bent, 0.001).len() >= 3);
}

#[test]
fn a_folder_that_is_no_take_says_so() {
    let error = read(std::path::Path::new("/nowhere/at/all")).expect_err("refused");
    assert!(error.contains("not a take"), "{error}");
}

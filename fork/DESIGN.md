# FinCut's look

FinCut is a remix of Concat, and its look is where that shows first. This
file says what the direction is and where it lives, so a later change
keeps to it or departs from it on purpose.

## Direction: glass over light

Decided 2026-11-29 by Justyn, for this project only: translucent panes over
a ground of soft coloured light, with motion. This sets aside the usual
FintonLabs rule against glass, gradients and heavy shadow. It applies to
FinCut and nowhere else.

- **The ground.** `ui/theme/aurora.slint`: four faint lights in amber, cyan,
  violet and rose on a near-black window. They drift on the launch screen
  and hold still in the editor.
- **The panes.** The surface ladder in `ui/theme/dark.slint` is white at a
  few percent rather than flat greys, so the ground tints every pane. The
  ladder still means what it meant: each step is told from the one under it.
- **The edge.** A pane's outline is a hairline of light, brighter at the top.
- **What floats is nearly solid.** Dialogs, menus, tooltips and toasts sit
  over busy content, and Slint cannot blur what is behind them, so they are
  glass in tint and edge only.
- **Footage is not tinted.** The preview monitor and the timeline's lanes
  stay opaque and neutral. Colour and exposure are judged there.

## Colour

Amber `#ffb340` and cyan `#3ad3e6` are FintonLabs' own, from its mark. Violet
`#7c5cff` and rose `#ff5a8a` are only ever light on the ground, never ink.

## Limits worth knowing

- Slint has no backdrop blur. Real blur would mean macOS window vibrancy
  (the desktop through the chrome) or a patch to the vendored Skia renderer.
- A Slint window redraws whole when anything in it changes, so continuous
  motion costs power. That is why the lights rest in the editor.
- There is no reduced-motion setting yet. One is owed before the drift is
  anything more than slow.
- The light palette has not been reworked; glass is the dark theme's.

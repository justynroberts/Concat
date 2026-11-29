# Recording the screen in FinCut

On the start page, **Record screen** opens a sheet:

| Choice | What it does |
|---|---|
| Record | A display, or one window. The list is read from macOS as the sheet opens. |
| Camera | None, or a camera recorded beside the screen. It lands as a round picture in the corner. |
| Microphone | None, or a microphone recorded with the camera. |
| Frame rate | 30 or 60 frames a second. |
| Countdown | Off, or 3-2-1 over the screen being recorded. The countdown window is gone before the first frame. |
| System sound | Whether the sound the Mac plays is recorded. |

**Start recording** counts down and records. Stop with **Command-Shift-2**
from anywhere, or come back to FinCut and press **Stop recording**. The take
becomes a project beside your others and opens already edited:

- the screen, with a zoom shot wherever you clicked, scrolled or came to rest
- the pointer, redrawn and smoothed, on a lane of its own
- a ring at each click
- the camera, when one was chosen

All of it is ordinary clips and keyframes, so every zoom can be moved,
retimed or deleted like anything else on the timeline.

The first time, macOS asks for **Screen Recording** (and Camera and
Microphone if you chose them). After allowing Screen Recording, quit and
reopen FinCut. Command-Shift-2 needs **Accessibility**; without it, use the
Stop button.

## From an agent

The same over MCP: `capture_sources`, `capture_start` (with `camera`,
`microphone`, `countdown`, `fps`), `capture_stop`, `take_import`.

## Where things are kept

Takes are written to `~/Movies/FinCut/takes/`. Each holds `screen.mp4` (no
pointer in it), `events.jsonl` (the pointer and the clicks), `meta.json`, and
`camera.mov` with `camera.json` when a camera or microphone was recorded.

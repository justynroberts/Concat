<p align="center">
  <img src="fork/readme/icon.png" alt="FinCut" width="112" />
</p>

<h1 align="center">FinCut</h1>
<p align="center"><b>The video editor for people who do demos.</b><br />Record your screen, and every click becomes a zoom shot. Then cut, title and polish it on a real timeline, or hand the edit to Claude.</p>

<p align="center">
  <a href="https://github.com/justynroberts/FinCut/releases/latest/download/FinCut-0.2.13.6-macos-arm64.dmg"><b>Download FinCut 0.2.13.6</b></a>
  · macOS 12 or later · Apple silicon · signed &amp; notarised
  <br />
  <a href="https://github.com/justynroberts/FinCut/releases/latest">Release notes</a>
  · <a href="https://github.com/justynroberts/FinCut/releases">All releases</a>
</p>

<p align="center">
  <a href="fork/readme/fincut-demo.mp4"><img src="fork/readme/demo-poster.jpg" alt="Watch the one-minute FinCut demo" width="100%" /></a>
  <br />
  <sub>▶ <a href="fork/readme/fincut-demo.mp4">Watch the one-minute demo</a> (with sound), a real app recorded and edited in FinCut. It was made in FinCut by <a href="fork/video/demo_video.py">a script</a>.</sub>
</p>

![The FinCut editor](fork/readme/editor.png)

## What it does

FinCut is for product demos, walkthroughs, tutorials and launch videos: you record, it edits, and you polish.

- **A real timeline.** Video, audio, titles, shapes and stickers on lanes, with keyframes, speed ramps, blend modes and stabilisation. Your footage stays on your Mac.
- **Effects in one place.** Over a hundred video effects, filters, adjustment layers, LUTs, transitions and audio effects, all on the GPU, in a single Effects tab.
- **Frames for where the video goes.** New projects start from YouTube, YouTube 4K, TikTok / Reels / Shorts, Instagram, Facebook, Pinterest or cinema presets.
- **Screen recording that edits itself.** Record a display or a window, with your camera and microphone if you like. Every click becomes a zoom shot. The pointer is redrawn and smoothed, and the camera lands as a bubble in the corner. All of it is ordinary clips and keyframes you can change. See [recording](fork/video/README-record.md).
- **Captions and speech.** Transcribe on the device with Whisper, and generate narration with text-to-speech.
- **Edit with Claude.** The AI page hands the open project to Claude Code and keeps the editor up while it works. Every change can be undone.
- **Scriptable.** A built-in MCP server exposes the whole editing API, so an agent can build a video from scratch. See [`docs/MCP.md`](docs/MCP.md) and the scripts in [`fork/video`](fork/video).

## Install

1. Download the disk image above and open it.
2. Drag **FinCut** to **Applications** and open it. It's notarised, so macOS opens it without a warning.
3. To record your screen, allow **Screen Recording** when macOS asks, then quit FinCut and open it again. Camera and Microphone permission are asked for only if you choose them.

FinCut checks for a newer release when it starts. **Settings → Version** downloads the new release, checks its digest and installs it.

### Use it from Claude Code

```sh
claude mcp add fincut -- /Applications/FinCut.app/Contents/MacOS/concat --mcp
```

<details>
<summary>Build from source</summary>

The Cargo workspace root is `src/`. You need Rust (the toolchain is pinned in `src/rust-toolchain.toml`), FFmpeg 7 development libraries, cmake and a C++ toolchain.

```sh
cd src
cargo dev                 # run the editor
cargo test                # the tests
```

`fork/release-macos.sh` builds the signed, notarised disk image.
</details>

## About

FinCut is a fork of [Concat](https://github.com/jub0t/Concat), the open-source video editor by Jareer Abdullah, with its own name, icon, screen recorder and a full MCP server. It isn't an official Concat build, so please report problems [here](https://github.com/justynroberts/FinCut/issues), not upstream.

This repository holds FinCut's source, one commit per release. Each release tag is the exact source of the build attached to it.

Licence: [AGPL-3.0-or-later](LICENSE).

The app being demoed in the video is [The Grid](https://thegrid.apps.fintonlabs.com). Stock photographs are from Unsplash ([credits](fork/video/assets/stock/CREDITS.md)).

<sub>Made by FintonLabs.</sub>

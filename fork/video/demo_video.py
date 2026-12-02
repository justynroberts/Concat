#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Justyn Roberts
"""FinCut's own demo video, made in FinCut.

    fork/video/demo_video.py [-o fork/readme/fincut-demo.mp4] [--keep frames/]

Footage is generated with ffmpeg, so the video carries nothing but FinCut:
its icon, a shot of the editor (fork/readme/editor.png) and its features.
"""
import argparse, os, subprocess, sys, tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fincut

ROOT = os.path.abspath(os.path.join(fincut.HERE, "..", ".."))
INK, LIME, SKY, DIM = "#0b0d11", "#d4f03c", "#6dd5ed", "#9aa4b2"
HEAD, BODY, MONO = "Inter", "Inter", "Google Sans Code"


def footage(work):
    """Three generated clips: nothing filmed, nothing anyone owns."""
    made = {}
    for name, src in {
        "dusk": "gradients=s=1920x1080:c0=0x1d2b64:c1=0xf8cdda:c2=0x4a6cf7:speed=0.03:d=10",
        "fractal": "mandelbrot=s=1920x1080:rate=30,trim=duration=10",
        "cells": "life=s=480x270:mold=10:r=30:ratio=0.1:death_color=#1b1f3a:life_color=#7cf2c0,scale=1920:1080:flags=neighbor,trim=duration=10",
    }.items():
        out = os.path.join(work, name + ".mp4")
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", src + ",format=yuv420p",
                        "-c:v", "libx264", out], check=True)
        made[name] = out
    return made


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("-o", "--out", default=os.path.join(ROOT, "fork", "readme", "fincut-demo.mp4"))
    ap.add_argument("--keep", help="also save a frame of each scene here")
    args = ap.parse_args()

    work = tempfile.mkdtemp(prefix="fincut-demo-", dir=os.path.expanduser("~/Movies"))
    mcp = fincut.Mcp(roots=[work, ROOT], log=os.path.join(work, "fincut.log"))
    f = fincut.Film(mcp, work, "FinCut Demo", 1920, 1080, INK)
    f.exits = False
    speaker = fincut.Voice(mcp, f.P, os.path.join(work, "voice"), speed=1.05)

    icon = os.path.join(work, "icon.png")
    subprocess.run(["rsvg-convert", "-w", "640", "-h", "640", os.path.join(ROOT, "fork", "icon.svg"), "-o", icon], check=True)
    shot = os.path.join(ROOT, "fork", "readme", "editor.png")
    clips = footage(work)

    t, marks = 0.0, []

    def scene(say, build, gap=0.4):
        nonlocal t
        wav, length = speaker.say(say)
        d = length + gap
        f.sound(wav, t + 0.15)
        f.subtitle(say, t + 0.15, length, maxchars=48)
        build(t, d)
        marks.append((t, d))
        t += d

    def hook(t0, d):
        f.image(clips["dusk"], t0, d)
        f.image(icon, t0, d, own=True, y=-0.12, scale=0.32, motion="pop", loop={"kind": "float", "seconds": 2.2, "amount": 0.5})
        f.text("FinCut", t0 + 0.2, d - 0.2, y=0.16, size=0.09, weight=800, font=HEAD, motion="pop")
        f.text("A video editor for your Mac", t0 + 0.5, d - 0.5, y=0.27, size=0.034, color="#e8ecf4", weight=600, font=BODY)
    scene("This is FinCut. A video editor for your Mac.", hook)

    def editor(t0, d):
        f.image(shot, t0, d, scale=0.82, zoom=(0.82, 0.9))
        f.text("A real timeline", t0 + 0.2, d - 0.2, y=-0.42, size=0.04, weight=800, font=HEAD, motion="rise")
    scene("Cut, layer and title on a real timeline. Your footage never leaves your machine.", editor)

    def looks(t0, d):
        half = d / 2
        f.image(clips["fractal"], t0, half)
        f.image(clips["cells"], t0 + half, d - half)
        f.text("100+ effects, filters and transitions", t0 + 0.2, d - 0.2, y=0.3, size=0.044, weight=800, font=HEAD,
               bg="#0b0d11cc", motion="rise", highlight=("100+", LIME))
    scene("Over a hundred effects, filters and transitions, all running on the GPU.", looks)

    def record(t0, d):
        f.image(clips["dusk"], t0, d)
        f.panel(t0, d, y=0.0, w=0.62, h=0.5, fill="#0b0d11ee", stroke="#2a313c")
        f.text("Record your screen", t0 + 0.1, d - 0.1, y=-0.15, size=0.05, weight=800, font=HEAD, motion="pop")
        f.text("Clicks become zoom shots.\nThe pointer is redrawn and smoothed.\nThe camera lands in the corner.",
               t0 + 0.5, d - 0.5, y=0.06, size=0.03, color="#e8ecf4", weight=600, font=BODY)
    scene("Record your screen, and every click becomes a zoom shot, already edited.", record)

    def agent(t0, d):
        f.image(clips["cells"], t0, d)
        f.panel(t0, d, y=0.0, w=0.84, h=0.42, fill="#0b0d11ee", stroke="#2a313c")
        f.text("Edit with Claude", t0 + 0.1, d - 0.1, y=-0.1, size=0.05, weight=800, font=HEAD, motion="pop", highlight=("Claude", SKY))
        f.text("claude mcp add fincut -- …/FinCut.app/Contents/MacOS/concat --mcp", t0 + 0.5, d - 0.5, y=0.07,
               size=0.018, color=LIME, weight=600, font=MONO)
    scene("Or hand the project to Claude, and edit by asking.", agent)

    def end(t0, d):
        f.image(clips["dusk"], t0, d)
        f.image(icon, t0, d, own=True, y=-0.14, scale=0.26, motion="pop")
        f.text("FinCut", t0, d, y=0.1, size=0.08, weight=800, font=HEAD, motion="pop", out=None)
        f.text("Free and open source · signed for macOS", t0 + 0.3, d - 0.3, y=0.2, size=0.03, color="#e8ecf4", weight=600, font=BODY, out=None)
        f.text("github.com/justynroberts/FinCut", t0 + 0.8, d - 0.8, y=0.3, size=0.03, color=INK, weight=800, font=MONO, bg=LIME, motion="pop", out=None)
    scene("FinCut. Free, open source, and signed for the Mac.", end, gap=1.2)

    for (start, _), kind in zip(marks[1:], ["push", "zoom-transition", "whip-pan", "light-leak-transition", "zoom-blur-transition"]):
        f.transition(start, kind, 0.5)
    f.effect(0, t, "vignette")
    f.place_subtitles(y=0.42, size=0.03)

    if args.keep:
        os.makedirs(args.keep, exist_ok=True)
        for i, (start, d) in enumerate(marks, 1):
            f.frame(start + d * 0.62, os.path.join(args.keep, f"demo-s{i}.png"))
    out = os.path.abspath(args.out)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    done = f.export(out)
    errors = mcp.errors
    mcp.close()
    print(f"{'wrote' if done else 'FAILED'} {out}  ·  {t:.1f} s  ·  project: {f.P}" + (f"  ·  {errors} error(s)" if errors else ""))
    return 0 if done and not errors else 1


if __name__ == "__main__":
    sys.exit(main())

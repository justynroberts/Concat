#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Justyn Roberts
"""FinCut's own demo video, made in FinCut.

    fork/video/demo_video.py [-o fork/readme/fincut-demo.mp4] [--keep frames/]

The app being demoed is The Grid (thegrid.apps.fintonlabs.com), recorded
by record_web_take.mjs as a FinCut take and edited by take_import.py: the
zooms, the pointer and the click rings in assets/app-demo are FinCut's own.
The photographs are from Unsplash (assets/stock, credited in
assets/stock/CREDITS.md). The music is synthesised here with ffmpeg, so the
film carries no licence but its own.
"""
import argparse, os, subprocess, sys, tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fincut

ROOT = os.path.abspath(os.path.join(fincut.HERE, "..", ".."))
STOCK = os.path.join(fincut.HERE, "assets", "stock")
INK, LIME, SKY = "#0b0d11", "#d4f03c", "#6dd5ed"
FONT, MONO = "Inter", "Google Sans Code"

# Lines start this long after a cut and end this long before the next one.
LEAD, TAIL = 0.5, 0.9


def music(out, seconds):
    """A soft four-chord pad, C, A minor, F, G at 90 bpm, with a kick on
    the beat and a hat between, faded at both ends."""
    bar = 60 / 90 * 4
    seg = f"floor(mod(t,{4 * bar})/{bar})"

    def pick(*hz):
        return f"if(lt({seg},1),{hz[0]},if(lt({seg},2),{hz[1]},if(lt({seg},3),{hz[2]},{hz[3]})))"

    voices = [pick(261.63, 220.00, 174.61, 196.00), pick(329.63, 261.63, 220.00, 246.94),
              pick(392.00, 329.63, 261.63, 293.66), pick(130.81, 110.00, 87.31, 98.00)]
    swell = f"pow(sin(PI*mod(t,{bar})/{bar}),0.6)"
    pad = "+".join(f"(sin(2*PI*{v}*t)+0.5*sin(2*PI*{v}*1.003*t)+0.15*sin(4*PI*{v}*t))" for v in voices)
    beat = 60 / 90
    kick = f"0.55*sin(2*PI*(48+70*exp(-mod(t,{beat})*30))*mod(t,{beat}))*exp(-mod(t,{beat})*9)"
    hat = f"0.05*(random(0)*2-1)*exp(-mod(t+{beat / 2},{beat})*60)"
    expr = f"0.045*({pad})*{swell}+{kick}+{hat}"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i",
                    f"aevalsrc='{expr}':s=48000:d={seconds}",
                    "-af", f"lowpass=f=5000,aecho=0.8:0.6:280:0.25,afade=t=in:d=1.5,afade=t=out:st={seconds - 2.5}:d=2.5,"
                           "loudnorm=I=-20:TP=-2,aformat=channel_layouts=stereo",
                    "-ar", "48000", out], check=True)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("-o", "--out", default=os.path.join(ROOT, "fork", "readme", "fincut-demo.mp4"))
    ap.add_argument("--keep", help="also save a frame of each scene here")
    args = ap.parse_args()

    work = tempfile.mkdtemp(prefix="fincut-demo-", dir=os.path.expanduser("~/Movies"))
    mcp = fincut.Mcp(roots=[work, ROOT], log=os.path.join(work, "fincut.log"))
    f = fincut.Film(mcp, work, "FinCut Demo", 1920, 1080, INK)
    f.exits = False
    speaker = fincut.Voice(mcp, f.P, os.path.join(work, "voice"), speed=1.0)

    icon = os.path.join(work, "fincut-icon.png")
    subprocess.run(["rsvg-convert", "-w", "640", "-h", "640", os.path.join(ROOT, "fork", "icon.svg"), "-o", icon], check=True)
    shot = os.path.join(ROOT, "fork", "readme", "editor.png")
    app = {k: os.path.join(fincut.HERE, "assets", "app-demo", f"thegrid-{k}.mp4") for k in ("clicks", "playing")}

    def photo(n):
        return os.path.join(STOCK, f"unsplash-{n}.jpg")

    def dim(t0, d, alpha="b0"):
        f.shape(t0, d, name="dim", kind="square", width=1.8, height=1.02, fill=INK + alpha, stroke="", motion=None, out=None)

    t, marks = 0.0, []

    def scene(say, build, hold=0.0):
        nonlocal t
        wav, length = speaker.say(say)
        d = LEAD + length + TAIL + hold
        f.sound(wav, t + LEAD, name=f"narration {len(marks) + 1}")
        f.subtitle(say, t + LEAD, length, maxchars=46)
        build(t, d)
        marks.append((t, d))
        t += d

    def hook(t0, d):
        f.image(photo(2), t0, d, zoom=(1.0, 1.08))
        dim(t0, d)
        f.image(icon, t0, d, own=True, y=-0.15, scale=0.26, motion="pop")
        f.text("FinCut", t0 + 0.2, d - 0.2, y=0.08, size=0.09, weight=800, font=FONT, motion="pop")
        f.text("Built for people who do demos", t0 + 0.5, d - 0.5, y=0.19, size=0.036, color=INK, bg=LIME, weight=700, font=FONT)
    scene("This is FinCut. The video editor for people who do demos.", hook)

    def label(t0, d, words):
        f.text(words, t0 + 0.3, d - 0.3, x=-0.47, y=-0.44, size=0.024, color=INK, bg=LIME, weight=700, font=FONT, align="left", motion="fade")

    def record(t0, d):
        f.image(app["clicks"], t0, d)
        label(t0, d, "Recorded in FinCut · zooms added for you")
    scene("Record your screen, and every click becomes a zoom shot, already edited.", record)

    def pointer(t0, d):
        f.image(app["playing"], t0, d)
        label(t0, d, "Smoothed pointer · click rings · all editable")
    scene("The pointer is smoothed and every click is marked, as ordinary clips you can change.", pointer)

    def edit(t0, d):
        f.image(photo(48), t0, d)
        dim(t0, d, "d8")
        f.image(shot, t0, d, own=True, y=0.03, scale=0.78, zoom=(0.78, 0.84))
        f.text("Then polish it", t0 + 0.2, d - 0.2, y=-0.43, size=0.04, weight=800, font=FONT, motion="rise")
    scene("Then cut, title and polish it on a real timeline, with keyframes, speed ramps and blend modes.", edit)

    def chips(t0, d, words, rows=2):
        per = (len(words) + rows - 1) // rows
        for i, w in enumerate(words):
            r, c = divmod(i, per)
            gap = min(0.3, 0.92 / per)
            x = -per * gap / 2 + 0.02 + c * gap
            f.text(w, t0 + 0.4 + i * 0.25, d - 0.4 - i * 0.25, x=x, y=0.02 + r * 0.13, size=0.032, color="#ffffff",
                   bg=INK + "e0", weight=700, font=FONT, align="left", motion="pop")

    def toolkit(t0, d):
        f.image(photo(42), t0, d, zoom=(1.0, 1.06))
        dim(t0, d, "c0")
        f.text("Everything a demo needs", t0 + 0.1, d - 0.1, y=-0.2, size=0.055, weight=800, font=FONT, motion="pop")
        chips(t0, d, ["Captions from speech", "Background removal", "Green screen", "Stabilise", "Voice-over", "100+ effects"])
    scene("Captions from your own voice, background removal, green screen, stabilising, voice-overs, and over a hundred effects and transitions.", toolkit)

    def platforms(t0, d):
        f.image(photo(3), t0, d, zoom=(1.0, 1.06))
        dim(t0, d, "c0")
        f.text("Framed for where it goes", t0 + 0.1, d - 0.1, y=-0.2, size=0.055, weight=800, font=FONT, motion="pop")
        chips(t0, d, ["YouTube 16:9", "TikTok · Reels 9:16", "Instagram 1:1", "Facebook 4:5"], rows=1)
    scene("And every project starts framed for where it is going: YouTube, TikTok, Instagram or Facebook.", platforms)

    def agent(t0, d):
        f.image(photo(5), t0, d, zoom=(1.0, 1.06))
        dim(t0, d, "d0")
        f.text("Edit with Claude", t0 + 0.1, d - 0.1, y=-0.1, size=0.06, weight=800, font=FONT, motion="pop", highlight=("Claude", SKY))
        f.text("claude mcp add fincut -- /Applications/FinCut.app/Contents/MacOS/concat --mcp", t0 + 0.5, d - 0.5, y=0.05,
               size=0.019, color=LIME, weight=600, font=MONO)
    scene("Or hand the project to Claude, and edit it by asking.", agent)

    def end(t0, d):
        f.image(photo(56), t0, d, zoom=(1.0, 1.05))
        dim(t0, d, "a0")
        f.image(icon, t0, d, own=True, y=-0.16, scale=0.24, motion="pop")
        f.text("FinCut", t0, d, y=0.07, size=0.08, weight=800, font=FONT, motion="pop", out=None)
        f.text("Built for people who do demos", t0 + 0.3, d - 0.3, y=0.17, size=0.032, color="#e8ecf4", weight=600, font=FONT, out=None)
        f.text("github.com/justynroberts/FinCut", t0 + 0.8, d - 0.8, y=0.27, size=0.03, color=INK, weight=800, font=MONO, bg=LIME, motion="pop", out=None)
    scene("FinCut. Free, open source, and built for demos.", end, hold=1.2)  # held while the music fades

    for (start, _), kind in zip(marks[1:], ["push", "zoom-transition", "whip-pan", "push", "light-leak-transition", "whip-pan", "zoom-blur-transition"]):
        f.transition(start, kind, 0.5)
    f.effect(0, t, "vignette")
    f.sound(music(os.path.join(work, "music-bed.wav"), t), 0, loud=-26, name="music bed")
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

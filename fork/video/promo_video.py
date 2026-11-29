#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Justyn Roberts
"""A vertical promo for FintonLabs, cut from the portfolio's own screenshots.

    fork/video/promo_video.py [-o promo.mp4] [--portfolio ~/work/portfolio/site]

Laid out scene by scene through FinCut's MCP server: nothing here is a
template, so it is also the worked example of driving the editor by hand.
"""
import argparse, os, subprocess, sys, tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fincut

INK, AMBER, CYAN, DIM = "#0b0d11", "#ffb340", "#3ad3e6", "#9aa4b2"
HEAD, BODY, MONO = "Archivo Black", "Inter", "Google Sans Code"
APPS = [
    ("The Grid", "STEP SEQUENCER", "thegrid", "A step sequencer, every voice synthesised as it plays."),
    ("MPCEE", "MPC 2000XL, REBUILT", "mpcee", "An MPC 2000 XL, rebuilt in a tab."),
    ("FinTracker", "MOD AND XM TRACKER", "fintracker", "A tracker that plays mods like a real Amiga."),
    ("Chordic", "CHORDS FROM MUSIC THEORY", "chordic", "Chord progressions, worked out from music theory."),
]
SMALL = [("DocFinlay", "DOCS", "docfinlay"), ("Blueprint", "DIAGRAMS", "blueprint"), ("Mobile SRE", "INCIDENT RESPONSE", "mobilesre")]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("-o", "--out", default=os.path.expanduser("~/Movies/FinCut/fintonlabs-promo.mp4"))
    ap.add_argument("--portfolio", default=os.path.expanduser("~/work/portfolio/site"))
    ap.add_argument("--mascot", default=os.path.expanduser("~/work/vst-scalex/assets/brand/fintonlabs-dog.png"))
    ap.add_argument("--voice", type=int, default=2001)
    ap.add_argument("--keep", help="also save a frame of each scene here")
    args = ap.parse_args()

    work = tempfile.mkdtemp(prefix="fincut-promo-", dir=os.path.expanduser("~/Movies"))
    mcp = fincut.Mcp(log=os.path.join(work, "fincut.log"))
    f = fincut.Film(mcp, work, "FintonLabs Promo", 1080, 1920, INK)
    f.exits = False
    speaker = fincut.Voice(mcp, f.P, os.path.join(work, "voice"), voice=args.voice, speed=1.08)

    def shot_file(name):
        png = os.path.join(work, name + ".png")
        if not os.path.exists(png):
            subprocess.run(["sips", "-s", "format", "png", os.path.join(args.portfolio, "shots", name + ".webp"), "--out", png],
                           check=True, stdout=subprocess.DEVNULL)
        return png

    mark = os.path.join(work, "mark.png")
    subprocess.run(["rsvg-convert", "-w", "512", os.path.join(fincut.HERE, "assets", "fintonlabs-mark.svg"), "-o", mark], check=True)
    mascot = args.mascot if os.path.exists(args.mascot) else mark

    t, marks = 0.0, []

    def scene(say, build, gap=0.3):
        nonlocal t
        wav, length = speaker.say(say)
        d = length + gap
        f.sound(wav, t + 0.1)
        f.subtitle(say, t + 0.1, length, maxchars=22)
        build(t, d)
        marks.append((t, d))
        t += d

    def hook(t0, d):
        f.image(mascot, t0, d, y=-0.17, scale=0.5, motion="pop", out="fade", loop={"kind": "float", "seconds": 2.0, "amount": 0.6})
        f.text("FintonLabs", t0 + 0.15, d - 0.15, y=0.07, size=0.07, color=AMBER, weight=800, font=HEAD, motion="pop")
        f.text("Instruments that run\nin a browser tab.", t0 + 0.4, d - 0.4, y=0.2, size=0.036, weight=700, font=BODY, highlight=("browser tab", CYAN))
    scene("Instruments that run in a browser tab.", hook)

    for n, (name, tag, shot, say) in enumerate(APPS, 1):
        accent = AMBER if n % 2 else CYAN

        def build(t0, d, name=name, tag=tag, shot=shot, n=n, accent=accent):
            f.image(shot_file(shot), t0, d, y=-0.03, zoom=(1.0, 1.12))
            f.text(f"{n:02d}", t0, d, x=-0.38, y=-0.3, size=0.026, color=INK, weight=800, font=MONO, bg=accent, motion="pop")
            f.text(name, t0 + 0.1, d - 0.1, y=-0.3, size=0.052, weight=800, font=HEAD, motion="pop")
            f.bar(t0 + 0.2, d - 0.2, y=-0.245, w=0.12, h=0.007, fill=accent)
            f.text(tag, t0 + 0.25, d - 0.25, y=0.2, size=0.022, color=accent, weight=700, font=MONO, motion="rise")
        scene(say, build)

    def small(t0, d):
        each = d / len(SMALL)
        for i, (name, tag, shot) in enumerate(SMALL):
            f.image(shot_file(shot), t0 + i * each, each, y=-0.03, motion="slide-up" if i else None, zoom=(1.0, 1.08))
            f.text(name, t0 + i * each, each, y=-0.3, size=0.052, weight=800, font=HEAD, motion="pop", out=None)
            f.text(tag, t0 + i * each, each, y=0.2, size=0.022, color=AMBER, weight=700, font=MONO, motion="rise", out=None)
        f.bar(t0, d, y=-0.245, w=0.12, h=0.007, fill=AMBER)
    scene("And the small apps around them. Docs, diagrams, incident response.", small)

    def end(t0, d):
        f.image(mascot, t0, d, y=-0.19, scale=0.46, motion="pop", loop={"kind": "float", "seconds": 2.0, "amount": 0.6})
        f.text("FintonLabs", t0, d, y=0.04, size=0.07, color=AMBER, weight=800, font=HEAD, motion="pop", out=None)
        f.text("Built and self-hosted.", t0 + 0.3, d - 0.3, y=0.14, size=0.034, weight=700, font=BODY, out=None)
        f.text("fintonlabs.com", t0 + 0.9, d - 0.9, y=0.24, size=0.032, color=INK, weight=800, font=MONO, bg=CYAN, motion="pop", out=None)
    scene("All built, and self-hosted. Finton Labs dot com.", end, gap=1.0)

    # Between scenes, laid over them; the header and subtitles ride above.
    kinds = ["light-leak-transition", "whip-pan", "push", "whip-pan", "zoom-transition", "zoom-blur-transition"]
    for (start, _), kind in zip(marks[1:], kinds):
        f.transition(start, kind, 0.5)
    f.effect(0, t, "vignette")
    first, last = marks[1][0], marks[-1][0]
    f.image(mark, first, last - first, own=True, x=-0.12, y=-0.43, scale=0.035, motion="fade", out="fade")
    f.text("FintonLabs", first, last - first, x=0.03, y=-0.43, size=0.02, color=DIM, weight=700, font=BODY, motion="fade")
    f.place_subtitles(y=0.37, size=0.038)

    if args.keep:
        os.makedirs(args.keep, exist_ok=True)
        for i, (start, d) in enumerate(marks, 1):
            f.frame(start + d * 0.62, os.path.join(args.keep, f"promo-s{i}.png"))
        f.frame(marks[2][0] + 0.02, os.path.join(args.keep, "promo-cut.png"))
    out = os.path.abspath(args.out)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    done = f.export(out)
    errors = mcp.errors
    mcp.close()
    print(f"{'wrote' if done else 'FAILED'} {out}  ·  {t:.1f} s  ·  project: {f.P}" + (f"  ·  {errors} error(s)" if errors else ""))
    return 0 if done and not errors else 1


if __name__ == "__main__":
    sys.exit(main())

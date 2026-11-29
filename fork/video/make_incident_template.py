#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Justyn Roberts
"""Builds the "Incident Recap" template in FinCut's template library.

    fork/video/make_incident_template.py [--logo pagerduty.svg]

The look lives in the template: open it in FinCut to restyle it, save it
again as a template, and incident_video.py fills the new one. What a fill
relies on is the names: every title it rewrites and every slot it fills
is named as incident_layout.py says.
"""
import argparse, os, shutil, subprocess, sys, tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fincut, incident_layout as L

INK, CARD, LINE = "#0b0d11", "#131820", "#2a313c"
MINT, RED, AMBER, CYAN, DIM = "#6ee7b7", "#ff5a5f", "#ffb340", "#3ad3e6", "#9aa4b2"
HEAD, BODY, MONO = "Archivo Black", "Inter", "Google Sans Code"


def placeholder_png(path, label):
    svg = path[:-4] + ".svg"
    open(svg, "w").write(
        f'<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="800"><rect width="1600" height="800" rx="24" fill="{CARD}" stroke="{LINE}" stroke-width="4"/>'
        f'<text x="800" y="420" font-family="Helvetica" font-size="56" fill="{DIM}" text-anchor="middle">{label}</text></svg>')
    subprocess.run(["rsvg-convert", svg, "-o", path], check=True)
    os.remove(svg)
    return path


def silence(path, seconds):
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo",
                    "-t", str(seconds), path], check=True)
    return path


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--logo", default=os.path.expanduser("~/work/mattermost-app-pagerduty/static/pagerduty.svg"),
                    help="the mark shown top left and on the title card (SVG or PNG)")
    ap.add_argument("--keep", help="also save preview frames into this folder")
    args = ap.parse_args()

    work = tempfile.mkdtemp(prefix="fincut-template-", dir=os.path.expanduser("~/Movies"))
    mcp = fincut.Mcp()
    f = fincut.Film(mcp, work, "IncidentRecapSource", L.W, L.H, INK)
    f.exits = False
    at, total = L.starts()

    mark = os.path.join(work, "fintonlabs-mark.png")
    subprocess.run(["rsvg-convert", "-w", "512", os.path.join(fincut.HERE, "assets", "fintonlabs-mark.svg"), "-o", mark], check=True)
    logo = None
    if os.path.exists(args.logo):
        logo = os.path.join(work, "logo.png")
        if args.logo.endswith(".svg"):
            subprocess.run(["rsvg-convert", "-h", "400", args.logo, "-o", logo], check=True)
        else:
            logo = args.logo

    slots = []

    def label(key, text):
        t, d = at[key]
        f.text(text, t, d, y=-0.425, size=0.02, color=DIM, weight=700, font=BODY, motion="fade", name=f"{key}.label")

    def narration(key):
        t, d = at[key]
        wav = silence(os.path.join(work, f"vo-{key}.wav"), d - L.VO_LEAD - L.VO_TAIL)
        f.sound(wav, t + L.VO_LEAD, name=f"{key}.vo")
        slots.append(wav)

    def stat(key, n, t, d, x, y, color, w=0.52, h=0.27, size=0.085):
        f.panel(t, d, x=x, y=y, w=w, h=h, motion="pop", name=f"{key}.stat{n}.panel")
        f.bar(t, d, x=x, y=y - h / 2 + 0.004, w=w * 0.92, h=0.008, fill=color, name=f"{key}.stat{n}.bar")
        f.text("00", t + 0.1, d - 0.1, x=x, y=y - 0.03, size=size, color=color, weight=800, font=HEAD, motion="pop", name=f"{key}.stat{n}.big")
        f.text("label", t + 0.2, d - 0.2, x=x, y=y + 0.08, size=0.026, color=DIM, weight=600, font=BODY, motion="fade", name=f"{key}.stat{n}.small")

    def row(key, n, t, d, y, color):
        f.panel(t, d, x=0.0, y=y, w=1.3, h=0.15, motion="slide-right", name=f"{key}.row{n}.panel")
        f.bar(t, d, x=-0.357, y=y, w=0.008, h=0.11, fill=color, name=f"{key}.row{n}.bar")
        f.text("00:00", t + 0.1, d - 0.1, x=-0.295, y=y, size=0.038, color=color, weight=700, font=MONO, motion="fade", name=f"{key}.row{n}.when")
        f.text("what happened", t + 0.15, d - 0.15, x=-0.2, y=y, size=0.032, weight=600, font=BODY, align="left", motion="fade", name=f"{key}.row{n}.what")

    # Scene 1: the title card.
    t, d = at["s1"]
    label("s1", "POST-INCIDENT SUMMARY")
    narration("s1")
    if logo:
        f.image(logo, t, d, x=0.0, y=-0.26, scale=0.12, motion="pop", out="fade")
    f.bar(t + 0.2, d - 0.2, y=-0.15, w=0.12, h=0.008, fill=RED)
    f.text("Incident #00000", t + 0.1, d - 0.1, y=-0.04, size=0.105, weight=800, font=HEAD, name="s1.number")
    f.text("PRIORITY 1", t + 0.3, d - 0.3, y=0.1, size=0.028, color=INK, weight=800, font=BODY, bg=RED, motion="pop", name="s1.priority")
    f.text("service", t + 0.3, d - 0.3, y=0.19, size=0.04, color=MINT, weight=700, font=MONO, name="s1.service")
    f.text("date  ·  triggered  ·  resolved", t + 0.5, d - 0.5, y=0.28, size=0.026, color=DIM, weight=500, font=BODY, name="s1.meta")

    # Scenes 2-4: one alert each, its chart beside what it measured.
    for i, key in enumerate(L.ALERT_SCENES):
        t, d = at[key]
        label(key, "WHAT HAPPENED" if i == 0 else "IMPACT")
        narration(key)
        chart = placeholder_png(os.path.join(work, f"chart-{key}.png"), f"alert chart {i + 1}")
        cid = f.image(chart, t, d, x=-0.18, y=-0.03, scale=0.56, zoom=(0.56, 0.6))
        f.call("clip_update", {"clipId": cid, "patch": {"name": f"{key}.chart"}})
        slots.append(chart)
        f.text("alert summary", t + 0.2, d - 0.2, x=-0.18, y=0.285, size=0.026, weight=600, font=BODY, motion="fade", name=f"{key}.summary")
        stat(key, 1, t + 0.4, d - 0.4, 0.33, -0.2, RED, h=0.24)
        stat(key, 2, t + 1.6, d - 1.6, 0.33, 0.07, AMBER, h=0.24)
        f.text("CRITICAL", t + 0.3, d - 0.3, x=0.33, y=0.255, size=0.024, color=INK, weight=800, font=BODY, bg=RED, motion="pop", name=f"{key}.chip")

    # Scene 5: what changed beforehand. Scene 6: the response.
    for key, text, colors in (("s5", "WHAT CHANGED BEFOREHAND", (AMBER, AMBER, AMBER)), ("s6", "RESPONSE", (MINT, MINT, MINT))):
        t, d = at[key]
        label(key, text)
        narration(key)
        for n in range(L.ROWS):
            row(key, n + 1, t + 0.2 + n * 1.6, d - 0.2 - n * 1.6, -0.2 + n * 0.18, colors[n])

    # Scene 7: the resolution.
    t, d = at["s7"]
    label("s7", "RESOLUTION")
    narration("s7")
    f.text("Resolved at 00:00 UTC", t + 0.2, d - 0.2, y=-0.24, size=0.075, weight=800, font=HEAD, name="s7.head", highlight=("Resolved", MINT))
    stat("s7", 1, t + 1.6, d - 1.6, -0.2, 0.06, MINT, w=0.6, size=0.075)
    stat("s7", 2, t + 2.8, d - 2.8, 0.2, 0.06, DIM, w=0.6, size=0.075)

    # Between scenes, and one jolt as the incident starts. Laid after the
    # scenes so they sit above them, and before the header so it rides over.
    cuts = [at[k][0] for k, _ in L.SCENES[1:]]
    for cut, kind in zip(cuts, ("glitch-transition", "push", "push", "zoom-transition", "slide", "zoom-blur-transition")):
        f.transition(cut, kind)
    f.effect(at["s2"][0] + 0.35, 0.5, "glitch")
    f.effect(0, total, "vignette")

    # The header, the whole way through.
    if logo:
        f.image(logo, 0, total, own=True, x=-0.46, y=-0.425, scale=0.05, motion="fade")
    f.image(mark, 0, total, own=True, x=0.465, y=-0.425, scale=0.05, motion="fade")
    f.text("FintonLabs", 0, total, x=0.405, y=-0.425, size=0.02, color=DIM, weight=700, font=BODY, motion="fade", out=None)
    f.text("#00000", 0, total, x=-0.39, y=-0.425, size=0.02, color=DIM, weight=700, font=MONO, motion="fade", out=None, name="header.id")
    f.bar(0, total, y=-0.375, w=1.68, h=0.002, fill=LINE, out=None)

    for file in slots:
        f.edit({"op": "setMediaPlaceholder", "mediaId": f.media[file], "placeholder": True})
    f.call("project_save", {})
    if args.keep:
        os.makedirs(args.keep, exist_ok=True)
        for key, _ in L.SCENES:
            t, d = at[key]
            f.frame(t + d - 1.0, os.path.join(args.keep, f"template-{key}.png"))
    # Saving over a template of the same name is refused; this one replaces it.
    config = mcp.call("concat_version", {}).get("dirs", {}).get("config")
    if config:
        shutil.rmtree(os.path.join(config, "templates", L.NAME), ignore_errors=True)
    saved = mcp.call("template_save", {"path": f.P, "name": L.NAME})
    print(f"template: {saved.get('path')}  ({len(saved.get('slots', []))} slots, {total:.1f} s)")
    print(f"source project: {f.P}" + (f"  ·  {mcp.errors} error(s)" if mcp.errors else ""))
    mcp.close()
    return 1 if mcp.errors else 0


if __name__ == "__main__":
    sys.exit(main())

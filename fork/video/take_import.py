#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Justyn Roberts
"""Opens a DemoDog take as a FinCut project, with the zooms and the cursor
laid out as keyframes on a timeline.

    fork/video/take_import.py <take.demodog> [-o out.mp4] [--project DIR]

A take is a cursor-free screen.mp4, the input events recorded with it
(events.jsonl) and its geometry (meta.json). DemoDog draws the result in
one pass; here it becomes clips: the screen with scale and position keys
for every zoom shot, the pointer on a lane of its own, a ring at each
click. Everything after that is ordinary editing.

The planner - moments, clusters, shots, the camera and the pointer's
filter - is DemoDog's (src/renderer/src/engine: autozoom.ts, camera.ts,
cursorTrack.ts, input.ts; MIT, fintonlabs.com), ported line for line so
the two agree on where the camera is at any instant.
"""
import argparse, bisect, json, math, os, subprocess, sys, tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fincut

ZOOM = dict(maxScale=2.1, minScale=1.25, lead=0.55, hold=1.4, mergeGap=1.8, bridgeGap=1.4, openingHold=1.5,
            maxShot=7, easeIn=1.25, easeOut=1.1, follow=0.42, smoothing=0.16,
            triggers=dict(clicks=True, scrolls=True, keys=False, appSwitches=True, dwell=True))
CURSOR = dict(smoothing=0.62, clickAnchoring=True, idleHide=3.0)
RATE = 240


# ── input.ts ────────────────────────────────────────────────────────────
def position_at(moves, times, t):
    if not moves:
        return None
    if t <= times[0]:
        return moves[0][1], moves[0][2]
    if t >= times[-1]:
        return moves[-1][1], moves[-1][2]
    hi = bisect.bisect_right(times, t)
    a, b = moves[hi - 1], moves[hi]
    span = b[0] - a[0]
    f = (t - a[0]) / span if span > 0 else 0
    return a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f


def parse_input(take):
    meta = json.load(open(os.path.join(take, "meta.json")))
    zero = meta["firstFrameHost"]
    inp = dict(moves=[], clicks=[], presses=[], scrolls=[], keys=[], apps=[])
    for line in open(os.path.join(take, "events.jsonl")):
        line = line.strip()
        if not line:
            continue
        e = json.loads(line)
        t, k = e["h"] - zero, e.get("k")
        if k == "m":
            inp["moves"].append((t, e["x"], e["y"]))
        elif k in ("down", "up"):
            inp["presses"].append((t, k == "down", e.get("b", 0)))
        elif k == "click":
            inp["clicks"].append(dict(t=t, x=e["x"], y=e["y"], button=e.get("b", 0)))
        elif k == "scroll":
            inp["scrolls"].append(dict(t=t, x=e["x"], y=e["y"]))
        elif k == "key":
            inp["keys"].append(dict(t=t))
        elif k == "app":
            rect = None
            if e.get("x") is not None and e.get("y") is not None and e.get("w") and e.get("h_px"):
                rect = dict(x=e["x"], y=e["y"], w=e["w"], h=e["h_px"])
            inp["apps"].append(dict(t=t, rect=rect))
    inp["moves"].sort()
    for key in ("clicks", "scrolls", "keys", "apps"):
        inp[key].sort(key=lambda item: item["t"])
    inp["presses"].sort()
    inp["times"] = [m[0] for m in inp["moves"]]
    # The button poll is the reliable click source: a press the monitor
    # never reported as a click becomes one, where the pointer was.
    for t, down, button in inp["presses"]:
        if not down or any(abs(c["t"] - t) < 0.08 and c["button"] == button for c in inp["clicks"]):
            continue
        p = position_at(inp["moves"], inp["times"], t)
        if p:
            inp["clicks"].append(dict(t=t, x=p[0], y=p[1], button=button))
    inp["clicks"].sort(key=lambda item: item["t"])
    return meta, inp


# ── autozoom.ts ─────────────────────────────────────────────────────────
def clamp(v, lo, hi):
    return min(hi, max(lo, v))


def detect_dwell(inp):
    moves, out = inp["moves"], []
    if len(moves) < 8:
        return out
    last_emit = -math.inf
    for i, m in enumerate(moves):
        if m[0] - last_emit < 2.0:
            continue
        travelled, j = 0.0, i - 1
        while j >= 0 and m[0] - moves[j][0] < 0.5:
            travelled += math.hypot(moves[j + 1][1] - moves[j][1], moves[j + 1][2] - moves[j][2])
            j -= 1
        if travelled < 300:
            continue
        moved, k = 0.0, i + 1
        while k < len(moves) and moves[k][0] - m[0] < 0.45:
            moved = max(moved, math.hypot(moves[k][1] - m[1], moves[k][2] - m[2]))
            k += 1
        if k >= len(moves) or moved > 20:
            continue
        out.append(dict(t=m[0], x=m[1], y=m[2], weight=0.45, rect=None))
        last_emit = m[0]
    return out


def collect_moments(inp, s, source, duration):
    moments, trig = [], s["triggers"]
    if trig["clicks"]:
        for c in inp["clicks"]:
            if 0 <= c["t"] <= duration:
                moments.append(dict(t=c["t"], x=c["x"], y=c["y"], weight=1, rect=None))
    if trig["scrolls"]:
        last = -math.inf
        for sc in inp["scrolls"]:
            if sc["t"] - last > 0.9:
                moments.append(dict(t=sc["t"], x=sc["x"], y=sc["y"], weight=0.55, rect=None))
            last = sc["t"]
    if trig["keys"]:
        last = -math.inf
        for key in inp["keys"]:
            if key["t"] - last > 0.8:
                p = position_at(inp["moves"], inp["times"], key["t"])
                if p:
                    moments.append(dict(t=key["t"], x=p[0], y=p[1], weight=0.5, rect=None))
            last = key["t"]
    if trig["appSwitches"]:
        for app in inp["apps"]:
            if app["t"] < 0.4 or app["t"] > duration or not app["rect"]:
                continue
            r = app["rect"]
            x1, y1 = max(0, r["x"]), max(0, r["y"])
            x2, y2 = min(source[0], r["x"] + r["w"]), min(source[1], r["y"] + r["h"])
            if x2 <= x1 or y2 <= y1 or x2 - x1 < source[0] * 0.12:
                continue
            rect = dict(x=x1, y=y1, w=x2 - x1, h=y2 - y1)
            moments.append(dict(t=app["t"], x=x1 + rect["w"] / 2, y=y1 + rect["h"] / 2, weight=0.75, rect=rect))
    if trig["dwell"]:
        moments.extend(detect_dwell(inp))
    moments.sort(key=lambda m: m["t"])
    return moments


def extend(bounds, m):
    r = m["rect"] or dict(x=m["x"], y=m["y"], w=0, h=0)
    b = bounds or (math.inf, math.inf, -math.inf, -math.inf)
    return min(b[0], r["x"]), min(b[1], r["y"]), max(b[2], r["x"] + r["w"]), max(b[3], r["y"] + r["h"])


def fit_scale(b, source):
    margin = source[0] * 0.15
    return min(source[0] / (b[2] - b[0] + margin * 2), source[1] / (b[3] - b[1] + margin * 2))


def cluster(moments, gap, source, min_scale):
    groups, current, bounds = [], [], None
    for m in moments:
        if not current:
            current, bounds = [m], extend(None, m)
            continue
        widened = extend(bounds, m)
        if m["t"] - current[-1]["t"] > gap or fit_scale(widened, source) < min_scale:
            groups.append(current)
            current, bounds = [m], extend(None, m)
        else:
            current.append(m)
            bounds = widened
    if current:
        groups.append(current)
    return groups


def same_area(a, b, source):
    scale = min(a["scale"], b["scale"])
    return abs(a["x"] - b["x"]) < source[0] / scale * 0.3 and abs(a["y"] - b["y"]) < source[1] / scale * 0.3


def stitch(segments, bridge_gap, max_shot, source):
    out = []
    for seg in segments:
        prev = out[-1] if out else None
        if prev:
            gap = seg["start"] - prev["end"]
            can_extend = prev["end"] - prev["start"] < max_shot
            if can_extend and gap < bridge_gap and same_area(prev, seg, source):
                ps, ns = prev["end"] - prev["start"], seg["end"] - seg["start"]
                w = ps / (ps + ns)
                prev["x"] = prev["x"] * w + seg["x"] * (1 - w)
                prev["y"] = prev["y"] * w + seg["y"] * (1 - w)
                prev["scale"] = min(prev["scale"], seg["scale"])
                prev["end"] = max(prev["end"], seg["end"])
                continue
            if can_extend and gap < bridge_gap:
                overlap = max(0.35, min(prev["easeOut"], seg["easeIn"], (prev["end"] - prev["start"]) / 2))
                prev["end"] = seg["start"] + overlap
                prev["easeOut"] = seg["easeIn"] = overlap
            elif gap < 0:
                prev["end"] = max(prev["start"] + 1.2, seg["start"] + 0.35)
            span = prev["end"] - prev["start"]
            prev["easeOut"] = min(prev["easeOut"], span / 2)
            prev["easeIn"] = min(prev["easeIn"], span / 2)
        if seg["end"] - seg["start"] >= 1.2:
            out.append(seg)
    return out


def generate_segments(inp, s, source, duration):
    segments = []
    for group in cluster(collect_moments(inp, s, source, duration), s["mergeGap"], source, s["minScale"]):
        bounds, cx, cy, sw = None, 0.0, 0.0, 0.0
        for m in group:
            bounds = extend(bounds, m)
            cx += m["x"] * m["weight"]
            cy += m["y"] * m["weight"]
            sw += m["weight"]
        scale = clamp(fit_scale(bounds, source), s["minScale"], s["maxScale"])
        if scale < s["minScale"] + 0.001:
            continue
        start = max(s["openingHold"], group[0]["t"] - s["lead"])
        end = min(duration, group[-1]["t"] + s["hold"])
        if end - start < 0.5:
            continue
        segments.append(dict(start=start, end=end, easeIn=s["easeIn"], easeOut=s["easeOut"], scale=scale,
                             x=cx / (sw or 1), y=cy / (sw or 1), follow=s["follow"]))
    return stitch(segments, s["bridgeGap"], s["maxShot"], source)


# ── cursorTrack.ts ──────────────────────────────────────────────────────
class OneEuro:
    def __init__(self, min_cutoff, beta, d_cutoff=1.0):
        self.min_cutoff, self.beta, self.d_cutoff = min_cutoff, beta, d_cutoff
        self.x = self.dx = 0.0
        self.started = False

    @staticmethod
    def alpha(cutoff, dt):
        return 1 / (1 + (1 / (2 * math.pi * cutoff)) / dt)

    def filter(self, x, dt):
        if not self.started:
            self.started, self.x, self.dx = True, x, 0.0
            return x
        dx = (x - self.x) / dt
        self.dx += self.alpha(self.d_cutoff, dt) * (dx - self.dx)
        self.x += self.alpha(self.min_cutoff + self.beta * abs(self.dx), dt) * (x - self.x)
        return self.x


class CursorTrack:
    def __init__(self, inp, duration, settings):
        self.duration = max(duration, 0.001)
        self.count = max(2, math.ceil(self.duration * RATE) + 1)
        raw = [position_at(inp["moves"], inp["times"], i / RATE) or (0.0, 0.0) for i in range(self.count)]
        s = clamp(settings["smoothing"], 0, 1)
        min_cutoff, beta, dt = 120 * 0.005 ** s, 0.02 * (1 - 0.7 * s), 1 / RATE
        fx, fy = OneEuro(min_cutoff, beta), OneEuro(min_cutoff, beta)
        xs = [fx.filter(p[0], dt) for p in raw]
        ys = [fy.filter(p[1], dt) for p in raw]
        # And backwards: the second pass cancels the first one's lag.
        bx, by = OneEuro(min_cutoff, beta), OneEuro(min_cutoff, beta)
        for i in range(self.count - 1, -1, -1):
            xs[i] = bx.filter(xs[i], dt)
            ys[i] = by.filter(ys[i], dt)
        if settings["clickAnchoring"]:
            span = round(0.14 * RATE)
            for click in inp["clicks"]:
                centre = round(click["t"] * RATE)
                for i in range(centre - span, centre + span + 1):
                    if 0 <= i < self.count:
                        w = 0.5 * (1 + math.cos(math.pi * abs(i - centre) / span))
                        xs[i] += (raw[i][0] - xs[i]) * w
                        ys[i] += (raw[i][1] - ys[i]) * w
        self.xs, self.ys = xs, ys
        self.opacity = [1.0] * self.count
        if settings["idleHide"] > 0:
            idle, fade = round(settings["idleHide"] * RATE), max(1, round(0.4 * RATE))
            clicks = {round(c["t"] * RATE) for c in inp["clicks"]}
            still = 0
            for i in range(1, self.count):
                moved = math.hypot(raw[i][0] - raw[i - 1][0], raw[i][1] - raw[i - 1][1])
                still = 0 if (moved >= 0.4 or i in clicks) else still + 1
                if still > idle:
                    self.opacity[i] = max(0.0, 1 - (still - idle) / fade)

    def at(self, t):
        f = clamp(t, 0, self.duration) * RATE
        i = min(self.count - 1, max(0, int(f)))
        j = min(self.count - 1, i + 1)
        frac = f - i
        return (self.xs[i] + (self.xs[j] - self.xs[i]) * frac, self.ys[i] + (self.ys[j] - self.ys[i]) * frac,
                self.opacity[i] + (self.opacity[j] - self.opacity[i]) * frac)


# ── camera.ts ───────────────────────────────────────────────────────────
def ease(x):
    t = clamp(x, 0, 1)
    return t * t * t * (t * (t * 6 - 15) + 10)


class Camera:
    def __init__(self, segments, smoothing, track, source, aspect):
        self.segments, self.track = segments, track
        if aspect > source[0] / source[1]:
            h = source[0] / aspect
            self.base = (0.0, (source[1] - h) / 2, float(source[0]), h)
        else:
            w = source[1] * aspect
            self.base = ((source[0] - w) / 2, 0.0, w, float(source[1]))
        if smoothing <= 0.001:
            self.taps = [(0.0, 1.0)]
        else:
            span = smoothing * 2
            self.taps = [(o, math.exp(-(o * o) / (2 * smoothing * smoothing)))
                         for o in (-span + 2 * span * i / 8 for i in range(9))]

    @staticmethod
    def envelope(seg, t):
        if t <= seg["start"] or t >= seg["end"]:
            return 0.0
        half = (seg["end"] - seg["start"]) / 2
        ein, eout = min(seg["easeIn"], half), min(seg["easeOut"], half)
        if ein > 0 and t < seg["start"] + ein:
            return ease((t - seg["start"]) / ein)
        if eout > 0 and t > seg["end"] - eout:
            return ease((seg["end"] - t) / eout)
        return 1.0

    def target(self, t):
        bx, by, bw, bh = self.base
        weight = cx = cy = scale = 0.0
        for seg in self.segments:
            w = self.envelope(seg, t)
            if w <= 0:
                continue
            px, py = seg["x"], seg["y"]
            if seg["follow"] > 0 and self.track:
                ux, uy, _ = self.track.at(t)
                px += (ux - px) * seg["follow"]
                py += (uy - py) * seg["follow"]
            cx += px * w
            cy += py * w
            scale += seg["scale"] * w
            weight += w
        rx, ry = bx + bw / 2, by + bh / 2
        if weight <= 0:
            return rx, ry, 1.0
        norm = min(1.0, weight)
        return rx + (cx / weight - rx) * norm, ry + (cy / weight - ry) * norm, 1 + (scale / weight - 1) * norm

    def at(self, t):
        """The viewport at `t`: (x, y, w, h) in source pixels, and its scale."""
        cx = cy = scale = total = 0.0
        for offset, weight in self.taps:
            tx, ty, ts = self.target(max(0.0, t + offset))
            cx += tx * weight
            cy += ty * weight
            scale += ts * weight
            total += weight
        cx, cy, scale = cx / total, cy / total, scale / total
        bx, by, bw, bh = self.base
        w, h = bw / scale, bh / scale
        x = clamp(cx, bx + w / 2, bx + bw - w / 2) - w / 2
        y = clamp(cy, by + h / 2, by + bh - h / 2) - h / 2
        return (x, y, w, h), scale


# ── onto a timeline ─────────────────────────────────────────────────────
def thin(keys, tolerance):
    """Drops the samples a straight line between their neighbours already
    says, so a held shot is two keys and a move is as many as it bends."""
    if len(keys) < 3:
        return keys
    out = [keys[0]]
    for i in range(1, len(keys) - 1):
        a, (t, v), b = out[-1], keys[i], keys[i + 1]
        line = a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0])
        if abs(v - line) > tolerance:
            out.append(keys[i])
    out.append(keys[-1])
    return out


def cursor_png(path):
    """An arrow with its tip at the picture's centre: a clip is placed by
    its centre, so that is where the pointer points."""
    svg = ('<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">'
           '<path d="M128 128 L128 206 L147 188 L161 221 L176 215 L162 182 L188 182 Z" fill="#111418" stroke="#ffffff" '
           'stroke-width="7" stroke-linejoin="round"/></svg>')
    open(path + ".svg", "w").write(svg)
    subprocess.run(["rsvg-convert", path + ".svg", "-o", path], check=True)
    os.remove(path + ".svg")
    return path


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("take", help="a DemoDog take folder")
    ap.add_argument("-o", "--out", help="also export the project to this video")
    ap.add_argument("--project", help="where the project folder is made (under your home)")
    ap.add_argument("--size", default="1920x1080", help="the timeline's frame")
    ap.add_argument("--keep", help="save frames at each click here")
    args = ap.parse_args()

    take = os.path.abspath(os.path.expanduser(args.take))
    meta, inp = parse_input(take)
    source = (meta["capture"]["width"], meta["capture"]["height"])
    duration = float(meta["duration"])
    W, H = (int(n) for n in args.size.split("x"))

    track = CursorTrack(inp, duration, CURSOR)
    segments = generate_segments(inp, ZOOM, source, duration)
    camera = Camera(segments, ZOOM["smoothing"], track, source, W / H)
    bx, by, bw, bh = camera.base

    work = args.project or tempfile.mkdtemp(prefix="fincut-take-", dir=os.path.expanduser("~/Movies"))
    mcp = fincut.Mcp(log=os.path.join(work, "fincut.log") if os.path.isdir(work) else None)
    name = os.path.basename(take).replace(".demodog", "") or "take"
    f = fincut.Film(mcp, work, name, W, H, "#0b0d11")
    f.exits = False

    screen = f.clip(os.path.join(take, "screen.mp4"), 0.0)
    pointer = f.clip(cursor_png(os.path.join(work, "pointer.png")), 0.0, duration, own=True, name="pointer")

    # A clip's scale is over its fitted size; `fill` is what makes the base
    # viewport the whole frame, and a zoom multiplies that.
    fit = min(W / source[0], H / source[1])
    fill = max(W / (source[0] * fit), H / (source[1] * fit))
    step = 1 / 30
    samples = [i * step for i in range(int(duration / step) + 1)] + [duration]
    keys = {(screen, "scale"): [], (screen, "offsetX"): [], (screen, "offsetY"): [],
            (pointer, "offsetX"): [], (pointer, "offsetY"): [], (pointer, "scale"): [], (pointer, "opacity"): []}
    for t in samples:
        (vx, vy, vw, vh), zoom = camera.at(t)
        at = t / duration
        # The viewport's centre, as a share of the base viewport from its middle.
        u = (vx + vw / 2 - bx) / bw - 0.5
        v = (vy + vh / 2 - by) / bh - 0.5
        keys[(screen, "scale")].append((at, fill * zoom))
        keys[(screen, "offsetX")].append((at, -u * zoom))
        keys[(screen, "offsetY")].append((at, -v * zoom))
        px, py, opacity = track.at(t)
        keys[(pointer, "offsetX")].append((at, (px - vx) / vw - 0.5))
        keys[(pointer, "offsetY")].append((at, (py - vy) / vh - 0.5))
        keys[(pointer, "scale")].append((at, 0.085 * (1 + (zoom - 1) * 0.6)))
        keys[(pointer, "opacity")].append((at, opacity))

    commands, total = [], 0
    tolerance = {"scale": 0.002, "offsetX": 0.0008, "offsetY": 0.0008, "opacity": 0.01}
    for (clip, prop), series in keys.items():
        for at, value in thin(series, tolerance[prop]):
            commands.append({"op": "setClipKey", "clipId": clip, "property": prop, "at": round(at, 6),
                             "value": round(value, 6), "ease": [0.0, 0.0, 1.0, 1.0]})
            total += 1
    for i in range(0, len(commands), 400):
        f.edit({"op": "batch", "commands": commands[i:i + 400]})

    # A ring at each click, where the click lands in the frame then.
    for click in inp["clicks"]:
        (vx, vy, vw, vh), zoom = camera.at(click["t"])
        f.shape(click["t"], 0.45, name="click", motion="pop", out="fade",
                x=(click["x"] - vx) / vw - 0.5, y=(click["y"] - vy) / vh - 0.5,
                kind="circle", width=0.05 * zoom, fill="", stroke="#ffb340", strokeWidth=0.006)

    f.call("project_save", {})
    print(f"{name}: {duration:.1f} s, {len(segments)} zoom shot(s), {len(inp['clicks'])} click(s), {total} keys")
    for seg in segments:
        print(f"  shot {seg['start']:.2f}-{seg['end']:.2f} s  x{seg['scale']:.2f}  at ({seg['x']:.0f}, {seg['y']:.0f})")
    if args.keep:
        os.makedirs(args.keep, exist_ok=True)
        for n, click in enumerate(inp["clicks"], 1):
            f.frame(click["t"] + 0.12, os.path.join(args.keep, f"{name}-click{n}.png"))
    done = True
    if args.out:
        done = f.export(os.path.abspath(os.path.expanduser(args.out)))
    errors = mcp.errors
    mcp.close()
    print(f"project: {f.P}" + (f"  ·  wrote {args.out}" if args.out and done else "") + (f"  ·  {errors} error(s)" if errors else ""))
    return 0 if done and not errors else 1


if __name__ == "__main__":
    sys.exit(main())

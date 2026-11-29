#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Justyn Roberts
"""A recap video of one PagerDuty incident, from its id.

    fork/video/incident_video.py <INCIDENT_ID> [-o recap.mp4]
    fork/video/incident_video.py <INCIDENT_ID> --plan board.json   # write the storyboard, render nothing
    fork/video/incident_video.py --from board.json -o recap.mp4    # render an edited storyboard

It reads the incident, its alerts, notes and change events from the
PagerDuty API (PAGERDUTY_API_KEY), writes a storyboard - what each scene
says and shows - and fills FinCut's "Incident Recap" template with it
(make_incident_template.py builds that). Everything shown is the
incident's own data; nothing is inferred, a root cause least of all. The
storyboard is plain JSON: edit the narration or the figures and render
that instead.
"""
import argparse, datetime as dt, json, os, re, subprocess, sys, tempfile, urllib.parse, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fincut, incident_layout as L

SEVERITY = {"critical": 0, "error": 1, "warning": 2, "info": 3}
# Which of an alert's details are worth a card, best first.
WORTH = [r"rate|pct|percent", r"fail|error", r"restart|count", r"latency|p9\d|duration", r"cost", r"slo|threshold|limit|used"]
DULL = re.compile(r"runbook|url|link|href|dedup|key$|^service$|^problem$|namespace|cluster|region|node|pod|host|container|test$|step|location", re.I)


def api(path, **query):
    key = os.environ.get("PAGERDUTY_API_KEY")
    if not key:
        raise SystemExit("PAGERDUTY_API_KEY is not set")
    host = os.environ.get("PAGERDUTY_API_HOST", "https://api.pagerduty.com")
    url = f"{host}{path}" + ("?" + urllib.parse.urlencode(query, doseq=True) if query else "")
    request = urllib.request.Request(url, headers={
        "Authorization": f"Token token={key}", "Accept": "application/vnd.pagerduty+json;version=2"})
    try:
        with urllib.request.urlopen(request, timeout=30) as reply:
            return json.load(reply)
    except urllib.error.HTTPError as error:
        raise SystemExit(f"PagerDuty answered {error.code} for {path}")


def when(text):
    return dt.datetime.fromisoformat(text.replace("Z", "+00:00")).astimezone(dt.timezone.utc)


def clean(summary):
    """An alert's or a change's summary as a sentence someone could say:
    no [tags], no pod hashes, no trailing detail in brackets."""
    text = re.sub(r"\[[^\]]*\]\s*", "", summary)
    text = re.sub(r"\s*\([^)]*\)", "", text)
    text = re.split(r"\s+-\s+", text)[0]
    text = re.sub(r"\b[\w.]+-[0-9a-f]{6,}-[0-9a-z]{4,}\b", "", text)
    return re.sub(r"\s+", " ", text).strip(" -:")


def clip_to(text, limit):
    text = " ".join(str(text).split())
    return text if len(text) <= limit else text[: limit - 1].rstrip() + "…"


def spoken(n):
    return f"{n:,}" if isinstance(n, int) else str(n)


def figures(details):
    """Up to two of an alert's details as (figure, label), the telling ones first."""
    found = []
    for key, value in (details or {}).items():
        if isinstance(value, (dict, list)) or DULL.search(key) or len(str(value)) > 12:
            continue
        if not re.search(r"\d", str(value)):
            continue
        rank = next((i for i, pattern in enumerate(WORTH) if re.search(pattern, key, re.I)), len(WORTH))
        label = re.sub(r"_(pct|ms)$", "", key).replace("_", " ")
        figure = str(value)
        if key.endswith("_ms") and figure.isdigit():
            figure = f"{int(figure) / 1000:g} s" if int(figure) >= 1000 else f"{figure} ms"
        elif figure.isdigit():
            figure = f"{int(figure):,}"
        found.append((rank, figure, label))
    found.sort(key=lambda item: item[0])
    return [(figure, label) for _, figure, label in found[:2]]


def duration_words(seconds):
    minutes = round(seconds / 60)
    if minutes < 1:
        return f"{round(seconds)} seconds", f"{round(seconds)} s"
    if minutes < 120:
        return f"{minutes} minutes", f"{minutes} min"
    return f"{minutes // 60} hours and {minutes % 60} minutes", f"{minutes // 60} h {minutes % 60} m"


def plan(incident_id):
    """The storyboard: every scene's narration and the words on screen."""
    incident = api(f"/incidents/{incident_id}")["incident"]
    alerts = api(f"/incidents/{incident_id}/alerts", limit=100).get("alerts", [])
    notes = api(f"/incidents/{incident_id}/notes").get("notes", [])
    try:
        changes = api(f"/incidents/{incident_id}/related_change_events", limit=25).get("change_events", [])
    except SystemExit:
        changes = []

    began = when(incident["created_at"])
    ended = when(incident["resolved_at"]) if incident.get("resolved_at") else None
    number = incident["incident_number"]
    service = (incident.get("service") or {}).get("summary", "unknown service")
    priority = (incident.get("priority") or {}).get("summary")
    rank = {"ONE": 1, "TWO": 2, "THREE": 3, "FOUR": 4, "FIVE": 5}.get((priority or "").upper(),
            int(re.sub(r"\D", "", priority or "") or 0) or None)
    took_say, took_show = duration_words((ended - began).total_seconds()) if ended else ("", "ongoing")

    board = {"incident": incident_id, "number": number, "scenes": {}}
    scenes = board["scenes"]
    scenes["s1"] = {
        "say": f"Incident {number}. {service}." + (f" Priority {rank}." if rank else ""),
        "number": f"Incident #{number}",
        "priority": f"PRIORITY {rank}" if rank else incident.get("urgency", "").upper() + " URGENCY",
        "service": service,
        "meta": f"{began:%-d %b %Y}  ·  triggered {began:%H:%M} UTC  ·  " + (f"resolved in {took_say}" if ended else "not resolved"),
        "header": f"#{number}" + (f"  ·  P{rank}" if rank else ""),
    }

    def chart_of(alert):
        for context in (alert.get("body") or {}).get("contexts", []) or []:
            if context.get("type") == "image" and context.get("src"):
                return context["src"]
        return None

    alerts.sort(key=lambda a: (SEVERITY.get(a.get("severity"), 9), chart_of(a) is None, a["created_at"]))
    for key, alert in zip(L.ALERT_SCENES, alerts):
        details = ((alert.get("body") or {}).get("details")) or {}
        stats = figures(details)
        line = clean(alert["summary"])
        say = line + "."
        if stats and stats[0][0].replace(",", "") not in line.replace(",", ""):
            say += f" {stats[0][1].capitalize()}: {stats[0][0]}."
        scenes[key] = {"say": say, "summary": clip_to(line, 70), "chip": (alert.get("severity") or "alert").upper(),
                       "chart": chart_of(alert), "details": {k: v for k, v in details.items() if not isinstance(v, (dict, list))},
                       "stats": [{"big": figure, "small": label} for figure, label in stats]}

    before = sorted((c for c in changes if when(c["timestamp"]) <= began), key=lambda c: c["timestamp"])[-L.ROWS:]
    rows = [{"when": f"{when(c['timestamp']):%H:%M}", "what": clip_to(clean(c["summary"]), 62)} for c in before]
    if rows:
        first = when(before[0]["timestamp"])
        minutes = max(1, round((began - first).total_seconds() / 60))
        say = (f"{len(rows)} change{'s' if len(rows) > 1 else ''} landed in the {minutes} minutes before. "
               f"The last, at {when(before[-1]['timestamp']):%H:%M}: {clean(before[-1]['summary'])}.")
    else:
        say = "No change events were recorded against this service beforehand."
    scenes["s5"] = {"say": say, "rows": rows}

    notes.sort(key=lambda n: n["created_at"])
    told = [n for n in notes if n.get("content", "").strip()]
    rows = []
    for note in told[: L.ROWS]:
        after = (when(note["created_at"]) - began).total_seconds()
        stamp = f"+{round(after)} s" if after < 120 else f"+{round(after / 60)} min"
        first_line = next((line for line in note["content"].splitlines() if line.strip()), "")
        rows.append({"when": stamp, "what": clip_to(re.sub(r"[^\x20-\x7e]", "", first_line).strip(" :"), 62)})
    if rows:
        first_after = (when(told[0]["created_at"]) - began).total_seconds()
        say = (f"{len(told)} notes were recorded during the response. "
               + ("The first came as the incident began" if first_after < 2 else
                  f"The first came {round(first_after)} seconds after the incident began")
               + f": {rows[0]['what'].rstrip('.')}.")
    else:
        say = "No notes were recorded during the response."
    scenes["s6"] = {"say": say, "rows": rows}

    if ended:
        scenes["s7"] = {"say": f"The incident was resolved at {ended:%H:%M} UTC, {took_say} after it began.",
                        "head": f"Resolved at {ended:%H:%M} UTC",
                        "stats": [{"big": took_show, "small": "time to resolve"},
                                  {"big": str(len(alerts)), "small": "alerts grouped into it"}]}
    else:
        scenes["s7"] = {"say": "The incident has not been resolved.", "head": f"Still {incident.get('status', 'open')}",
                        "stats": [{"big": str(len(alerts)), "small": "alerts grouped into it"}]}
    return board


def card(path, title, details):
    """A picture for an alert that brought no chart: its details, set out."""
    rows = list(details.items())[:7]
    esc = lambda s: str(s).replace("&", "&amp;").replace("<", "&lt;")
    body = "".join(
        f'<text x="80" y="{230 + i * 78}" font-family="Menlo, monospace" font-size="34" fill="#9aa4b2">{esc(clip_to(k, 28))}</text>'
        f'<text x="760" y="{230 + i * 78}" font-family="Menlo, monospace" font-size="34" fill="#ffffff">{esc(clip_to(v, 38))}</text>'
        for i, (k, v) in enumerate(rows))
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="800"><rect width="1600" height="800" rx="24" fill="#131820" stroke="#2a313c" stroke-width="4"/>'
           f'<text x="80" y="120" font-family="Helvetica" font-weight="bold" font-size="44" fill="#ffffff">{esc(clip_to(title, 58))}</text>'
           f'<rect x="80" y="150" width="1440" height="3" fill="#2a313c"/>{body}</svg>')
    open(path + ".svg", "w").write(svg)
    subprocess.run(["rsvg-convert", path + ".svg", "-o", path], check=True)
    os.remove(path + ".svg")
    return path


def render(board, out, keep=None, voice=2002):
    work = tempfile.mkdtemp(prefix="fincut-incident-", dir=os.path.expanduser("~/Movies"))
    mcp = fincut.Mcp(log=os.path.join(work, "fincut.log"))
    template = next((t for t in mcp.call("template_list", {}) or [] if t.get("name") == L.NAME), None)
    if template is None:
        raise SystemExit(f'no "{L.NAME}" template: run make_incident_template.py first')
    at, total = L.starts()
    scenes = board["scenes"]

    # The narration needs an open project to be spoken into; a scratch one.
    scratch = fincut.Film(mcp, work, "scratch", L.W, L.H, "#000000")
    speaker = fincut.Voice(mcp, scratch.P, os.path.join(work, "voice"), voice=voice)

    fills, spoken_for = {}, {}
    for slot in template["slots"]:
        name = slot["name"]
        key = next((k for k, _ in L.SCENES if f"-{k}." in name), None)
        if key is None:
            raise SystemExit(f"the template has a slot this does not know: {name}")
        scene = scenes.get(key)
        if slot["kind"] == "audio":
            room = at[key][1] - L.VO_LEAD - L.VO_TAIL
            text = (scene or {}).get("say") or ""
            if text:
                fills[slot["mediaId"]], spoken_for[key] = speaker.fitted(text, room)
            else:
                silent = os.path.join(work, f"silence-{key}.wav")
                subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo", "-t", str(room), silent], check=True)
                fills[slot["mediaId"]] = silent
        else:
            picture = os.path.join(work, f"chart-{key}.png")
            src = (scene or {}).get("chart")
            if src and os.path.exists(src):
                picture = src
            elif src:
                # A bigger render where the chart's own service offers one.
                url = re.sub(r"size=\d+x\d+", "size=1600x800", src)
                try:
                    urllib.request.urlretrieve(url, picture)
                except Exception:
                    card(picture, (scene or {}).get("summary", ""), (scene or {}).get("details", {}))
            else:
                card(picture, (scene or {}).get("summary", "No further alert"), (scene or {}).get("details", {}))
            fills[slot["mediaId"]] = picture
    mcp.call("project_close", {"path": scratch.P, "save": False})

    name = f"Incident {board.get('number', '')}".strip()
    project = os.path.join(work, name)
    made = mcp.call("template_instantiate", {"template": template["path"], "location": work, "name": name,
                                             "fills": [{"mediaId": k, "file": v} for k, v in fills.items()]})
    if not made:
        raise SystemExit("the template could not be filled")
    by_name = {}
    for clip in made.get("timeline", {}).get("clips", []):
        by_name.setdefault(clip["name"], []).append(clip["id"])

    titles = fincut.Titles(mcp, project)

    def write(field, text):
        for clip_id in by_name.get(field, []):
            titles.write(clip_id, text)

    def drop(prefix):
        ids = [i for n, v in by_name.items() if n.startswith(prefix) for i in v]
        if ids:
            mcp.call("clips_remove", {"path": project, "clipIds": ids, "ripple": False})

    s1 = scenes["s1"]
    for field in ("number", "priority", "service", "meta"):
        write(f"s1.{field}", s1[field])
    write("header.id", s1["header"])
    for key in L.ALERT_SCENES:
        scene = scenes.get(key)
        if not scene:
            for part in ("summary", "chip", "stat1", "stat2"):
                drop(f"{key}.{part}")
            continue
        write(f"{key}.summary", scene["summary"])
        write(f"{key}.chip", scene["chip"])
        for n in (1, 2):
            stat = (scene.get("stats") or [])[n - 1 : n]
            if stat:
                write(f"{key}.stat{n}.big", stat[0]["big"])
                write(f"{key}.stat{n}.small", stat[0]["small"])
            else:
                drop(f"{key}.stat{n}.")
    for key in ("s5", "s6"):
        rows = scenes[key].get("rows", [])
        for n in range(1, L.ROWS + 1):
            if n <= len(rows):
                write(f"{key}.row{n}.when", rows[n - 1]["when"])
                write(f"{key}.row{n}.what", rows[n - 1]["what"])
            else:
                drop(f"{key}.row{n}.")
    s7 = scenes["s7"]
    write("s7.head", s7["head"])
    for n in (1, 2):
        stat = s7.get("stats", [])[n - 1 : n]
        if stat:
            write(f"s7.stat{n}.big", stat[0]["big"])
            write(f"s7.stat{n}.small", stat[0]["small"])
        else:
            drop(f"s7.stat{n}.")

    film = fincut.Film.__new__(fincut.Film)
    film.m, film.P, film.w, film.h, film.media, film.cues = mcp, project, L.W, L.H, {}, []
    for key, length in spoken_for.items():
        film.subtitle(scenes[key]["say"], at[key][0] + L.VO_LEAD, length)
    film.place_subtitles()

    if keep:
        os.makedirs(keep, exist_ok=True)
        for key, _ in L.SCENES:
            film.frame(at[key][0] + at[key][1] - 1.2, os.path.join(keep, f"{name.replace(' ', '-')}-{key}.png"))
    done = film.export(out)
    errors = mcp.errors
    mcp.close()
    print(f"{'wrote' if done else 'FAILED'} {out}  ·  project: {project}" + (f"  ·  {errors} error(s)" if errors else ""))
    return 0 if done and not errors else 1


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("incident", nargs="?", help="the PagerDuty incident id")
    ap.add_argument("-o", "--out", help="the video to write (under your home folder)")
    ap.add_argument("--plan", metavar="JSON", help="write the storyboard here and stop")
    ap.add_argument("--from", dest="board", metavar="JSON", help="render this storyboard")
    ap.add_argument("--keep", metavar="DIR", help="also save a frame of each scene here")
    ap.add_argument("--voice", type=int, default=2002, help="the speech model's voice id")
    args = ap.parse_args()
    if args.board:
        board = json.load(open(args.board))
    elif args.incident:
        board = plan(args.incident)
    else:
        ap.error("an incident id, or --from a storyboard")
    if args.plan:
        json.dump(board, open(args.plan, "w"), indent=2)
        print(f"storyboard: {args.plan}")
        return 0
    out = os.path.abspath(args.out or os.path.expanduser(f"~/Movies/FinCut/incident-{board.get('number', 'recap')}.mp4"))
    os.makedirs(os.path.dirname(out), exist_ok=True)
    return render(board, out, keep=args.keep, voice=args.voice)


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Justyn Roberts
"""Drives FinCut through its MCP server, and a few helpers for laying out
scenes with it. Standard library only.

The server is `concat --mcp headless`, found in FINCUT_BIN, the installed
app, or this checkout's dist/. It writes under the user's home unless
CONCAT_MCP_ROOTS names other folders; `Mcp(roots=[...])` sets that.
"""
import hashlib, json, os, shutil, subprocess, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def binary():
    for path in (
        os.environ.get("FINCUT_BIN"),
        "/Applications/FinCut.app/Contents/MacOS/concat",
        os.path.join(HERE, "..", "..", "dist", "FinCut.app", "Contents", "MacOS", "concat"),
    ):
        if path and os.path.exists(path):
            return path
    raise SystemExit("FinCut is not installed: set FINCUT_BIN to its concat binary")


class Mcp:
    """One MCP session over stdio."""

    def __init__(self, roots=None, log=None):
        env = dict(os.environ)
        if roots:
            env["CONCAT_MCP_ROOTS"] = os.pathsep.join(roots)
        self.log = open(log or os.devnull, "w")
        self.p = subprocess.Popen([binary(), "--mcp", "headless"], env=env, text=True,
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log)
        self.n = 0
        self.errors = 0
        self.quiet = False
        self.rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                "clientInfo": {"name": "fincut-video", "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, message):
        self.p.stdin.write(json.dumps(message) + "\n")
        self.p.stdin.flush()

    def rpc(self, method, params=None):
        self.n += 1
        self.send({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params or {}})
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise SystemExit("FinCut's MCP server stopped; see its log")
            reply = json.loads(line)
            if reply.get("id") == self.n:
                return reply

    def call(self, tool, args):
        """A tool's structured result, or {} with the error printed."""
        reply = self.rpc("tools/call", {"name": tool, "arguments": args})
        result = reply.get("result") or {}
        if result.get("isError") or "content" not in result:
            text = next((c["text"] for c in result.get("content", []) if c.get("type") == "text"), reply.get("error"))
            self.errors += 1
            if not self.quiet:
                print(f"!! {tool} {json.dumps(args)[:160]} -> {str(text)[:300]}")
            return {}
        if result.get("structuredContent") is not None:
            return result["structuredContent"]
        # A reply that is a list has no structured form; its text is the JSON.
        text = next((c["text"] for c in result["content"] if c.get("type") == "text"), "")
        try:
            return json.loads(text)
        except ValueError:
            return {}

    def wait(self, job):
        status = {}
        while job:
            status = self.call("job_wait", {"job": job, "timeoutSeconds": 300})
            if status.get("state") != "running":
                break
        return status

    def close(self):
        self.p.stdin.close()
        self.p.wait(timeout=60)


def seconds_of(path):
    return float(subprocess.check_output(
        ["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", path]))


class Voice:
    """Narration: FinCut's speech model when it is downloaded, the system
    voice otherwise. Lines are cached by their text."""

    def __init__(self, mcp, project, cache, voice=2002, speed=1.0):
        self.mcp, self.project, self.cache, self.voice, self.speed = mcp, project, cache, voice, speed
        os.makedirs(cache, exist_ok=True)
        models = mcp.call("models_list", {}).get("speech", [])
        self.model = next((m["id"] for m in models if m.get("downloaded")), None)

    def say(self, text, speed=None):
        speed = speed or self.speed
        key = hashlib.sha1(f"{self.model}|{self.voice}|{speed:.3f}|{text}".encode()).hexdigest()[:16]
        out = os.path.join(self.cache, key + ".wav")
        if not os.path.exists(out):
            made = None
            if self.model:
                job = self.mcp.call("speech_speak", {"path": self.project, "text": text, "model": self.model,
                                                     "voice": self.voice, "speed": speed}).get("job")
                made = (self.mcp.wait(job).get("result") or {}).get("file")
            if made:
                shutil.copy(made, out)
            else:
                aiff = out[:-4] + ".aiff"
                subprocess.run(["say", "-v", "Daniel", "-r", str(int(175 * speed)), "-o", aiff, text], check=True)
                subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", aiff, "-ar", "48000", "-ac", "2", out], check=True)
                os.remove(aiff)
        return out, seconds_of(out)

    def fitted(self, text, room):
        """A line that ends inside `room` seconds, spoken faster if it has
        to be, as a file exactly `room` long (a slot takes no shorter)."""
        file, length = self.say(text)
        if length > room - 0.3:
            file, length = self.say(text, min(1.35, self.speed * length / (room - 0.4) * 1.03))
        padded = os.path.join(self.cache, f"fit-{hashlib.sha1((file + str(room)).encode()).hexdigest()[:12]}.wav")
        fade = f",afade=t=out:st={room - 0.25}:d=0.25" if length > room else ""
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", file, "-af", f"apad=whole_dur={room}{fade}",
                        "-t", str(room), "-ar", "48000", "-ac", "2", padded], check=True)
        return padded, min(length, room)


class Film:
    """A project being laid out: scenes of pictures, shapes and titles."""

    def __init__(self, mcp, folder, name, width, height, canvas):
        self.m, self.P, self.w, self.h = mcp, os.path.join(folder, name), width, height
        shutil.rmtree(self.P, ignore_errors=True)
        os.makedirs(folder, exist_ok=True)
        mcp.call("project_create", {"location": folder, "name": name,
                                    "video": {"width": width, "height": height, "rateNum": 30, "rateDen": 1, "canvas": canvas}})
        self.media = {}
        self.cues = []
        # False when scenes are joined by transitions: a clip that fades
        # out ahead of the cut leaves the transition nothing to carry.
        self.exits = True

    def call(self, tool, args):
        return self.m.call(tool, {"path": self.P, **args})

    def edit(self, command):
        return self.call("edit_apply", {"command": command})

    def imp(self, file):
        if file not in self.media:
            self.media[file] = self.call("media_import", {"file": file}).get("createdId")
        return self.media[file]

    def clip(self, file, start, dur=None, own=False, name=None):
        r = self.edit({"op": "addClipAtFirstFree", "mediaId": self.imp(file), "start": start})
        cid = r.get("createdId")
        if cid and own:
            r = self.call("clips_move_to_new_lane", {"moves": [{"clipId": cid, "start": start}]})
        if cid and dur is not None:
            have = next((c["duration"] for c in r.get("timeline", {}).get("clips", []) if c["id"] == cid), dur)
            if abs(have - dur) > 0.01:
                self.call("clip_trim", {"clipId": cid, "edge": "end", "delta": dur - have})
        if cid and name:
            self.call("clip_update", {"clipId": cid, "patch": {"name": name}})
        return cid

    def look(self, cid, x=None, y=None, scale=None, motion=None, out=None, loop=None, name=None, filters=None):
        if not cid:
            return
        move = {k: v for k, v in {"offsetX": x, "offsetY": y, "scale": scale}.items() if v is not None}
        if move:
            self.call("clip_transform", {"clipId": cid, **move})
        patch, mo = {}, {}
        if not getattr(self, "exits", True):
            out = None
        if motion:
            mo["in"] = {"kind": motion, "seconds": 0.45}
        if out:
            mo["out"] = {"kind": out, "seconds": 0.3}
        if loop:
            mo["loop"] = loop
        if mo:
            patch["motion"] = mo
        if name:
            patch["name"] = name
        if filters:
            patch["filters"] = filters
        if patch:
            self.call("clip_update", {"clipId": cid, "patch": patch})

    def image(self, file, start, dur, own=False, zoom=None, **kw):
        cid = self.clip(file, start, dur, own=own)
        self.look(cid, **kw)
        if zoom and cid:
            for at, value in ((0.0, zoom[0]), (1.0, zoom[1])):
                self.call("keyframe_set", {"clipId": cid, "property": "scale", "at": at, "value": value})
        return cid

    def sound(self, file, start, loud=-14, name=None):
        cid = self.clip(file, start)
        self.look(cid, name=name, filters=[{"id": "concat.loudness", "params": {"target": loud}}])
        return cid

    def text(self, content, start, dur, x=None, y=0.0, size=0.06, color="#ffffff", weight=700, align="center",
             bg="", font="Inter", motion="rise", out="fade", name=None, highlight=None, **style):
        st = {"content": content, "fontSize": size, "color": color, "fontWeight": weight, "align": align,
              "fontFamily": font, "shadow": False, **style}
        if bg:
            st["background"] = bg
        cid = self.call("title_add", {"start": start, "duration": dur, "above": True, "style": st, "offsetY": y}).get("createdId")
        self.look(cid, x=x, motion=motion, out=out, name=name)
        if cid and highlight:
            word, colour = highlight
            at = content.find(word)
            if at >= 0:
                self.call("title_style_words", {"clipId": cid, "start": at, "end": at + len(word), "patch": {"color": colour}})
        return cid

    def shape(self, start, dur, name="shape", x=None, y=None, motion="fade", out="fade", **style):
        cid = self.edit({"op": "addShapeClip", "start": start, "duration": dur, "name": name, "above": True, "style": style}).get("createdId")
        self.look(cid, x=x, y=y, motion=motion, out=out)
        return cid

    def panel(self, start, dur, x=0.0, y=0.0, w=0.5, h=0.3, fill="#131820", stroke="#2a313c", name="panel", **kw):
        return self.shape(start, dur, name=name, x=x, y=y, kind="square", width=w, height=h, fill=fill,
                          stroke=stroke, strokeWidth=0.003, cornerRadius=0.02, **kw)

    def bar(self, start, dur, x=0.0, y=0.0, w=0.2, h=0.006, fill="#ffffff", name="bar", **kw):
        return self.shape(start, dur, name=name, x=x, y=y, kind="square", width=w, height=h, fill=fill,
                          stroke="", cornerRadius=0.5, **kw)

    def transition(self, at, kind, dur=0.7):
        return self.edit({"op": "addTransitionClip", "start": at - dur / 2, "duration": dur,
                          "transitionId": "concat." + kind, "name": kind}).get("createdId")

    def effect(self, start, dur, kind):
        return self.edit({"op": "addLayerClip", "start": start, "duration": dur,
                          "effectId": "concat." + kind, "name": kind}).get("createdId")

    def subtitle(self, text, start, dur, maxchars=34):
        chunks, cur = [], ""
        for word in text.split():
            if cur and (len(cur) + 1 + len(word) > maxchars or cur[-1] in ".?!"):
                chunks.append(cur)
                cur = word
            else:
                cur = (cur + " " + word).strip()
        if cur:
            chunks.append(cur)
        total, t = sum(len(c) for c in chunks), start
        for chunk in chunks:
            d = dur * len(chunk) / total
            self.cues.append({"start": round(t, 3), "end": round(t + d - 0.02, 3), "text": chunk})
            t += d

    def place_subtitles(self, y=0.41, size=0.034):
        if self.cues:
            self.call("captions_add", {"captions": self.cues, "offsetY": y, "style": {
                "fontFamily": "Inter", "fontSize": size, "fontWeight": 700, "color": "#ffffff",
                "background": "#000000cc", "backgroundRadius": 0.008}})

    def frame(self, time, out, scale=2):
        self.call("preview_frame", {"time": time, "output": out, "width": self.w // scale, "height": self.h // scale})
        return out

    def export(self, out, **spec):
        self.call("project_save", {})
        status = self.m.wait(self.call("export_start", {"output": out, **spec}).get("job"))
        return status.get("state") == "done"


def clips(mcp, project):
    """Every clip on the open project's timeline, as timeline_read has it."""
    return mcp.call("timeline_read", {"path": project}).get("timeline", {}).get("clips", [])


class Titles:
    """The titles of an open project, to rewrite their words and keep
    their look. A patch's text is a whole style, so the style a title has
    goes back with the new words: read once from the project's document,
    whose fields are the API's own spelt with underscores."""

    def __init__(self, mcp, project):
        self.mcp, self.project = mcp, project
        items = mcp.call("project_get", {"path": project}).get("project", {}).get("items", {})
        self.styles = {cid: item["content"]["title"] for cid, item in items.items()
                       if isinstance(item.get("content"), dict) and "title" in item["content"]}

    # Where the document's name for a field is not the API's with underscores.
    RENAMED = {"plate": "background", "plate_padding_x": "backgroundPaddingX",
               "plate_padding_y": "backgroundPaddingY", "plate_radius": "backgroundRadius", "case": "textCase"}

    @classmethod
    def camel(cls, name):
        if name in cls.RENAMED:
            return cls.RENAMED[name]
        head, *rest = name.split("_")
        return head + "".join(part.capitalize() for part in rest)

    def write(self, clip_id, content):
        if clip_id not in self.styles:
            self.mcp.errors += 1
            print(f"!! no title {clip_id} to rewrite")
            return
        style = {self.camel(k): v for k, v in self.styles[clip_id].items() if k != "runs" and not isinstance(v, (dict, list))}
        style["content"] = content
        self.mcp.call("clip_update", {"path": self.project, "clipId": clip_id, "patch": {"text": style}})
        # Words that had a look of their own keep it where they still stand.
        was = self.styles[clip_id].get("content", "")
        for run in self.styles[clip_id].get("runs", []):
            start, end = run.get("start", 0), run.get("end", 0)
            if was[start:end] and was[start:end] == content[start:end]:
                patch = {self.camel(k): v for k, v in run.items() if k not in ("start", "end")}
                self.mcp.call("title_style_words", {"path": self.project, "clipId": clip_id,
                                                    "start": start, "end": end, "patch": patch})

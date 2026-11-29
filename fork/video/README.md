# Videos from FinCut's MCP server

Scripts that drive FinCut through `concat --mcp`. Python 3, standard
library only, plus `ffmpeg` and `rsvg-convert` on the path. They find
FinCut in `/Applications`, or wherever `FINCUT_BIN` points.

## An incident recap from a PagerDuty incident id

```sh
export PAGERDUTY_API_KEY=...
fork/video/make_incident_template.py        # once: builds the "Incident Recap" template
fork/video/incident_video.py Q0ZUWVWP3NANN0 # writes ~/Movies/FinCut/incident-<number>.mp4
```

The second command reads the incident, its alerts, notes and change events,
writes a storyboard, speaks the narration with FinCut's speech model (the
macOS voice when no model is downloaded), fills the template and exports.
About a minute and a half for a one-minute video on an M1.

What it shows is the incident's own data: the three most severe alerts with
their charts, the change events before the trigger, the first notes of the
response, and the resolution. It does not state a root cause.

To change what is said or shown, edit the storyboard:

```sh
fork/video/incident_video.py Q0ZUWVWP3NANN0 --plan board.json
$EDITOR board.json
fork/video/incident_video.py --from board.json -o ~/Movies/recap.mp4
```

To change the look, open the template's source project (the path
`make_incident_template.py` prints) in FinCut, restyle it, and save it as a
template called "Incident Recap" again. A fill finds titles and slots by
name (`s3.stat1.big`, `s5.row2.what`, ...; see `incident_layout.py`), so
keep the names and the scene lengths, and anything else can move.

## A promo

`promo_video.py` lays a vertical promo out scene by scene, with no
template: the worked example of calling the editor's tools directly.

## Things worth knowing

- The server writes only under your home folder unless `CONCAT_MCP_ROOTS`
  lists other folders.
- A slot takes no file shorter than its clip, so narration is padded to
  its slot's length, and spoken faster when a line would overrun.
- A patch to a title's text replaces its whole style. `fincut.Titles`
  sends the style back with the new words.
- Transitions and effect layers act on everything on the lanes beneath
  them. Lay them after the scenes and before anything that should ride
  over a cut, such as a header or subtitles.

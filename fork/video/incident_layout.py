# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Justyn Roberts
"""The incident recap's shape, shared by the script that builds its
template and the one that fills it: how long each scene is, and the names
of the titles and slots a fill writes into."""

NAME = "Incident Recap"
W, H = 1920, 1080
# (key, seconds). Scenes 2-4 each show one alert.
SCENES = [("s1", 6.5), ("s2", 8.5), ("s3", 8.5), ("s4", 8.5), ("s5", 10.5), ("s6", 11.0), ("s7", 9.5)]
ALERT_SCENES = ("s2", "s3", "s4")
ROWS = 3
VO_LEAD = 0.25  # narration starts this long into its scene
VO_TAIL = 0.35  # and its slot ends this long before the scene does


def starts():
    out, t = {}, 0.0
    for key, seconds in SCENES:
        out[key] = (t, seconds)
        t += seconds
    return out, t

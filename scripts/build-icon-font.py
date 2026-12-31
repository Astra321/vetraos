#!/usr/bin/env python3
"""Draws the VetraOS interface icons and compiles them into one small font.

Every icon is one or more SVG path strings on a 24 x 24 grid, drawn as a line
of STROKE width with round ends. A leading "!" fills the shape instead.
A font, because an icon then takes its colour from the button it sits in,
hover and disabled included, and stays sharp at every size.

    python3 scripts/build-icon-font.py            (needs the fonttools package)

writes crates/vibe-shell/assets/vetra-icons.ttf and crates/vibe-shell/src/glyphs.rs.
"""
import math
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.recordingPen import RecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path

STROKE, EM, DESCENT, FIRST = 1.75, 1200, 180, 0xE000
DOT = "!M{0} {1}a{2} {2} 0 1 0 {3} 0a{2} {2} 0 1 0 -{3} 0z"


def dot(x, y, r=1.15):
    return DOT.format(x - r, y, r, 2 * r)


def circle(x, y, r):
    return dot(x, y, r)[1:]


def rect(x, y, w, h, r=2):
    return (f"M{x + r} {y}h{w - 2 * r}a{r} {r} 0 0 1 {r} {r}v{h - 2 * r}a{r} {r} 0 0 1 -{r} {r}"
            f"h-{w - 2 * r}a{r} {r} 0 0 1 -{r} -{r}v-{h - 2 * r}a{r} {r} 0 0 1 {r} -{r}z")


FILE = "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"
FOLD = "M14 3v5h5"
BELL = "M6 16V11a6 6 0 0 1 12 0v5l1.5 1.5h-15z"
SPEAKER = "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z"

ICONS = {
    # Navigation
    "search": [circle(10.5, 10.5, 6.5), "M15.5 15.5L20.5 20.5"],
    "close": ["M6 6L18 18", "M18 6L6 18"],
    "check": ["M4.5 12.5L10 18L19.5 7"],
    "plus": ["M12 5V19", "M5 12H19"],
    "minus": ["M5 12H19"],
    "more": [dot(5, 12, 1.5), dot(12, 12, 1.5), dot(19, 12, 1.5)],
    "chevron_right": ["M9 5.5L15.5 12L9 18.5"],
    "chevron_left": ["M15 5.5L8.5 12L15 18.5"],
    "chevron_down": ["M5.5 9L12 15.5L18.5 9"],
    "chevron_up": ["M5.5 15L12 8.5L18.5 15"],
    "arrow_left": ["M20 12H4.5", "M11 5L4 12L11 19"],
    "arrow_right": ["M4 12H19.5", "M13 5L20 12L13 19"],
    "arrow_up": ["M12 20V4.5", "M5 11L12 4L19 11"],
    "refresh": ["M20 12a8 8 0 1 1-2.6-5.9L20 8.5", "M20 3.5V8.5H15"],
    "undo": ["M4 12a8 8 0 1 0 2.6-5.9L4 8.5", "M4 3.5V8.5H9", "M12 8V12.5L15 14.5"],
    "external": ["M14 4H20V10", "M20 4L11 13", "M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4"],
    "grid": [rect(4, 4, 6.5, 6.5, 1.5), rect(13.5, 4, 6.5, 6.5, 1.5), rect(4, 13.5, 6.5, 6.5, 1.5), rect(13.5, 13.5, 6.5, 6.5, 1.5)],
    "list": ["M9 6H20", "M9 12H20", "M9 18H20", dot(4.5, 6), dot(4.5, 12), dot(4.5, 18)],
    "sliders": ["M4 7H12", "M18 7H20", circle(15, 7, 2.5), "M4 17H6", "M12 17H20", circle(9, 17, 2.5)],
    "layers": ["M12 3.5L3.5 8L12 12.5L20.5 8z", "M3.5 12L12 16.5L20.5 12", "M3.5 16L12 20.5L20.5 16"],
    # Files
    "home": ["M4 11L12 4L20 11", "M6 9.5V18a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V9.5", "M10 20V14H14V20"],
    "folder": ["M3.5 7a2 2 0 0 1 2-2H9.5L12 7.5H18.5a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5.5a2 2 0 0 1-2-2z"],
    "folder_plus": ["M3.5 7a2 2 0 0 1 2-2H9.5L12 7.5H18.5a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5.5a2 2 0 0 1-2-2z", "M12 10.5V16", "M9.2 13.2H14.8"],
    "file": [FILE, FOLD],
    "file_text": [FILE, FOLD, "M8.5 12.5H15.5", "M8.5 16.5H13.5"],
    "file_code": [FILE, FOLD, "M10 12L8 14.5L10 17", "M14 12L16 14.5L14 17"],
    "image": [rect(3.5, 4.5, 17, 15), circle(8.5, 9.5, 1.5), "M4 17L9.5 12.5L13 15.5L16 13L20 16.5"],
    "music": [circle(7, 17.5, 2.5), circle(17, 15.5, 2.5), "M9.5 17.5V6L19.5 4V15.5"],
    "video": [rect(3.5, 5, 17, 14), "M10.2 9L15 12L10.2 15z"],
    "archive": [rect(3.5, 4.5, 17, 4.5, 1.2), "M5 9V17.5a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9", "M10 13H14"],
    "download": ["M12 4V15", "M7 10.5L12 15.5L17 10.5", "M4.5 19.5H19.5"],
    "trash": ["M4 6.5H20", "M9 6.5V5a1.5 1.5 0 0 1 1.5-1.5h3a1.5 1.5 0 0 1 1.5 1.5V6.5", "M6 6.5L6.8 18.6a2 2 0 0 0 2 1.9h6.4a2 2 0 0 0 2-1.9L18 6.5", "M10 11V16", "M14 11V16"],
    "eye": ["M2.5 12C5 7.5 8.2 5.5 12 5.5S19 7.5 21.5 12C19 16.5 15.8 18.5 12 18.5S5 16.5 2.5 12z", circle(12, 12, 2.8)],
    "eye_off": ["M9.5 5.8C10.3 5.6 11.1 5.5 12 5.5C15.8 5.5 19 7.5 21.5 12C20.8 13.2 20.1 14.2 19.3 15.1", "M6.2 7.4C4.8 8.5 3.6 10 2.5 12C5 16.5 8.2 18.5 12 18.5C13.9 18.5 15.6 18 17.2 17", "M4 4L20 20"],
    "copy": [rect(8.5, 8.5, 12, 12), "M5.5 15.5a2 2 0 0 1-2-2V5.5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2"],
    "cut": [circle(6, 6.5, 2.6), circle(6, 17.5, 2.6), "M8.2 8.2L20 18.5", "M8.2 15.8L20 5.5"],
    "clipboard": ["M8.5 5H7a2 2 0 0 0-2 2v11.5a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-1.5", rect(8.5, 3, 7, 4, 1.2)],
    "pencil": ["M4 20L5 15.5L15.8 4.7a2 2 0 0 1 2.8 0l.7.7a2 2 0 0 1 0 2.8L8.5 19z", "M13.5 7L17 10.5"],
    "drive": ["M4 13L6.5 6a1.8 1.8 0 0 1 1.7-1.2h7.6A1.8 1.8 0 0 1 17.5 6L20 13", rect(3.5, 13, 17, 6.5), dot(16.8, 16.3, 1.1)],
    "eject": ["M5.5 14L12 6L18.5 14z", "M5.5 18.5H18.5"],
    "pin": ["M9 4H15L14.2 10L17.5 13.5H6.5L9.8 10z", "M12 13.5V20.5"],
    "link": ["M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1", "M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"],
    "share": [circle(17.5, 5.5, 2.4), circle(6.5, 12, 2.4), circle(17.5, 18.5, 2.4), "M8.6 10.8L15.4 6.8", "M8.6 13.2L15.4 17.2"],
    # System
    "display": [rect(3, 4.5, 18, 12), "M12 16.5V20", "M8 20H16"],
    "volume": [SPEAKER, "M15.5 9.2a4 4 0 0 1 0 5.6", "M18.2 6.6a7.7 7.7 0 0 1 0 10.8"],
    "volume_off": [SPEAKER, "M16 9.5L21 14.5", "M21 9.5L16 14.5"],
    "keyboard": [rect(2.5, 6, 19, 12), dot(6.5, 10, 0.95), dot(10.2, 10, 0.95), dot(13.8, 10, 0.95), dot(17.5, 10, 0.95), "M8 14.2H16"],
    "globe": [circle(12, 12, 8.5), "M3.5 12H20.5", "M12 3.5C14.6 6 15.8 8.8 15.8 12S14.6 18 12 20.5C9.4 18 8.2 15.2 8.2 12S9.4 6 12 3.5z"],
    "wifi": ["M2.8 9.2a13.2 13.2 0 0 1 18.4 0", "M6 12.8a8.6 8.6 0 0 1 12 0", "M9.1 16.2a4.2 4.2 0 0 1 5.8 0", dot(12, 19.2, 1.2)],
    "bluetooth": ["M7 7.5L17 16.5L12 20.5V3.5L17 7.5L7 16.5"],
    "shield": ["M12 3.5L19 6V11.5C19 15.8 16.2 18.9 12 20.5C7.8 18.9 5 15.8 5 11.5V6z", "M9 12L11.3 14.2L15.2 10"],
    "battery": [rect(2.5, 7.5, 16, 9), "M21.2 10.8V13.2", "!M5.3 10.2h6v3.6h-6z"],
    "power": ["M12 3.5V11.5", "M7.2 6.2a8 8 0 1 0 9.6 0"],
    "restart": ["M20 12a8 8 0 1 1-2.6-5.9L20 8.5", "M20 3.5V8.5H15"],
    "log_out": ["M10 20H6.5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2H10", "M9.5 12H20", "M16 7.5L20.5 12L16 16.5"],
    "lock": [rect(5, 10.5, 14, 10), "M8 10.5V7.5a4 4 0 0 1 8 0v3", "M12 14.5V16.5"],
    "moon": ["M20 14.2A8.3 8.3 0 1 1 9.8 4A6.6 6.6 0 0 0 20 14.2z"],
    "sun": [circle(12, 12, 3.8), "M12 2.8V4.4", "M12 19.6V21.2", "M2.8 12H4.4", "M19.6 12H21.2", "M5.5 5.5L6.6 6.6", "M17.4 17.4L18.5 18.5", "M5.5 18.5L6.6 17.4", "M17.4 6.6L18.5 5.5"],
    "bell": [BELL, "M10 20.5a2.3 2.3 0 0 0 4 0"],
    "bell_off": ["M8.2 6.4A6 6 0 0 1 18 11V14", "M6 9.5V16L4.5 17.5H16.5", "M10 20.5a2.3 2.3 0 0 0 4 0", "M4 4L20 20"],
    "info": [circle(12, 12, 8.5), "M12 11.2V16.2", dot(12, 7.9)],
    "warning": ["M12 4L21 19.5H3z", "M12 10V14", dot(12, 16.8)],
    "clock": [circle(12, 12, 8.5), "M12 7V12.3L15.5 14.3"],
    "calendar": [rect(3.5, 5, 17, 15.5), "M3.5 10H20.5", "M8 3V6.5", "M16 3V6.5"],
    "cpu": [rect(6, 6, 12, 12), rect(9.5, 9.5, 5, 5, 0.8), "M9.5 3V6", "M14.5 3V6", "M9.5 18V21", "M14.5 18V21", "M3 9.5H6", "M3 14.5H6", "M18 9.5H21", "M18 14.5H21"],
    "windows": [rect(4, 4, 7, 7, 0.8), rect(13, 4, 7, 7, 0.8), rect(4, 13, 7, 7, 0.8), rect(13, 13, 7, 7, 0.8)],
    "package": ["M12 3L20 7.3V16.7L12 21L4 16.7V7.3z", "M4 7.3L12 11.6L20 7.3", "M12 11.6V21"],
    "wrench": ["M14.5 6.5a4.6 4.6 0 0 1 5-3L16.8 6.2L17.8 7.2L20.5 4.5a4.6 4.6 0 0 1-6 6L7.3 19.2a2 2 0 0 1-2.8-2.8z"],
    "user": [circle(12, 8, 4), "M4.5 20.5C5.2 16.8 8 14.8 12 14.8S18.8 16.8 19.5 20.5"],
    "key": [circle(8, 16, 4), "M10.9 13.1L20 4", "M16.2 7.8L19 10.6"],
    "heart_pulse": ["M3 12H7.5L10 6L14 18L16.5 12H21"],
    "crop": ["M6.5 2.5V17.5H21.5", "M2.5 6.5H17.5V21.5"],
    "window": [rect(3.5, 5, 17, 14), "M3.5 9.5H20.5"],
    # Work
    "terminal": [rect(3, 4.5, 18, 15), "M7 9.5L10 12L7 14.5", "M12.5 15H16.5"],
    "code": ["M8 6.5L2.8 12L8 17.5", "M16 6.5L21.2 12L16 17.5", "M13.7 5L10.3 19"],
    "server": [rect(3.5, 4, 17, 6.8), rect(3.5, 13.2, 17, 6.8), dot(7.3, 7.4), dot(7.3, 16.6)],
    "sparkles": ["M11 4L12.9 10.1L19 12L12.9 13.9L11 20L9.1 13.9L3 12L9.1 10.1z", "M18.8 3.5V7.5", "M16.8 5.5H20.8"],
    "database": ["M4.5 6.2C4.5 4.6 7.9 3.5 12 3.5S19.5 4.6 19.5 6.2S16.1 8.9 12 8.9S4.5 7.8 4.5 6.2z", "M4.5 6.2V17.8C4.5 19.4 7.9 20.5 12 20.5S19.5 19.4 19.5 17.8V6.2", "M4.5 12C4.5 13.6 7.9 14.7 12 14.7S19.5 13.6 19.5 12"],
    "message": ["M20.5 14.5a2 2 0 0 1-2 2H9L4.5 20.5V16.5A2 2 0 0 1 3.5 14.5V6a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2z"],
    "send": ["M12 19.5V5", "M5.5 11.5L12 5L18.5 11.5"],
    "mic": [rect(9, 3, 6, 11, 3), "M5.5 11.5a6.5 6.5 0 0 0 13 0", "M12 18V21"],
    "mic_off": ["M9 9V11a3 3 0 0 0 4.8 2.4", "M15 11V6a3 3 0 0 0-5.7-1.3", "M5.5 11.5a6.5 6.5 0 0 0 10.6 5", "M18.5 11.5a6.5 6.5 0 0 1-.5 2.5", "M12 18V21", "M4 4L20 20"],
    "play": ["M7.5 4.8L19 12L7.5 19.2z"],
    "pause": ["M8.5 5V19", "M15.5 5V19"],
    "stop": [rect(6, 6, 12, 12)],
    "skip_next": ["M5.5 5.5L15 12L5.5 18.5z", "M18.5 5.5V18.5"],
    "skip_back": ["M18.5 5.5L9 12L18.5 18.5z", "M5.5 5.5V18.5"],
}


def points(segment_start, op, args):
    """The points of one curve segment, close enough together to look round."""
    p0 = segment_start
    if op == "lineTo":
        return [args[0]]
    if op == "qCurveTo":
        (c, p) = args
        args = (tuple(a + 2 / 3 * (b - a) for a, b in zip(p0, c)), tuple(a + 2 / 3 * (b - a) for a, b in zip(p, c)), p)
    a, b, c = args
    size = math.dist(p0, a) + math.dist(a, b) + math.dist(b, c)
    n = max(6, min(28, int(size * 2.2)))
    out = []
    for i in range(1, n + 1):
        t, u = i / n, 1 - i / n
        out.append(tuple(u**3 * p0[k] + 3 * u * u * t * a[k] + 3 * u * t * t * b[k] + t**3 * c[k] for k in (0, 1)))
    return out


def subpaths(d):
    pen = RecordingPen()
    parse_path(d, pen)
    path, out = [], []
    for op, args in pen.value:
        if op == "moveTo":
            path = [args[0]]
        elif op in ("closePath", "endPath"):
            closed = op == "closePath"
            clean = [p for i, p in enumerate(path) if i == 0 or math.dist(p, path[i - 1]) > 1e-3]
            if closed and len(clean) > 1 and math.dist(clean[0], clean[-1]) < 1e-3:
                clean.pop()
            out.append((clean, closed))
        else:
            path.extend(points(path[-1], op, args))
    return out


def area(c):
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(c, c[1:] + c[:1])) / 2


def turned(c, positive):
    return c if (area(c) > 0) == positive else c[::-1]


def outline(path, closed):
    """Contours that cover a line of STROKE width along the points of the path.

    All turn the same way, so they may overlap: together they fill one shape."""
    h, n = STROKE / 2, len(path)

    def normal(a, b):
        l = math.dist(a, b)
        return ((b[1] - a[1]) / l, (a[0] - b[0]) / l)

    def bend(i):
        a, b, c = path[i - 1], path[i], path[(i + 1) % n]
        x, y = normal(a, b), normal(b, c)
        return math.degrees(math.acos(max(-1, min(1, x[0] * y[0] + x[1] * y[1]))))

    corners = [i for i in (range(n) if closed else range(1, n - 1)) if bend(i) > 24]
    if closed and not corners:  # a round, closed line: a ring
        sides = []
        for s in (h, -h):
            ring = []
            for i in range(n):
                x, y = normal(path[i - 1], path[i]), normal(path[i], path[(i + 1) % n])
                m = (x[0] + y[0], x[1] + y[1])
                k = s / (math.hypot(*m) or 1)
                ring.append((path[i][0] + m[0] * k, path[i][1] + m[1] * k))
            sides.append(ring)
        sides.sort(key=lambda c: abs(area(c)))
        return [turned(sides[1], True), turned(sides[0], False)]
    if closed:
        path = path[corners[0]:] + path[:corners[0]] + [path[corners[0]]]
        cuts = [0] + [c - corners[0] for c in corners[1:]] + [n]
    else:
        cuts = [0] + corners + [n - 1]
    out = []
    for a, b in zip(cuts, cuts[1:]):  # each stretch without a corner, with round ends
        run = path[a:b + 1]
        norms = [normal(p, q) for p, q in zip(run, run[1:])]
        side = []
        for i in range(len(run)):
            x, y = norms[max(0, i - 1)], norms[min(i, len(norms) - 1)]
            m = (x[0] + y[0], x[1] + y[1])
            l = math.hypot(*m)
            side.append((m[0] / l * h, m[1] / l * h))
        left = [(p[0] + s[0], p[1] + s[1]) for p, s in zip(run, side)]
        right = [(p[0] - s[0], p[1] - s[1]) for p, s in zip(run, side)]

        def cap(p, s):
            start = math.atan2(s[1], s[0])
            return [(p[0] + h * math.cos(start + math.pi * k / 9), p[1] + h * math.sin(start + math.pi * k / 9)) for k in range(1, 9)]

        contour = left + cap(run[-1], side[-1]) + right[::-1] + cap(run[0], (-side[0][0], -side[0][1]))
        out.append(turned(contour, True))
    return out


def glyph(parts):
    pen = TTGlyphPen(None)
    scale = EM / 24
    for part in parts:
        for path, closed in subpaths(part.lstrip("!")):
            for contour in [turned(path, True)] if part.startswith("!") else outline(path, closed):
                # TrueType fills what turns clockwise with y upwards, which is this way round here
                pts = [(round(x * scale), round((24 - y) * scale) - DESCENT) for x, y in contour]
                pen.moveTo(pts[0])
                for p in pts[1:]:
                    pen.lineTo(p)
                pen.closePath()
    return pen.glyph()


def main():
    crate = Path(__file__).resolve().parent.parent / "crates/vibe-shell"
    names = list(ICONS)
    order = [".notdef", "space"] + names
    empty = TTGlyphPen(None).glyph()
    glyphs = {".notdef": empty, "space": empty} | {n: glyph(ICONS[n]) for n in names}
    fb = FontBuilder(EM, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap({0x20: "space"} | {FIRST + i: n for i, n in enumerate(names)})
    fb.setupGlyf(glyphs)
    # The side bearing has to be where the shape starts, or renderers move the shape to the left
    fb.setupHorizontalMetrics({g: (EM, getattr(fb.font['glyf'][g], 'xMin', 0) or 0) for g in order})
    fb.setupHorizontalHeader(ascent=EM - DESCENT, descent=-DESCENT)
    # Without the last three, fontdb (the font list of iced) skips the file
    fb.setupNameTable({
        "familyName": "Vetra Icons",
        "styleName": "Regular",
        "uniqueFontIdentifier": "VetraIcons-Regular",
        "fullName": "Vetra Icons",
        "psName": "VetraIcons-Regular",
    })
    fb.setupOS2(sTypoAscender=EM - DESCENT, sTypoDescender=-DESCENT, usWinAscent=EM - DESCENT, usWinDescent=DESCENT)
    fb.setupPost()
    fb.font["head"].created = fb.font["head"].modified = 0  # the same file every time
    fb.font.recalcTimestamp = False
    fb.save(crate / "assets/vetra-icons.ttf")
    lines = [
        "//! Interface icons, one character each in the \"Vetra Icons\" font.",
        "//! Written by scripts/build-icon-font.py: change the drawings there, not here.",
        "#![allow(dead_code)]",
        "",
    ] + [f"pub const {n.upper()}: char = '\\u{{{FIRST + i:x}}}';" for i, n in enumerate(names)]
    (crate / "src/glyphs.rs").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(len(names), "icons,", (crate / "assets/vetra-icons.ttf").stat().st_size, "bytes")


if __name__ == "__main__":
    main()

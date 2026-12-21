#!/usr/bin/env python3
"""Sample the radial overlay's torus pixels in a `ctl screenshot` PNG (stdlib only).

Usage:
  wedge_counts.py <png> [count] <gui_w> <gui_h>
  wedge_counts.py torus <open.png> <closed.png> <count> <gui_w> <gui_h>

The geometry is the jar's (`RadialMenuRenderer`): wedge `i` of `count` is the
annular sector from INNER = 40 to OUTER = 100 GUI px around the screen centre,
starting at `-90 + 360*(i - 0.5)/count` degrees and spanning `360/count`. The
sample band is the rectangle `runtime::RadialMenu::band` centres on the wedge
middle at MIDDLE_DISTANCE = 70, kept only where it lies inside that sector.

The fill is translucent (alpha 0.6, 0.7 for the highlighted wedge), so a band
pixel is a palette colour blended over the world. The world behind it is read
at radius 105 on the same ray (or the matching pixel of the closed frame in
`torus` mode) and each pixel is classified by the palette entry whose
per-channel alphas `(pixel - world)/(palette - world)` agree; pixels that match
no entry are skipped. Per band it reports:

  band       the jar's BOOKMARKED pixels (the highlight, counted by the
             classifier, so a bookmark is countable independently of the rest);
  painted    pixels classified as a translucent palette fill;
  text       near-white label pixels (the jar draws titles 0xCCFFFFFF);
  height     the label's vertical extent in GUI pixels;
  dominant   the palette entry most painted pixels match, or null;
  counts     the per-entry match counts behind `dominant`;
  alpha      the median implied alpha of the painted pixels.

`torus` adds `rings`: the share of each sampled radius that differs from the
closed frame (so 0 inside INNER and past OUTER, 1 on the ring), `ring_fill`:
the share that differs *and* classifies as the ring's translucent palette
fill, so a drifting chat HUD or cloud cannot pass for the ring, and
`wedge_share`: each wedge's covered share of its own angular slice at radius
70. The closed/open differential means nothing stable between the two frames
(world, crosshair) can be mistaken for the ring.

The palette is `RadialMenuRenderer.segmentColor`'s: BLUE (0.15,0.35,0.85),
TEAL (0.1,0.65,0.65), INDIGO (0.25,0.2,0.7) for the last wedge of an odd ring,
HOVERED (1.0,0.55,0.1) and BOOKMARKED (0.85,0.1,0.15).
"""
from __future__ import annotations

import json
import math
import struct
import sys
import zlib

# The jar's palette, as its float triples; the bytes are the same rounded 8-bit.
PALETTE = {
    "blue": (0.15, 0.35, 0.85),
    "teal": (0.1, 0.65, 0.65),
    "indigo": (0.25, 0.2, 0.7),
    "hovered": (1.0, 0.55, 0.1),
    "bookmarked": (0.85, 0.1, 0.15),
}
PALETTE_BYTES = {
    name: tuple(round(c * 255.0) for c in rgb) for name, rgb in PALETTE.items()
}

# RadialMenuRenderer geometry, in GUI pixels.
INNER = 40.0
OUTER = 100.0
MIDDLE = 70.0
# runtime::RadialMenu::SAMPLE_HALF: the sample band's half extents.
SAMPLE_HALF = (24.0, 25.0)
# Angles sampled on one radius (two samples per degree is plenty).
RING_SAMPLES = 720
# A band pixel must sit this far inside the sector's edges.
SECTOR_MARGIN = 2.0


def wedge_span(index: int, count: int):
    """The jar's (start, span) degrees for a wedge, or None."""
    if count < 1 or index >= count:
        return None
    return (-90.0 + 360.0 * (index - 0.5) / count, 360.0 / count)


def sector_contains(x: float, y: float, index: int, count: int,
                    margin: float = 0.0) -> bool:
    """Whether a GUI point, relative to the centre, is on the wedge's sector."""
    span = wedge_span(index, count)
    if span is None:
        return False
    start, size = span
    radius = math.hypot(x, y)
    if radius < INNER + margin or radius > OUTER - margin:
        return False
    angle = math.degrees(math.atan2(y, x))
    offset = (angle - start) % 360.0
    return margin <= offset <= size - margin


def band(index: int, count: int, gui):
    """The same band `runtime::RadialMenu::band` returns: GUI px [x, y, w, h]."""
    span = wedge_span(index, count)
    if span is None or gui[0] <= 0 or gui[1] <= 0:
        return None
    start, size = span
    angle = math.radians(start + size / 2.0)
    cx = gui[0] / 2.0 + math.cos(angle) * MIDDLE
    cy = gui[1] / 2.0 + math.sin(angle) * MIDDLE
    return [cx - SAMPLE_HALF[0], cy - SAMPLE_HALF[1],
            2 * SAMPLE_HALF[0], 2 * SAMPLE_HALF[1]]


def read_png(path: str):
    """(width, height, raw RGB or RGBA bytes), a stdlib decoder."""
    raw = open(path, "rb").read()
    if raw[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    pos, idat = 8, bytearray()
    width = height = depth = colour = interlace = 0
    while pos < len(raw):
        (n,) = struct.unpack(">I", raw[pos:pos + 4])
        kind = raw[pos + 4:pos + 8]
        body = raw[pos + 8:pos + 8 + n]
        pos += 12 + n
        if kind == b"IHDR":
            width, height, depth, colour, _, _, interlace = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat.extend(body)
        elif kind == b"IEND":
            break
    if depth != 8 or colour not in (2, 6) or interlace:
        raise ValueError(f"unsupported PNG depth={depth} colour={colour} interlace={interlace}")
    channels = 3 if colour == 2 else 4
    data = zlib.decompress(idat)
    stride = width * channels
    out = bytearray(stride * height)
    prev = bytearray(stride)
    at = 0
    for y in range(height):
        filt = data[at]
        at += 1
        row = bytearray(data[at:at + stride])
        at += stride
        for i in range(stride):
            a = row[i - channels] if i >= channels else 0
            b = prev[i]
            c = prev[i - channels] if i >= channels else 0
            if filt == 1:
                row[i] = (row[i] + a) & 0xFF
            elif filt == 2:
                row[i] = (row[i] + b) & 0xFF
            elif filt == 3:
                row[i] = (row[i] + ((a + b) >> 1)) & 0xFF
            elif filt == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                row[i] = (row[i] + pred) & 0xFF
            elif filt != 0:
                raise ValueError(f"bad PNG filter {filt}")
        out[y * stride:(y + 1) * stride] = row
        prev = row
    return width, height, out


def pixel(pix, width: int, height: int, channels: int, x: float, y: float):
    """The RGBA pixel at a (float) device coordinate, clamped to the image."""
    xi = min(width - 1, max(0, int(round(x))))
    yi = min(height - 1, max(0, int(round(y))))
    at = (yi * width + xi) * channels
    return (pix[at], pix[at + 1], pix[at + 2],
            pix[at + 3] if channels == 4 else 255)


def is_text(r: int, g: int, b: int, a: int) -> bool:
    """The label's near-white pixels: the jar draws them 0xCCFFFFFF.

    Over the translucent band they stay bright (0.8 white + 0.2 band), so
    every channel is >= 204; the world HUD and the grey item icon are darker
    and the spread rule keeps neutral greys out.
    """
    return a >= 64 and min(r, g, b) >= 170 and max(r, g, b) - min(r, g, b) >= 12


def classify(colour, world):
    """The palette entry a translucent blend implies: (name, alpha) or None.

    A pixel is `alpha * palette + (1 - alpha) * world`; for the right entry the
    per-channel alphas agree tightly and the re-blended colour lands back on
    the pixel. The thresholds are measured against real frames: the torus bands
    keep thousands of pixels while a bare world (no ring) keeps ~1, so a world
    pixel can never pass for a band. A world pixel implies alpha 0 for every
    entry; an opaque fill implies alpha 1; both are outside the window, so an
    opaque fill reads no palette at all.
    """
    best = None
    for name, entry in PALETTE_BYTES.items():
        alphas = [
            (colour[ch] - world[ch]) / (entry[ch] - world[ch])
            for ch in range(3)
            if abs(entry[ch] - world[ch]) >= 30
        ]
        if len(alphas) < 2 or max(alphas) - min(alphas) > 0.15:
            continue
        alpha = sorted(alphas)[len(alphas) // 2]
        if not 0.45 <= alpha <= 0.85:
            continue
        error = sum(
            abs(colour[ch] - (world[ch] + alpha * (entry[ch] - world[ch])))
            for ch in range(3)
        )
        if error > 30:
            continue
        if best is None or error < best[2]:
            best = (name, alpha, error)
    if best is None:
        return None
    return best[0], best[1]


def median(values):
    if not values:
        return None
    values = sorted(values)
    return values[len(values) // 2]


EMPTY_BAND = {
    "band": 0, "painted": 0, "text": 0, "height": 0, "dominant": None,
    "counts": {name: 0 for name in PALETTE_BYTES}, "alpha": None,
}


def band_facts(pix, width, height, channels, gui, index, count, world_pix=None):
    """One wedge's band: palette, highlight, text and alpha."""
    rect = band(index, count, gui)
    if rect is None:
        return dict(EMPTY_BAND)
    sx, sy = width / gui[0], height / gui[1]
    cx, cy = gui[0] / 2.0, gui[1] / 2.0
    counts = {name: 0 for name in PALETTE_BYTES}
    alphas = []
    highlight = painted = text = 0
    top = bottom = None
    for y in range(math.floor(rect[1]), math.ceil(rect[1] + rect[3])):
        for x in range(math.floor(rect[0]), math.ceil(rect[0] + rect[2])):
            dx, dy = x + 0.5 - cx, y + 0.5 - cy
            if not sector_contains(dx, dy, index, count, SECTOR_MARGIN):
                continue
            at_x, at_y = (x + 0.5) * sx, (y + 0.5) * sy
            colour = pixel(pix, width, height, channels, at_x, at_y)
            if world_pix is None:
                radius = math.hypot(dx, dy)
                world = pixel(pix, width, height, channels,
                              (cx + dx * 105.0 / radius) * sx,
                              (cy + dy * 105.0 / radius) * sy)[:3]
            else:
                world = pixel(world_pix, width, height, channels, at_x, at_y)[:3]
            if is_text(*colour):
                text += 1
                top = y if top is None else min(top, y)
                bottom = y
                continue
            found = classify(colour[:3], world)
            if found is None:
                continue
            name, alpha = found
            painted += 1
            counts[name] += 1
            alphas.append(alpha)
            if name == "bookmarked":
                highlight += 1
    dominant = max(counts, key=lambda name: counts[name]) if any(counts.values()) else None
    return {
        "band": highlight,
        "painted": painted,
        "text": text,
        "height": 0 if top is None else bottom - top + 1,
        "dominant": dominant,
        "counts": counts,
        "alpha": median(alphas),
    }


def _summary(width, height, gui, count, bands):
    zero = bands[0] if bands else dict(EMPTY_BAND)
    one = bands[1] if len(bands) > 1 else dict(EMPTY_BAND)
    return {
        "width": width,
        "height": height,
        "gui": list(gui),
        "count": count,
        "bands": [band(i, count, gui) for i in range(count)],
        "wedge0": zero["band"],
        "wedge1": one["band"],
        "text0": zero["text"],
        "text1": one["text"],
        "height0": zero["height"],
        "height1": one["height"],
        "palette": [entry["dominant"] for entry in bands],
        "counts": [entry["counts"] for entry in bands],
        "painted": [entry["painted"] for entry in bands],
        "alpha": [entry["alpha"] for entry in bands],
    }


def count(path: str, count: int = 2, gui=(0, 0)) -> dict:
    width, height, pix = read_png(path)
    channels = 4 if len(pix) == width * height * 4 else 3
    gui = (gui[0] or width, gui[1] or height)
    bands = [
        band_facts(pix, width, height, channels, gui, index, count)
        for index in range(count)
    ]
    return _summary(width, height, gui, count, bands)


def torus(open_path: str, closed_path: str, count: int = 2, gui=(0, 0)) -> dict:
    width, height, opened = read_png(open_path)
    other_width, other_height, closed = read_png(closed_path)
    if (width, height) != (other_width, other_height):
        raise ValueError(
            f"{closed_path}: {other_width}x{other_height} != {width}x{height}"
        )
    channels = 4 if len(opened) == width * height * 4 else 3
    gui = (gui[0] or width, gui[1] or height)
    sx, sy = width / gui[0], height / gui[1]
    cx, cy = gui[0] / 2.0, gui[1] / 2.0

    def differs(x: float, y: float) -> bool:
        now = pixel(opened, width, height, channels, x * sx, y * sy)
        before = pixel(closed, width, height, channels, x * sx, y * sy)
        return max(abs(now[ch] - before[ch]) for ch in range(3)) > 24

    rings = {}
    ring_fill = {}
    for radius in (10, 35, 45, 70, 95, 105):
        changed = classified = 0
        for step in range(RING_SAMPLES):
            angle = math.radians(step * 360.0 / RING_SAMPLES)
            x, y = cx + math.cos(angle) * radius, cy + math.sin(angle) * radius
            now = pixel(opened, width, height, channels, x * sx, y * sy)
            before = pixel(closed, width, height, channels, x * sx, y * sy)
            if max(abs(now[ch] - before[ch]) for ch in range(3)) > 24:
                changed += 1
                if classify(now[:3], before[:3]) is not None:
                    classified += 1
        rings[str(radius)] = changed / RING_SAMPLES
        # Only the classified changes are the ring's own translucent fill: a
        # drifting chat HUD or cloud also changes a pixel, but never into a
        # palette blend at the torus's alpha.
        ring_fill[str(radius)] = classified / RING_SAMPLES

    wedge_share = []
    for index in range(count):
        start, size = wedge_span(index, count)
        filled = total = 0
        for step in range(RING_SAMPLES):
            degrees = step * 360.0 / RING_SAMPLES - 180.0
            if (degrees - start) % 360.0 > size:
                continue
            total += 1
            angle = math.radians(degrees)
            if differs(cx + math.cos(angle) * MIDDLE, cy + math.sin(angle) * MIDDLE):
                filled += 1
        wedge_share.append(filled / total if total else 0.0)

    bands = [
        band_facts(opened, width, height, channels, gui, index, count, closed)
        for index in range(count)
    ]
    summary = _summary(width, height, gui, count, bands)
    summary["rings"] = rings
    summary["ring_fill"] = ring_fill
    summary["wedge_share"] = wedge_share
    return summary


if __name__ == "__main__":
    args = sys.argv[1:]
    if args and args[0] == "torus":
        ring = int(args[3]) if len(args) > 3 else 2
        size = (int(args[4]), int(args[5])) if len(args) > 5 else (0, 0)
        print(json.dumps(torus(args[1], args[2], ring, size)))
    else:
        ring = int(args[1]) if len(args) > 1 else 2
        size = (int(args[2]), int(args[3])) if len(args) > 3 else (0, 0)
        print(json.dumps(count(args[0], ring, size)))

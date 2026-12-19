#!/usr/bin/env python3
"""Count radial-overlay highlight pixels in a `ctl screenshot` PNG (stdlib only).

The two sample bands are the fixed GUI fractions produced by
`runtime::RadialMenu::band` for a two-entry ring: wedge 0 is the right band,
wedge 1 the left band (the jar numbers wedges clockwise from the top). The
highlight colour is opaque green (0xFF00FF00); nothing in the flat-stone test
scene is bright green, so a count above the threshold can only come from the
overlay. Alpha and anti-aliasing are tolerated by dominance rather than by an
exact match.
"""
from __future__ import annotations

import json
import struct
import sys
import zlib

# [x, y, width, height] as fractions of the GUI/screenshot, from the rule.
WEDGE_0 = [0.61, 0.45, 0.06, 0.10]
WEDGE_1 = [0.33, 0.45, 0.06, 0.10]


def read_png(path: str) -> tuple[int, int, bytearray]:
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


def is_text(r: int, g: int, b: int, a: int) -> bool:
    """The label's near-white pixels: the jar draws them 0xCCFFFFFF.

    The bands are saturated green/blue and the flat stone scene is grey well
    under 170, so only the white label (blended over any band) qualifies; the
    stone item icon stays below the threshold too.
    """
    return a >= 64 and r >= 170 and g >= 170 and b >= 170 \
        and max(r, g, b) - min(r, g, b) <= 40


def count_band(pix: bytearray, width: int, height: int, channels: int,
               band: list[float]) -> dict:
    x0 = int(width * band[0])
    x1 = min(width, int(width * (band[0] + band[2])))
    y0 = int(height * band[1])
    y1 = min(height, int(height * (band[1] + band[3])))
    highlighted = 0
    text = 0
    top = bottom = None
    for y in range(y0, y1):
        row = y * width * channels
        for x in range(x0, x1):
            i = row + x * channels
            r, g, b = pix[i], pix[i + 1], pix[i + 2]
            a = pix[i + 3] if channels == 4 else 255
            if a >= 64 and g > 140 and g > r + 60 and g > b + 60:
                highlighted += 1
            if is_text(r, g, b, a):
                text += 1
                top = y if top is None else min(top, y)
                bottom = y
    return {
        "band": highlighted,
        "text": text,
        # The label's measured height in pixels: the vertical extent of its
        # near-white pixels (0 when none was drawn).
        "height": 0 if top is None else bottom - top + 1,
    }


def count(path: str) -> dict:
    width, height, pix = read_png(path)
    channels = 3 if len(pix) == width * height * 3 else 4
    zero = count_band(pix, width, height, channels, WEDGE_0)
    one = count_band(pix, width, height, channels, WEDGE_1)
    return {
        "width": width,
        "height": height,
        "bands": [WEDGE_0, WEDGE_1],
        "wedge0": zero["band"],
        "wedge1": one["band"],
        "text0": zero["text"],
        "text1": one["text"],
        "height0": zero["height"],
        "height1": one["height"],
    }


if __name__ == "__main__":
    print(json.dumps(count(sys.argv[1])))

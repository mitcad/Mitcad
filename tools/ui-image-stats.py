#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Pixel statistics of a region of an XWD screen dump (xwd -root), for UI
tests that check what the view draws without comparing to stored images.

Usage: ui-image-stats.py dump.xwd x y width height [other.xwd]
       ui-image-stats.py --changed dump.xwd other.xwd x y width height
       ui-image-stats.py --shot screenshot.png
       ui-image-stats.py --silhouettes a.xwd b.xwd x y width height
       ui-image-stats.py --image-silhouette shot.xwd x y width height image.png fx fy fwidth fheight
       ui-image-stats.py --png-changed a.png b.png x y width height
       ui-image-stats.py --vertical-lines dump.xwd x y width height length
       ui-image-stats.py --line-runs shot.png x0 y0 x1 y1

Prints JSON with pixel counts in the region:
  pixels   all of them
  object   differ from the row's background (the most common colour of the
           region's first pixels in the row: the view's gradient runs down)
  dark     luminance below 80 (a dark background)
  light    luminance above 170 (light lines on a dark theme's background)
  grey    objects of little colour darker than the light background (edges
           and lines; also the darkest shading)
  warm     red clearly above green and blue (a red body)
  yellow   strong red and green, little blue (Section Analysis' caps)
  blue     blue clearly above red and green (sketch curves)
  changed  differ from the same pixel of other.xwd, when given
Only the standard library is used.

--changed counts only what "changed" counts above and prints JSON: pixels,
the region's, and changed. It decodes only the pixels whose bytes differ, so
two dumps that are nearly alike (a highlighted edge) take a fraction of the
time of the full statistics, which decode and class every pixel of the view
(mitcad#6239, tools/ui-pick-test.sh).

--shot analyses a PNG written by the app's --screenshot (the macOS UI
test, tools/ui-macos-test.sh; the Windows test does the same in
tools/ui-windows-shots-lib.ps1) and prints JSON:
  width, height   of the image
  background      median brightness of the light background gradient
  face_percent    share of "face" pixels: inside a uniformly coloured area
                  and clearly darker than the row's background (the
                  orientation cube in the upper right corner is left out)
  shades          the face pixels grouped by brightness, brightest first:
                  every group of at least 1.5 % of the image, with its
                  luma, mean r, g, b, pixels and percent
  bluish          every shade is the bluish grey of the body (b >= r and
                  b - r <= 40)
  side_ratio      the darker shades' pixels / the brightest one's (side
                  faces relative to the top face), null with one shade
  colors          distinct colours (5 bits per channel): 1 for a blank image
A Retina screenshot (twice the window's 1280 pixels) is analysed with
every second pixel and twice the distances.

--silhouettes compares what two dumps show in the region (the shaded and
the rendered view, tools/ui-render-test.sh): a pixel is the object's when
it differs from its row's background as for "object" above. Prints JSON:
  a, b      the object pixels of each
  both      those of both
  iou       both / those of either (1: the same silhouette)
  box_a, box_b  their bounding boxes in the region, [x0, y0, x1, y1]

--image-silhouette compares what a dump shows in the region with a
rendered image file with an alpha channel (File > Render Image's
transparent PNG, tools/ui-render-image-test.sh) that shows the frame fx,
fy, fwidth, fheight of the screen (the image's frame in the view, around
the region): the dump's object pixels as for "object" above, and the
image's pixels whose alpha is above one half, taken where each region
pixel falls in the frame, scaled to the image. Prints the same JSON as
--silhouettes (a: the dump, b: the image), plus the image's width and
height.

--png-changed compares a region of two PNG images of the same size (the
app's --screenshot of the view) and prints JSON: pixels, the region's, and changed, those that differ by more
than 24 in a channel.

--vertical-lines finds the lines down the region at least `length`
pixels long (a cylinder's outlines seen from its side, mitcad#2155,
tools/ui-view-outline-test.sh): a column's run is its longest run of dark
pixels (luminance below 150, on a light background), gaps of up to 2
pixels bridged; the columns whose run is that long, within 2 pixels of
each other, are one line. Prints JSON:
  lines    how many lines
  places   each line's middle column in the region and its longest run

--line-runs reads a PNG (ui_capture's screenshot of a drawing sheet, dark
ink on light paper, tools/ui-drawing-hidden-runs-look.sh, mitcad#2780) along
the screen segment x0 y0 x1 y1, clipped to the image: the line is looked for
up to 3 pixels to either side of the segment (the offset whose pixels are
darkest most often), then each pixel step along it is ink when a pixel up
to 1 pixel across the line has a luminance below 160, else paper. Prints
JSON:
  length       the segment's length in pixels
  sampled      the pixel steps inside the image
  offset       the line's offset across the segment, pixels
  ink          the steps of ink
  dashes       runs of ink
  gaps         runs of paper between two dashes
  longest_ink, longest_gap   in pixel steps
"""

import json
import struct
import sys
import zlib
from collections import Counter
from itertools import accumulate


def xwd_dump(path):
    """An XWD dump's pixel bytes, width, height, bytes per line, bytes per
    pixel, byte order and colour masks with their shifts."""
    with open(path, "rb") as file:
        data = file.read()
    fields = struct.unpack(">25I", data[:100])
    header_size, version, pixmap_format = fields[0], fields[1], fields[2]
    width, height = fields[4], fields[5]
    byte_order, bits_per_pixel, bytes_per_line = fields[7], fields[11], fields[12]
    masks = fields[14], fields[15], fields[16]
    ncolors = fields[19]
    if version != 7 or pixmap_format != 2 or bits_per_pixel not in (24, 32):
        raise SystemExit("unsupported XWD: need a 24/32-bit ZPixmap dump")
    pixels = data[header_size + ncolors * 12:]
    step = bits_per_pixel // 8
    order = "little" if byte_order == 0 else "big"
    shifts = [(m & -m).bit_length() - 1 for m in masks]
    return pixels, width, height, bytes_per_line, step, order, masks, shifts


def region_rows(path, rx, ry, rw, rh):
    pixels, width, height, bytes_per_line, step, order, masks, shifts = xwd_dump(path)
    rx, ry = max(0, rx), max(0, ry)
    rw, rh = min(rw, width - rx), min(rh, height - ry)
    rows = []
    # What X servers write nearly always: a byte a channel, blue first. Whole
    # rows are taken apart then, not pixel after pixel (mitcad#7669).
    whole_bytes = step == 4 and order == "little" and masks == (0xff0000, 0xff00, 0xff)
    for y in range(ry, ry + rh):
        start = y * bytes_per_line + rx * step
        line = pixels[start:start + rw * step]
        if whole_bytes:
            rows.append(list(zip(line[2::4], line[1::4], line[::4])))
            continue
        row = []
        for x in range(0, len(line), step):
            value = int.from_bytes(line[x:x + step], order)
            row.append(tuple((value & m) >> s for m, s in zip(masks, shifts)))
        rows.append(row)
    return rows


def dump_changed(a_path, b_path, region):
    """--changed: the region's pixels that differ between two XWD dumps, as
    the full statistics' "changed" counts them."""
    a, width, height, line_bytes, step, order, masks, shifts = xwd_dump(a_path)
    b, *b_layout = xwd_dump(b_path)
    if b_layout != [width, height, line_bytes, step, order, masks, shifts]:
        raise SystemExit("the dumps differ in size or pixel format")
    rx, ry, rw, rh = region
    rx, ry = max(0, rx), max(0, ry)
    rw, rh = max(0, min(rw, width - rx)), max(0, min(rh, height - ry))
    channels = list(zip(masks, shifts))
    changed = 0
    for y in range(ry, ry + rh):
        start = y * line_bytes + rx * step
        row_a, row_b = a[start:start + rw * step], b[start:start + rw * step]
        if row_a == row_b:
            continue
        for x in range(0, len(row_a), step):
            if row_a[x:x + step] == row_b[x:x + step]:
                continue
            va = int.from_bytes(row_a[x:x + step], order)
            vb = int.from_bytes(row_b[x:x + step], order)
            if max(abs(((va & m) >> s) - ((vb & m) >> s)) for m, s in channels) > 40:
                changed += 1
    return {"pixels": rw * rh, "changed": changed}


def unfilter_up(row, prev):
    """Adds two rows byte by byte modulo 256, 8 bytes at a time."""
    n = len(row)
    a = int.from_bytes(row, "little")
    b = int.from_bytes(prev, "little")
    low = int.from_bytes(b"\x7f" * n, "little")
    high = int.from_bytes(b"\x80" * n, "little")
    return ((((a & low) + (b & low)) ^ ((a ^ b) & high))).to_bytes(n, "little")


def read_png(path):
    """Decodes an 8-bit, non-interlaced RGB or RGBA PNG (what Qt writes);
    returns width, height, bytes per pixel and the rows' bytes."""
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit("not a PNG file: " + path)
    pos, idat, header = 8, [], None
    while pos + 8 <= len(data):
        size, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + size]
        pos += 12 + size
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat.append(body)
        elif kind == b"IEND":
            break
    if header is None or not idat:
        raise SystemExit("truncated PNG file: " + path)
    width, height, depth, color, _, _, interlace = header
    if depth != 8 or color not in (2, 6) or interlace != 0:
        raise SystemExit("unsupported PNG: need 8-bit RGB or RGBA, not interlaced")
    bpp = 3 if color == 2 else 4
    stride = width * bpp
    raw = zlib.decompress(b"".join(idat))
    if len(raw) < height * (stride + 1):
        raise SystemExit("truncated PNG data: " + path)
    rows, prev = [], bytes(stride)
    for y in range(height):
        start = y * (stride + 1)
        kind, line = raw[start], raw[start + 1:start + 1 + stride]
        if kind == 1:  # Sub: a running sum per channel
            out = bytearray(stride)
            for c in range(bpp):
                out[c::bpp] = bytes([v & 255 for v in accumulate(line[c::bpp])])
            line = bytes(out)
        elif kind == 2:  # Up
            line = unfilter_up(line, prev)
        elif kind in (3, 4):  # Average, Paeth: each byte depends on its left one
            out = bytearray(line)
            for i in range(stride):
                a = out[i - bpp] if i >= bpp else 0
                b = prev[i]
                if kind == 3:
                    out[i] = (out[i] + ((a + b) >> 1)) & 255
                else:
                    c = prev[i - bpp] if i >= bpp else 0
                    p = a + b - c
                    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                    pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                    out[i] = (out[i] + pred) & 255
            line = bytes(out)
        elif kind != 0:
            raise SystemExit("unsupported PNG filter %d" % kind)
        rows.append(line)
        prev = line
    return width, height, bpp, rows


def shot_stats(path):
    """The statistics of --shot: the same as tools/ui-windows-shots-lib.ps1's."""
    w, h, bpp, rows = read_png(path)
    scale = max(1, round(w / 1280))
    step, off = scale, 2 * scale
    background = []
    for y in range(h):
        row = rows[y]
        edge = sorted((row[i] * 299 + row[i + 1] * 587 + row[i + 2] * 114) // 1000
                      for i in range(max(0, w - 9 * scale) * bpp, w * bpp, bpp))
        background.append(edge[len(edge) // 2])
    median = sorted(background)[h // 2]
    cube = min(w, h) // 3
    samples = ((w + step - 1) // step) * ((h + step - 1) // step)
    sums = [[0, 0, 0, 0] for _ in range(256 // 8 + 1)]
    colors, faces, d = set(), 0, off * bpp
    for y in range(0, h, step):
        row = rows[y]
        inside = off <= y < h - off
        up, down = (rows[y - off], rows[y + off]) if inside else (row, row)
        limit = background[y] - 12
        for x in range(0, w, step):
            i = x * bpp
            r, g, b = row[i], row[i + 1], row[i + 2]
            colors.add((r >> 3, g >> 3, b >> 3))
            luma = (r * 299 + g * 587 + b * 114) // 1000
            if luma > limit or not inside or x < off or x >= w - off:
                continue
            if x > w - cube and y < cube:
                continue
            uniform = True
            for other, j in ((row, i - d), (row, i + d), (up, i), (down, i)):
                if (abs(r - other[j]) > 4 or abs(g - other[j + 1]) > 4
                        or abs(b - other[j + 2]) > 4):
                    uniform = False
                    break
            if not uniform:
                continue
            bucket = sums[luma // 8]
            bucket[0] += 1
            bucket[1] += r
            bucket[2] += g
            bucket[3] += b
            faces += 1
    shades = []
    for index in range(len(sums) - 1, -1, -1):
        n, r, g, b = sums[index]
        if n * 1000 < 15 * samples:
            continue
        shades.append({"luma": index * 8 + 4, "pixels": n, "percent": 100.0 * n / samples,
                       "r": r // n, "g": g // n, "b": b // n})
    side_ratio = None
    if len(shades) >= 2:
        side_ratio = sum(s["pixels"] for s in shades[1:]) / shades[0]["pixels"]
    return {"width": w, "height": h, "background": median,
            "face_percent": 100.0 * faces / samples, "shades": shades,
            "bluish": all(s["b"] >= s["r"] and s["b"] - s["r"] <= 40 for s in shades),
            "side_ratio": side_ratio, "colors": len(colors)}


def object_mask(rows):
    """The pixels that differ from their row's background (its first ones)."""
    mask = set()
    for y, row in enumerate(rows):
        background = Counter(row[:8]).most_common(1)[0][0]
        for x, colour in enumerate(row):
            if colour == background:
                continue
            r, g, b = colour
            if max(abs(r - background[0]), abs(g - background[1]), abs(b - background[2])) > 24:
                mask.add((x, y))
    return mask


def silhouettes(a_path, b_path, region):
    a = object_mask(region_rows(a_path, *region))
    b = object_mask(region_rows(b_path, *region))

    def box(mask):
        if not mask:
            return None
        xs = [x for x, _ in mask]
        ys = [y for _, y in mask]
        return [min(xs), min(ys), max(xs), max(ys)]

    both = len(a & b)
    either = len(a | b)
    return {"a": len(a), "b": len(b), "both": both, "iou": both / either if either else 0.0,
            "box_a": box(a), "box_b": box(b)}


def image_silhouette(shot_path, region, image_path, frame):
    a = object_mask(region_rows(shot_path, *region))
    width, height, bpp, rows = read_png(image_path)
    if bpp != 4:
        raise SystemExit("the image has no alpha channel: " + image_path)
    rx, ry, rw, rh = region
    fx, fy, fw, fh = frame
    b = set()
    for y in range(rh):
        iy = (ry + y - fy) * height // fh
        if not 0 <= iy < height:
            continue
        row = rows[iy]
        for x in range(rw):
            ix = (rx + x - fx) * width // fw
            if 0 <= ix < width and row[ix * 4 + 3] > 127:
                b.add((x, y))

    def box(mask):
        if not mask:
            return None
        xs = [x for x, _ in mask]
        ys = [y for _, y in mask]
        return [min(xs), min(ys), max(xs), max(ys)]

    both = len(a & b)
    either = len(a | b)
    return {"a": len(a), "b": len(b), "both": both, "iou": both / either if either else 0.0,
            "box_a": box(a), "box_b": box(b), "width": width, "height": height}


def png_changed(a_path, b_path, region):
    """--png-changed: the region's pixels that differ between two PNG images."""
    rx, ry, rw, rh = region
    wa, ha, bpp_a, rows_a = read_png(a_path)
    wb, hb, bpp_b, rows_b = read_png(b_path)
    if (wa, ha) != (wb, hb):
        raise SystemExit("the images differ in size: %dx%d, %dx%d" % (wa, ha, wb, hb))
    stats = {"pixels": 0, "changed": 0}
    for y in range(max(0, ry), min(ha, ry + rh)):
        for x in range(max(0, rx), min(wa, rx + rw)):
            pa = rows_a[y][x * bpp_a:x * bpp_a + 3]
            pb = rows_b[y][x * bpp_b:x * bpp_b + 3]
            stats["pixels"] += 1
            if max(abs(pa[0] - pb[0]), abs(pa[1] - pb[1]), abs(pa[2] - pb[2])) > 24:
                stats["changed"] += 1
    return stats


def vertical_lines(path, region, length):
    """--vertical-lines: the dark lines down the region at least `length` long."""
    rows = region_rows(path, *region)
    width = len(rows[0]) if rows else 0
    runs = []
    for x in range(width):
        best = run = gap = 0
        for row in rows:
            r, g, b = row[x]
            if 0.299 * r + 0.587 * g + 0.114 * b < 150:
                run += gap + 1
                gap = 0
                best = max(best, run)
            elif run and gap < 2:
                gap += 1
            else:
                run = gap = 0
        runs.append(best)
    places, start = [], None
    for x in range(width + 3):
        long_run = x < width and runs[x] >= length
        if long_run and start is None:
            start = end = x
        elif long_run:
            end = x
        elif start is not None and x - end > 2:
            places.append({"x": (start + end) // 2, "run": max(runs[start:end + 1])})
            start = None
    return {"lines": len(places), "places": places}


def line_runs(path, x0, y0, x1, y1):
    """--line-runs: the dashes and gaps of the line along a screen segment."""
    width, height, bpp, rows = read_png(path)
    dx, dy = x1 - x0, y1 - y0
    length = (dx * dx + dy * dy) ** 0.5
    steps = int(length)
    result = {"length": round(length, 1), "sampled": 0, "offset": 0, "ink": 0, "dashes": 0, "gaps": 0,
              "longest_ink": 0, "longest_gap": 0}
    if steps < 1:
        return result
    ux, uy = dx / length, dy / length
    nx, ny = -uy, ux

    def luminance(x, y):
        x, y = int(round(x)), int(round(y))
        if x < 0 or y < 0 or x >= width or y >= height:
            return None
        p = rows[y][x * bpp:x * bpp + 3]
        return 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]

    inside = [t for t in range(steps + 1) if luminance(x0 + ux * t, y0 + uy * t) is not None]
    result["sampled"] = len(inside)
    if not inside:
        return result

    def dark(t, across):
        v = luminance(x0 + ux * t + nx * across, y0 + uy * t + ny * across)
        return v is not None and v < 160

    # The line's own offset: drawing coordinates logged in whole pixels may
    # put the segment a pixel or two beside it. The nearest offset with at
    # least half the ink of the darkest one: a dashed line beside a
    # continuous one a few pixels away is still found.
    order = (0, -1, 1, -2, 2, -3, 3)
    counts = {across: sum(1 for t in inside if dark(t, across)) for across in order}
    most = max(counts.values())
    offset = next(across for across in order if 2 * counts[across] >= most)
    result["offset"] = offset
    ink = [any(dark(t, offset + d) for d in (-1, 0, 1)) for t in inside]
    result["ink"] = sum(ink)
    runs = []
    for value in ink:
        if runs and runs[-1][0] == value:
            runs[-1][1] += 1
        else:
            runs.append([value, 1])
    # Paper before the first dash and after the last one is not a gap.
    while runs and not runs[0][0]:
        runs.pop(0)
    while runs and not runs[-1][0]:
        runs.pop()
    dashes = [n for value, n in runs if value]
    gaps = [n for value, n in runs if not value]
    result.update({"dashes": len(dashes), "gaps": len(gaps), "longest_ink": max(dashes, default=0),
                   "longest_gap": max(gaps, default=0)})
    return result


def main():
    if len(sys.argv) == 7 and sys.argv[1] == "--line-runs":
        print(json.dumps(line_runs(sys.argv[2], *[float(v) for v in sys.argv[3:7]])))
        return
    if len(sys.argv) == 8 and sys.argv[1] == "--vertical-lines":
        print(json.dumps(vertical_lines(sys.argv[2], [int(v) for v in sys.argv[3:7]], int(sys.argv[7]))))
        return
    if len(sys.argv) == 12 and sys.argv[1] == "--image-silhouette":
        print(json.dumps(image_silhouette(sys.argv[2], [int(v) for v in sys.argv[3:7]], sys.argv[7],
                                          [int(v) for v in sys.argv[8:12]])))
        return
    if len(sys.argv) == 8 and sys.argv[1] == "--silhouettes":
        print(json.dumps(silhouettes(sys.argv[2], sys.argv[3], [int(v) for v in sys.argv[4:8]])))
        return
    if len(sys.argv) == 8 and sys.argv[1] == "--changed":
        print(json.dumps(dump_changed(sys.argv[2], sys.argv[3], [int(v) for v in sys.argv[4:8]])))
        return
    if len(sys.argv) == 8 and sys.argv[1] == "--png-changed":
        print(json.dumps(png_changed(sys.argv[2], sys.argv[3], [int(v) for v in sys.argv[4:8]])))
        return
    if len(sys.argv) == 3 and sys.argv[1] == "--shot":
        print(json.dumps(shot_stats(sys.argv[2])))
        return
    if len(sys.argv) not in (6, 7):
        raise SystemExit(__doc__)
    region = [int(v) for v in sys.argv[2:6]]
    rows = region_rows(sys.argv[1], *region)
    other = region_rows(sys.argv[6], *region) if len(sys.argv) == 7 else None
    stats = {"pixels": 0, "object": 0, "dark": 0, "light": 0, "grey": 0, "warm": 0, "yellow": 0, "blue": 0}
    if other is not None:
        stats["changed"] = 0
    for y, row in enumerate(rows):
        background = Counter(row[:8]).most_common(1)[0][0]
        for x, (r, g, b) in enumerate(row):
            stats["pixels"] += 1
            luminance = 0.299 * r + 0.587 * g + 0.114 * b
            if max(abs(r - background[0]), abs(g - background[1]), abs(b - background[2])) > 24:
                stats["object"] += 1
                if max(r, g, b) - min(r, g, b) <= 30 and luminance < 170:
                    stats["grey"] += 1
            if luminance < 80:
                stats["dark"] += 1
            if luminance > 170:
                stats["light"] += 1
            if r > g + 40 and r > b + 40:
                stats["warm"] += 1
            if r > 150 and g > 110 and b < g - 60:
                stats["yellow"] += 1
            if b > r + 80 and b > g + 30:
                stats["blue"] += 1
            if other is not None:
                o = other[y][x]
                if max(abs(r - o[0]), abs(g - o[1]), abs(b - o[2])) > 40:
                    stats["changed"] += 1
    print(json.dumps(stats))


if __name__ == "__main__":
    main()

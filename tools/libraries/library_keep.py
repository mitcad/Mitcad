# SPDX-License-Identifier: MIT
"""Files a regenerated library keeps as they were (mitcad#4270).

A library is a git repository, and a fetched one is a clone of its whole
history: every version a file was written in stays in every later Fetch.
A regenerated file whose bytes differ while what it holds is the same
would add a whole new copy each time, and the parts library's history
grew so: 2.8.0 and 2.12.0 each wrote about 790 previews again (some 32 MB
packed each) whose pictures did not change, only their render's noise, and
2.8.0 wrote 333 designs again (30 MB) whose stored bodies differed in the
last bits of some numbers. So the generators write a new file only when
it differs in what it shows or holds:

- keep_picture: a preview whose new render shows the same picture as the
  library's (same_picture: few squares of SAME_BLOCK pixels whose mean
  colour moved, none far) keeps the library's bytes.
- keep_design: a design whose new file is the library's apart from the
  picture every save draws into the file (its `preview`, mitcad#5009; one
  file may have it and the other not) and the stored bodies' data, whose
  bodies have the same size of data and the
  same physical properties (`mitcad-cli info --json --properties`: each
  body's volume, centre, bounds, mass and inertia within SAME_RELATIVE),
  keeps the library's bytes.

Only the standard library and mitcad-cli.
"""

import base64
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib

import library_previews as previews

# Two pictures of a part are the same picture when, of their squares of
# SAME_BLOCK x SAME_BLOCK pixels, at most SAME_SHARE differ in their mean
# colour by more than SAME_LEVEL and none by more than SAME_LIMIT (sRGB
# 0..255). A render of an unchanged part differs from the earlier one by
# its sampling noise and by small differences of the part's triangulation,
# here and there a few levels: of 2.8.0's and 2.12.0's 1600 rewritten
# previews whose parts did not change, 99 % had no square moved by more
# than 3.3 levels and at most 2 squares of 4096 by more than 2. A change of
# material or colour moves much of the part (the pictures 2.13.0 changed:
# 18 % of the squares or more, even where no square moved by more than 6
# levels; a small part's 0.3 %, by up to 16 levels), a change of shape
# some squares by far more. A picture near the limits is written new: one
# copy too many costs less than a picture that no longer shows its part.
SAME_BLOCK = 4
SAME_LEVEL = 2.0
SAME_SHARE = 0.005
SAME_LIMIT = 8.0
# Two designs' numbers are the same within this share of the larger (or
# of 1 for numbers under 1): the last bits of a body's coordinates differ
# from one build of the importer to another.
SAME_RELATIVE = 1e-7


def _block_means(data, block):
    """A PNG image's mean colour in each `block` x `block` square, sRGB
    0..255 laid over the background where it is transparent: (width,
    height, list of [r, g, b] by square, row by row)."""
    width, height, rows = previews.read_png(data)
    across, down = (width + block - 1) // block, (height + block - 1) // block
    sums = [[0.0, 0.0, 0.0, 0] for _ in range(across * down)]
    background = previews.BACKGROUND
    for y, row in enumerate(rows):
        base = (y // block) * across
        for x in range(width):
            a = row[4 * x + 3] / 255.0
            square = sums[base + x // block]
            for c in range(3):
                square[c] += row[4 * x + c] * a + background[c] * (1 - a)
            square[3] += 1
    return width, height, [[s[c] / s[3] for c in range(3)] for s in sums]


def picture_difference(old, new, block=SAME_BLOCK):
    """How much two PNG pictures differ, by their `block` x `block`
    squares' mean colours: (the largest difference of a colour channel of
    a square, 0..255; the share of the squares that differ by more than
    SAME_LEVEL); None when they differ in size or either is no PNG image
    the reader takes."""
    try:
        w0, h0, a = _block_means(old, block)
        w1, h1, b = _block_means(new, block)
    except (previews.PreviewError, zlib.error, struct.error, IndexError, ValueError):
        return None
    if (w0, h0) != (w1, h1) or not a:
        return None
    squares = [max(abs(p[c] - q[c]) for c in range(3)) for p, q in zip(a, b)]
    return max(squares), sum(1 for d in squares if d > SAME_LEVEL) / len(squares)


def same_picture(difference):
    """Whether a picture_difference() is that of the same picture."""
    return difference is not None and difference[0] <= SAME_LIMIT and difference[1] <= SAME_SHARE


def keep_picture(old, new):
    """The picture to write into the library: `old`, the library's, when
    `new` shows the same; else `new`. (picture, True when it is the
    library's)."""
    if old is None or new is None:
        return new, False
    if old == new or same_picture(picture_difference(old, new)):
        return old, True
    return new, False


def _without_bodies_data(value, breps):
    """The design's JSON with each stored body's data (a `brep` object's
    `data`) left out and collected in `breps`, its size kept."""
    if isinstance(value, dict):
        out = {}
        for key, item in value.items():
            if key == "brep" and isinstance(item, dict) and isinstance(item.get("data"), str):
                breps.append(item)
                out[key] = {k: v for k, v in item.items() if k != "data"}
            else:
                out[key] = _without_bodies_data(item, breps)
        return out
    if isinstance(value, list):
        return [_without_bodies_data(item, breps) for item in value]
    return value


def _body_data(brep):
    """A stored body's data as its bytes (decompressed when it is)."""
    data = base64.b64decode(brep["data"])
    return zlib.decompress(data) if brep.get("compression") == "zlib" else data


def same_numbers(a, b, relative=SAME_RELATIVE):
    """Whether two JSON values are the same, their numbers within
    `relative` (of the larger, or of 1 under 1)."""
    if isinstance(a, bool) or isinstance(b, bool):
        return a is b
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(a - b) <= relative * max(1.0, abs(a), abs(b))
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(same_numbers(a[k], b[k], relative) for k in a)
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(same_numbers(x, y, relative) for x, y in zip(a, b))
    return a == b


def _properties(cli, design):
    """`mitcad-cli info --json --properties` of a design (its report with
    each body's volume, centre and bounds, and the physical properties),
    or None when it fails."""
    try:
        result = subprocess.run([str(cli), "info", design, "--json", "--properties"], capture_output=True,
                                text=True, encoding="utf-8", errors="replace", timeout=600)
    except (OSError, subprocess.TimeoutExpired):
        return None
    if result.returncode != 0:
        return None
    try:
        return json.loads(result.stdout)
    except ValueError:
        return None


def same_design(cli, old, new, scratch):
    """Whether two design files (bytes) hold the same design: the same
    JSON apart from the file's own picture (`preview`, drawn from the
    design at each save) and the stored bodies' data, each body's data of the same
    size and, where the data differ, the same properties of the bodies
    (mitcad-cli, both read from files of the same name in `scratch`)."""
    if old == new:
        return True
    try:
        old_breps, new_breps = [], []
        old_json, new_json = json.loads(old.decode("utf-8")), json.loads(new.decode("utf-8"))
        for document in (old_json, new_json):
            document.pop("preview", None)
        old_json = _without_bodies_data(old_json, old_breps)
        new_json = _without_bodies_data(new_json, new_breps)
        if old_json != new_json:
            return False
        differ = False
        for a, b in zip(old_breps, new_breps):
            x, y = _body_data(a), _body_data(b)
            if len(x) != len(y):
                return False
            differ = differ or x != y
    except (ValueError, UnicodeDecodeError, zlib.error, KeyError, TypeError, AttributeError):
        return False
    if not differ:
        return True
    # The bodies as MitCad reads them: both under the same file name, so
    # that nothing but their content can tell them apart.
    os.makedirs(scratch, exist_ok=True)
    cleanup_options = {"ignore_cleanup_errors": True} if sys.version_info >= (3, 10) else {}
    with tempfile.TemporaryDirectory(prefix="keep-design-", dir=scratch, **cleanup_options) as work:
        reports = []
        for name, data in (("old", old), ("new", new)):
            folder = os.path.join(work, name)
            os.makedirs(folder)
            path = os.path.join(folder, "design.mitcad")
            with open(path, "wb") as f:
                f.write(data)
            reports.append(_properties(cli, path))
    if reports[0] is None or reports[1] is None:
        return False
    return same_numbers(reports[0], reports[1])


def keep_design(cli, target, old, scratch):
    """After a generator wrote the design file `target`: the library's
    bytes `old` written back when the new file holds the same design
    (same_design). True when they were."""
    if old is None:
        return False
    try:
        with open(target, "rb") as f:
            new = f.read()
    except OSError:
        return False
    if new == old:
        return True
    if not same_design(cli, old, new, scratch):
        return False
    with open(target, "wb") as f:
        f.write(old)
    return True


def read_old(path):
    """The library's current file at `path` (bytes), or None."""
    try:
        with open(path, "rb") as f:
            return f.read()
    except OSError:
        return None


def copy_design(cli, source, target, scratch):
    """Copies a made design into the library at `target`, keeping the
    library's file when it holds the same design. True when kept."""
    old = read_old(target)
    shutil.copyfile(source, target)
    return keep_design(cli, target, old, scratch)

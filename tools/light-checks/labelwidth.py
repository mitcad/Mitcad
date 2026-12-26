# SPDX-License-Identifier: MIT
"""The width of a toolbar label as the label test measures it.

app/tests/ribbon_label_fit.cpp holds every label under a toolbar icon to
`ribbonLabelWidthLimit` of the Floating layout's 30 px icon (two and a half
icons, 75 px; app/framework/RibbonLabels.cpp), measured on one line with
QFontMetrics::horizontalAdvance in the labels' font: 0.85 of the 9 pt
interface font (`ribbonLabelFontScale`), at the offscreen platform's 96 dots
to the inch. On Linux the interface font is fontconfig's `sans-serif`, and a
character it has no glyph for (Japanese, Chinese, Korean) is drawn in the
fallback font of its language.

This module reads those fonts' own tables (TrueType or OpenType, a
collection too) without a font library: the glyph of each character
(`cmap`), its advance (`hmtx`), the pair kerning of the `kern` feature
(`GPOS`), at the size FreeType sets (`head`'s flag 3 rounds the pixels per
em to whole pixels, as the Noto fonts ask). The sum is rounded as Qt rounds
its fixed-point advances. Calibrated against the widths the test printed in
the bundle checks (tools/light-checks/README.md, "Label widths").
"""

import importlib.util
import os
import re
import shutil
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

# The labels' size: 0.85 of 9 pt at 96 dots to the inch.
POINTS = 9.0 * 0.85
DPI = 96.0
# ribbonLabelWidthLimit(30) on Linux and Windows: 30 * 5 / 2.
LIMIT = 75
# An English label up to this wide here may be whole in Windows' narrower
# interface font, where the test then holds its translations: the widest
# seen whole there is 80 px (README, "Names at the edge of the room").
EDGE = 81
# A label within this many pixels of the limit is a warning (the script's
# error against the test's own widths stays within it; README).
MARGIN = 3

# fontconfig's patterns of the interface font and the fallbacks of the
# scripts it lacks, in the order they are tried.
PATTERNS = ("sans-serif", "sans-serif:lang=ja", "sans-serif:lang=zh-cn", "sans-serif:lang=ko")


class FontError(Exception):
    """A font file that cannot be read, or no font at all."""


def _u16(data, at):
    return struct.unpack_from(">H", data, at)[0]


def _i16(data, at):
    return struct.unpack_from(">h", data, at)[0]


def _u32(data, at):
    return struct.unpack_from(">I", data, at)[0]


class Font:
    """One face of a font file: its glyphs, advances and pair kerning."""

    def __init__(self, path, index=0):
        self.path = path
        try:
            with open(path, "rb") as handle:
                data = handle.read()
        except OSError as error:
            raise FontError(f"{path}: {error}") from error
        start = 0
        if data[:4] == b"ttcf":
            count = _u32(data, 8)
            if index >= count:
                raise FontError(f"{path}: no face {index} of {count}")
            start = _u32(data, 12 + 4 * index)
        self.data = data
        self.tables = {}
        for i in range(_u16(data, start + 4)):
            record = start + 12 + 16 * i
            self.tables[data[record:record + 4].decode("latin-1")] = (_u32(data, record + 8), _u32(data, record + 12))
        for tag in ("head", "hhea", "hmtx", "cmap", "maxp"):
            if tag not in self.tables:
                raise FontError(f"{path}: no {tag} table")
        head = self.tables["head"][0]
        self.units = _u16(data, head + 18)
        metrics = _u16(data, self.tables["hhea"][0] + 34)
        glyphs = _u16(data, self.tables["maxp"][0] + 4)
        hmtx = self.tables["hmtx"][0]
        self.advances = [_u16(data, hmtx + 4 * i) for i in range(metrics)]
        self.advances += [self.advances[-1]] * max(0, glyphs - metrics)
        self.cmap = self._cmap()
        self.kerning = self._kerning()

    # The character map: format 12 (every plane) before format 4.
    def _cmap(self):
        data = self.data
        base = self.tables["cmap"][0]
        subtables = {}
        for i in range(_u16(data, base + 2)):
            record = base + 4 + 8 * i
            platform, encoding = _u16(data, record), _u16(data, record + 2)
            at = base + _u32(data, record + 4)
            subtables.setdefault((_u16(data, at), platform, encoding), at)
        for key in ((12, 3, 10), (12, 0, 4), (12, 0, 6), (4, 3, 1), (4, 0, 3), (4, 0, 4)):
            if key in subtables:
                at = subtables[key]
                return self._format12(at) if key[0] == 12 else self._format4(at)
        raise FontError(f"{self.path}: no Unicode character map")

    def _format12(self, at):
        data = self.data
        out = {}
        for i in range(_u32(data, at + 12)):
            group = at + 16 + 12 * i
            first, last, glyph = _u32(data, group), _u32(data, group + 4), _u32(data, group + 8)
            for code in range(first, last + 1):
                out[code] = glyph + code - first
        return out

    def _format4(self, at):
        data = self.data
        segments = _u16(data, at + 6) // 2
        ends = at + 14
        starts = ends + 2 * segments + 2
        deltas = starts + 2 * segments
        ranges = deltas + 2 * segments
        out = {}
        for i in range(segments):
            first, last = _u16(data, starts + 2 * i), _u16(data, ends + 2 * i)
            delta, offset = _u16(data, deltas + 2 * i), _u16(data, ranges + 2 * i)
            for code in range(first, last + 1):
                if code == 0xFFFF:
                    continue
                if offset == 0:
                    glyph = (code + delta) & 0xFFFF
                else:
                    glyph = _u16(data, ranges + 2 * i + offset + 2 * (code - first))
                    glyph = (glyph + delta) & 0xFFFF if glyph else 0
                if glyph:
                    out[code] = glyph
        return out

    # Pair kerning: the PairPos lookups of every `kern` feature of GPOS.
    def _kerning(self):
        if "GPOS" not in self.tables:
            return []
        data = self.data
        gpos = self.tables["GPOS"][0]
        features = gpos + _u16(data, gpos + 6)
        lookups = gpos + _u16(data, gpos + 8)
        chosen = set()
        for i in range(_u16(data, features)):
            record = features + 2 + 6 * i
            if data[record:record + 4] == b"kern":
                feature = features + _u16(data, record + 4)
                chosen.update(_u16(data, feature + 4 + 2 * j) for j in range(_u16(data, feature + 2)))
        out = []
        for index in sorted(chosen):
            lookup = lookups + _u16(data, lookups + 2 + 2 * index)
            kind = _u16(data, lookup)
            for j in range(_u16(data, lookup + 4)):
                sub = lookup + _u16(data, lookup + 6 + 2 * j)
                sub_kind = kind
                if kind == 9:
                    sub_kind = _u16(data, sub + 2)
                    sub = sub + _u32(data, sub + 4)
                if sub_kind == 2:
                    pair = self._pair(sub)
                    if pair:
                        out.append(pair)
        return out

    def _coverage(self, at):
        data = self.data
        out = {}
        if _u16(data, at) == 1:
            for i in range(_u16(data, at + 2)):
                out[_u16(data, at + 4 + 2 * i)] = i
        else:
            for i in range(_u16(data, at + 2)):
                rec = at + 4 + 6 * i
                first, last, index = _u16(data, rec), _u16(data, rec + 2), _u16(data, rec + 4)
                for glyph in range(first, last + 1):
                    out[glyph] = index + glyph - first
        return out

    def _classes(self, at):
        data = self.data
        out = {}
        if _u16(data, at) == 1:
            first = _u16(data, at + 2)
            for i in range(_u16(data, at + 4)):
                out[first + i] = _u16(data, at + 6 + 2 * i)
        else:
            for i in range(_u16(data, at + 2)):
                rec = at + 4 + 6 * i
                for glyph in range(_u16(data, rec), _u16(data, rec + 2) + 1):
                    out[glyph] = _u16(data, rec + 4)
        return out

    @staticmethod
    def _value_size(fmt):
        return 2 * bin(fmt & 0xFF).count("1")

    @staticmethod
    def _x_advance(data, at, fmt):
        """The XAdvance of a value record (its third field), 0 without one."""
        if not fmt & 0x4:
            return 0
        return _i16(data, at + 2 * bin(fmt & 0x3).count("1"))

    def _pair(self, at):
        """A PairPos subtable as (format, coverage, data) or None."""
        data = self.data
        fmt = _u16(data, at)
        coverage = self._coverage(at + _u16(data, at + 2))
        first, second = _u16(data, at + 4), _u16(data, at + 6)
        size1, size2 = self._value_size(first), self._value_size(second)
        if fmt == 1:
            sets = {}
            for glyph, index in coverage.items():
                pair_set = at + _u16(data, at + 10 + 2 * index)
                pairs = {}
                for k in range(_u16(data, pair_set)):
                    rec = pair_set + 2 + k * (2 + size1 + size2)
                    pairs[_u16(data, rec)] = self._x_advance(data, rec + 2, first)
                sets[glyph] = pairs
            return (1, sets, None)
        if fmt == 2:
            classes1 = self._classes(at + _u16(data, at + 8))
            classes2 = self._classes(at + _u16(data, at + 10))
            count1, count2 = _u16(data, at + 12), _u16(data, at + 14)
            table = at + 16
            values = [[self._x_advance(data, table + ((c1 * count2) + c2) * (size1 + size2), first)
                       for c2 in range(count2)] for c1 in range(count1)]
            return (2, coverage, (classes1, classes2, values))
        return None

    def kern(self, left, right):
        """The pair's adjustment in font units: the first subtable of each
        lookup that covers the left glyph decides."""
        total = 0
        for fmt, covered, extra in self.kerning:
            if fmt == 1:
                if left in covered:
                    total += covered[left].get(right, 0)
            elif left in covered:
                classes1, classes2, values = extra
                total += values[classes1.get(left, 0)][classes2.get(right, 0)]
        return total


def find_fonts():
    """The interface font and its fallbacks as fontconfig names them, as
    (path, index); FontError without fontconfig."""
    if shutil.which("fc-match") is None:
        raise FontError("no fc-match (fontconfig) to find the interface font")
    out = []
    for pattern in PATTERNS:
        result = subprocess.run(["fc-match", "-f", "%{file}\t%{index}", pattern], capture_output=True, text=True)
        if result.returncode != 0 or "\t" not in result.stdout:
            continue
        path, index = result.stdout.split("\t", 1)
        found = (path, int(index or 0))
        if os.path.isfile(path) and found not in out:
            out.append(found)
    if not out:
        raise FontError("fontconfig names no sans-serif font")
    return out


class Measure:
    """Labels measured in the first font and, character by character, the
    fallbacks for what it lacks."""

    def __init__(self, fonts=None, points=POINTS, dpi=DPI):
        if fonts is None:
            fonts = find_fonts()
        self.fonts = [font if isinstance(font, Font) else Font(*font) for font in fonts]
        # Qt rounds a point size's pixels to whole pixels (QFontPrivate::
        # engineForScript): 7.65 pt at 96 dpi is 10.2 px, drawn at 10.
        self.pixels = float(round(points * dpi / 72.0))

    def _font(self, char):
        for font in self.fonts:
            if ord(char) in font.cmap:
                return font
        return self.fonts[0]

    def width(self, text):
        """The label's width in whole pixels, as QFontMetrics::
        horizontalAdvance gives it (the px the test prints)."""
        return (self.fixed(text) + 32) // 64

    def whole(self, text, limit=LIMIT):
        """Whether the label is shown whole: QFontMetrics::elidedText keeps
        a text whose unrounded width is within the room, so a label of
        "75 px" may be elided."""
        return self.fixed(text) <= limit * 64

    def fixed(self, text):
        """The label's width in Qt's 1/64 px: each glyph's advance cut to
        1/64 px, the interface font's pair kerning (a fallback's left out:
        with it the Japanese labels came a pixel narrower than the test
        measured them)."""
        total = 0
        previous = None
        for char in text:
            font = self._font(char)
            glyph = font.cmap.get(ord(char), 0)
            scale = self.pixels / font.units
            if previous is not None and previous[0] is font and font is self.fonts[0]:
                total += round(font.kern(previous[1], glyph) * scale * 64)
            if glyph < len(font.advances):
                total += int(font.advances[glyph] * scale * 64)
            previous = (font, glyph)
        return total

    def verdict(self, text, limit=LIMIT, margin=MARGIN):
        """("FAIL" | "WARN" | None, the width in whole pixels): FAIL when
        the label is not whole, WARN when it is within `margin` px of the
        room."""
        fixed = self.fixed(text)
        width = (fixed + 32) // 64
        if fixed > limit * 64:
            return "FAIL", width
        if fixed > (limit - margin) * 64:
            return "WARN", width
        return None, width


def add_font_argument(parser):
    parser.add_argument("--font", action="append", metavar="FILE[:INDEX]",
                        help="measure in this font file (a face of a collection by its index); repeated: the "
                        "fallbacks in order (default: fontconfig's sans-serif and its CJK fallbacks)")


def measure_of(args):
    """The Measure of the --font arguments, else of fontconfig's fonts;
    FontError when there is none."""
    if not args.font:
        return Measure()
    fonts = []
    for given in args.font:
        path, _, index = given.rpartition(":") if re.search(r":\d+$", given) else (given, "", "0")
        fonts.append((path, int(index or 0)))
    return Measure(fonts)


def shown(text):
    """The label as the toolbar shows a text (ribbonButtonLabel in
    RibbonLabels.cpp): no mnemonic "&" ("&&" is one "&"), spaces
    simplified, no closing ellipsis."""
    plain = []
    i = 0
    while i < len(text):
        if text[i] == "&" and i + 1 < len(text):
            i += 1
        plain.append(text[i])
        i += 1
    label = " ".join("".join(plain).split())
    if label.endswith("…"):
        label = label[:-1]
    elif label.endswith("..."):
        label = label[:-3]
    return label.strip()


# Which texts the label test measures (app/tests/ribbon_label_fit.cpp,
# labels()): the short label table, every command of the default layout by
# its label as shortLabelOf in Ribbon.cpp takes it, the extras' commands and
# the buttons that are no command's.

LAYOUT = "app/resources/layout/default.json"
TEST = "app/tests/ribbon_label_fit.cpp"
LABELS = "app/framework/RibbonLabels.cpp"
SCAN = "tools/command-labels/command-labels.py"
LITERAL = r'"((?:[^"\\]|\\.)*)"'
NOOP = r'QT_TRANSLATE_NOOP\(\s*' + LITERAL + r'\s*,\s*' + LITERAL + r'\s*\)'
TABLE_ENTRY = re.compile(r'\{\s*' + LITERAL + r'\s*,\s*(?:' + LITERAL + r'\s*,\s*)?' + NOOP + r'\s*\}')
TEXT_ENTRY = re.compile(r'\{\s*' + LITERAL + r'\s*,\s*\{\s*' + LITERAL + r'\s*,\s*' + LITERAL
                        + r'\s*\}\s*,\s*\{([^{}]*)\}\s*\}')
PAIR_ENTRY = re.compile(r'\{\s*' + LITERAL + r'\s*,\s*' + LITERAL + r'\s*\}')


class Label:
    """A text the test measures: what it is, its catalogue key (context,
    source, disambiguation), where it is written, and whether its English
    must be whole too (the short label table, the Select group's filters)."""

    def __init__(self, what, key, place, whole_in_english=False):
        self.what = what
        self.key = key
        self.place = place  # (file, line)
        self.whole_in_english = whole_in_english


def unescape(literal):
    return re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t"}.get(m.group(1), m.group(1)), literal)


def _block(text, table, required):
    """The body of a C++ table `<table>[] = { ... };` and its offset."""
    match = re.search(re.escape(table) + r"\[\]\s*=\s*\{(.*?)\n\};", text, re.S)
    if not match:
        if required:
            raise lclib.SetupError(f"no table {table}")
        return "", 0
    return match.group(1), match.start(1)


def _entries(text, table, pattern, required=True):
    body, offset = _block(text, table, required)
    for match in pattern.finditer(body):
        yield match, text.count("\n", 0, offset + match.start()) + 1


def load_scan(root):
    path = os.path.join(root, SCAN)
    spec = importlib.util.spec_from_file_location("command_labels", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SCANNED = {}


def scanned(root):
    """(the layout's command ids, the names command-labels.py finds of them
    in app/ less its tests), read once a run."""
    if root not in SCANNED:
        scan = load_scan(root)
        ids = scan.layout_ids(os.path.join(root, LAYOUT))
        SCANNED[root] = ids, scan.scan([os.path.join(root, "app")], [os.path.join(root, "app", "tests")], ids)
    return SCANNED[root]


def ribbon_labels(root):
    """Every text the label test measures, one Label per catalogue key."""
    for name in (LAYOUT, TEST, LABELS, SCAN):
        if not os.path.isfile(os.path.join(root, name)):
            raise lclib.SetupError(f"no {name} in the worktree")
    labels_text = lclib.read_text(root, LABELS)
    test_text = lclib.read_text(root, TEST)
    layout_text = lclib.read_text(root, LAYOUT)
    out = {}

    def add(label):
        out.setdefault(label.key, label)

    # The table's short labels (shortLabelIds(): kShortLabels, kOwnContextLabels).
    table = {}
    for name in ("kShortLabels", "kOwnContextLabels"):
        for match, line in _entries(labels_text, name, TABLE_ENTRY):
            command = unescape(match.group(1))
            key = (unescape(match.group(3)), unescape(match.group(4)), "")
            table[command] = key
            add(Label(command, key, (LABELS, line), whole_in_english=True))
    for match, line in _entries(test_text, "kWholeInEnglish", PAIR_ENTRY, required=False):
        key = (unescape(match.group(1)), unescape(match.group(2)), "")
        add(Label(f"the button {key[1]}", key, (TEST, line), whole_in_english=True))
    # The test's own texts of commands (kCommandTexts): the last entry of a
    # command decides, as the test's loop takes it; one with a part (%1) is
    # not measured here.
    texts = {}
    for match, line in _entries(test_text, "kCommandTexts", TEXT_ENTRY):
        argument = match.group(4).strip()
        key = (unescape(match.group(2)), unescape(match.group(3)), "")
        texts[unescape(match.group(1))] = (key, bool(argument), line)
    ids, listed = scanned(root)

    def command_key(command):
        """shortLabelOf's order: its own short label, the test's RibbonLabel
        text, the table's, the test's other text, its name."""
        name, short = listed.get(command, (None, None))
        known = texts.get(command)
        if short:
            return short, None
        if known and known[0][0] == "RibbonLabel":
            return known[0], (TEST, known[2])
        if command in table:
            return table[command], None
        if known:
            return (None, None) if known[1] else (known[0], (TEST, known[2]))
        return name, None

    commands = sorted(command for command in ids if not command.startswith("test.") and command not in table)
    extra = re.compile(r'QStringLiteral\(\s*' + LITERAL + r'\s*\)')
    for match, _ in _entries(test_text, "kExtraCommands", extra, required=False):
        commands.append(unescape(match.group(1)))
    for command in commands:
        key, place = command_key(command)
        if key is None:
            continue
        if place is None:
            at = layout_text.find(f'"{command}"')
            place = (LAYOUT, layout_text.count("\n", 0, at) + 1 if at >= 0 else 1)
        add(Label(command, tuple(key), place))
    for match, line in _entries(test_text, "kOwnButtons", PAIR_ENTRY, required=False):
        key = (unescape(match.group(1)), unescape(match.group(2)), "")
        add(Label(f"the button {key[1]}", key, (TEST, line)))
    return list(out.values())

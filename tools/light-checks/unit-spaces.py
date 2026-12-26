#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A test's expected text with a plain space between a number and its unit
where the program shows a nonbreaking one, found by reading (mitcad#6881).

  unit-spaces.py [ROOT] [--base REF]
  unit-spaces.py [ROOT] --merged [--head REV] [--base REF]

Q  "The bar (1.5 in) is thinner than the part" in a CHECK of app/tests, or in
   a line of a UI script that waits for a shown text, where the program
   joins the two with U+00A0; and a UI script's `set nbsp ' '` whose
   character is an ordinary space

What the program shows is read from its own texts: the literals of app/ that
have U+00A0 before a unit, and the CNC messages whose lengths
app/cam/CamMessages.cpp puts in the design's unit (kCamLengthMessages). An
expected text counts when the words around its number are those around the
number of such a text. On a branch the texts of its target count too: a
branch cut before the program joined them expects the plain space. The
log's own lines (`CAM …`) keep plain spaces and are not looked at, nor is a
text without other words ("6.35 mm").

README.md, "The slip checks", has its numbers on the bundles. Run with
`python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402
import slipslib  # noqa: E402
import treelib  # noqa: E402
from slipslib import Finding  # noqa: E402

CHECK = "unit-spaces"
NBSP = "\u00a0"
MESSAGES = "app/cam/CamMessages.cpp"
LENGTHS = ("mm", "in", "cm", "m", "ft", "yd", "mil", "µm")
UNITS = LENGTHS + ("mm²", "in²", "mm³", "cm³", "mm/min", "in/min", "m/min", "ft/min", "m/s", "m/s²", "ft/s", "rpm", "kW", "W", "%", "MB", "GB",
                   "kg", "g", "s", "ms", "min", "h", "N", "kN", "Nm", "MPa", "GPa", "Pa", "kPa", "°C", "°F", "K", "Hz", "kHz", "MPa")
UNIT = r"(?:%s)(?![\w²³/])" % "|".join(sorted(map(re.escape, set(UNITS)), key=len, reverse=True))
# A number as a test writes it: itself, a pattern of one, a placeholder.
NUMBER = r"(?:%L?\d|(?<![\w%])[-+]?\d[\d.,]*(?<![.,])|\[0-9[^\]\s]*\][+*]?|\d+)"
PLACE = r"(%s)(%s)(%s)"
# How many words on each side of a number are looked at.
AROUND = 4

TOKEN = re.compile(r"""//[^\n]*|/\*.*?\*/|"(?:[^"\\\n]|\\.)*"(?:\s*"(?:[^"\\\n]|\\.)*")*|'(?:[^'\\\n]|\\.)+'""", re.S)
PIECE = re.compile(r'"((?:[^"\\\n]|\\.)*)"', re.S)
ESCAPE = re.compile(r"\\(?:u\{([0-9a-fA-F]+)\}|u([0-9a-fA-F]{4})|(x[cC]2\\x[aA]0)|(.))", re.S)


def unescaped(run):
    """The text of a run of string literals."""
    return ESCAPE.sub(lambda m: chr(int(m.group(1) or m.group(2), 16)) if m.group(1) or m.group(2) else NBSP if m.group(3)
                      else {"n": "\n", "t": "\t"}.get(m.group(4), m.group(4)), "".join(PIECE.findall(run)))


def literals(text):
    """[(index, text)] of a source's string literals, comments left out."""
    return [(match.start(), unescaped(match.group(0))) for match in TOKEN.finditer(text) if match.group(0)[0] == '"']


def spots(text, space):
    """[(words before, unit, words after, index)] of the numbers of a text
    with such a space before their unit. The words end at another number."""
    out = []
    for match in re.finditer(PLACE % (NUMBER, space, UNIT), text):
        out.append((words(text[:match.start()])[-AROUND:], match.group(3), words(text[match.end():], True)[:AROUND], match.start()))
    return out


def words(text, after=False):
    """The words next to a number, up to a value or the end of the text."""
    cut = re.split(r"%L?\d|\d[\d.,]*|\[0-9[^\]\s]*\][+*]?|\.\*|\n", text)
    return re.findall(r"[^\W\d_]+", cut[0] if after else cut[-1])


class Shown:
    """The numbers with a unit that the program shows joined."""

    def __init__(self):
        self.places, self.seen = {}, set()

    def add(self, text, space, where):
        for before, unit, after, _ in spots(text, space):
            if len(before) + len(after) >= 2:
                key = (before[-1] if before else None, after[0] if after else None)
                self.places.setdefault(key, []).append((before, kind(unit), after, where))

    def read(self, tree):
        """The texts of a tree's program."""
        messages = tree.read(MESSAGES) or ""
        if re.search(r"kNoBreakSpace|0x00A0|\\u00a0", messages, re.I):
            for at, text in literals(messages):
                self.add(text, " ", (MESSAGES, treelib.line_at(messages, at)))
        names = [name for name in program(tree) if tree.key(name) not in self.seen]
        self.seen.update(map(tree.key, names))
        for path, text in tree.each(names):
            if NBSP not in text and not re.search(r"\\u00a0|\\u\{0*a0\}", text, re.I):
                continue
            for at, literal in literals(text):
                if NBSP in literal:
                    self.add(literal, NBSP, (path, treelib.line_at(text, at)))

    def joins(self, before, unit, after):
        """Where the program shows this number joined; None when not."""
        keys = {(b, a) for b in (before[-1] if before else None, None) for a in (after[0] if after else None, None)}
        for key in keys:
            for left, unit_, right, where in self.places.get(key, ()):
                if unit_ == kind(unit) and agree(left[::-1], before[::-1]) and agree(right, after):
                    return where
        return None


def agree(wanted, given):
    """Whether a text's words begin with those of a template."""
    return len(given) >= len(wanted) and given[:len(wanted)] == wanted


def kind(unit):
    """A length is shown in the design's own unit."""
    for suffix in ("", "²", "/min"):
        if unit in [length + suffix for length in LENGTHS] and not (suffix == "/min" and unit in ("m/min", "ft/min")):
            return "length" + suffix
    return "m/min" if unit == "ft/min" else unit


def program(tree):
    """The files whose texts the program shows."""
    return [name for name in tree.files if name.startswith("app/") and name.endswith((".cpp", ".hpp"))
            and not name.startswith("app/tests/") and name != MESSAGES]


# --------------------------------------------------- the expected texts

# The lines of the application's log that hold a text as it is shown.
LOGGED = re.compile(r"\^?(?:Status\b|Message band\b|Preview [^:]*:|Panel .*\bnote\b)")
STEP = re.compile(r"^[ \t]*([\w-]+)[ \t]+(.*)$", re.M)
QUOTED = re.compile(r"'([^'\n]*)'")
PROPERTY = re.compile(r"\S+\s+(?:text|toolTip|placeholderText|windowTitle)\s+'")
PLAIN = re.compile(r"withPlainSpaces|(?:0x00A0|kNoBreakSpace|\\u00a0['\"])[^;\n]{0,20},\s*(?:QLatin1Char|QChar|QStringLiteral|QLatin1String)?\(?"
                   r"\s*['\"] ['\"]|\.simplified\(\)", re.I)


# A function of a test file, or a value that is one.
HELPER = re.compile(r"^(?:[\w:<>&*]+[ \t]+)+[&*]?(\w+)\([^;{}]*\)[^;{}]*\{|\bauto\s+(\w+)\s*=\s*\[", re.M)


def script_texts(text):
    """[(index, expected text)] of a UI script's steps for a shown text."""
    out = []
    for step in STEP.finditer(text):
        name, rest = step.groups()
        quoted = QUOTED.search(rest)
        if not quoted or "no-" in name:
            continue
        shown = quoted.group(1)
        if name.endswith("-log") and LOGGED.match(shown) or name == "expect-widget-property" and PROPERTY.match(rest):
            shown = re.sub(r"\\([.()\[\]+*?|^$])", r"\1", re.sub(r"\[([^\w\]^])\]", r"\1", shown))
            out.append((step.start(2) + quoted.start(1), shown.replace("${nbsp}", NBSP)))
    return out


def test_texts(text):
    """[(index, expected text)] of a unit test's checks of a shown text."""
    out = []
    bare = TOKEN.sub(lambda m: re.sub(r"[^\n]", " ", m.group(0)), text)
    plain = readers_of_plain(bare, text)
    for at, literal in literals(text):
        if " " not in literal or not re.search(r"\d ", literal):
            continue
        start = max(bare.rfind(mark, 0, at) for mark in ";{}") + 1
        statement = bare[start:(bare.find(";", at) + 1) or len(bare)]
        if not re.match(r"\s*(?:CHECK|QVERIFY|QCOMPARE|expect)\w*\s*\(", statement) or \
                re.search(r"\blog|[a-z]Log|[lL]ogged|!=|!\s*[\w.()>, :-]*(?:contains|startsWith|endsWith)", statement):
            continue
        if any(word in plain for word in re.findall(r"\w+", statement)):
            continue
        out.append((at, literal))
    return out


def readers_of_plain(bare, text):
    """The names of a test file's helpers that turn a shown text's spaces
    into plain ones."""
    out = {"withPlainSpaces", "simplified"}
    made = [(match.start(), match.group(1) or match.group(2)) for match in HELPER.finditer(bare)]
    for match in PLAIN.finditer(text):
        out.update([name for at, name in made if at < match.start()][-1:])
    return out


def tests(name):
    return name.startswith("app/tests/") and name.endswith((".cpp", ".hpp")) or name.endswith(".mitcad-ui")


SET = re.compile(r"^[ \t]*set[ \t]+nbsp[ \t]+'([^'\n]*)'", re.M)


def check_q(after, before, sides):
    out, shown = [], None
    for path in sides.changed:
        if not tests(path):
            continue
        text = after.read(path)
        added, _ = sides.lines(path)

        def counts(at, text=text, added=added):
            line = treelib.line_at(text, at)
            return line if added is None or line in added else None
        script = path.endswith(".mitcad-ui")
        for made in SET.finditer(text) if script else ():
            line = counts(made.start(1))
            if line and made.group(1) != NBSP:
                out.append(Finding([(path, line)], "the variable nbsp holds another character than U+00A0", (path, "nbsp")))
        for at, expected in script_texts(text) if script else test_texts(text):
            line = counts(at)
            if not line:
                continue
            for left, unit, right, _ in spots(expected, " "):
                if len(left) + len(right) < 2:
                    continue
                if shown is None:
                    shown = Shown()
                    for tree in {id(tree): tree for tree in (after, sides.tip)}.values():
                        shown.read(tree)
                where = shown.joins(left, unit, right)
                if where:
                    out.append(Finding([(path, line), where],
                                       f"\"{' '.join(left[-2:] + ['…', unit] + right[:2])}\" has a plain space before {unit}, where the "
                                       f"program shows U+00A0 ({where[0]}:{where[1]})", (path, line)))
                    break
    return out


CHECKS = {"Q": ("a plain space before a unit", check_q)}
# (on a branch, on a merged tree): README.md has the numbers.
ENABLED = {letter: (True, True) for letter in CHECKS}


if __name__ == "__main__":
    lclib.run(CHECK, lambda: slipslib.main(CHECK, CHECKS, ENABLED, __doc__.split("\n")[0],
                                           lambda sides: (sides.after, sides.before)))

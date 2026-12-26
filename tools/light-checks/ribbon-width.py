#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every translated toolbar label fits under its icon.

The app.unit test ribbon_label_fit (app/tests/ribbon_label_fit.cpp) holds
each language's label of a toolbar button to the room under the icon, 75
px of the labels' font, wherever the English label fits there; a label
over it is elided ("Atvaizduoti visk…"). This check measures, without a
build, the translations of those labels in app/translations/mitcad_*.ts
with the font's own metrics (labelwidth.py: fontconfig's sans-serif and its
CJK fallbacks, as the test's offscreen platform draws them) and prints

- `<file>:<line>: <language>: <command>'s label "<text>" is <N> px of 75 ...`
  for a label over the room (a finding: the test fails on it), and
- the same as `warning:` for a label within 3 px of it (the measurement
  matches the test's within a pixel; README, "Label widths"), and
- a `warning:` for a label over the room whose English label is over it too,
  but by so little that Windows' narrower interface font may show it whole:
  the test holds the languages to it there.

  ribbon-width.py [ROOT] [--base REF] [--files F...] [--all] [--font FILE[:INDEX]...]

By default it reads the catalogues changed since the merge base with
--base and, in them, the messages whose lines changed (the translation
job: `--base HEAD` for its uncommitted fill); --files and --all every
label of the given or of every catalogue. Without fontconfig and without
--font it skips. Run with `python3 -I`.
"""

import bisect
import os
import re
import sys
import xml.parsers.expat

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import labelwidth  # noqa: E402
import lclib  # noqa: E402

CHECK = "ribbon-width"
FOLDER = "app/translations"
CATALOGUE = re.compile(r"^app/translations/mitcad_([A-Za-z_]+)\.ts$")
# English's plural forms and the tests' pseudo-language are no language.
NOT_LANGUAGES = ("en", "xx")


def catalogue(name):
    match = CATALOGUE.match(name)
    return match.group(1) if match and match.group(1) not in NOT_LANGUAGES else None


class Message:
    def __init__(self, context, line):
        self.context = context
        self.source = ""
        self.comment = ""
        self.translation = ""
        self.kind = ""
        self.numerus = False
        self.first = line  # the message's first line
        self.at = line  # its translation's line
        self.last = line

    def key(self):
        return (self.context, self.source, self.comment)


NAME = re.compile(r"<context>\s*<name>(.*?)</name>", re.S)


def changed_messages(path, lines):
    """messages() of a catalogue, those with one of the lines only: the file
    is read as XML once without a handler (a broken one is an error as in
    messages()), and only these messages with their context are read whole."""
    with open(path, "rb") as handle:
        data = handle.read()
    parser = xml.parsers.expat.ParserCreate()
    try:
        parser.Parse(data, True)
    except xml.parsers.expat.ExpatError as error:
        raise lclib.SetupError(f"{path}: {error}") from error
    text = data.decode("utf-8")
    if "<!--" in text or "<![CDATA[" in text or not re.match(r"<\?xml[^>]*encoding=\"utf-8\"", text, re.I):
        return messages(path)           # not as lupdate writes it
    ends = [match.start() for match in re.finditer("\n", text)] + [len(text)]
    names = [(match.start(), match.group(1)) for match in NAME.finditer(text)]
    out, done = [], 0
    for number in sorted(lines):
        if number > len(ends):
            break
        first, last = ends[number - 2] + 1 if number > 1 else 0, ends[number - 1]
        # The messages with a part of this line, from its end back.
        found, at = [], last
        while at > done:
            start = text.rfind("<message", done, at)
            end = text.find("</message>", start) + len("</message>") if start >= 0 else 0
            if end <= first:
                break
            if text[start + len("<message")] in " >\n":
                found.append((start, end))
            at = start
        for start, end in reversed(found):
            named = bisect.bisect(names, (start,)) - 1
            name = names[named][1] if named >= 0 else ""
            line = bisect.bisect_left(ends, start) + 1
            out += messages(path, f"<TS><context><name>{name}</name>{text[start:end]}</context></TS>".encode(),
                            line - 1 - name.count("\n"))
            done = end
    return out


def messages(path, part=None, before=0):
    """The messages of a Qt catalogue, with their lines; of `part`, a piece
    of it that stands `before` lines further down, when given."""
    parser = xml.parsers.expat.ParserCreate()
    out = []
    state = {"context": "", "message": None, "text": None, "in": []}

    def start(tag, attributes):
        state["in"].append(tag)
        line = parser.CurrentLineNumber + before
        if tag == "message":
            state["message"] = Message(state["context"], line)
            state["message"].numerus = attributes.get("numerus") == "yes"
        elif tag in ("name", "source", "comment", "translation"):
            state["text"] = []
            if tag == "translation" and state["message"] is not None:
                state["message"].kind = attributes.get("type", "")
                state["message"].at = line

    def data(text):
        if state["text"] is not None:
            state["text"].append(text)

    def end(tag):
        state["in"].pop()
        message = state["message"]
        text = "".join(state["text"]) if state["text"] is not None else ""
        if tag == "name" and state["in"] and state["in"][-1] == "context":
            state["context"] = text
        elif message is not None and tag in ("source", "comment", "translation"):
            setattr(message, tag, text)
        if tag in ("name", "source", "comment", "translation"):
            state["text"] = None
        if tag == "message" and message is not None:
            message.last = parser.CurrentLineNumber + before
            out.append(message)
            state["message"] = None

    parser.StartElementHandler = start
    parser.CharacterDataHandler = data
    parser.EndElementHandler = end
    try:
        if part is not None:
            parser.Parse(part, True)
        else:
            with open(path, "rb") as handle:
                parser.ParseFile(handle)
    except xml.parsers.expat.ExpatError as error:
        raise lclib.SetupError(f"{path}: {error}") from error
    return out


def main():
    parser = lclib.parser(__doc__.split("\n")[0])
    labelwidth.add_font_argument(parser)
    args = parser.parse_args()
    selection = lclib.Selection(args)
    root = selection.root
    names = selection.files(lambda name: catalogue(name) is not None, lambda: lclib.walk(root, FOLDER, (".ts",)))
    if not names:
        print(f"{CHECK}: the branch changes no catalogue of the app (app/translations/mitcad_*.ts)")
        return 0
    try:
        measure = labelwidth.measure_of(args)
    except labelwidth.FontError as error:
        print(f"{CHECK}: skip: {error}")
        return 0
    labels = {label.key: label for label in labelwidth.ribbon_labels(root)}
    room = labelwidth.LIMIT
    findings = []
    warnings = []
    for name in names:
        code = catalogue(name)
        lines = selection.lines(name)
        path = os.path.join(root, name)
        for message in messages(path) if lines is None else changed_messages(path, lines):
            label = labels.get(message.key())
            if label is None or message.numerus or message.kind in ("vanished", "obsolete"):
                continue
            if lines is not None and not lines.intersection(range(message.first, message.last + 1)):
                continue
            text = labelwidth.shown(message.translation)
            english = labelwidth.shown(message.source)
            if not text:
                continue
            where = f"{name}:{message.at}: "
            # The test holds a language only where the English label fits:
            # here, or in Windows' narrower interface font.
            if not measure.whole(english):
                if measure.whole(english, labelwidth.EDGE) and not measure.whole(text, labelwidth.EDGE):
                    warnings.append(where + f"warning: {code}: {label.what}'s label \"{text}\" is "
                                    f"{measure.width(text)} px of {room}, \"{english}\" {measure.width(english)} px: "
                                    "where Windows' narrower font shows the English label whole, the test "
                                    "ribbon_label_fit fails there; give the command a short label")
                continue
            verdict, width = measure.verdict(text)
            if verdict is None:
                continue
            what = f"{code}: {label.what}'s label \"{text}\" is {width} px of {room} (\"{english}\" in English)"
            if verdict == "FAIL":
                findings.append(where + what + ": over the room under its icon, the test ribbon_label_fit "
                                "elides it; use a shorter word or abbreviation")
            else:
                warnings.append(where + "warning: " + what + f": within {labelwidth.MARGIN} px of the room")
    for warning in warnings:
        print(warning)
    return lclib.report(CHECK, findings, "translated toolbar labels wider than the room under the icon")


if __name__ == "__main__":
    lclib.run(CHECK, main)

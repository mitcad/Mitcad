#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Keeps the Preferences paths of the UI reference on pages that exist.

The UI reference (docs/ui-reference/*.md) says where a setting is:
"Preferences › 3D View › Plane color", or "the Sketch page of Tools ›
Preferences". When the pages were grouped (mitcad#5812) its paths went on
naming the page Display, which was gone, and General for settings that had
left it. This check reads the pages and the placement table from
app/view/PreferencePages.cpp and fails when a path names

- a page that Preferences does not have, or
- a setting of SETTINGS below on another page than the table's.

A setting that SETTINGS does not have is not checked, only its page: add its
label and its row's key when the reference names it.

  check-ui-reference-preferences.py [ROOT]
      checks the reference of the checkout ROOT (this one without it);
      prints each wrong path and exits 1.

Run with `python3 -I`; it needs no build (the ctest
repo.ui-reference-preferences).
"""

import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

PAGES = "app/view/PreferencePages.cpp"
REFERENCE = "docs/ui-reference"

# The settings the reference names in a path: the label's beginning, and the
# row's key in preferenceRowPlaces.
SETTINGS = {
    "Body edge color": "bodyEdgeColor",
    "Component colors": "componentPalette",
    "Construction curve color": "constructionColor",
    "Dark value fields": "darkValueFields",
    "Extrude starts with": "preferencesExtrudeStart",
    "Hidden edge style": "preferencesHiddenEdgeStyle",
    "High-contrast pointer": "highContrastPointer",
    "Highlight the active component": "browserHighlightActive",
    "Hover color": "hoverColor",
    "Plane color": "planeColor",
    "Profile fill": "profileFillColor",
    "Selection color": "selectionColor",
    "Show design policy": "browserShowDesignPolicy",
    "Show hints in the message band": "messageBandHints",
    "Sketch steps": "sketchStepsPlace",
    "Start Edit in Place": "preferencesLinkedRowEditInPlace",
    "Timeline: History list": "timelinePresentation",
    "Toolbar labels": "ribbonLabels",
    "Use drop-down lists": "extrudeDropDowns",
    "Warnings at cursor": "warningsAtCursor",
}


def read(path):
    with open(path, encoding="utf-8") as handle:
        return handle.read()


def starting(names, text):
    """The longest of the names that text starts with as whole words, or None."""
    fitting = [name for name in names if re.match(re.escape(name) + r"(?!\w)", text)]
    return max(fitting, key=len, default=None)


def wrong_paths(text, titles, rows):
    """(paths found, what is wrong with them) in a document's text. titles:
    {page's title: its id}; rows: {row's key: its page's id}."""
    # A path goes on over a line's end and through bold and italic marks.
    text = " ".join(text.replace("*", "").split())
    count = 0
    found = []
    for match in re.finditer(r"\bPreferences › ", text):
        count += 1
        rest = text[match.end():]
        shown = match.group(0) + rest[:60]
        page = starting(titles, rest)
        if page is None:
            found.append('"%s…": Preferences has no such page' % shown)
            continue
        rest = rest[len(page):]
        setting = starting(SETTINGS, rest[3:]) if rest.startswith(" › ") else None
        if setting and rows[SETTINGS[setting]] != titles[page]:
            title = next(name for name, key in titles.items() if key == rows[SETTINGS[setting]])
            found.append('"%s…": %s is on the page %s' % (shown, setting, title))
    for match in re.finditer(r"\bthe ((?:(?! page\b)[^.,;:›]){1,40}) page of Tools › Preferences\b", text):
        count += 1
        if match.group(1) not in titles:
            found.append('"%s": Preferences has no such page' % match.group(0))
    return count, found


def check(root):
    source = read(os.path.join(root, *PAGES.split("/")))
    titles = {title: page for page, title in
              re.findall(r'\{"(\w+)",\s*QT_TRANSLATE_NOOP\("View", "([^"]+)"\),\s*"\w+",', source)}
    rows = dict(re.findall(r'\{"([^"]+)",\s*"(\w+)",\s*"[^"]+"\}', source))
    found = ["%s: no row %s (%s) in preferenceRowPlaces" % (PAGES, key, label)
             for label, key in SETTINGS.items() if rows.get(key) not in titles.values()]
    count = 0
    if not found:
        for path in sorted(glob.glob(os.path.join(root, *REFERENCE.split("/"), "*.md"))):
            paths, wrong = wrong_paths(read(path), titles, rows)
            count += paths
            found += ["%s/%s: %s" % (REFERENCE, os.path.basename(path), problem) for problem in wrong]
        if not count:
            found.append("%s: no Preferences path is found" % REFERENCE)
    for problem in found:
        print("check-ui-reference-preferences: " + problem)
    if not found:
        print("check-ui-reference-preferences: the %d paths name pages that exist" % count)
    return 1 if found else 0


def main(argv):
    if len(argv) > 1 or any(arg.startswith("-") for arg in argv):
        print(__doc__, file=sys.stderr)
        return 2
    return check(argv[0] if argv else ROOT)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

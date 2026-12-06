#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The logged menu orders of tools/ui-sort-menus-test.sh (mitcad#3260).

A menu's entries are logged as "A | B > [C | D] | - | E": "-" a separator,
a submenu as its title with its entries in brackets. Sorted means: within
each section (between separators) the labels from A to Z, case-insensitive,
in the interface language's order, and the same in every submenu.

  sort-menus-check.py first <log>          the first run: the SOLID CREATE
      menu before and after the preference was turned on (the same entries
      in each section, sorted after it), and the face's context menu sorted
      with Solid and its More holding the entries they were built with; the
      browser's and the timeline's context menus (mitcad#3498) sorted, each
      with the entries it was built with (its "Context menu: " line).
  sort-menus-check.py language <log> <code>  the run in another language:
      the logged menus sorted in that language's order.
  sort-menus-check.py off <log> <first log>  the run that turned it off: the
      SOLID CREATE menu and the face's Solid and More as in the first run
      before the preference was on; the browser's and the timeline's
      context menus shown as built (no "Menu sorted" line).
Prints "ok   …" lines; exits 1 with "FAIL: …" lines on a failure.
"""

import sys
from collections import Counter

# Finnish orders å, ä and ö after z, and ü as y.
FINNISH = str.maketrans({"å": "z\u0001", "ä": "z\u0002", "ö": "z\u0003", "ü": "y"})

failures = []


def fail(message):
    failures.append(message)
    print(f"FAIL: {message}")


def key(label, language):
    folded = label.casefold()
    return folded.translate(FINNISH) if language == "fi" else folded


def parse(text):
    """The entries: None for a separator, else (label, children or None)."""
    pos = 0

    def entries():
        nonlocal pos
        out = []
        while True:
            name, children = [], None
            while pos < len(text):
                if text.startswith(" > [", pos):
                    pos += 4
                    children = entries()
                    pos += 1  # its closing bracket
                    continue
                if text.startswith(" | ", pos) or text[pos] == "]":
                    break
                name.append(text[pos])
                pos += 1
            label = "".join(name).strip()
            out.append(None if label == "-" and children is None else (label, children))
            if text.startswith(" | ", pos):
                pos += 3
                continue
            return out

    return entries()


def sections(entries):
    out = [[]]
    for entry in entries:
        if entry is None:
            out.append([])
        else:
            out[-1].append(entry)
    return out


def check_sorted(entries, language, where):
    ok = True
    for section in sections(entries):
        labels = [label for label, _ in section]
        if labels != sorted(labels, key=lambda label: key(label, language)):
            fail(f"{where}: not from A to Z: {' | '.join(labels)}")
            ok = False
        for label, children in section:
            if children is not None:
                ok = check_sorted(children, language, f"{where} > {label}") and ok
    return ok


def check_same(configured, shown, where):
    """The same entries in each section, in any order; submenus likewise."""
    first, second = sections(configured), sections(shown)
    if len(first) != len(second):
        fail(f"{where}: {len(second)} sections, configured {len(first)}")
        return False
    ok = True
    for a, b in zip(first, second):
        if Counter(label for label, _ in a) != Counter(label for label, _ in b):
            fail(f"{where}: a section's entries changed: {[l for l, _ in a]} -> {[l for l, _ in b]}")
            ok = False
            continue
        children = {label: sub for label, sub in b if sub is not None}
        for label, sub in a:
            if sub is not None:
                ok = check_same(sub, children.get(label) or [], f"{where} > {label}") and ok
    return ok


def lines(log, prefix):
    """(index, rest) of the log's lines that start with the prefix (not the
    driver's echo of a step that names it)."""
    found = []
    with open(log, encoding="utf-8", errors="replace") as handle:
        for index, line in enumerate(handle):
            if line.startswith(prefix):
                found.append((index, line[len(prefix):].rstrip("\n")))
    return found


def index_of(log, text):
    found = lines(log, text)
    return found[0][0] if found else None


def before(found, index):
    return [rest for at, rest in found if at < index]


def after(found, index):
    return [rest for at, rest in found if at > index]


def flat(text):
    return [entry for entry in text.split(" | ") if entry]


RIBBON = "Ribbon menu SOLID/CREATE: "
# The browser's and the timeline's context menus shown sorted (mitcad#3498).
BROWSER = "Menu sorted browser menu: "
TIMELINE = "Menu sorted timeline menu: "


def check_panel_menus(log, start, language):
    """The browser's and the timeline's menus logged sorted after the log's
    line `start`: from A to Z, each with the entries of the "Context menu: "
    line just before it (the order they were built in)."""
    built = lines(log, "Context menu: ")
    for prefix, name in ((BROWSER, "the browser's context menu"), (TIMELINE, "the timeline's context menu")):
        shown = [(at, rest) for at, rest in lines(log, prefix) if at > start]
        if not shown:
            fail(f"{name}: not logged sorted")
            continue
        ok = True
        for at, rest in shown:
            menu = parse(rest)
            ok = check_sorted(menu, language, name) and ok
            before_it = [text for index, text in built if index < at]
            if not before_it:
                fail(f"{name}: no entries logged as it was built")
                ok = False
            elif Counter(flat(before_it[-1])) != Counter(entry[0] for entry in menu if entry):
                fail(f"{name}: entries differ from those built: {before_it[-1]} -> {rest}")
                ok = False
        if ok:
            print(f"ok   {name} from A to Z within its sections, the entries it was built with ({language})")


def first_run(log):
    on = index_of(log, "Preferences: sort menus on")
    if on is None:
        fail("the preference was not turned on")
        return
    ribbon = lines(log, RIBBON)
    configured, shown = before(ribbon, on), after(ribbon, on)
    if not configured or not shown:
        fail("the SOLID CREATE menu was not logged before and after the preference")
        return
    configured, shown = parse(configured[0]), parse(shown[0])
    if configured == shown:
        fail("the SOLID CREATE menu did not change its order")
    if check_sorted(shown, "en", "SOLID CREATE") and check_same(configured, shown, "SOLID CREATE"):
        print("ok   the SOLID CREATE menu and its submenus from A to Z within their sections")
    context = after(lines(log, "Menu sorted context menu: "), on)
    if not context:
        fail("no sorted context menu logged")
        return
    menu = parse(context[-1])
    if check_sorted(menu, "en", "the context menu"):
        print("ok   the face's context menu and its submenus from A to Z within their sections")
    solid = next((entry[1] for entry in menu if entry and entry[0] == "Solid"), None)
    if solid is None:
        fail("no Solid submenu in the sorted context menu")
        return
    built = after(lines(log, "Context menu Solid: "), on)
    if built and Counter(flat(built[-1])) != Counter(entry[0] for entry in solid if entry):
        fail(f"Solid's entries differ from those built: {built[-1]}")
    more = next((entry[1] for entry in solid if entry and entry[0] == "More"), None)
    built_more = after(lines(log, "Context menu Solid More: "), on)
    if more is None or not built_more:
        fail("no More submenu in the sorted Solid submenu")
    elif Counter(flat(built_more[-1])) != Counter(entry[0] for entry in more if entry):
        fail(f"More's entries differ from those built: {built_more[-1]}")
    else:
        print("ok   Solid and its selection-dependent More hold the entries they were built with")
    for prefix in (BROWSER, TIMELINE):
        early = [at for at, _ in lines(log, prefix) if at < on]
        if early:
            fail(f"'{prefix.strip()}' logged before the preference was on")
    check_panel_menus(log, on, "en")


def language_run(log, language):
    for prefix, name in (("Menu sorted SOLID/CREATE: ", "SOLID CREATE"), (RIBBON, "SOLID CREATE (its log)"),
                         ("Menu sorted context menu: ", "the context menu")):
        found = lines(log, prefix)
        if not found:
            fail(f"{name}: not logged")
            continue
        if check_sorted(parse(found[-1][1]), language, name):
            print(f"ok   {name} from A to Z in the language's order ({language})")
    check_panel_menus(log, -1, language)


def off_run(log, first):
    on = index_of(first, "Preferences: sort menus on")
    off = index_of(log, "Preferences: sort menus off")
    if on is None or off is None:
        fail("the preference was not turned on and off")
        return
    for prefix, name in ((RIBBON, "the SOLID CREATE menu"), ("Context menu Solid: ", "Solid"),
                         ("Context menu Solid More: ", "Solid's More")):
        configured = before(lines(first, prefix), on)
        shown = after(lines(log, prefix), off)
        if not configured or not shown:
            fail(f"{name}: not logged in both runs")
        elif configured[0] != shown[-1]:
            fail(f"{name}: '{shown[-1]}', configured '{configured[0]}'")
        else:
            print(f"ok   {name} in its configured order again")
    for prefix, name in ((BROWSER, "the browser's context menu"), (TIMELINE, "the timeline's context menu")):
        if [at for at, _ in lines(log, prefix) if at > off]:
            fail(f"{name}: shown sorted after the preference was off")
        else:
            print(f"ok   {name} as built again")


def main(arguments):
    if len(arguments) >= 2 and arguments[0] == "first":
        first_run(arguments[1])
    elif len(arguments) >= 3 and arguments[0] == "language":
        language_run(arguments[1], arguments[2])
    elif len(arguments) >= 3 and arguments[0] == "off":
        off_run(arguments[1], arguments[2])
    else:
        print(__doc__)
        return 2
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

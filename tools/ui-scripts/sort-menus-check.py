#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The logged menu orders of tools/ui-sort-menus-test.sh (mitcad#3260).

A menu's entries are logged as "A | B > [C | D] | - | E": "-" a separator,
a submenu as its title with its entries in brackets. Sorted menus show
one alphabetical list in the interface language, with a separator
only under the context menu's Repeat and Recent Commands heading.

  sort-menus-check.py first <log>          the first run: the SOLID CREATE
      menu before and after the preference was turned on (the same entries
      in one list), and the face's context menu sorted
      with Solid and its More holding the entries they were built with; the
      browser's and the timeline's context menus (mitcad#3498) sorted, each
      with the entries it was built with (its "Context menu: " line).
  sort-menus-check.py language <log> <code>  the run in another language:
      the logged menus sorted in that language's order.
  sort-menus-check.py off <log> <first log>  the run that turned it off: the
      SOLID CREATE menu and the face's Solid and More as in the first run
      before the preference was on; the browser's and the timeline's
      context menus shown as built (no "Menu sorted" line).
  sort-menus-check.py styles <log>         the Docked run (mitcad#3635):
      the navigation bar's Visual Style and View › Visual Style sorted
      after the preference was turned on, as configured again after it
      was turned off.
In the first, language and styles runs the ☰ menu's View and Tools ›
Libraries (mitcad#7914) as well: from A to Z without separators, and in
the styles run with the entries, and after it was turned off in the order,
they had before.
In the first, language and off runs the two Visual Style menus
(mitcad#3635) as well: sorted with the entries they were
configured with, and in the off run in that order again.
Prints "ok   …" lines; exits 1 with "FAIL: …" lines on a failure.
"""

import re
import sys
from collections import Counter

# Finnish orders å, ä and ö after z, and ü as y.
FINNISH = str.maketrans({"å": "z\u0001", "ä": "z\u0002", "ö": "z\u0003", "ü": "y"})

failures = []


def fail(message):
    failures.append(message)
    print(f"FAIL: {message}")


def number(match):
    """A number as text that sorts by its value, as menuSortOrder has it:
    a fraction after one dot, each part of a longer chain on its own."""
    parts = match.group().split(".")
    if len(parts) == 2:
        return parts[0].zfill(20) + "." + parts[1].ljust(20, "0")
    return ".".join(part.zfill(20) + "." + "0" * 20 for part in parts)


def key(label, language):
    folded = re.sub(r"\d+(?:\.\d+)*", number, label.casefold())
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


def check_sorted(entries, language, where, heading=False):
    groups = sections(entries)
    ok = True
    if len(groups) > 1:
        if not heading or len(groups) != 2 or not (1 <= len(groups[0]) <= 2) or not groups[1]:
            fail(f"{where}: unexpected separator in the sorted list")
            ok = False
        if heading and language == "en":
            title = [label for label, _ in groups[0]]
            if not all(label.startswith("Repeat ") or label == "Recent Commands" for label in title):
                fail(f"{where}: unexpected entries above the separator: {title}")
                ok = False
    labels = [label for label, _ in groups[-1]]
    if labels != sorted(labels, key=lambda label: key(label, language)):
        fail(f"{where}: not from A to Z: {' | '.join(labels)}")
        ok = False
    for label, children in groups[-1]:
        if children is not None:
            ok = check_sorted(children, language, f"{where} > {label}") and ok
    return ok


def check_same(configured, shown, where):
    """The same entries, ignoring order and separators, also in submenus."""
    first = [entry for entry in configured if entry is not None]
    second = [entry for entry in shown if entry is not None]
    if Counter(label for label, _ in first) != Counter(label for label, _ in second):
        fail(f"{where}: entries changed: {[label for label, _ in first]} -> {[label for label, _ in second]}")
        return False
    ok = True
    children = {label: sub for label, sub in second if sub is not None}
    for label, sub in first:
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

# The navigation bar's Visual Style and View › Visual Style (mitcad#3635):
# sorted as they open, back in their configured order as they open after
# the preference was turned off.
STYLE_MENUS = (("navigation bar Visual Style", "the navigation bar's Visual Style"),
               ("VIEW/VISUAL STYLE", "View › Visual Style"))


def sorted_prefix(menu):
    return f"Menu sorted {menu}: "


def configured_prefix(menu):
    return f"Menu in configured order {menu}: "


def check_style_menus(log, start, language, configured=None):
    """The two Visual Style menus logged sorted after the log's line
    `start`: from A to Z, with their configured entries when supplied."""
    for menu, name in STYLE_MENUS:
        shown = after(lines(log, sorted_prefix(menu)), start)
        if not shown:
            fail(f"{name}: not logged sorted")
            continue
        ok = True
        for rest in shown:
            ok = check_sorted(parse(rest), language, name) and ok
            if configured and menu in configured:
                ok = check_same(parse(configured[menu]), parse(rest), name) and ok
        if ok:
            print(f"ok   {name} from A to Z ({language})")


# The ☰ menu's View and Tools › Libraries (mitcad#7914), logged as they open
# in the order they show.
BAR_MENUS = (("Context menu View: ", "View"), ("Libraries menu: ", "Tools › Libraries"))


def check_bar_menus(log, start, end, language, menus=BAR_MENUS):
    """Each menu's lines between the log's lines `start` and `end` from A to
    Z, without separators, with the entries it had before `start` when it was
    logged there."""
    for prefix, name in menus:
        found = lines(log, prefix)
        shown = [rest for at, rest in found if start < at < end]
        if not shown:
            fail(f"{name}: not logged while the preference was on")
            continue
        earlier = before(found, start)
        ok = True
        for rest in shown:
            ok = check_sorted(parse(rest), language, name) and ok
            if earlier:
                ok = check_same(parse(earlier[-1]), parse(rest), name) and ok
        if ok:
            print(f"ok   {name} from A to Z ({language})")


def check_bar_menus_back(log, on, off):
    """Each menu after the line `off` exactly as it was before the line `on`."""
    for prefix, name in BAR_MENUS:
        found = lines(log, prefix)
        earlier, back = before(found, on), after(found, off)
        if not earlier or not back:
            fail(f"{name}: not logged before the preference was on and after it was off")
        elif earlier[-1] != back[-1]:
            fail(f"{name}: '{back[-1]}', configured '{earlier[-1]}'")
        else:
            print(f"ok   {name} in its configured order again")


def check_style_menus_back(log, start, sorted_before):
    """After the log's line `start` the two Visual Style menus logged in
    their configured order again, not sorted, with the sorted menus'
    entries (`sorted_before`, by menu) when known; returns
    their configured entries by menu."""
    found = {}
    for menu, name in STYLE_MENUS:
        if after(lines(log, sorted_prefix(menu)), start):
            fail(f"{name}: shown sorted after the preference was off")
        back = after(lines(log, configured_prefix(menu)), start)
        if not back:
            fail(f"{name}: not back in its configured order")
            continue
        found[menu] = back[-1]
        earlier = sorted_before.get(menu)
        if earlier is not None and not check_same(parse(back[-1]), parse(earlier), name):
            continue
        print(f"ok   {name} in its configured order again")
    return found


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
            print(f"ok   {name} in one A-to-Z list with the entries it was built with ({language})")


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
        print("ok   the SOLID CREATE menu and its submenus from A to Z")
    context = after(lines(log, "Menu sorted context menu: "), on)
    if not context:
        fail("no sorted context menu logged")
        return
    menu = parse(context[-1])
    if check_sorted(menu, "en", "the context menu", heading=True):
        print("ok   the face's context menu and its submenus from A to Z")
    selected = flat(context[-1])
    if selected and selected[0].startswith("Repeat "):
        selected = selected[1:]
    if selected[:2] != ["Recent Commands", "-"]:
        fail("the 3D context menu does not begin with its available heading commands")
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
    # The navigation bar's Visual Style (mitcad#3635): its configured
    # entries (logged without separators) before the preference, sorted
    # with the same entries after it.
    check_style_menus(log, on, "en")
    check_bar_menus(log, on, sys.maxsize, "en")
    configured = [rest for rest in before(lines(log, "Context menu: "), on) if rest.startswith("Shaded | ")]
    shown = after(lines(log, sorted_prefix(STYLE_MENUS[0][0])), on)
    if not configured or not shown:
        fail("the navigation bar's Visual Style not logged before and after the preference")
    elif Counter(flat(configured[-1])) != Counter(entry for entry in flat(shown[-1]) if entry != "-"):
        fail(f"the navigation bar's Visual Style: entries changed: {configured[-1]} -> {shown[-1]}")
    else:
        print("ok   the navigation bar's Visual Style holds the entries it was configured with")


def language_run(log, language):
    for prefix, name in (("Menu sorted SOLID/CREATE: ", "SOLID CREATE"), (RIBBON, "SOLID CREATE (its log)"),
                         ("Menu sorted context menu: ", "the context menu")):
        found = lines(log, prefix)
        if not found:
            fail(f"{name}: not logged")
            continue
        if check_sorted(parse(found[-1][1]), language, name, heading=prefix == "Menu sorted context menu: "):
            print(f"ok   {name} from A to Z in the language's order ({language})")
    check_panel_menus(log, -1, language)
    check_style_menus(log, -1, language)
    check_bar_menus(log, -1, sys.maxsize, language, BAR_MENUS[1:])
    # The ☰ menu's headings: the first menu logged after Alt opened it.
    alt = index_of(log, "Menus by the keys (Alt): ")
    headings = after(lines(log, "Context menu: "), alt) if alt is not None else []
    if not headings:
        fail("the ☰ menu: not logged")
    elif check_sorted(parse(headings[0]), language, "the ☰ menu"):
        print(f"ok   the ☰ menu from A to Z in the language's order ({language})")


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
    # The two Visual Style menus (mitcad#3635): sorted before it was turned
    # off, in the same window as configured after it, the bar's as in the
    # first run before the preference was on.
    sorted_before = {}
    for menu, _ in STYLE_MENUS:
        found = before(lines(log, sorted_prefix(menu)), off)
        if found:
            sorted_before[menu] = found[-1]
    if sorted_before:
        check_style_menus(log, -1, "en")
    else:
        fail("the Visual Style menus not logged sorted before the preference was off")
    back = check_style_menus_back(log, off, sorted_before)
    bar = back.get(STYLE_MENUS[0][0])
    first_bar = [rest for rest in before(lines(first, "Context menu: "), on) if rest.startswith("Shaded | ")]
    if bar is not None and first_bar:
        if [entry for entry in flat(bar) if entry != "-"] != flat(first_bar[0]):
            fail(f"the navigation bar's Visual Style: '{bar}', configured '{first_bar[0]}'")
        else:
            print("ok   the navigation bar's Visual Style in the first run's configured order")


def styles_run(log):
    on = index_of(log, "Preferences: sort menus on")
    off = index_of(log, "Preferences: sort menus off")
    if on is None or off is None or off < on:
        fail("the preference was not turned on and then off")
        return
    for menu, name in STYLE_MENUS:
        if before(lines(log, sorted_prefix(menu)), on):
            fail(f"{name}: sorted before the preference was on")
    sorted_lines = {}
    for menu, name in STYLE_MENUS:
        shown = [rest for at, rest in lines(log, sorted_prefix(menu)) if on < at < off]
        if not shown:
            fail(f"{name}: not logged sorted while the preference was on")
            continue
        sorted_lines[menu] = shown[-1]
        if check_sorted(parse(shown[-1]), "en", name):
            print(f"ok   {name} from A to Z (Docked)")
    check_style_menus_back(log, off, sorted_lines)
    check_bar_menus(log, on, off, "en")
    check_bar_menus_back(log, on, off)


def main(arguments):
    if len(arguments) >= 2 and arguments[0] == "first":
        first_run(arguments[1])
    elif len(arguments) >= 3 and arguments[0] == "language":
        language_run(arguments[1], arguments[2])
    elif len(arguments) >= 3 and arguments[0] == "off":
        off_run(arguments[1], arguments[2])
    elif len(arguments) >= 2 and arguments[0] == "styles":
        styles_run(arguments[1])
    else:
        print(__doc__)
        return 2
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

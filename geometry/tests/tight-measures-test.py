# SPDX-License-Identifier: MIT
"""No result is taken or refused by whether two volumes or areas agree within
a small share of them where the geometry kernel's quick rule measured one
(mitcad#7186).

That rule (BRepGProp without a tolerance: volume_of, solid_volume, area_of,
face_area and the like) takes one set of Gauss points over a whole edge. On a
body bounded by a spline whose knot spans are run through at another speed
each it can be off by several ten-thousandths, and a right result was refused
for it. Such a place measures with closed_volume_of or spanned_area_of
(geometry/src/util.hpp), which go knot span by knot span.

Reads the .cpp files of a folder. The quick measures are the functions whose
body calls BRepGProp's volume or surface integral without a tolerance, in the
file itself or (volume_of) in util.cpp. A statement is a finding where it
compares and names two or more quantities so measured, beside a share of
1e-5 or less, or kTolerance's, or a limit made with one. A place where that is right is in
ALLOWED, with the reason.

  python3 tight-measures-test.py <folder>     prints each finding as file:line
  python3 tight-measures-test.py --self-test  checks the reading on planted text
"""

import os
import re
import sys

# (file, a piece of the statement's text): why it is right there.
ALLOWED = {
    ("dressup.cpp", "std::abs(detail::volume_of(past.Shape())) > 1.0e-6"):
        "whether the part past the body is empty, and whether the body grew: no two held together",
}

MEASURE = re.compile(r"^(?:static |inline )?double (\w+)\(const TopoDS_(?:Shape|Face)& \w+\) \{(.*?)^\}", re.M | re.S)
QUICK = re.compile(r"BRepGProp::(?:Volume|Surface)Properties\([^,;]+,\s*\w+(?:,\s*(?:true|false))*\);")
LAMBDA = re.compile(r"const auto (\w+) = \[[^\]]*\]\(const TopoDS_\w+& \w+\) \{ return ([^;]*); \};")
ONE_LINE = re.compile(r"^(?:static |inline )?double (\w+)\(const TopoDS_\w+& \w+\) \{ return ([^;]*); \}", re.M)
SHARE = re.compile(r"\b\d(?:\.\d*)?e-(?:0?[5-9]|[1-9]\d)\s*\*|\bk(?:Area|Volume)Share\s*\*|\bkTolerance \* std::max")
# A measure times a share all but one: `whole * (1.0 - 1.0e-6)`.
ALL_BUT = re.compile(r"\(1\.0 [-+] \d(?:\.\d*)?e-(?:0?[5-9]|[1-9]\d)\)")
SET = re.compile(r"\b(\w+)\s*(?:\+=|-=|(?<![<>=!])=(?!=))\s*(.*)", re.S)
# How many statements back a name's value is looked for.
REACH = 60


def code(text):
    """The source with comments and the insides of strings blanked, its lines
    where they were."""
    def blank(match):
        found = match.group(0)
        if found.startswith('"'):
            return '""'
        return re.sub(r"[^\n]", "", found)
    return re.sub(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\\n])*"', blank, text, flags=re.S)


def statements(text):
    """(line, statement) of the text, split at ';' and braces."""
    start = 0
    for match in re.finditer(r"[;{}]", text):
        piece = text[start:match.start()]
        if piece.strip():
            lead = len(piece) - len(piece.lstrip())
            yield text.count("\n", 0, start + lead) + 1, " ".join(piece.split())
        start = match.end()


def quick_measures(text):
    """The file's own functions that measure by the quick rule."""
    return {m.group(1) for m in MEASURE.finditer(text) if QUICK.search(m.group(2))}


def without_limits(statement):
    """The statement without its limits: a share times what follows it."""
    out = []
    at = 0
    for match in SHARE.finditer(statement):
        if match.start() < at:
            continue
        out.append(statement[at:match.start()])
        depth, end = 0, match.end()
        while end < len(statement):
            c = statement[end]
            if c == "(":
                depth += 1
            elif c == ")":
                if depth == 0:
                    break
                depth -= 1
            elif depth == 0 and (c in "<>&|?," or statement.startswith((" + ", " - "), end)):
                break
            end += 1
        at = end
    out.append(statement[at:])
    return "".join(out)


def findings(text, shared=("volume_of",)):
    """(line, statement) of each tight comparison of quick measures."""
    text = code(text)
    quick = quick_measures(text) | set(shared)
    # (A file's own function of a shared one's name that measures otherwise.)
    quick -= {m.group(1) for m in MEASURE.finditer(text) if not QUICK.search(m.group(2))}
    if not quick:
        return
    call = re.compile(r"(?<!\w)(?:" + "|".join(sorted(quick)) + r")\(")
    wrapped = {m.group(1) for one in (LAMBDA, ONE_LINE) for m in one.finditer(text) if call.search(m.group(2))}
    if wrapped:
        call = re.compile(r"(?<!\w)(?:" + "|".join(sorted(quick | wrapped)) + r")\(")
    measured, limits = {}, {}
    for number, (line, statement) in enumerate(statements(text)):
        def known(names):
            return [n for n, at in names.items()
                    if number - at <= REACH and re.search(rf"(?<![\w.>]){re.escape(n)}\b(?!\()", rest)]
        rest = without_limits(statement)
        tight = SHARE.search(statement) or ALL_BUT.search(statement) or known(limits)
        if tight and re.search(r"(?<![<\w-])[<>]=? | [<>]=? ", rest):
            count = len(call.findall(rest)) + len(known(measured))
            if count >= 2:
                yield line, statement
        given = SET.search(statement)
        if given and not re.search(r"\b(?:for|if|while) \(", statement):
            name, rest = given.group(1), given.group(2)
            compares = re.search(r" [<>]=? ", rest)
            if not compares and call.search(rest):
                measured[name] = number
            elif not compares and SHARE.search(rest):
                limits[name] = number
            elif f"{name} +=" not in statement:
                measured.pop(name, None)
                limits.pop(name, None)


PLANTED = """
double size_of(const TopoDS_Shape& s) {
  GProp_GProps p;
  BRepGProp::VolumeProperties(s, p);
  return p.Mass();
}
double close_of(const TopoDS_Shape& s) {
  GProp_GProps p;
  BRepGProp::VolumeProperties(s, p, 1.0e-9, true);
  return p.Mass();
}
void f() {
  const double before = size_of(a);
  if (std::abs(size_of(b) - before) > 1.0e-6 * std::max(1.0, before)) { // found
    return;
  }
  const double allowed = 1.0e-6 * std::max(1.0, before);
  const double after = std::abs(detail::volume_of(b));
  if (n != 1 || std::abs(after - before) > allowed) { // found
    return;
  }
  if (after < before) { // an order
    return;
  }
  if (std::abs(after - before) > 0.25 * before) { // a rough size
    return;
  }
  if (size_of(c) > 1.0e-6 * std::max(1.0, before)) { // whether it is empty
    return;
  }
  bool lost = size_of(b) < before * (1.0 - 1.0e-6); // found
  const double close = close_of(a);
  const double right = detail::closed_volume_of(b);
  if (std::abs(close - close_of(b)) + std::abs(close - right) > 1.0e-6 * close) { // measured closely
    return;
  }
  const bool crosses = std::abs(size_of(a) - size_of(b)) > 1.0e-5 * std::max(1.0, before); // found
}
"""


def self_test():
    want = [n for n, line in enumerate(PLANTED.split("\n"), 1) if line.endswith("// found")]
    got = [line for line, _ in findings(PLANTED)]
    if got != want:
        print(f"FAIL the planted places are at lines {want}, found at {got}")
        return 1
    print("ok   the planted places are found, and no other")
    return 0


def main():
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    if sys.argv[1] == "--self-test":
        return self_test()
    folder = sys.argv[1]
    files = sorted(n for n in os.listdir(folder) if n.endswith(".cpp"))
    used, failed = set(), 0
    for name in files:
        with open(os.path.join(folder, name), encoding="utf-8") as f:
            text = f.read()
        for line, statement in findings(text):
            allowed = [key for key in ALLOWED if key[0] == name and key[1] in statement]
            if allowed:
                used.update(allowed)
                continue
            failed += 1
            print(f"FAIL {name}:{line}: two measures of the kernel's quick rule held together closely: "
                  f"{statement[:220]}")
    for key in sorted(set(ALLOWED) - used):
        failed += 1
        print(f"FAIL no such place any more, take it out of ALLOWED: {key[0]}: {key[1]}")
    if failed:
        print("measure with closed_volume_of or spanned_area_of (geometry/src/util.hpp)")
        return 1
    if not files:
        print(f"FAIL no sources in {folder}")
        return 1
    print(f"ok   {len(files)} sources read, {len(used)} places allowed")
    return 0


if __name__ == "__main__":
    sys.exit(main())

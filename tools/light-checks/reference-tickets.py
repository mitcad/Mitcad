#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""No heading or text of the API reference names a ticket (mitcad#5460).

The reference says what MitCad does; the tickets and git keep the history
(mitcad#5290). core/mcp's test
`reference::tickets_tests::no_heading_or_text_of_the_reference_names_a_ticket`
(core/mcp/src/reference_tickets_tests.rs) fails the bundle check of a
branch that writes `(mitcad#714)` into a topic file; its log does not say
which branch did (bundle-dev-1055 and -1056 failed on four branches' lines
and were filed as a failure of dev itself). This check reads the same lines
with a port of that test and of `api_reference::clean`'s ticket rules
(core/mcp/src/api_reference/clean.rs), in seconds and without a build:

- outside code, a ticket is `mitcad#714`, `mitcad_private#5`,
  `mitcad-private#5`, `GitHub #557`, or a bare `#12` after a space, an
  opening parenthesis, a comma, a semicolon or at the start;
- in code (a backtick span, a fenced block) only a ticket with its
  repository counts: a bare `#1` is code's own (a G-code variable, a
  face's piece);
- a link's target is left out: a heading of another document may carry
  a number.

  reference-tickets.py [ROOT] [--base REF] [--files F...] [--all]

The files: the topic files `core/model-api/src/reference/*.md` (not its
README, which core/mcp does not embed); the lines: those the branch added
(with --files and --all, every line). Run with `python3 -I`.
"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "reference-tickets"
REFERENCE = "core/model-api/src/reference/"
# clean.rs `REPOSITORIES`.
REPOSITORIES = ("mitcad", "mitcad_private", "mitcad-private", "github")


def is_topic_file(name):
    rest = name[len(REFERENCE):]
    return name.startswith(REFERENCE) and rest.endswith(".md") and "/" not in rest and rest != "README.md"


def spans(text):
    """clean.rs `spans`: [(is code, text)]; an unclosed backtick leaves the
    rest prose."""
    out = []
    rest = text
    while True:
        opening = rest.find("`")
        if opening < 0:
            if rest:
                out.append((False, rest))
            return out
        closing = rest.find("`", opening + 1)
        if closing < 0:
            out.append((False, rest))
            return out
        if opening > 0:
            out.append((False, rest[:opening]))
        out.append((True, rest[opening + 1:closing]))
        rest = rest[closing + 1:]


def word_char(c):
    return c.isascii() and (c.isalnum() or c in "_-")


def tickets(prose):
    """clean.rs `tickets`: the start of each ticket reference."""
    found = []
    at = prose.find("#")
    while at >= 0:
        end = at + 1
        while end < len(prose) and prose[end].isascii() and prose[end].isdigit():
            end += 1
        following = prose[end:end + 1]
        if end > at + 1 and not (following and following.isalnum()):
            word = at
            while word > 0 and word_char(prose[word - 1]):
                word -= 1
            prefix = prose[word:at].lower()
            if prefix:
                if prefix in REPOSITORIES:
                    found.append(word)
            elif at >= 7 and prose[at - 7:at].lower() == "github ":
                found.append(at - 7)
            elif at == 0 or prose[at - 1] in " (,;":
                found.append(at)
        at = prose.find("#", at + 1)
    return found


def has_ticket(text):
    """clean.rs `has_ticket`: a ticket outside the code spans, or a link to
    a heading that names one (`#…-mitcad1632`)."""
    if any(not code and tickets(part) for code, part in spans(text)):
        return True
    if "](" not in text:
        return False
    at = text.find("-mitcad")
    while at >= 0:
        if text[at + 7:at + 8].isdigit():
            return True
        at = text.find("-mitcad", at + 1)
    return False


def names_ticket(code):
    """clean.rs `names_ticket`: a ticket with its repository."""
    return any(not code[start:].startswith("#") for start in tickets(code))


def without_link_targets(line):
    """reference_tickets_tests.rs: `[text](target)` as `[text]`."""
    out = []
    rest = line
    while True:
        at = rest.find("](")
        if at < 0:
            break
        end = rest.find(")", at + 2)
        if end < 0:
            break
        out.append(rest[:at + 1])
        rest = rest[end + 1:]
    out.append(rest)
    return "".join(out)


def naming_tickets(text):
    """reference_tickets_tests.rs `naming_tickets`: [(line number, line)]."""
    found = []
    fenced = False
    lines = text.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    for number, raw in enumerate(lines, 1):
        line = without_link_targets(raw[:-1] if raw.endswith("\r") else raw)
        if line.lstrip().startswith("```"):
            fenced = not fenced
            continue
        if fenced:
            names = names_ticket(line)
        else:
            names = has_ticket(line) or any(code and names_ticket(span) for code, span in spans(line))
        if names:
            found.append((number, line))
    return found


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root
    files = selection.files(is_topic_file, lambda: lclib.walk(root, REFERENCE.rstrip("/"), (".md",)))
    findings = []
    for name in files:
        counted = selection.lines(name)
        for number, line in naming_tickets(lclib.read_text(root, name)):
            if counted is None or number in counted:
                shown = line.strip()
                shown = shown if len(shown) <= 160 else shown[:157] + "..."
                findings.append(f"{name}:{number}: {shown}: names a ticket; say what MitCad does without it "
                                "(a heading renamed gets its row in tools/reference-move/manifest.tsv and its links)")
    return lclib.report(CHECK, findings, "ticket references in the API reference")


if __name__ == "__main__":
    lclib.run(CHECK, main)

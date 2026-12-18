#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""reference-tickets.py on fixture references (mitcad#5460): the lines
core/mcp's `no_heading_or_text_of_the_reference_names_a_ticket` fails on,
and only those a branch added."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

FENCE = "`" * 3
TOPIC = "core/model-api/src/reference/solids.md"

# reference_tickets_tests.rs
# `tickets_are_found_in_headings_text_and_code_but_not_in_link_targets`:
# lines 1, 3, 5 and 8 name a ticket.
MIXED = ("## Fillets (mitcad#12)\n\nSee GitHub #5.\n\nAs `mitcad#7` says.\n\n"
         f"{FENCE}json\n{{\"note\": \"mitcad#9\"}}\n{{\"g\": \"#1\"}}\n{FENCE}\n\n"
         "[Its panel](../../../../app/COMMANDS.md#fillets-mitcad12) and "
         "[one](#fillets).\n\nFace `#1` and a G-code `#3`.\n")

CLEAN = ("# Solids\n\n## Fillets\n\nA fillet rounds edges; see "
         "[the panel](../../../../app/COMMANDS.md#fillet-panel-mitcad3123).\n\n"
         "The items `#88`, a G-code `#3`, a list (a, b; c), C#, x#1 and a size #12a.\n")


class ReferenceTickets(lctest.Case):
    def lines_found(self, lines):
        return [int(line.split(":")[1]) for line in self.findings(lines)]

    def test_the_lines_the_core_mcp_test_finds(self):
        self.write({TOPIC: MIXED})
        status, lines = self.check("reference-tickets.py", "--all")
        self.assertEqual(status, 1, lines)
        self.assertEqual(self.lines_found(lines), [1, 3, 5, 8], lines)
        self.assertTrue(all(line.startswith(TOPIC + ":") and "names a ticket" in line
                            for line in self.findings(lines)), lines)

    def test_prose_ticket_forms(self):
        text = ("(#12) at the start\n#14 alone\nlist, #15\nlist; #16\nmitcad_private#3\nmitcad-private#4\n"
                "a [link](x.md#a-mitcad5) and a [named](y.md#b) mitcad#6\n"
                "an unclosed `code with mitcad#7\n"
                "in `code GitHub #8` too\n")
        self.write({TOPIC: CLEAN + text})
        status, lines = self.check("reference-tickets.py", "--all")
        self.assertEqual(status, 1, lines)
        first = CLEAN.count("\n") + 1
        self.assertEqual(self.lines_found(lines), list(range(first, first + 9)), lines)

    def test_a_clean_reference_and_its_readme(self):
        self.write({TOPIC: CLEAN, "core/model-api/src/reference/README.md": "# Reference (mitcad#2606)\n",
                    "docs/notes.md": "Fixed in mitcad#5.\n"})
        status, lines = self.check("reference-tickets.py", "--all")
        self.assertEqual(status, 0, lines)
        self.assertIn("reference-tickets: ok", lines)

    def test_a_branch_answers_for_the_lines_it_added(self):
        self.base({TOPIC: CLEAN + "Old text (mitcad#1).\n"})
        status, lines = self.check("reference-tickets.py", "--base", "base")
        self.assertEqual(status, 0, lines)
        self.commit({TOPIC: CLEAN + "Old text (mitcad#1).\nThe new rule\n(mitcad#5459) holds.\n"})
        status, lines = self.check("reference-tickets.py", "--base", "base")
        self.assertEqual(status, 1, lines)
        self.assertEqual(self.lines_found(lines), [CLEAN.count("\n") + 3], lines)
        status, lines = self.check("reference-tickets.py", "--files", TOPIC)
        self.assertEqual(self.lines_found(lines), [CLEAN.count("\n") + 1, CLEAN.count("\n") + 3], lines)


if __name__ == "__main__":
    lctest.main()

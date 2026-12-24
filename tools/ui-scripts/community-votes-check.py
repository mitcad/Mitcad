# SPDX-License-Identifier: MIT
"""Votes and reports of Community components (mitcad#1962): what the
stand-in holds.

Reads the stand-in's /fake/libraries answer (a file given as the argument)
and checks that the Hex bolt has one vote, Ada Example's up, and one report
of a wrong dimension with what was typed. Exit status 0 when it does; what
was found is printed.
"""
import json
import sys


def main(path):
    with open(path, encoding="utf-8") as answer:
        state = json.load(answer)
    print(json.dumps({"votes": state.get("votes"), "reports": state.get("reports")}))
    votes = [{"library": "example-bolts", "component": "hex-bolt", "account": "Ada Example", "value": 1}]
    reports = [{
        "kind": "component", "ref": "example-bolts/hex-bolt", "reason": "wrong_dimensions",
        "details": "Measured on the model.", "good_faith": True, "reporter": "Ada Example",
        "part": {"row": "M5x16", "dimension": "k", "standard_value": "3.5 mm", "model_value": "3 mm"},
    }]
    return 0 if state.get("votes") == votes and state.get("reports") == reports else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))

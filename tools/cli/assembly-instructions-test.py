# SPDX-License-Identifier: MIT
"""Assembly instructions made with add_assembly_instructions on the real
kernel (mitcad#7285), of the cabinet of assembly_instructions_design.py:

- with every setting left out: a cover, a parts page and a page for each of
  the five steps, A4 portrait; written to PDF, seven pages; every view
  drawn; the screws at 1:1 on the parts page, a detail of them on their
  step's page;
- four steps on a page without the cover and the parts page: two pages;
- the explode view given another step order and saved: opened again, the
  pages are in that order;
- in a design whose step puts a part inside a closed block, where no view
  can show it, the command says so with the step's name.

  python3 assembly-instructions-test.py --cli <mitcad-cli> --generator <make-fastener-library.py> --work <folder>
"""

import argparse
import json
import queue
import subprocess
import sys
import threading

import test_time_scale
from assembly_instructions_design import STEPS, Work, board, cabinet, check, fail

TIMEOUT = test_time_scale.limit(60)


def drawn(sheet, count):
    """A sheet of `count` drawn: nothing on it is broken or gone."""
    return {"expect": {"query": {"query": "drawing", "drawing": "D1", "sheet": sheet},
                       "result": {"sheets": [{"warnings": []} if k == sheet else {} for k in range(count)]}}}


def sheets(names, drawing="D1"):
    return {"expect": {"query": {"query": "drawing", "drawing": drawing},
                       "result": {"sheets": [{"name": name} for name in names]}}}


class Session:
    """mitcad-cli mcp over stdin and stdout, which gives a command's answer; a
    reader thread for timeouts."""

    def __init__(self, work):
        self.process = subprocess.Popen([work.cli, "mcp", "--workspace", work.folder], stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=work.environment)
        self.lines = queue.Queue()
        self.last = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                    "clientInfo": {"name": "mitcad-assembly-instructions-test", "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def read(self):
        for line in self.process.stdout:
            self.lines.put(line)
        self.lines.put(b"")

    def send(self, message):
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def request(self, method, params):
        self.last += 1
        self.send({"jsonrpc": "2.0", "id": self.last, "method": method, "params": params})
        try:
            line = self.lines.get(timeout=TIMEOUT)
        except queue.Empty:
            fail(f"{method} timed out")
        answer = json.loads(line) if line else {"error": "mitcad-cli mcp ended"}
        if "error" in answer:
            fail(f"{method}: {answer}")
        return answer["result"]

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent", {})
        if result.get("isError"):
            fail(f"{name}: {content}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = Work(args.cli, args.generator, args.work)

    pages = ["Cover", "Parts needed", "Step 1", "Step 2", "Step 3", "Step 4", "Step 5"]
    design, _ = work.run("cabinet", [
        *cabinet(work.library),
        {"cmd": "add_assembly_instructions", "explode": "Explode1"},
        sheets(pages),
        {"expect": {"query": {"query": "drawing", "drawing": "D1"},
                    "result": {"sheets": [{"size": "A4", "orientation": "portrait", "page": {"kind": "cover"}}] +
                               [{"page": {"kind": kind}} for kind in ["parts"] + ["steps"] * 5]}}},
        *[drawn(sheet, len(pages)) for sheet in range(len(pages))],
        # The screws as large as they are.
        {"expect": {"query": {"query": "drawing", "drawing": "D1", "sheet": 1}, "at": "sheets.1.views",
                    "some": {"scale": 1.0}}},
        # Too small on their step's page: a detail beside its picture.
        {"expect": {"query": {"query": "drawing", "drawing": "D1", "sheet": 6}, "at": "sheets.6.views",
                    "some": {"type": "detail"}}},
        {"cmd": "add_assembly_instructions", "explode": "Explode1", "name": "Booklet", "steps_per_page": 4,
         "cover": False, "parts_page": False},
        sheets(["Step 1-4", "Step 5"], "Booklet"),
    ])
    _, count = work.pdf(design, "D1", "instructions.pdf")
    check(count == len(pages), f"a page each for the cover, the parts and the steps: {count}")
    _, count = work.pdf(design, "Booklet", "booklet.pdf")
    check(count == 2, f"five steps, four on a page: {count} pages")

    # The shelf before the second side.
    work.run("reordered", [
        {"cmd": "edit_explode_view", "name": "Explode1", "move_step": 4, "to": 3},
        {"expect": {"query": {"query": "drawing", "drawing": "D1", "sheet": 2}, "at": "sheets.2.annotations",
                    "some": {"text": STEPS[1]}}},
        drawn(2, len(pages)),
    ], opened=design)

    session = Session(work)
    document = session.tool("document_create", {})["document"]

    def command(step):
        answer = session.tool("model_command", {"document": document, "command": step, "hints": False})["result"]
        return json.loads(answer) if isinstance(answer, str) else answer

    # A new design starts with an empty component that is active: the block
    # and the core go beside it.
    command({"cmd": "activate_component", "component": "C0"})
    for step in board("Block", [0, 0, 0], [100, 100, 100], 0) + board("Core", [40, 40, 40], [10, 10, 10], 1):
        command(step)
    command({"cmd": "add_explode_view", "steps": [
        {"name": "Put the core in", "occurrences": ["Core:1"], "distance": 5, "direction": "x"},
        {"name": "Lay the block down", "occurrences": ["Block:1"], "distance": 200, "direction": "z"}]})
    made = command({"cmd": "add_assembly_instructions", "explode": "Explode1"})
    session.close()
    told = made.get("warnings", [])
    # (The block's own step shows it over the core: nothing hides it.)
    check(len(told) == 1 and "Put the core in" in told[0] and "hidden" in told[0],
          f"the step nobody sees is told: {told}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# SPDX-License-Identifier: MIT
# check-all sources: core/model-cam/src/document/cam.rs core/model-cam/src/document/cam core/model-api/src/cam.rs
# check-all sources: core/model/src/document/stock_words.rs core/model/src/cam/stock_material.rs core/model-leaves/src/material_machining.rs
# check-all sources: tools/cli/tests/cam_stock_material.json
"""A CAM setup takes its body's material, on the geometry kernel
(mitcad#7215).

`mitcad-cli run tools/cli/tests/cam_stock_material.json` builds a block of
aluminum with a pocket, a mill with a tool that has cutting data for
Aluminum 6061 and Titanium 6Al-4V (T1) and one with plain speeds alone (T2),
and Setup 1 with a Pocket (T1) and an Outline (T2), and saves it.
mitcad-cli mcp opens it (nothing is saved) and the test checks:

1. the setup is From Body and its material the body's Aluminum, cut as
   Aluminum 6061; generated and posted, the program turns T1 at that row's
   9540 rpm and feeds at its 2003 mm/min, T2, which has no row, at the
   calculator's 11930 rpm and 2004 mm/min (mitcad#8008), not at its plain
   4000 rpm;
2. the body made of titanium: both are out of date; generated again the
   Pocket runs at the titanium row's 1270 rpm and 133 mm/min and the Outline
   at the calculator's 1590 rpm, with the same points, and nothing of the
   aluminum's speeds is left;
3. the body back to aluminum by undo: the first program again, line by line.

  python3 cam-stock-material-test.py --cli <mitcad-cli> --script <cam_stock_material.json> --work <folder>
"""

import argparse
import json
import os
import queue
import subprocess
import sys
import threading

import test_time_scale

TIMEOUT = test_time_scale.limit(300)
PROTOCOL = "2025-11-25"
BODY = "F1.b0"


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli, workspace):
        self.stderr = open(os.path.join(workspace, "mcp-stderr.txt"), "wb")
        self.process = subprocess.Popen([cli, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-cam-stock-material-test",
                                                   "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def read(self):
        while True:
            line = self.process.stdout.readline()
            self.messages.put(line)
            if not line:
                return

    def send(self, message):
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def request(self, method, params):
        self.next_id += 1
        self.send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        try:
            line = self.messages.get(timeout=TIMEOUT)
        except queue.Empty:
            sys.exit(f"FAIL: {method} timed out")
        check(line, f"mitcad-cli mcp ended at {method}")
        response = json.loads(line)
        check(response.get("id") == self.next_id and "error" not in response, f"{method}: {response}")
        return response["result"]

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent", {})
        check(not result.get("isError"), f"{name} {json.dumps(arguments)[:400]}: {content}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


class Design:
    """The design opened in a session."""

    def __init__(self, session, path):
        self.session = session
        self.document = session.tool("document_open", {"path": path})["document"]

    def ask(self, tool, key, request):
        result = self.session.tool(tool, {"document": self.document, key: request})["result"]
        return json.loads(result) if isinstance(result, str) else result

    def query(self, request):
        return self.ask("model_query", "query", request)

    def command(self, request):
        return self.ask("model_command", "command", request)

    def material(self):
        return self.query({"query": "cam_setups"})["setups"][0]["stock_material_now"]

    def states(self):
        return {o["name"]: o["state"]
                for o in self.query({"query": "cam_operations", "setup": 1})["operations"]}

    def generate(self):
        self.command({"cmd": "cam_generate", "setup": 1})
        check(self.states() == {"Pocket": "up_to_date", "Outline": "up_to_date"},
              f"generated: {self.states()}")

    def program(self):
        text = self.query({"query": "cam_post", "setup": 1})["text"]
        return [line.strip() for line in text.splitlines() if line.strip()]


def words(program, letter):
    """The values of a letter's words in a program's code, in order."""
    values = []
    for line in program:
        code = line.split("(")[0].split(";")[0]
        for word in code.split():
            if word[:1] == letter:
                try:
                    values.append(float(word[1:]))
                except ValueError:
                    pass
    return values


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--script", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    os.makedirs(options.work, exist_ok=True)
    path = os.path.join(os.path.abspath(options.work), "cam-stock-material.mitcad")
    made = subprocess.run([options.cli, "run", options.script, "--save", path],
                          capture_output=True, text=True, timeout=TIMEOUT)
    check(made.returncode == 0, f"mitcad-cli run: {made.stdout}{made.stderr}")
    session = Session(options.cli, os.path.abspath(options.work))
    design = Design(session, path)

    # 1. Aluminum.
    now = design.material()
    check((now.get("from"), now.get("name"), now.get("cuts_like"), now.get("source"))
          == ("body", "Aluminum", "Aluminum 6061", "body"), f"the setup's material: {now}")
    check(not now.get("warning"), f"a warning: {now}")
    design.generate()
    aluminum = design.program()
    speeds, feeds = words(aluminum, "S"), words(aluminum, "F")
    check(9540.0 in speeds and 11930.0 in speeds and 4000.0 not in speeds, f"speeds: {speeds}")
    check(2003.0 in feeds and 2004.0 in feeds, f"feeds: {sorted(set(feeds))}")
    print("ok   aluminum: 9540 rpm and 2003 mm/min from the body's material")

    # 2. Titanium.
    design.command({"cmd": "set_body_material", "uid": BODY, "material": "titanium"})
    now = design.material()
    check(now.get("name") == "Titanium" and now.get("cuts_like") == "Titanium 6Al-4V",
          f"the setup's material: {now}")
    check(design.states() == {"Pocket": "out_of_date", "Outline": "out_of_date"},
          f"with titanium: {design.states()}")
    design.generate()
    titanium = design.program()
    speeds, feeds = words(titanium, "S"), words(titanium, "F")
    check(1270.0 in speeds and 1590.0 in speeds and 9540.0 not in speeds, f"speeds: {speeds}")
    check(133.0 in feeds and 2003.0 not in feeds and 2004.0 not in feeds, f"feeds: {sorted(set(feeds))}")
    for axis in "XYZ":
        check(words(titanium, axis) == words(aluminum, axis), f"other {axis} coordinates")
    print("ok   titanium: both out of date, then 1270 and 1590 rpm on the same paths")

    # 3. Back: Generate Toolpaths, then the material.
    design.command({"cmd": "undo"})
    design.command({"cmd": "undo"})
    check(design.material().get("name") == "Aluminum", f"undone: {design.material()}")
    check(design.states() == {"Pocket": "up_to_date", "Outline": "up_to_date"},
          f"undone: {design.states()}")
    check(design.program() == aluminum, "undone, the program is another one")
    print("ok   undone: the aluminum's program again")
    session.close()
    print("PASS: the stock's material from the body")


if __name__ == "__main__":
    main()

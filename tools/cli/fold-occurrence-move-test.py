# SPDX-License-Identifier: MIT
"""Keep as Placement from the two agent clients (mitcad#6688), on the real
kernel: fold_occurrence_move through `mitcad-cli run` and `mitcad-cli mcp`.

Two parts, the second turned 180 degrees about Z by Move1: `run` makes and
saves the design, `mcp` opens it (a new document of its own would hold a
Component1 already). Both fold Move1: the fold answers alike, no Move is left
in the timeline, the part's placement is the one Move1 gave it, one undo
brings Move1 back and one redo folds it again. The design the script saves
opens so. A Move of a grounded part is refused by both with the same words.

  python3 fold-occurrence-move-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import queue
import subprocess
import sys
import tempfile
import threading

import test_time_scale

TIMEOUT = test_time_scale.limit(60)
PROTOCOL = "2025-11-25"
NEAR = 1e-9


def box():
    return {"cmd": "add_feature", "def": {
        "type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10,
        "height": 5, "operation": "new_body"}}


# Base:1 (O1) at the origin and Lid:1 (O2) at x = 30, a box each (F1, F2);
# Move1 (F3) turns Lid:1 by 180 degrees about Z: to x = -30.
DESIGN = [
    {"cmd": "create_component", "name": "Base"},
    box(),
    {"cmd": "activate_component", "component": "C0"},
    {"cmd": "create_component", "name": "Lid", "transform": {"translation": [30, 0, 0]}},
    box(),
    {"cmd": "activate_component", "component": "C0"},
    {"cmd": "add_feature", "def": {
        "type": "move_occurrence", "occurrences": ["O2"],
        "transform": {"type": "rotate", "axis": {"type": "origin", "axis": "z"},
                      "angle": "180 deg"}}},
]
FOLD = {"cmd": "fold_occurrence_move", "feature": "F3"}
COMPONENTS = {"query": "components"}
TIMELINE = {"query": "timeline"}
TURNED = [[-1, 0, 0, -30], [0, -1, 0, 0], [0, 0, 1, 0]]
REFUSAL = "Lid:1 is grounded"
UNFOLDED = "design.mitcad"


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)
    print(f"ok   {message}")


def native(value):
    return json.loads(value) if isinstance(value, str) else value


def is_turned(transform):
    return all(abs(a - b) < NEAR
               for row, wanted in zip(transform, TURNED) for a, b in zip(row, wanted))


def lid(components):
    return next(o["transform"] for o in components["occurrences"] if o["name"] == "Lid:1")


def moves(timeline):
    return [f["name"] for f in timeline["features"] if f["type"] == "move_occurrence"]


def check_states(client, folded, before, after, undone, redone):
    """Each state is its components and timeline answers."""
    check(folded["deleted"] == "F3" and
          [(o["occurrence"], o["name"]) for o in folded["occurrences"]] == [("O2", "Lid:1")] and
          is_turned(folded["occurrences"][0]["transform"]),
          f"{client}: the fold answers the Move and where Lid:1 is")
    check(moves(before[1]) == ["Move1"] and is_turned(lid(before[0])), f"{client}: Move1 turns Lid:1")
    check(moves(after[1]) == [] and is_turned(lid(after[0])),
          f"{client}: no Move in the timeline, Lid:1 still turned")
    check(moves(undone[1]) == ["Move1"] and is_turned(lid(undone[0])), f"{client}: one undo brings Move1 back")
    check(moves(redone[1]) == [] and is_turned(lid(redone[0])), f"{client}: redone")


class Script:
    """`mitcad-cli run` in the work folder."""

    def __init__(self, cli, folder):
        self.cli = cli
        self.folder = folder

    def run(self, name, steps, *options):
        path = os.path.join(self.folder, f"{name}.json")
        answers = os.path.join(self.folder, f"{name}-answers.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(steps, f)
        done = subprocess.run([self.cli, "run", path, *options, "--answers", answers],
                              capture_output=True, text=True, encoding="utf-8", timeout=TIMEOUT,
                              check=False)
        if done.returncode != 0:
            return None, done.stdout + done.stderr
        with open(answers, encoding="utf-8") as f:
            return json.load(f), ""


def script(cli, folder):
    print("--- mitcad-cli run")
    client = Script(cli, folder)
    look = [{"query": COMPONENTS}, {"query": TIMELINE}]
    made, error = client.run("design", DESIGN, "--save", os.path.join(folder, UNFOLDED))
    if made is None:
        fail(f"the design: {error}")
    saved = os.path.join(folder, "folded.mitcad")
    answers, error = client.run(
        "fold", [*DESIGN, *look, FOLD, *look, {"cmd": "undo"}, *look, {"cmd": "redo"}, *look],
        "--save", saved)
    if answers is None:
        fail(f"the script: {error}")
    n = len(DESIGN)
    check_states("run", answers[n + 2], answers[n:n + 2], answers[n + 3:n + 5],
                 answers[n + 6:n + 8], answers[n + 9:n + 11])
    opened, error = client.run("opened", look, "--open", saved)
    if opened is None:
        fail(f"the saved design: {error}")
    check(moves(opened[1]) == [] and is_turned(lid(opened[0])), "run: saved and opened so")
    refused, error = client.run(
        "refused", [*DESIGN, {"cmd": "ground_occurrence", "occurrence": "O2"}, FOLD])
    check(refused is None and REFUSAL in error, f"run: a grounded part's Move is refused: {REFUSAL}")
    return answers[n + 2]


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli, folder):
        self.stderr = open(os.path.join(folder, "mcp-stderr.txt"), "wb")
        self.process = subprocess.Popen([cli, "mcp", "--workspace", folder],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-fold-move-test",
                                                   "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, message):
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def read(self):
        while True:
            line = self.process.stdout.readline()
            self.messages.put(line)
            if not line:
                return

    def request(self, method, params):
        self.next_id += 1
        self.send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        try:
            line = self.messages.get(timeout=TIMEOUT)
        except queue.Empty:
            fail(f"{method} timed out")
        if not line:
            fail(f"mitcad-cli mcp ended at {method} {json.dumps(params)[:300]}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            fail(f"{method}: {response}")
        return response["result"]

    def tool(self, name, arguments):
        """Whether the tool failed, and its content."""
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        return bool(result.get("isError")), result.get("structuredContent", {})

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


class Design:
    """A design of the workspace, open in the session."""

    def __init__(self, session, path):
        self.session = session
        self.document = self.done("document_open", {"path": path})["document"]

    def done(self, name, arguments):
        failed, content = self.session.tool(name, arguments)
        if failed:
            fail(f"{name} {json.dumps(arguments)[:400]}: {content}")
        return content

    def arguments(self, command):
        return {"document": self.document, "command": command, "hints": False}

    def command(self, command):
        return native(self.done("model_command", self.arguments(command))["result"])

    def refused(self, command):
        failed, content = self.session.tool("model_command", self.arguments(command))
        if not failed:
            fail(f"{command} was not refused: {content}")
        return json.dumps(content)

    def look(self):
        return [native(self.done("model_query", {"document": self.document,
                                                 "query": query})["result"])
                for query in (COMPONENTS, TIMELINE)]


def mcp(cli, folder):
    print("--- mitcad-cli mcp")
    session = Session(cli, folder)
    design = Design(session, UNFOLDED)
    before = design.look()
    folded = design.command(FOLD)
    after = design.look()
    design.command({"cmd": "undo"})
    undone = design.look()
    design.command({"cmd": "redo"})
    check_states("mcp", folded, before, after, undone, design.look())
    design.command({"cmd": "undo"})
    design.command({"cmd": "ground_occurrence", "occurrence": "O2"})
    error = design.refused(FOLD)
    check(REFUSAL in error, f"mcp: a grounded part's Move is refused: {REFUSAL}")
    check(moves(design.look()[1]) == ["Move1"], "mcp: refused, Move1 stays")
    session.close()
    return folded


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    # A folder of this run's own: --save finds no file there.
    folder = tempfile.mkdtemp(prefix="run-", dir=work)
    answers = [{key: folded[key] for key in ("deleted", "occurrences")}
               for folded in (script(args.cli, folder), mcp(args.cli, folder))]
    check(answers[0] == answers[1], f"both clients answer the same: {answers}")
    print("PASS")


if __name__ == "__main__":
    main()

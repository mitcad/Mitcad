# SPDX-License-Identifier: MIT
# check-all sources: core/appinfo/src/unfinished.rs core/model-api/src/unfinished.rs core/ffi/src/appinfo.rs
# check-all sources: core/ffi/src/mcp.rs core/mcp/src tools/cli/main.cpp
# check-all sources: tools/ui-scripts/simulate-loudspeaker.json
"""mitcad-cli with and without --experimental (mitcad#7998,
docs/experimental.md): a loudspeaker study, an unfinished feature, made with
the option; without it the usage, the headless MCP server's lists and its
reference name nothing of it, its commands and its study are refused in words,
and a design that has one is the same after open, change and save.

  python3 experimental-test.py --cli <mitcad-cli> --design <simulate-loudspeaker.json> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(60)
REFUSED = "is not available in this version of MitCad"
CLOSED = "Loudspeaker1 cannot be opened in this version of MitCad"
STUDIES = {"query": "simulation_studies"}
DRIVERS = {"query": "driver_data"}


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


class Runs:
    """mitcad-cli in one folder, with the option or without."""

    def __init__(self, cli, folder):
        self.cli = cli
        self.folder = folder

    def start(self, experimental, *arguments, given=None):
        option = ["--experimental"] if experimental else []
        return subprocess.run([self.cli, *option, *arguments], cwd=self.folder, input=given, capture_output=True,
                              text=True, encoding="utf-8", timeout=TIMEOUT, check=False)

    def write(self, name, value):
        with open(os.path.join(self.folder, name), "w", encoding="utf-8") as f:
            json.dump(value, f)

    def script(self, experimental, name, steps, *options, queries=()):
        """`run` of the steps: the finished process and the queries' answers
        (None where the run failed)."""
        self.write(f"{name}.json", steps)
        arguments = ["run", f"{name}.json", *options]
        for k, query in enumerate(queries):
            self.write(f"{name}-query{k}.json", query)
            arguments += ["--query", f"{name}-query{k}.json", f"{name}-answer{k}.json"]
        done = self.start(experimental, *arguments)
        if done.returncode != 0:
            return done, None
        answers = []
        for k in range(len(queries)):
            with open(os.path.join(self.folder, f"{name}-answer{k}.json"), encoding="utf-8") as f:
                answers.append(json.load(f))
        return done, answers

    def ask(self, experimental, design, queries):
        name = f"ask-{design.partition('.')[0]}-{'with' if experimental else 'without'}"
        done, answers = self.script(experimental, name, [], "--open", design, queries=queries)
        check(answers is not None, f"{name}: {done.stdout}{done.stderr}")
        return answers

    def server(self, experimental, design):
        """What the headless MCP server lists, its reference, and its answers
        to a query and a command of the feature."""
        messages = [
            ("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                            "clientInfo": {"name": "test", "version": "1"}}),
            ("notifications/initialized", None),
            ("tools/list", {}),
            ("resources/read", {"uri": "mitcad://reference/commands"}),
            ("tools/call", {"name": "document_open", "arguments": {"path": os.path.join(self.folder, design)}}),
            ("tools/call", {"name": "model_reference", "arguments": {}}),
            ("tools/call", {"name": "model_query", "arguments": {
                "document": "D1", "query": {"query": "loudspeaker_box", "study": "Loudspeaker1"}}}),
            ("tools/call", {"name": "model_command", "arguments": {
                "document": "D1", "command": {"cmd": "tune_loudspeaker", "study": "Loudspeaker1"}}}),
        ]
        lines = []
        for number, (method, params) in enumerate(messages):
            message = {"jsonrpc": "2.0", "method": method}
            if params is not None:
                message.update(id=number, params=params)
            lines.append(json.dumps(message) + "\n")
        done = self.start(experimental, "mcp", "--workspace", self.folder, given="".join(lines))
        answers = {}
        for line in done.stdout.splitlines():
            message = json.loads(line)
            answers[message.get("id")] = message
        check(set(range(len(messages))) - {1} <= set(answers), f"the MCP server: {done.stdout[-2000:]}{done.stderr}")
        listed = "".join(json.dumps(answers[number]) for number in (0, 2, 3, 5)).lower()
        return listed, json.dumps(answers[6]), json.dumps(answers[7])


def study_of(rows):
    return next(row for row in rows if row["name"] == "Loudspeaker1")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("--cli", "--design", "--work"):
        parser.add_argument(name, required=True)
    args = parser.parse_args()
    folder = os.path.abspath(args.work)
    os.makedirs(folder, exist_ok=True)
    runs = Runs(os.path.abspath(args.cli), folder)
    with open(args.design, encoding="utf-8") as f:
        steps = json.load(f)
    study = {"cmd": "add_simulation_study", "kind": "loudspeaker", "name": "Loudspeaker1",
             "bodies": [{"body": "F2.b0"}, {"body": "F7.b0", "occurrence": "Woofer:1"},
                        {"body": "F11.b0", "occurrence": "Tweeter:1"}]}

    # The usage names the option, and what it adds only with it.
    plain, whole = (runs.start(experimental, "--help").stdout for experimental in (False, True))
    check("--experimental" in plain, "the usage names the option")
    for word in ("oudspeaker", "driver data", "--stop-after"):
        check(word not in plain, f"the usage without the option: {word}")
        check(word in whole, f"the usage with the option: {word}")
    print("ok   the usage")

    # Made with the option alone; without it the first step of the feature
    # says why.
    done, _ = runs.script(False, "refused", [*steps, study], "--save", "refused.mitcad")
    check(done.returncode != 0 and f"set_driver_data {REFUSED}" in done.stdout + done.stderr,
          f"driver data without the option: {done.returncode}\n{done.stdout}{done.stderr}")
    plain_steps = [step for step in steps if "driver" not in step.get("cmd", "")]
    done, _ = runs.script(False, "study", [*plain_steps, study])
    check(done.returncode != 0 and f"loudspeaker {REFUSED}" in done.stdout + done.stderr,
          f"a study without the option: {done.returncode}\n{done.stdout}{done.stderr}")
    done, _ = runs.script(True, "made", [*steps, study], "--save", "design.mitcad")
    check(done.returncode == 0, f"the design with the option: {done.stdout}{done.stderr}")
    print("ok   the study made with the option and refused without it")

    # Opened, changed and saved without the option.
    done, answers = runs.script(False, "change", [{"cmd": "add_parameter", "name": "Shelf", "value": 300}],
                                "--open", "design.mitcad", "--save", "changed.mitcad", queries=[STUDIES])
    check(answers is not None, f"the change without the option: {done.stdout}{done.stderr}")
    row = study_of(answers[0])
    check(set(row) == {"name", "identity", "available", "why"} and row["available"] is False and CLOSED in row["why"],
          f"the study without the option: {row}")
    before = runs.ask(True, "design.mitcad", [STUDIES, DRIVERS])
    after = runs.ask(True, "changed.mitcad", [STUDIES, DRIVERS, {"query": "parameters"}])
    check(study_of(before[0])["kind"] == "loudspeaker" and len(before[1]["components"]) == 2, f"the design: {before}")
    check(before == after[:2], f"after open, change and save:\n{before}\n{after[:2]}")
    check(any(row["name"] == "Shelf" for row in after[2]), "the change is saved")
    print("ok   the study and the drivers the same after open, change and save")

    # Solving it, and the option of its solve alone.
    done = runs.start(False, "simulate", "design.mitcad", "Loudspeaker1")
    check(done.returncode != 0 and CLOSED in done.stdout + done.stderr, f"simulate: {done.stdout}{done.stderr}")
    done = runs.start(False, "simulate", "design.mitcad", "Loudspeaker1", "--stop-after", "1")
    check(done.returncode == 2, f"--stop-after without the option: {done.returncode}")
    print("ok   simulate")

    listed, query, command = runs.server(False, "design.mitcad")
    for word in ("loudspeaker", "driver data", "driver_data", "stop_after"):
        at = listed.find(word)
        check(at < 0, f"the MCP server without the option names {word}: {listed[max(at - 200, 0):at + 100]}")
    check(f"loudspeaker_box {REFUSED}" in query, f"a query without the option: {query}")
    check(f"tune_loudspeaker {REFUSED}" in command, f"a command without the option: {command}")
    listed, query, command = runs.server(True, "design.mitcad")
    for word in ("loudspeaker_box", "set_driver_data", "driver data", "stop_after"):
        check(word in listed, f"the MCP server with the option: {word}")
    check(REFUSED not in query + command and "found" in query, f"with the option: {query}\n{command}")
    print("ok   the MCP server")


if __name__ == "__main__":
    main()

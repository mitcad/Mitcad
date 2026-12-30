# SPDX-License-Identifier: MIT
"""A design worked on through `mitcad-cli mcp`, for the tests that need many
refusals or a whole session of an agent (mitcad#7196, mitcad#7909).

`Session` speaks MCP over the program's stdin and stdout, `Design` is one
document open in it. `Findings` collects what is wrong, so that one run tells
every case that fails and not only the first.
"""

import json
import os
import queue
import subprocess
import sys
import threading

import test_time_scale

TIMEOUT = test_time_scale.limit(80)
PROTOCOL = "2025-11-25"


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


class Findings:
    """What is wrong, told together at the end."""

    def __init__(self):
        self.wrong = []

    def expect(self, condition, message):
        if not condition:
            self.wrong.append(message)
        return condition

    def close(self, words):
        if self.wrong:
            fail("\n  ".join([f"{len(self.wrong)} wrong:", *self.wrong]))
        print(f"ok: {words}")


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli, workspace, name):
        os.makedirs(workspace, exist_ok=True)
        self.stderr = open(os.path.join(workspace, "mcp-stderr.txt"), "wb")
        self.process = subprocess.Popen([cli, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self._read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": name, "version": "1"}})
        self._send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def _read(self):
        while True:
            line = self.process.stdout.readline()
            self.messages.put(line)
            if not line:
                return

    def _send(self, message):
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def request(self, method, params):
        self.next_id += 1
        self._send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        return self.answer(self.next_id, f"{method} {json.dumps(params)[:400]}")

    def answer(self, request, words=""):
        """The next answer, which is the one to this request."""
        try:
            line = self.messages.get(timeout=TIMEOUT)
        except queue.Empty:
            fail(f"request {request} timed out: {words}")
        if not line:
            fail(f"mitcad-cli mcp ended at request {request}: {words}")
        response = json.loads(line)
        if response.get("id") != request or "error" in response:
            fail(f"request {request}: {words}: {response}")
        return response["result"]

    def call(self, name, arguments):
        """A tool's answer: whether it is an error, and its content."""
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        return bool(result.get("isError")), result.get("structuredContent", {})

    def tool(self, name, arguments):
        error, content = self.call(name, arguments)
        check(not error, f"{name} {json.dumps(arguments)}: {json.dumps(content)[:2000]}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


class Design:
    """One design open in the session."""

    def __init__(self, session, document=None):
        self.session = session
        self.document = document or session.tool("document_create", {})["document"]

    def query(self, request):
        # Every face and edge, not the first ones (mitcad#7465).
        if request.get("query") in ("faces", "edges"):
            request = {"most": 100000, **request}
        return self.session.tool("model_query", {"document": self.document,
                                                 "query": request})["result"]

    def listed(self, request, key):
        """A list answer's items (an array, or an object with them)."""
        answer = self.query(request)
        return answer[key] if isinstance(answer, dict) else answer

    def attempt(self, command):
        """A command that may be refused: whether it was, and the content."""
        return self.session.call("model_command", {"document": self.document,
                                                   "command": command})

    def command(self, command):
        error, content = self.attempt(command)
        check(not error and isinstance(content.get("result"), dict),
              f"{json.dumps(command)}: {json.dumps(content)[:2000]}")
        return content["result"]

    def undo(self):
        self.command({"cmd": "undo"})

    def state(self):
        """What a refused command must leave as it was."""
        document = self.query({"query": "document"})
        return {"timeline": self.query({"query": "timeline"}),
                "parameters": self.query({"query": "parameters"}),
                "bodies": self.query({"query": "bodies"}),
                "undo": [document["undo_depth"], document["undo"], document["features"]]}

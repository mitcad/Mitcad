#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""More assistants than places against a running MitCad (mitcad#6605), each
through the actual bridge, `mitcad-cli mcp --connect`.

Usage: ui-mcp-idle-release.py <mitcad-cli> <folder>
         runs the flow against the application that publishes its listener in
         MITCAD_MCP_DISCOVERY_DIR; the bridges' stderr goes to <folder>. It
         makes <folder>/released once the first assistant was let go and
         waits for <folder>/go before that one's next call, so that the
         caller can look at the window meanwhile (its UI test,
         ui-mcp-idle-release-test.sh).

  - eight assistants connect and list the tools, as idle sessions do; the
    listing of the instances says full and lets none go;
  - a ninth connects and its document_list works: the first, unused the
    longest, was let go; it still lists the same tools and connects by itself
    for its next call, with an update of the resource it subscribed to;
  - all eight places used by a call within five minutes: a ninth is refused
    in words, and none of the eight is let go;
  - one of them ends: the one refused gets its place at its next call.
Only the standard library is used.
"""

import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import time

TIMEOUT = 60
CONTEXT = "mitcad://ui-context"
LET_GO = "gave this idle connection's place to another assistant"
BACK = "connected to MitCad again"
FULL = "8 assistants are working in MitCad"


def load_live():
    """The live flow's bridge and helpers (tools/ui-mcp-live.py)."""
    spec = importlib.util.spec_from_file_location("ui_mcp_live", Path(__file__).with_name("ui-mcp-live.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


LIVE = load_live()
check = LIVE.check


class Assistant:
    """A bridge with its client's name, initialized."""

    def __init__(self, cli, folder, label):
        self.label = label
        self.log = folder / (label + ".stderr.log")
        self.bridge = LIVE.Bridge(cli, dict(os.environ), self.log)

    def initialize(self):
        answer = self.bridge.request("initialize", {
            "protocolVersion": LIVE.PROTOCOL, "capabilities": {},
            "clientInfo": {"name": self.label, "version": "1"}})
        check("result" in answer, self.label + ": initialize: " + repr(answer))
        self.bridge.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def tools(self):
        return [tool["name"] for tool in self.bridge.request("tools/list")["result"]["tools"]]

    def said(self, words):
        """How many times the bridge said so. Its log is read through a file
        of this script's own: the bridge writes at the place its file has."""
        return self.log.read_text(encoding="utf-8", errors="replace").count(words)

    def counts(self):
        return self.said(LET_GO), self.said(BACK)

    def works(self):
        check(self.bridge.tool("document_list", {})["documents"], self.label + ": document_list named no document")

    def refused(self):
        value = self.bridge.tool("document_list", {}, error=True)
        check(FULL in value["error"] and "isconnect" not in value["error"], self.label + ": refused with " + repr(value))


def listed_full(cli):
    listed = subprocess.run([cli, "mcp", "--list-instances"], capture_output=True, timeout=TIMEOUT, check=True)
    instances = json.loads(listed.stdout)["instances"]
    return len(instances) == 1 and instances[0].get("full") is True


def wait_for(condition, what):
    deadline = time.monotonic() + TIMEOUT
    while not condition():
        check(time.monotonic() < deadline, "timed out: " + what)
        time.sleep(0.05)


def run_flow(cli, folder, assistants, say=print):
    def connect(label):
        # Kept before its handshake, so that it is stopped whatever happens.
        assistants.append(Assistant(cli, folder, label))
        assistants[-1].initialize()
        return assistants[-1]

    # The first is the one to be let go: the window shows its assistant. Each
    # lists the tools before the next connects, so that the first is the one
    # unused the longest.
    eight, listed = [], []
    for number in range(1, 9):
        eight.append(connect("claude-code" if number == 1 else "release-test-%d" % number))
        listed.append(eight[-1].tools())
    first, second = eight[0], eight[1]
    check(first.bridge.request("resources/subscribe", {"uri": CONTEXT}).get("result") == {}, "subscribe to " + CONTEXT)
    check(listed_full(cli), "--list-instances did not say that all places are taken")
    for assistant in eight:
        check("result" in assistant.bridge.request("ping"), assistant.label + ": ping")
    check([assistant.counts() for assistant in eight] == [(0, 0)] * 8, "the listing let an assistant go")
    say("ok   eight idle assistants connected; the listing says full and lets none go", flush=True)

    ninth = connect("release-test-9")
    ninth.works()
    wait_for(lambda: first.counts() == (1, 0), "the first assistant was not let go for the ninth")
    check([assistant.counts() for assistant in eight[1:]] == [(0, 0)] * 7, "more than one assistant was let go")
    say("ok   a ninth assistant's document_list works; the one unused the longest was let go", flush=True)

    (folder / "released").touch()
    wait_for((folder / "go").exists, "the caller did not go on")
    check(first.tools() == listed[0], "the released bridge lists other tools than the window did")
    first.bridge.tool("model_reference", {})
    check(first.counts() == (1, 0), "the released bridge connected without a call for the window")
    first.bridge.notifications.clear()
    first.works()
    check(first.counts() == (1, 1), "the released assistant's call did not connect it again")
    check(CONTEXT in [note["params"]["uri"] for note in first.bridge.notifications
                      if note.get("method") == "notifications/resources/updated"],
          "no update of the subscribed resource: " + repr(first.bridge.notifications))
    say("ok   the released assistant lists the same tools and its next call works", flush=True)

    # The first's call let the second go. With the other six used as well,
    # nobody gives way.
    wait_for(lambda: second.counts() == (1, 0), "the second assistant was not let go for the first")
    working = [ninth, first] + eight[2:]
    for assistant in working:
        assistant.works()
    before = [assistant.counts() for assistant in working]
    second.refused()
    connect("release-test-10").refused()
    check(listed_full(cli), "--list-instances did not say that all places are taken")
    for assistant in working:
        assistant.works()
    check([assistant.counts() for assistant in working] == before, "a working assistant was let go")
    say("ok   with eight assistants at work the next ones are refused in words, and none of the eight is let go",
        flush=True)

    eight[2].bridge.finish()
    # The listener hears of that end in its own time.
    wait_for(lambda: not listed_full(cli), "the ended assistant's place did not become free")
    second.works()
    check(second.counts() == (1, 1), "the refused assistant did not connect once a place was free")
    say("ok   a place that became free is taken by the next call", flush=True)


def main(argv):
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    cli, folder = argv[1], Path(argv[2]).resolve()
    assistants = []
    try:
        LIVE.wait_for_listener(cli, dict(os.environ), seconds=TIMEOUT)
        run_flow(cli, folder, assistants)
        print("PASS: idle assistants give way")
        return 0
    except Exception as error:  # noqa: BLE001 - the test reports any failure
        print("FAIL: idle assistants give way: " + str(error), file=sys.stderr)
        for assistant in assistants:
            print(assistant.label + ": " + assistant.log.read_text(encoding="utf-8", errors="replace")[-1000:],
                  file=sys.stderr)
        return 1
    finally:
        for assistant in assistants:
            assistant.bridge.stop()


if __name__ == "__main__":
    sys.exit(main(sys.argv))

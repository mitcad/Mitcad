#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The working context for controllers over live MCP (mitcad#4989) against a
running MitCad: the resource mitcad://ui-context through the actual bridge,
`mitcad-cli mcp --connect`, as a macro keypad or a button deck would use it.

Usage: ui-mcp-context.py --make-design <mitcad-cli> <folder>
         writes the design (a sketch F1, its extrude F2 and a 3D sketch F3)
         and prints its path;
       ui-mcp-context.py [--finish FILE] <mitcad-cli> <design.mitcad>
         runs the flow against the application, which opened the design
         with --mcp-folder (its folder) and publishes its listener in
         MITCAD_MCP_DISCOVERY_DIR; FILE is touched at the end, pass or fail
         (the macOS runner's driver quits then).

The flow, the same on Linux (tools/ui-mcp-context-test.sh), Windows
(tools/ui-windows-mcp-context-test.ps1) and macOS
(tools/ui-macos-mcp-context-test.sh), Floating and Docked:
  - resources/list lists the resource; subscribe, then read: the initial
    context of the open design (its handle, Design, a tab, no sketch);
  - no update for the same context: ui_state, a model change (a sketch
    made with model_command) and a click on the tab already shown;
  - a connection that has not authenticated gets neither the resource nor
    its updates (refused with authenticated false, nothing more on an idle
    one while the context changes);
  - Solid -> Assembly -> Solid with clicks on the toolbar's tabs, each one
    update;
  - the new sketch edited from Solid: SKETCH, 2d; a command panel opened in
    it (Project) keeps the sketch; Finish Sketch: Solid again;
  - from Assembly: the sketch edited and cancelled, Assembly again; the 3D
    sketch F3 edited (3d) and finished, Assembly again;
  - unsubscribed: no update, the read still current;
  - document_new: the new design's context; ui_state with the first
    design's handle: its context again (Solid); the first design replaced
    by document_open: the new handle's context;
  - a reconnected bridge reads the context of the design it uses, as
    ui_state reports that design, and its new subscription hears the
    Assembly tab.
Only the standard library is used.
"""

import importlib.util
import json
import os
from pathlib import Path
import re
import select
import socket
import subprocess
import sys
import time

URI = "mitcad://ui-context"
TIMEOUT = 60


def load_live():
    """The live flow's bridge and helpers (tools/ui-mcp-live.py)."""
    spec = importlib.util.spec_from_file_location("ui_mcp_live", Path(__file__).with_name("ui-mcp-live.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


LIVE = load_live()
check = LIVE.check


def design_script():
    """mitcad-cli run's commands: a 60 x 40 rectangle on XY (F1) extruded 20
    (F2), and an empty 3D sketch on XY (F3)."""
    rect = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
    return [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
        {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": rect}],
                                       "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        {"cmd": "sketch3d.create", "support": "xy"},
    ]


def make_design(cli, folder):
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    script = folder / "context.json"
    design = folder / "context.mitcad"
    script.write_text(json.dumps(design_script()), encoding="utf-8")
    made = subprocess.run([cli, "run", str(script), "--save", str(design)], capture_output=True, timeout=TIMEOUT)
    check(made.returncode == 0 and design.exists(),
          "mitcad-cli: " + made.stdout.decode("utf-8", "replace") + made.stderr.decode("utf-8", "replace"))
    return design


def read_context(bridge):
    response = bridge.request("resources/read", {"uri": URI})
    check("result" in response, "resources/read of " + URI + ": " + repr(response))
    contents = response["result"]["contents"][0]
    check(contents["uri"] == URI and contents["mimeType"] == "application/json", "the contents: " + repr(contents))
    state = json.loads(contents["text"])
    check(set(state) == {"document", "workspace", "tab", "sketch_editing", "sketch_kind"},
          "the context's fields: " + repr(state))
    return state


def updates(bridge):
    return [note for note in bridge.notifications
            if note.get("method") == "notifications/resources/updated" and note.get("params", {}).get("uri") == URI]


def wait_context(bridge, predicate, what, seconds=20):
    """The context once `predicate` holds of it, after an update of it."""
    deadline = time.monotonic() + seconds
    while True:
        if updates(bridge):
            state = read_context(bridge)
            if predicate(state):
                bridge.notifications.clear()
                return state
        check(time.monotonic() < deadline, "no update of the context for " + what + "; it is " + repr(read_context(bridge)))
        time.sleep(0.1)
        bridge.request("ping")


def quiet(bridge, what, seconds=1.5):
    """No update of the context for a while (pings let the bridge pass on
    what the application sent meanwhile)."""
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        time.sleep(0.1)
        bridge.request("ping")
    check(not updates(bridge), what + " sent an update: " + repr(updates(bridge)))


def no_sketch(state):
    return state["sketch_editing"] is False and state["sketch_kind"] is None


def tab_place(bridge, tab, seconds=30):
    """The tab's place in the window, as the toolbar last logged it ("Ribbon
    tab ASSEMBLY at x,y"): ui_click's coordinates."""
    deadline = time.monotonic() + seconds
    pattern = re.compile(r"Ribbon tab (.+?) (?:at (\d+),(\d+)|out of sight|folded)\s*$")
    while True:
        last = None
        for line in bridge.tool("ui_log", {"limit": 2000})["lines"]:
            found = pattern.search(line["text"])
            if found and found.group(1) == tab:
                last = found
        if last is not None and last.group(2) is not None:
            return [int(last.group(2)), int(last.group(3))]
        check(time.monotonic() < deadline,
              "the toolbar's tab " + tab + " is not in sight: " + (last.group(0) if last else "never logged"))
        time.sleep(0.2)


def show_tab(bridge, tab):
    """A click on the toolbar's tab, as the user's."""
    bridge.tool("ui_click", {"at": tab_place(bridge, tab)})


def show_tab_and_wait(bridge, tab):
    show_tab(bridge, tab)
    return wait_context(bridge, lambda s: s["tab"] == tab and no_sketch(s), "the " + tab + " tab")


def listener_port(cli):
    listed = subprocess.run([cli, "mcp", "--list-instances"], capture_output=True, timeout=TIMEOUT, check=True)
    return json.loads(listed.stdout)["instances"][0]["port"]


def refused_without_token(port):
    """Lines without the instance's token: refused, then closed; the
    resource never comes."""
    for first in ({"jsonrpc": "2.0", "id": 1, "method": "resources/read", "params": {"uri": URI}},
                  {"mitcadAuth": "not-the-token"}):
        with socket.create_connection(("127.0.0.1", port), timeout=10) as sock:
            sock.sendall(json.dumps(first).encode("utf-8") + b"\n")
            sock.sendall(json.dumps({"jsonrpc": "2.0", "id": 2, "method": "resources/subscribe",
                                     "params": {"uri": URI}}).encode("utf-8") + b"\n")
            received = b""
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                try:
                    data = sock.recv(4096)
                except OSError:
                    break
                if not data:
                    break
                received += data
        check(received == b'{"authenticated":false}\n',
              "a connection without the token got " + repr(received[:400]))


def nothing_received(sock):
    readable = select.select([sock], [], [], 0.5)[0]
    if not readable:
        return True
    try:
        return sock.recv(4096) == b""
    except OSError:
        return True


def timeline_uids(bridge):
    return [feature["uid"] for feature in
            bridge.tool("model_query", {"query": {"query": "timeline"}})["result"]["features"]]


def run_flow(bridge, cli, design, say=print):
    document = bridge.tool("document_list", {})["documents"][0]["document"]
    rows = bridge.request("resources/list")["result"]["resources"]
    row = next((row for row in rows if row["uri"] == URI), None)
    check(row is not None and row["mimeType"] == "application/json", "resources/list: " + repr(rows)[:2000])
    # Subscribe, then read: no change between the two is missed.
    check(bridge.request("resources/subscribe", {"uri": URI}).get("result") == {}, "subscribe to " + URI)
    state = read_context(bridge)
    check(state["document"] == document and state["workspace"] == "DESIGN" and state["tab"] and no_sketch(state),
          "the initial context: " + repr(state))
    if state["tab"] != "SOLID":
        show_tab_and_wait(bridge, "SOLID")
    say("ok   subscribed, then read the initial context: " + json.dumps(state))

    # The same context again: no update.
    bridge.notifications.clear()
    bridge.tool("ui_state", {})
    before = timeline_uids(bridge)
    bridge.tool("model_command", {"command": {"cmd": "sketch.create"}})
    made = [uid for uid in timeline_uids(bridge) if uid not in before]
    check(len(made) == 1, "model_command sketch.create made " + repr(made))
    sketch = made[0]
    show_tab(bridge, "SOLID")
    quiet(bridge, "ui_state, a sketch made with model_command and a click on the tab shown")
    check(read_context(bridge)["tab"] == "SOLID", "the context after the clicks")
    say("ok   no update for ui_state, a model change and a click on the tab already shown")

    # Not authenticated: neither the resource nor its updates.
    port = listener_port(cli)
    refused_without_token(port)
    idle = socket.create_connection(("127.0.0.1", port), timeout=5)
    try:
        show_tab_and_wait(bridge, "ASSEMBLY")
        check(nothing_received(idle), "a connection that did not authenticate heard of the change")
    finally:
        idle.close()
    say("ok   a connection without the token is refused, and one that never authenticates hears nothing")
    show_tab_and_wait(bridge, "SOLID")
    say("ok   Solid -> Assembly -> Solid, one update each")

    # A sketch edited from Solid; a command panel in it keeps the sketch.
    edited = bridge.tool("ui_command", {"edit": sketch})
    check(edited.get("mode") == "sketch", "the sketch did not open: " + repr(edited)[:2000])
    state = wait_context(bridge, lambda s: s["sketch_editing"] and s["sketch_kind"] == "2d", "the sketch opened")
    check(state["tab"] == "SKETCH" and state["document"] == document, "the sketch's context: " + repr(state))
    opened = bridge.tool("ui_command", {"id": "sketch.project", "finish": "keep_open"})
    check(opened.get("open") is True, "Project's panel did not stay open: " + repr(opened)[:2000])
    state = read_context(bridge)
    check(state["sketch_editing"] and state["sketch_kind"] == "2d", "the context with a panel in the sketch: " + repr(state))
    bridge.tool("ui_command", {"finish": "cancel"})
    check(read_context(bridge)["sketch_editing"], "the sketch closed with the panel")
    say("ok   the sketch opened from Solid: " + json.dumps(state) + "; Project's panel in it keeps the sketch")
    bridge.notifications.clear()
    bridge.tool("ui_command", {"id": "sketch.finish"})
    state = wait_context(bridge, no_sketch, "Finish Sketch")
    check(state["tab"] == "SOLID", "after Finish Sketch: " + repr(state))
    say("ok   Finish Sketch: the Solid tab again")

    # From Assembly: Cancel Sketch, and a 3D sketch, both back on Assembly.
    show_tab_and_wait(bridge, "ASSEMBLY")
    bridge.tool("ui_command", {"edit": sketch})
    state = wait_context(bridge, lambda s: s["sketch_kind"] == "2d", "the sketch opened from Assembly")
    check(state["tab"] == "SKETCH", "the sketch from Assembly: " + repr(state))
    bridge.tool("ui_command", {"finish": "cancel"})
    state = wait_context(bridge, no_sketch, "Cancel Sketch")
    check(state["tab"] == "ASSEMBLY", "after Cancel Sketch: " + repr(state))
    edited = bridge.tool("ui_command", {"edit": "F3"})
    check(edited.get("mode") == "sketch", "the 3D sketch did not open: " + repr(edited)[:2000])
    state = wait_context(bridge, lambda s: s["sketch_editing"] and s["sketch_kind"] == "3d", "the 3D sketch opened")
    check(state["tab"] == "SKETCH", "the 3D sketch's context: " + repr(state))
    bridge.tool("ui_command", {"id": "sketch.finish"})
    state = wait_context(bridge, no_sketch, "the 3D sketch finished")
    check(state["tab"] == "ASSEMBLY", "after the 3D sketch: " + repr(state))
    say("ok   from Assembly: Cancel Sketch and a finished 3D sketch return to the Assembly tab")

    # Unsubscribed: no update, the read current.
    check(bridge.request("resources/unsubscribe", {"uri": URI}).get("result") == {}, "unsubscribe")
    bridge.notifications.clear()
    show_tab(bridge, "SOLID")
    quiet(bridge, "a tab shown after unsubscribing")
    check(read_context(bridge)["tab"] == "SOLID", "the read after unsubscribing")
    check(bridge.request("resources/subscribe", {"uri": URI}).get("result") == {}, "subscribe again")
    say("ok   unsubscribed: no update, the read still current")

    # Another design, the first again by its handle, the first replaced.
    second = bridge.tool("document_new", {"name": "context-second"})["document"]
    state = wait_context(bridge, lambda s: s["document"] == second, "the new design")
    check(state["workspace"] == "DESIGN" and state["tab"] and no_sketch(state), "the new design's context: " + repr(state))
    bridge.tool("ui_state", {"document": document})
    state = wait_context(bridge, lambda s: s["document"] == document, "the first design again")
    check(state["tab"] == "SOLID" and no_sketch(state), "the first design's context: " + repr(state))
    replaced = bridge.tool("document_open", {"document": document, "path": str(design), "discard": True})["document"]
    check(replaced != document, "document_open kept the handle")
    state = wait_context(bridge, lambda s: s["document"] == replaced, "the replaced design")
    check(state["tab"] and no_sketch(state), "the replaced design's context: " + repr(state))
    say("ok   another design, the first one by its handle and the first one replaced: each one's context")


def reconnect(cli, folder, say=print):
    """A new bridge: the context of the design it uses, then its updates."""
    bridge = LIVE.Bridge(cli, dict(os.environ), Path(folder) / "context-reconnect.stderr.log")
    try:
        bridge.initialize()
        check(bridge.request("resources/subscribe", {"uri": URI}).get("result") == {}, "subscribe after reconnecting")
        state = read_context(bridge)
        used = bridge.tool("ui_state", {})
        check(state["document"] == used["document"] and state["sketch_editing"] == (used["sketch"] is not None),
              "the context after reconnecting: " + repr(state) + " for " + repr(used["document"]))
        tab = "SOLID" if state["tab"] == "ASSEMBLY" else "ASSEMBLY"
        show_tab_and_wait(bridge, tab)
        say("ok   reconnected: the context of the design it uses, then its update (" + tab + ")")
        bridge.finish()
    finally:
        bridge.stop()


def main(argv):
    if len(argv) == 4 and argv[1] == "--make-design":
        print(make_design(argv[2], argv[3]))
        return 0
    finish = None
    if len(argv) == 5 and argv[1] == "--finish":
        finish = Path(argv[2])
        argv = argv[:1] + argv[3:]
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    cli, design = argv[1], Path(argv[2]).resolve()
    bridge = None
    try:
        LIVE.wait_for_listener(cli, dict(os.environ), seconds=TIMEOUT)
        bridge = LIVE.Bridge(cli, dict(os.environ), design.parent / "context-bridge.stderr.log")
        bridge.initialize()
        run_flow(bridge, cli, design)
        bridge.finish()
        reconnect(cli, design.parent)
        print("PASS: the working context over live MCP")
        return 0
    except Exception as error:  # noqa: BLE001 - the test reports any failure
        print("FAIL: the working context over live MCP: " + str(error), file=sys.stderr)
        if bridge is not None:
            print(bridge.stderr()[-4000:], file=sys.stderr)
        return 1
    finally:
        if bridge is not None:
            bridge.stop()
        if finish is not None:
            finish.touch()


if __name__ == "__main__":
    sys.exit(main(sys.argv))

#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The live MCP checks of a run without a folder for designs, on Windows.

Usage: ui-windows-mcp-test.py --make-design <mitcad-cli> <folder>
         writes the design of tools/ui-mcp-live.py and prints its path;
       ui-windows-mcp-test.py <mitcad-cli> <design.mitcad>
         runs the checks against the application, which opened the design
         without --mcp-folder and publishes its listener in
         MITCAD_MCP_DISCOVERY_DIR.

tools/ui-windows-mcp-test.ps1 runs both, then tools/ui-mcp-live.py against
an application with a folder. What that flow does not see:
  - the exact catalog without a folder: no ui_click, ui_type or ui_dialog;
  - model_import of an STL sent inline with no folder allowed: one mesh
    body that model_query lists, the agent's undo step, undone;
  - model_export refused while the sketch F4 is edited (mitcad#750).
Only the standard library is used.
"""

import base64
import importlib.util
import os
from pathlib import Path
import sys
import time


def load_live():
    """The live flow's bridge and helpers (tools/ui-mcp-live.py)."""
    spec = importlib.util.spec_from_file_location("ui_mcp_live", Path(__file__).with_name("ui-mcp-live.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


LIVE = load_live()
check = LIVE.check


def run_checks(bridge):
    names = {tool["name"] for tool in bridge.request("tools/list")["result"]["tools"]}
    expected = LIVE.LIVE_TOOLS - {"ui_click", "ui_type", "ui_dialog"}
    check(names == expected, "Live catalog without a folder: missing " + repr(sorted(expected - names))
          + "; unexpected " + repr(sorted(names - expected)))
    print("ok   the live catalog without a folder for designs")

    # The design may still be computing.
    deadline = time.monotonic() + LIVE.TIMEOUT
    while True:
        opened = bridge.tool("document_list", {})["documents"][0]
        if opened.get("editable"):
            break
        check(time.monotonic() < deadline, "The design did not become editable: " + repr(opened))
        time.sleep(0.1)
    document = opened["document"]

    def bodies(uid):
        listed = bridge.tool("model_query", {"document": document, "query": {"query": "bodies"}})["result"]
        return [body for body in listed if body["uid"] == uid]

    data = base64.b64encode(LIVE.TETRAHEDRON_STL.encode("ascii")).decode("ascii")
    imported = bridge.tool("model_import", {"document": document, "data": data, "filename": "inline-part.stl"})
    made = imported["result"]["bodies"]
    check(len(made) == 1 and made[0]["kind"] == "mesh" and imported["filename"] == "inline-part.stl",
          "model_import inline: " + repr(imported)[:2000])
    listed = bodies(made[0]["uid"])
    check(len(listed) == 1 and listed[0].get("mesh"), "model_query's mesh body: " + repr(listed))
    undo = bridge.tool("ui_state", {})["undo"]
    check(undo.endswith(" (agent)") and "inline-part.stl" in undo, "model_import's undo text: " + repr(undo))
    bridge.tool("model_command", {"document": document, "command": {"cmd": "undo"}})
    check(not bodies(made[0]["uid"]), "undo did not take the import out")
    print("ok   model_import of an STL sent inline, without a folder for designs, then undo")

    # F5 after the sketch is rolled back while it is edited (mitcad#750).
    edited = bridge.tool("ui_command", {"document": document, "edit": "F4"})
    check(edited["mode"] == "sketch" and edited["sketch"] == "F4", "Sketch F4 was not opened: " + repr(edited))
    refused = bridge.tool("model_export", {"document": document, "path": "edited.stl", "format": "stl"}, error=True)
    check("Finish the sketch" in refused["error"], "model_export with a sketch open: " + repr(refused))
    bridge.tool("ui_command", {"document": document, "finish": "cancel"})
    print("ok   model_export waits for the sketch")


def main(argv):
    if len(argv) == 4 and argv[1] == "--make-design":
        print(LIVE.make_design(argv[2], argv[3]))
        return 0
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    cli, design = argv[1], Path(argv[2]).resolve()
    bridge = None
    try:
        LIVE.wait_for_listener(cli, dict(os.environ))
        bridge = LIVE.Bridge(cli, dict(os.environ), design.parent / "no-folder-bridge.stderr.log")
        bridge.initialize()
        run_checks(bridge)
        bridge.finish()
        print("PASS: live MCP without a folder for designs")
        return 0
    except Exception as error:  # noqa: BLE001 - the test reports any failure
        print("FAIL: live MCP without a folder: " + str(error), file=sys.stderr)
        return 1
    finally:
        if bridge is not None:
            bridge.stop()


if __name__ == "__main__":
    sys.exit(main(sys.argv))

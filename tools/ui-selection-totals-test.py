# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/framework/Selection.cpp app/framework/SelectionTotals.cpp
# check-all sources: app/framework/SelectionCardFields.cpp app/view/ViewController.cpp core/model-api/src/analysis.rs
"""The selection card's totals, Mass and Material (mitcad#4624), in both Qt layouts, through MCP.

MitCad Cloud feedback report 1821: two edges of 2743 mm and 2993 mm
selected outside a command show Total length 5736 mm. Run as the other
selection-card tests (cmake/ui-tests/shared/ui-selection-totals.cmake; Linux under Xvfb):
  python3 ui-selection-totals-test.py <app> <cli> <output> [qt-bin]
The TestDriver reads the visible selection card and checks its plain text.

1. The default lines (Component, Body, Area, Volume and totals): the two
   rims (Total length 5736 mm, 225.827 in in an inch design), all twelve
   edges of a 30 x 20 x 10 mm box (Total length 240 mm past the card's
   eight blocks), its six faces (Total area 2200 mm²), a face with its
   body (no total of the two), two bodies (their area and volume) and a
   component picked with its own body (the body once: 6000 mm³, not
   12000), and no Mass or Material line. The inch design comes with the
   rims still selected.
2. Mass and Material shown, Area and Volume hidden, as saved settings read
   at the start: a body's Mass and its material, a component of two
   materials (Mixed) with its bodies' mass, two bodies' Total mass, the
   component with one of its bodies (each body once), the material changed
   and undone with the body still selected (the card asks again), and no
   Area or Volume line.
"""

import importlib.util
import math
import os
from pathlib import Path
import sys
import tempfile

# python3 -I (the Linux wrappers) leaves this script's folder off the
# path; ui_macos_lock lives beside it.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ui_macos_lock import gui_lock, headless_executable
from ui_own_folders import own_folders


def support_module():
    spec = importlib.util.spec_from_file_location(
        "selection_mcp_support", Path(__file__).with_name("ui-macos-mcp-test.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


MCP = support_module()

# The card's lines as Preferences › Display › Selection card saves them.
MASS_AND_MATERIAL = ("[view]\nselectionCard\\area=false\nselectionCard\\volume=false\n"
                     "selectionCard\\mass=true\nselectionCard\\material=true\n")


def box(corner):
    return {"cmd": "add_feature", "def": {
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": corner, "length": 30, "width": 20, "height": 10,
        "operation": "new_body"}}


def run(app, cli, out, qt_bin):
    with gui_lock() as gui_options:
        for chrome in ("docked", "floating"):
            _run_case(app, cli, out, qt_bin, gui_options, chrome, "totals")
            _run_case(app, cli, out, qt_bin, gui_options, chrome, "mass")


def _run_case(app, cli, out, qt_bin, gui_options, chrome, part):
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=chrome + "-" + part + "-", dir=out) as directory:
        work = Path(directory)
        env = dict(os.environ)
        env.pop("MITCAD_TEST_INPUT", None)
        for key, folder in (("MITCAD_SETTINGS_DIR", "settings"), ("MITCAD_AUTOSAVE_DIR", "autosave"),
                            ("MITCAD_PROJECTS_DIR", "projects"), ("MITCAD_THUMBNAIL_DIR", "thumbnails"),
                            ("MITCAD_CRASH_DIR", "crashes"), ("MITCAD_MCP_DISCOVERY_DIR", "discovery")):
            env[key] = str(work / folder)
        own_folders(env, work, out)
        env.update(MITCAD_RESULT_STORE="off", MITCAD_START_PAGE="0", MITCAD_NEW_DESIGN_VIEW="0",
                   MITCAD_LANGUAGE="en", MITCAD_NO_UPDATE_CHECK="1", QT_FORCE_STDERR_LOGGING="1",
                   MITCAD_SELECTION_WORK=str(work))
        if qt_bin:
            env["PATH"] = qt_bin + os.pathsep + env.get("PATH", "")
        if part == "mass":
            # Saved before the start, read by it as after a restart; the
            # organization's folder on Linux and Windows, its domain's on macOS.
            for organization in ("Mitcad", "mitcad.org"):
                folder = work / "settings" / organization
                folder.mkdir(parents=True, exist_ok=True)
                (folder / "Mitcad.ini").write_text(MASS_AND_MATERIAL, encoding="utf-8")
        if part == "totals":
            cases = [
                ("rims", r"(?s)Total length: 5736 mm"),
                ("rims-inches", r"(?s)Total length: 225\.827 in"),
                ("box-edges", r"(?s)Total length: 240 mm.*Showing the first 8 items"),
                ("box-faces", r"(?s)Total area: 2200 mm²"),
                ("face-and-body", r"(?s)\A(?!.*Total).*Area:.*Volume:"),
                ("bodies", r"(?s)Total area: [0-9][^\n]* mm²\nTotal volume: [0-9][^\n]* mm³"),
                ("component-and-body", r"(?s)\A(?!.*Mass:)(?!.*Material:).*Total area: 2200 mm²\nTotal volume: 6000 mm³"),
            ]
        else:
            cases = [
                ("body", r"(?s)\A(?!.*Area:)(?!.*Volume:).*Mass: 0\.016 kg\nMaterial: Alumin"),
                ("component", r"(?s)Mass: 0\.063 kg\nMaterial: Mixed"),
                ("bodies", r"(?s)\A(?!.*Total volume)(?!.*Total area).*Total mass: 0\.03[0-9]* kg"),
                ("component-and-body", r"(?s)Total mass: 0\.06[0-9]* kg"),
                ("edited", r"(?s)Mass: 0\.047 kg\nMaterial: Steel"),
                ("undone", r"(?s)Mass: 0\.016 kg\nMaterial: Alumin"),
            ]
        script = "expect-ever 'View area'\n"
        script += "expect-file '${MITCAD_SELECTION_WORK}/framed' 60\nwait-idle 30\n"
        # The log has ordinary spaces where the card's masses have nonbreaking
        # ones (mitcad#7582).
        logged = {} if part == "totals" else {
            "body": "^Idle card measurements: .*Mass: 0[.]016 kg ",
            "bodies": "^Idle card totals: .*Total mass: 0[.]03[0-9]* kg",
        }
        for name, expected in cases:
            script += "expect-file '${MITCAD_SELECTION_WORK}/" + name + "' 60\n"
            script += "expect-selection-info '" + expected + "'\n"
            if name in logged:
                script += "wait-log '" + logged[name] + "' 10\n"
        script += "expect-file '${MITCAD_SELECTION_WORK}/finish' 60\nquit\n"
        step_count = len(script.splitlines())
        executable = headless_executable(app, work, env)
        name = chrome + "-" + part
        gui = MCP.Gui(executable, env, out, name, script, "qt", ["--chrome=" + chrome], gui_options=gui_options)
        bridge = None
        try:
            discovery = Path(env["MITCAD_MCP_DISCOVERY_DIR"])
            # As long as the script's own steps wait: the first UI test on a
            # test node reads the newly linked application over the network,
            # and a run there can stand still for about 30 s
            # (docs/development.md); the shared 20 s ended such a start.
            MCP.wait_for(lambda: discovery.exists() and bool(list(discovery.glob("*.json"))),
                         "selection GUI endpoint", gui, timeout=60)
            bridge = MCP.Bridge(cli, env, out, name + "-bridge")
            bridge.initialize()
            document = bridge.tool("document_list", {})["documents"][0]["document"]

            def command(value):
                bridge.tool("model_command", {"document": document, "command": value})

            def query(value):
                return bridge.tool("model_query", {"document": document, "query": value})["result"]

            def new_body(value):
                previous = {body["uid"] for body in query({"query": "bodies"})}
                command(value)
                return next(body["uid"] for body in query({"query": "bodies"}) if body["uid"] not in previous)

            def edges(body, occurrence=""):
                return [{"kind": "edge", "owner": body, "name": row["name"], "occurrence": occurrence}
                        for row in query({"query": "edges", "body": body})]

            def faces(body):
                return [{"kind": "face", "owner": body, "name": row["names"][0], "occurrence": ""}
                        for row in query({"query": "faces", "body": body})]

            def body_item(body, occurrence=""):
                return {"kind": "body", "owner": body, "occurrence": occurrence}

            # A fresh GUI document has an active Component1 occurrence: the
            # root's bodies are made in C0.
            command({"cmd": "activate_component", "component": "C0"})
            plate = new_body(box([0, 0]))

            def holder(name, materials):
                # A component of its own with a box per material, placed
                # once; its occurrence and its bodies.
                command({"cmd": "create_component", "name": name})
                made = []
                for index, material in enumerate(materials):
                    made.append(new_body(box([0, 40 * index])))
                    if material:
                        command({"cmd": "set_body_material", "uid": made[-1], "material": material})
                command({"cmd": "activate_component", "component": "C0"})
                row = next(row for row in query({"query": "components"})["occurrences"]
                           if row["name"] == name + ":1")
                return row, made

            if part == "totals":
                # The two rims of the report: circles of 2743 mm and 2993 mm.
                rims = []
                for length, center in ((2743.0, [0, 3000]), (2993.0, [4000, 3000])):
                    cylinder = new_body({"cmd": "add_feature", "def": {
                        "type": "cylinder", "plane": "xy", "center": center,
                        "diameter": length / math.pi, "height": 10, "operation": "new_body"}})
                    rims.append(next(edge for edge, row in zip(edges(cylinder),
                                                               query({"query": "edges", "body": cylinder}))
                                     if row["curve"] == "circle"))
                    last_cylinder = cylinder
                row, inside = holder("Holder", [None])
                component = {"kind": "component", "owner": row["component"], "occurrence": row["uid"]}
                steps = [
                    ("rims", [], rims),
                    ("rims-inches", [{"cmd": "set_units", "length": "in"}], rims),
                    ("box-edges", [{"cmd": "set_units", "length": "mm"}], edges(plate)),
                    ("box-faces", [], faces(plate)),
                    ("face-and-body", [], [faces(plate)[0], body_item(plate)]),
                    ("bodies", [], [body_item(plate), body_item(last_cylinder)]),
                    ("component-and-body", [], [component, body_item(inside[0], row["uid"])]),
                ]
            else:
                command({"cmd": "set_body_material", "uid": plate, "material": "aluminum"})
                row, inside = holder("Pair", ["aluminum", "steel"])
                component = {"kind": "component", "owner": row["component"], "occurrence": row["uid"]}
                steps = [
                    ("body", [], [body_item(plate)]),
                    ("component", [], [component]),
                    ("bodies", [], [body_item(plate), body_item(inside[0], row["uid"])]),
                    ("component-and-body", [], [component, body_item(inside[1], row["uid"])]),
                    ("edited", [{"cmd": "set_body_material", "uid": plate, "material": "steel"}],
                     [body_item(plate)]),
                    ("undone", [{"cmd": "undo"}], [body_item(plate)]),
                ]
            # view.* MCP replies wait for the camera animation to end.
            bridge.tool("ui_command", {"document": document, "id": "view.fit"})
            (work / "framed").touch()
            # What is selected already is not selected again after the design
            # changed: the card has to follow the change by itself.
            held = None

            def select(items):
                nonlocal held
                if items != held:
                    bridge.tool("ui_select", {"document": document, "items": items})
                    held = items

            for index, (step, commands, selected) in enumerate(steps):
                if step == "edited":
                    # The body is selected before the design changes.
                    select(selected)
                for value in commands:
                    command(value)
                select(selected)
                (work / step).touch()
                following = steps[index + 1][0] if index + 1 < len(steps) else "finish"
                marker = ": expect-file '${MITCAD_SELECTION_WORK}/" + following + "'"
                MCP.wait_for(lambda: marker in gui.log_text(), name + " " + step + " checked", gui)
            bridge.finish()
            (work / "finish").touch()
            gui.process.wait(timeout=30)
            completed = "TestDriver: quit (%d of %d steps)" % (step_count, step_count)
            MCP.check(gui.process.returncode == 0 and completed in gui.log_text()
                      and "TestDriver: FAIL" not in gui.log_text(), gui.log_text())
            print("PASS:", chrome, part)
        finally:
            if bridge is not None:
                bridge.stop()
            gui.stop()


if __name__ == "__main__":
    if len(sys.argv) not in (4, 5):
        raise SystemExit("usage: ui-selection-totals-test.py <app> <cli> <output> [qt-bin]")
    run(str(Path(sys.argv[1]).resolve()), str(Path(sys.argv[2]).resolve()),
        Path(sys.argv[3]).resolve(), sys.argv[4] if len(sys.argv) == 5 else "")

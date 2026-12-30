# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/StepAnnotations.cpp app/files/MainWindowFiles.cpp
# check-all sources: app/view/AnnotationsWindow.cpp geometry/io core/model-api/src/step_annotations.rs tools/cli
"""The annotations of STEP AP242 files (mitcad#7236) through File > Export
and File > Import, on a block with a dimension, a datum, a feature control
frame, a note that is hidden and a dimension to an origin plane:

1. the Export dialog in the light theme: Include annotations is off and
   disabled for AP214, its tooltip saying why, and on for AP242; the file is
   written with the hidden note too;
2. the import of a file whose dimension was changed by hand, first with
   Bodies Only, then with Include Annotations: three annotations, the value
   the geometry does not have kept and marked in the Annotations window, and
   the Import Report with it and with the picture that has no data;
3. both dialogs once more in the dark theme.

The pictures stay in the output folder.

Usage: ui-step-annotations-test.py <app> <cli> <output folder> [<Qt's bin>]
       ui-step-annotations-test.py prepare <cli> <output folder>
       ui-step-annotations-test.py verify <output folder>
"""
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile

from ui_design_locks import fresh_folder
from ui_own_folders import own_folders

REGION = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
TOP = {"body": "F2.b0", "face": f"F2:end({REGION})"}
BOTTOM = {"body": "F2.b0", "face": f"F2:start({REGION})"}
AP214 = "STEP AP214 (*.step)"
AP242 = "STEP AP242 (*.step)"
PICTURES = [f"{name}-{theme}.png" for name in ("export", "question", "report", "view") for theme in ("light", "dark")]


def design(directory):
    """The block of 40 x 30 x 20 mm with its annotations, exported."""
    return [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
        {"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": "F1", "region": REGION}],
            "extent": {"type": "distance", "distance": "20 mm"}, "operation": "new_body"}},
        {"cmd": "add_annotation", "name": "Height", "a": TOP, "b": BOTTOM,
         "tolerance": {"type": "deviations", "upper": 0.2, "lower": -0.1}},
        {"cmd": "add_annotation", "a": BOTTOM, "letter": "A"},
        {"cmd": "add_annotation", "name": "Parallel", "a": TOP,
         "frame": {"characteristic": "parallelism", "value": 0.05, "datums": ["A"]}},
        {"cmd": "add_annotation", "name": "Edges", "a": TOP, "text": "Deburr all edges"},
        {"cmd": "edit_annotation", "name": "Edges", "visible": False},
        {"cmd": "add_annotation", "name": "Above", "a": TOP, "b": {"datum": "xy"}},
        {"cmd": "export", "path": str(directory / "written.step"), "format": "step", "schema": "ap242"},
    ]


def with_another_height(text):
    """The file with 20.25 mm as the Height's value, as a person would edit
    it: its geometry stays 20 mm high."""
    changed, count = re.subn(r"(LENGTH_MEASURE\(\s*)(?:20\.0*|19\.9999\d*|20\.0000\d*)(\s*\)[^;]*?'nominal value')",
                             r"\g<1>20.25\g<2>", text)
    if count != 1:
        raise RuntimeError(f"{count} nominal values of 20 mm in the file instead of one")
    return changed


def prepare(cli, directory, environment=None):
    """The design, the file to import and the driver's steps."""
    fresh_folder(directory)
    # An earlier run's results: Export would ask whether to replace its file,
    # and its pictures would stand for this run's.
    for name in ["out.step", "annotations-light.png"] + PICTURES:
        (directory / name).unlink(missing_ok=True)
    fixture = directory / "design.json"
    fixture.write_text(json.dumps(design(directory)), encoding="utf-8")
    with (directory / "setup.log").open("wb") as log:
        subprocess.run([cli, "run", str(fixture), "--save", str(directory / "design.mitcad")], check=True,
                       env=environment, stdout=log, stderr=subprocess.STDOUT, timeout=60)
    written = (directory / "written.step").read_text(encoding="utf-8")
    (directory / "given.step").write_text(with_another_height(written), encoding="utf-8")
    (directory / "step-annotations.mitcad-ui").write_text(workflow(directory), encoding="utf-8")


def workflow(directory):
    """The in-process test driver's steps (MITCAD_TEST_INPUT)."""
    quote = lambda name: shlex.quote((directory / name).as_posix())
    # macOS message boxes expose the question instead of the window title.
    question = r"focus-dialog '^Import Annotations$|^given\.step has annotations as data\.' 20"

    def choose_file(name):
        return ["mark", "command file.import", "focus-dialog '^Import$' 20", "key ctrl+a", "type " + quote(name),
                "sleep 300", "key Return"]

    export = ["mark", "command file.export", "focus-dialog '^Export$' 20"]
    ap242 = ["qt-choice exportType " + shlex.quote(AP242),
             "expect-widget-property exportAnnotations enabled true",
             "expect-widget-property exportAnnotations checked true"]
    lines = ["wait-idle", "expect-model-bodies 1 24000", "color-scheme light", "wait-idle"]
    # 1. The option by the file's schema; the file with the hidden note.
    lines += export + [
        "expect-log '^Export dialog annotations: 4 shown, 1 hidden$' 20",
        "key ctrl+a", "type " + quote("out.step"), "sleep 300",
        "qt-choice exportType " + shlex.quote(AP214),
        "expect-widget-property exportAnnotations enabled false",
        "expect-widget-property exportAnnotations checked false",
        "expect-widget-property exportAnnotations toolTip "
        "'STEP AP214 has no place for annotations; choose STEP AP242'",
        "expect-widget-property exportHiddenAnnotations enabled false"]
    lines += ap242 + [
        "expect-widget-property exportHiddenAnnotations enabled true",
        "expect-widget-property exportHiddenAnnotations checked false",
        "button '^Include hidden annotations$' exportHiddenAnnotations",
        "expect-texts-whole", "expect-dialog-appearance light",
        "screenshot-dialog " + quote("export-light.png"),
        "button '^OK$'", "focus-main",
        "expect-log '^Exported .*/out\\.step: step, .*4 annotation' 60",
        "expect-file " + quote("out.step"),
        # 2. The edited file into a new design: the bodies alone, taken
        # back, then with its annotations. New Design asks for the preset in
        # the test's fresh profile.
        "mark", "command file.new_design",
        "focus-dialog '^(New Design|Choose a design preset[.])$' 20",
        "button '^Hybrid$' newDesignPresetHybrid", "focus-main",
        "expect-log '^New document' 30", "wait-idle", "capture-undo-depth before"]
    lines += choose_file("given.step") + [
        question, "button '^Bodies Only$'", "focus-main",
        "expect-log '^Import Annotations: bodies only$' 20",
        "expect-log '^Imported given\\.step as ' 60", "wait-idle",
        "expect-no-log '^Import report annotations:'",
        "expect-model-bodies 1 24000", "expect-undo-depth ${before} 1",
        "key ctrl+z", "expect-log '^Undo: Import given\\.step' 20", "wait-idle"]
    lines += choose_file("given.step") + [
        question, "expect-texts-whole", "screenshot-dialog " + quote("question-light.png"),
        "button '^Include Annotations$'",
        "expect-log '^Import report annotations: given\\.step: 3 in, 0 as notes, 1 disagree, 0 left out, "
        "2 remarks$' 60",
        "focus-dialog '^Import Report$' 20",
        "expect-widget-property annotationReport windowTitle 'Import Report'",
        "expect-dialog-fits", "expect-texts-whole",
        "screenshot-dialog " + quote("report-light.png"),
        "key Escape", "expect-dialog-gone '^Import Report$'", "focus-main",
        "expect-log '^Imported given\\.step as .*3 annotation\\(s\\)' 20",
        # One undo step for the bodies and the annotations.
        "expect-model-bodies 1 24000", "expect-undo-depth ${before} 1",
        "expect-model-text '{\"query\": \"annotations\"}' name=Height.label.text '^20\\.25 \\+0\\.2/-0\\.1$'",
        "command view.home", "command view.fit", "wait-idle",
        "mark", "command view.annotations",
        "expect-log '^Annotations disagrees Height: the text gives 20\\.25, the geometry measures 20$' 20",
        "focus-dialog '^Annotations' 20", "screenshot-dialog " + quote("annotations-light.png"),
        "key Escape", "focus-main", "wait-idle", "screenshot " + quote("view-light.png")]
    # 3. In the dark theme; the file goes into a component of its own.
    lines += ["color-scheme dark", "wait-idle", "expect-view-background dark",
              "screenshot " + quote("view-dark.png")]
    lines += export + ap242 + [
        "expect-dialog-appearance dark", "expect-texts-whole", "screenshot-dialog " + quote("export-dark.png"),
        "key Escape", "expect-dialog-gone '^Export$'", "focus-main"]
    lines += choose_file("given.step") + [
        r"focus-dialog '^Where to Import$|^Import given\.step into a new component named given, "
        r"or into the active component\?$' 20",
        "button '^New Component$'", question,
        "expect-dialog-appearance dark", "expect-texts-whole",
        "screenshot-dialog " + quote("question-dark.png"),
        "button '^Include Annotations$'", "focus-dialog '^Import Report$' 60",
        "expect-dialog-appearance dark", "expect-texts-whole",
        "screenshot-dialog " + quote("report-dark.png"), "key Escape", "focus-main",
        "expect-log '^Imported given\\.step as .*3 annotation\\(s\\)' 20",
        "expect-never 'Could not export|Could not import'", "quit"]
    return "\n".join(lines) + "\n"


def verify(directory):
    """The exported file: the four annotations as data, the fifth, on an
    origin plane, as a picture only."""
    directory = Path(directory)
    text = (directory / "out.step").read_text(encoding="utf-8")
    for entity, number in (("DIMENSIONAL_LOCATION", 1), ("DATUM_FEATURE", 1), ("DRAUGHTING_CALLOUT", 5)):
        found = len(re.findall(rf"= {entity}\(", text))
        if found != number:
            raise RuntimeError(f"{found} {entity} in the file instead of {number}")
    if "PARALLELISM_TOLERANCE" not in text or "Deburr all edges" not in text:
        raise RuntimeError("the frame or the hidden note is not in the file")
    missing = [name for name in PICTURES if not (directory / name).is_file()]
    if missing:
        raise RuntimeError("no picture " + ", ".join(missing))


def run(app, cli, directory, qt_bin=None):
    directory = Path(directory).resolve()
    environment = dict(os.environ)
    if qt_bin:
        environment["PATH"] = qt_bin + os.pathsep + environment.get("PATH", "")
    prepare(cli, directory, environment)
    with tempfile.TemporaryDirectory(prefix="settings-", dir=directory) as temporary:
        for variable in ("SETTINGS", "AUTOSAVE", "PROJECTS", "THUMBNAIL", "CRASH"):
            environment["MITCAD_" + variable + "_DIR"] = str(Path(temporary) / variable.lower())
        own_folders(environment, temporary, directory)
        environment.update(MITCAD_TEST_INPUT=str(directory / "step-annotations.mitcad-ui"),
                           MITCAD_RESULT_STORE="off", MITCAD_START_PAGE="0", MITCAD_NEW_DESIGN_VIEW="0",
                           MITCAD_LANGUAGE="en", MITCAD_NO_UPDATE_CHECK="1", QT_FORCE_STDERR_LOGGING="1")
        if sys.platform.startswith("linux"):
            # The GTK platform theme gives both schemes; the generic one
            # ignores the steps' color-scheme. So does the GTK one in the
            # caller's desktop session (mitcad#2404), so none is passed on,
            # nor its session bus, as in ui-test-lib.sh.
            environment["QT_QPA_PLATFORMTHEME"] = "gtk3"
            for name in ("GTK_THEME", "MITCAD_TEST_COLOR_SCHEME", "XDG_CURRENT_DESKTOP",
                         "GNOME_DESKTOP_SESSION_ID", "DESKTOP_SESSION", "KDE_FULL_SESSION", "WAYLAND_DISPLAY"):
                environment.pop(name, None)
            environment["DBUS_SESSION_BUS_ADDRESS"] = "unix:path=/nonexistent/mitcad-ui-test-bus"
        log_path = directory / "step-annotations.log"
        with log_path.open("wb") as log:
            result = subprocess.run([app, "--ui=qt", "--no-native-dialogs", "--no-recovery", "--no-mcp",
                                     "--open", str(directory / "design.mitcad")],
                                    env=environment, stdout=log, stderr=subprocess.STDOUT, timeout=210)
        text = log_path.read_text(encoding="utf-8", errors="replace")
        if (result.returncode or any(line.startswith("TestDriver: FAIL") for line in text.splitlines())
                or "TestDriver: quit" not in text):
            raise RuntimeError("the STEP annotations' UI workflow failed: " + str(log_path))
    verify(directory)
    print("PASS: annotations out to a STEP AP242 file and in from one, with the option by schema, the report "
          "and both themes")


if __name__ == "__main__":
    if sys.argv[1] == "prepare":
        prepare(sys.argv[2], Path(sys.argv[3]).resolve())
    elif sys.argv[1] == "verify":
        verify(sys.argv[2])
    else:
        run(*sys.argv[1:])

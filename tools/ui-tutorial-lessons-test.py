#!/usr/bin/env python3
# check-all sources: docs/examples/tutorials app/tutorials app/webbrowser app/drawings app/projects
# SPDX-License-Identifier: MIT
"""MitCad's lessons of the example tutorials repository (docs/examples/tutorials,
mitcad#5930, mitcad#6104): Drafting, Drawing, Bottom up and Hybrid.

Without `walk`, the start of each lesson from its own card in Help >
Tutorials..., in both layouts, Floating and Docked:

- every lesson listed, not started, and started in a design of its own; its
  page loaded with the bridge, ready, at its first part with its progress
  recorded (step 1 of its parts);
- Drafting: Begin, then its first guide step (the workspace selector), its
  drawing made as the page tells, and the lesson's pane kept beside the
  drawing (mitcad#7743): on the sheet, the Model tab, back on the sheet and
  on a second one, in a narrow window, and in Design once the drawing is
  closed, the page never loaded again and going on at its next part; once
  left, no pane beside the drawing opened again, wide or narrow;
- Drawing: Begin, then Open the bracket: its starting design
  (bracket.mitcad) opened in the lesson's window, its solid read by the
  page, then the Create Drawing part's first guide step; left there and
  continued from its card in the design it was left in, the page offering
  that part, which is then shown;
- Bottom up: Begin, then the assembly's checkpoint shown;
- Hybrid: Begin, then the design's checkpoint answering in words that the
  design is not saved to a project yet, passed with Go on anyway, then New
  Component's guide step shown.

With `walk <lesson>`, that lesson followed to its last part, Finish, in the
Floating layout only: the commands, typed values and names its page tells
(tools/ui_tutorial_lesson_walks.py), and its results:

- drafting-2d: the plate, its holes, center lines and dimensions; Sheet1 at
  1:1, Sheet2 at 1:2; the PDF with both pages;
- drawing-part: the bracket's four views and five dimensions; after d1 = 80
  the 60 reads 80 and the hole's 45 stays; the PDF of the sheet;
- assembly-bottom-up: three designs in a project; after Update Link the
  linked pin is 40 mm and the copy 30 mm, both joined to the plate, also
  after the assembly is closed and opened again; the Browser's rows;
- assembly-hybrid: one design with Plate and two Pins, both 40 mm and
  joined, also after the design is closed and opened again; the Browser's
  rows.

Usage:
  ui-tutorial-lessons-test.py [walk <lesson>] <mitcad> <mitcad-cli> <directory> [<Qt bin>]
                              [<browser component>] [<example>]

The helpers (the environment, a run of the application, git) are
tools/ui-tutorials-test.py's. The test's many small files (the source, the
fetched library, the installed tutorials, the browser's profile, the
application's settings, the projects a lesson makes) are in a temporary folder
on Linux (small_files); <directory> keeps the script, the log, the PDF a
lesson saves and, of a walk that failed, its projects.
"""
import contextlib
import importlib.util
import json
from pathlib import Path
import shutil
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def _module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


base = _module("ui_tutorials_test", HERE / "ui-tutorials-test.py")
walks = _module("ui_tutorial_lesson_walks", HERE / "ui_tutorial_lesson_walks.py")

# Each lesson's id and how many parts its page has (its progress's steps).
LESSONS = {
    "drafting-2d": 12,
    "drawing-part": 11,
    "assembly-bottom-up": 10,
    "assembly-hybrid": 10,
}

# The layout a lesson is followed to its end in.
WALK_LAYOUT = "floating"

# A walk's pacing of the test driver: a 10 ms tick, and after an input a
# settle of 50 ms (the drawing lessons, whose places stay) or 100 ms (the
# assemblies, whose Browser and timeline log their rows' places anew),
# instead of the driver's 50 and 250 ms. A walk is hundreds of steps, mostly
# short answers of the command line, and each waits for what the application
# logs, so the driver's own pauses were more than half of its time. The
# steps' times go into the run's log.
SETTLE_MS = {"drafting-2d": "50", "drawing-part": "50", "assembly-bottom-up": "100", "assembly-hybrid": "100"}


@contextlib.contextmanager
def small_files(directory):
    """The folder of the files no one reads after the run, some 600 small
    ones: the source and each run's own (run_folder). On Linux a temporary
    folder of the test's own, removed after it:
    the test cluster's nodes reach the build tree over the network, where
    making these files, and removing the earlier run's, took up to a quarter
    of the drawing lesson's time and varied with the network's load
    (mitcad#7504), and where each version of an assembly lesson's project
    waited for the file server's disks (mitcad#7810). Elsewhere `directory`,
    a local disk's, as before."""
    if not sys.platform.startswith("linux"):
        yield Path(directory).resolve()
        return
    folder = Path(tempfile.mkdtemp(prefix="mitcad-tutorial-lessons-")).resolve()
    try:
        yield folder
    finally:
        # A browser process that is still ending may write into its profile;
        # the test runner removes the test's temporary folder in any case.
        shutil.rmtree(folder, ignore_errors=True)


def run_folder(files, run_):
    """One run's own folder in `files`, run_app's `files`: its cache,
    installed tutorials, browser profile, settings and recovery files, and a
    walk's projects."""
    folder = files / run_
    folder.mkdir(exist_ok=True)
    return folder


def prepare(directory, files, example=None, runs=base.LAYOUTS):
    """The example repository as the source, in `files` (every tutorial's
    min_mitcad lowered: a development build has the version of
    CMakeLists.txt), and a folder in `directory` for each of `runs`, after
    what an earlier run left is removed. Returns the source's address and
    the lessons' manifests."""
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ["course", "source.git"] + list(runs) + [run_ + ".mitcad-ui" for run_ in runs]:
        base.remove(directory / name)
    example = Path(example).resolve() if example else base.EXAMPLE
    course = files / "course"
    shutil.copytree(example, course)
    # The drawing lesson's bracket: the public tree keeps design files only
    # in the test folders, so while the example has no copy of its own the
    # test supplies the same design (tools/cli/tests/v1_boss.mitcad).
    bracket = course / "tutorials" / "drawing-part" / "designs" / "bracket.mitcad"
    if not bracket.is_file():
        bracket.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(HERE / "cli" / "tests" / "v1_boss.mitcad", bracket)
    manifests = {}
    for path in sorted((course / "tutorials").glob("*/tutorial.json")):
        manifest = json.loads(path.read_text(encoding="utf-8"))
        manifest["min_mitcad"] = "0.1.0"
        path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        manifests[manifest["id"]] = manifest
    missing = [lesson for lesson in LESSONS if lesson not in manifests]
    if missing:
        raise RuntimeError("the example has no lesson %s" % ", ".join(missing))
    base.git(course, "init", "-q")
    base.git(course, "add", "-A")
    base.git(course, "commit", "-q", "-m", "The example tutorials")
    source = files / "source.git"
    base.git(files, "clone", "-q", "--bare", str(course), str(source))
    for run_ in runs:
        (directory / run_).mkdir()
    return directory, source.as_posix(), manifests


def listed(lesson, manifest, words):
    return "'^Tutorials: listed %s \\(%s\\) from .*: %s$'" % (lesson, base.re_text(manifest["title"]), words)


says = walks.says
item_shown = walks.item_shown
click = walks.click


def tutorials_list():
    return [
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
    ]


def source_listed(source, manifests, lessons):
    """The example as the only source, its `lessons` listed, not started."""
    lines = ["set-setting tutorials/sources '%s'" % json.dumps([source])] + tutorials_list() + [
        "expect-log '^Library fetched: tutorials Example tutorials \\(\\) from ' 60",
    ]
    lines += ["expect-log %s 30" % listed(lesson, manifests[lesson], "not started") for lesson in lessons]
    return lines + ["wait-idle"]


def started(lesson, manifest, how="start"):
    """The tutorials list shown, the lesson's card's action pressed, and its
    page ready at its first part (Start) or offering to continue
    (Continue)."""
    return tutorials_list() + opened(lesson, manifest, how)


def opened(lesson, manifest, how="start"):
    """The lesson's card's action pressed in the tutorials list shown, and
    its page ready, at its first part after Start."""
    button = "Start" if how == "start" else "Continue"
    lines = [
        "wait-idle",
        "button '^%s$' tutorialStart_%s" % (button, lesson),
        "expect-log '^Tutorials: chosen %s \\(%s\\)$' 20" % (lesson, how),
        "expect-log '^Tutorial: opened %s ' 30" % base.re_text(manifest["title"]),
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/%s/index\\.html \\(bridge: yes\\)$' 90" % lesson,
        says("ready %s$" % lesson),
    ]
    if how == "start":
        lines += [
            says("part 1 of %d intro$" % LESSONS[lesson]),
            "expect-log '^Tutorial: progress %s: in progress \\(step 1 of %d\\)$' 30" % (lesson, LESSONS[lesson]),
            item_shown("intro.1"),
        ]
    return lines + ["wait-idle"]


def leave():
    return ["mark", "command help.leave_tutorial", "expect-log '^Tutorial: pane closed$' 20", "wait-idle"]


def lesson_beside_drawing():
    """The lesson's pane in sight, its page the same one, and the drawing's
    bar (its sheets' tabs) not under it."""
    return [
        "wait-idle",
        "expect-widget-property tutorialDock visible true",
        "expect-widget-property tutorialPage visible true",
        "expect-widget-property tutorialLeave visible true",
        "expect-widget-property drawingSheets visible true",
        "expect-widgets-disjoint tutorialDock drawingBar",
        "expect-no-log '^Tutorial page loaded'",
    ]


def drafting_in_its_drawing():
    """From the Drafting lesson's Begin to its fourth part, through the
    drawing it makes and back to Design; then left, and the drawing opened
    again without it (mitcad#7743)."""
    lines = walks.create_drawing() + ["mark", "key Escape", "wait-log '^Drawing tool: selection'"]
    lines += lesson_beside_drawing()
    lines += walks.done("blank", 3, walks.part(3, 12, "model-tab"), walks.shown("model"))
    lines += ["wait-idle", "mark", "click-logged '^Drawing Model tab at '",
              "wait-log '^Drawing model space shown: D1'", says("done model$")] + lesson_beside_drawing()
    lines += ["mark", "click-logged '^Drawing Sheet tab 1 at '",
              "wait-log '^Drawing model space left for sheet 1$'"] + lesson_beside_drawing()
    lines += ["mark", "click-logged '^Drawing Add Sheet at '",
              "wait-log '^Drawing sheet dialog opened'", "focus-dialog '^Add Sheet$'", "button '^OK$'", "focus-main",
              "wait-log '^Drawing sheet tabs: Sheet1 [|] Sheet2; current 2 Sheet2; '"] + lesson_beside_drawing()
    lines += ["mark", "fit-main-frame 820 760 least"] + lesson_beside_drawing()
    # Design again: the lesson goes on where it was.
    lines += ["mark", "command drawing.close", "wait-log '^Drawing closed'", "wait-idle",
              "expect-widget-property tutorialDock visible true",
              "expect-no-log '^Tutorial page loaded'"]
    lines += click("Continue", "model-tab.2") + [walks.part(4, 12, "units")] + leave()
    lines += ["expect-widget-property tutorialDock visible false"]
    # Without a lesson.
    lines += ["window-resize 1280 860", "wait-idle", "mark",
              "dblclick-logged '^Browser Root/Drawings/Drawing1 at '",
              "wait-log '^Drawing opened: D1 Drawing1'", "wait-idle",
              "expect-widget-property drawingSheets visible true",
              "expect-widget-property tutorialDock visible false",
              "fit-main-frame 820 760 least", "wait-idle",
              "expect-widget-property tutorialDock visible false",
              "window-resize 1280 860", "wait-idle",
              "mark", "command drawing.close", "wait-log '^Drawing closed'", "wait-idle"]
    return lines


def workflow(source, manifests):
    """The start of every lesson."""
    lines = source_listed(source, manifests, LESSONS)

    # Drawing: the bracket opened in the lesson's window and read, then the
    # Create Drawing part; left, continued there from the card.
    lines += started("drawing-part", manifests["drawing-part"])
    lines += click("Begin") + [says("part 2 of 11 part$"), item_shown("part.1")]
    lines += click("Open the bracket") + [
        # The copy in tutorial-designs/<id> carries the time it was made:
        # bracket-<yyyyMMdd-hhmmss>.mitcad.
        "expect-log '^Tutorial: works in its starting design bracket(-[0-9]{8}-[0-9]{6})?\\.mitcad$' 60",
        says("bracket volume [1-9][0-9]*$", 60),
        says("opened designs/bracket\\.mitcad$", 60),
        says("part 3 of 11 create$"),
        "expect-log '^Tutorial: progress drawing-part: in progress \\(step 3 of 11\\)$' 30",
        "expect-log '^Guide: step selector started: ' 30",
    ] + leave()
    lines += tutorials_list() + [
        "expect-log %s 30" % listed("drawing-part", manifests["drawing-part"], "in progress \\(step 3 of 11\\)"),
    ]
    lines += opened("drawing-part", manifests["drawing-part"], how="continue") + [
        "expect-log '^Tutorial: continues in the design it was left in$' 30",
        says("offered to continue at 3, left at 3$"),
        "expect-no-log '^Guide: step [a-z-]+ started: '",
    ]
    lines += click("Continue at part 3") + [
        says("part 3 of 11 create$"),
        "expect-log '^Guide: step selector started: ' 30",
    ] + leave()

    # Bottom up: the assembly's checkpoint.
    lines += started("assembly-bottom-up", manifests["assembly-bottom-up"])
    lines += click("Begin") + [says("part 2 of 10 assembly$")] + leave()

    # Hybrid: a check answered in words, passed, then New Component's step.
    lines += started("assembly-hybrid", manifests["assembly-hybrid"])
    lines += click("Begin") + [says("part 2 of 10 design$"), item_shown("design.1")]
    lines += click("Done") + [
        says("check design\\.1 not yet: Save this design to a project as hybrid "),
    ]
    lines += click("Go on anyway") + [
        says("checkpoint design\\.1 passed by the learner$"),
        says("part 3 of 10 plate$"),
        "expect-log '^Guide: step new-plate started: target command solid\\.new_component' 30",
        says("step new-plate shown$"),
    ] + leave()

    # Drafting: the blank drawing's part, in its drawing. The last
    # one: its design is changed, and the next would start in another tab.
    lines += ["window-resize 1280 860"]
    lines += started("drafting-2d", manifests["drafting-2d"])
    lines += click("Begin") + [
        says("part 2 of 12 blank$"),
    ] + drafting_in_its_drawing()
    return "\n".join(lines + ["quit"]) + "\n"


def run(app, cli, directory, qt_bin=None, component=None, example=None):
    del cli  # the same arguments as the other UI tests; nothing to build here
    with small_files(directory) as files:
        directory, source, manifests = prepare(directory, files, example)
        script = workflow(source, manifests)
        for layout in base.LAYOUTS:
            (directory / (layout + ".mitcad-ui")).write_text(script, encoding="utf-8")
            base.run_app(app, directory / layout, layout, qt_bin, component,
                         script=directory / (layout + ".mitcad-ui"), arguments=("--chrome=" + layout,),
                         files=run_folder(files, layout))
    print("PASS: the example repository's lessons (Drafting, Drawing, Bottom up, Hybrid) listed and started "
          "from their cards in the Floating and the Docked layout; each page ready at its first part with its "
          "progress; their first guide steps shown; the drafting lesson's pane kept beside its drawing and back "
          "in Design; the drawing lesson's bracket opened and read, then continued "
          "from its card at the part it was left at; a checkpoint's check answered in words")


def walk_script(lesson, source, manifests, folder, projects):
    """The walk of one lesson, its PDF saved in `folder` and its projects in
    `projects`: its start as in workflow(), then every part to Finish."""
    steps = {
        "drafting-2d": lambda: walks.drafting_2d(folder.as_posix() + "/plate.pdf"),
        "drawing-part": lambda: walks.drawing_part(folder.as_posix() + "/bracket.pdf"),
        "assembly-bottom-up": lambda: walks.assembly_bottom_up(projects.as_posix()),
        "assembly-hybrid": lambda: walks.assembly_hybrid(projects.as_posix()),
    }[lesson]
    # A size of the window of its own: the places clicked on a sheet and in
    # the view do not depend on the display's.
    lines = ["window-resize 1500 940"] + source_listed(source, manifests, [lesson])
    lines += opened(lesson, manifests[lesson]) + steps()
    return "\n".join(lines + ["quit"]) + "\n"


def walk(lesson, app, cli, directory, qt_bin=None, component=None, example=None):
    del cli
    if lesson not in LESSONS:
        raise RuntimeError("no lesson %s: %s" % (lesson, ", ".join(LESSONS)))
    with small_files(directory) as files:
        directory, source, manifests = prepare(directory, files, example, runs=(WALK_LAYOUT,))
        folder = directory / WALK_LAYOUT
        work = run_folder(files, WALK_LAYOUT)
        projects = work / "projects"
        projects.mkdir()
        # Git without this computer's own configuration: the versions' author is
        # the one the lesson's New Project dialog is given.
        config = work / "gitconfig"
        config.write_text("", encoding="utf-8")
        script = directory / (WALK_LAYOUT + ".mitcad-ui")
        script.write_text(walk_script(lesson, source, manifests, folder, projects), encoding="utf-8")
        try:
            base.run_app(app, folder, WALK_LAYOUT, qt_bin, component, script=script,
                         arguments=("--chrome=" + WALK_LAYOUT,), files=work,
                         extra_environment={"MITCAD_PROJECTS_DIR": str(projects),
                                            "GIT_CONFIG_GLOBAL": str(config), "GIT_CONFIG_NOSYSTEM": "1",
                                            "MITCAD_TEST_STEP_MS": "10", "MITCAD_TEST_SETTLE_MS": SETTLE_MS[lesson],
                                            "MITCAD_TEST_STEP_TIMES": "1",
                                            # What takes the X server's focus: Qt closes
                                            # an open list when the application loses it.
                                            "MITCAD_LOG_X_FOCUS": "1",
                                            # The screen at a failed step, beside the log.
                                            "MITCAD_TEST_FAILURE_PICTURE": str(folder / "walk")})
        except RuntimeError:
            # What the lesson had saved until then, beside the log.
            if work != folder:
                with contextlib.suppress(OSError):
                    shutil.copytree(projects, folder / "projects")
            raise
    if lesson == "drafting-2d":
        walks.check_pdf(folder / "plate.pdf", 2, ("Plate", "PL-001", "ALL DIMENSIONS IN MM. SCALE 1:1"))
    elif lesson == "drawing-part":
        walks.check_pdf(folder / "bracket.pdf", 1, ("Bracket", "BR-001", "80", "45"), absent=("60",))
    print("PASS: the lesson %s followed from its card to its last part in the Floating layout, with the commands, "
          "values and names its page tells, and its results checked" % lesson)


if __name__ == "__main__":
    arguments = sys.argv[1:]
    mode = run
    if arguments[:1] == ["walk"]:
        mode = walk
        arguments = arguments[1:]
    if len(arguments) < (4 if mode is walk else 3):
        print(__doc__.strip(), file=sys.stderr)
        sys.exit(2)
    mode(*arguments)

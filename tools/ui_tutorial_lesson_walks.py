# SPDX-License-Identifier: MIT
"""The lessons of the example tutorials repository followed to their last
part (mitcad#6104): the input script of each lesson's walk, for
tools/ui-tutorial-lessons-test.py's walk mode, and what its PDF must hold.

A walk does what the lesson's page says, part by part, with the commands,
typed values and names it tells, and clicks the page's own Done, Continue
and Finish; after each part it checks the result in the design. Each
function returns the lines of the walk after the lesson's Start (the page
ready at its first part, "Begin" not yet clicked).

The test's source is not MitCad's public repository, so MitCad refuses the
guide step that would point at an export (a tutorial's own source may not
lead work out of MitCad): the page then shows the same work as a checkpoint
with Done, which the walks use.

The window is 1500 x 940 where the screen has room for it. The Windows test
machine's screen is 1024 x 768, where the window stays 1028 x 749: toolbar
groups are folded there and a command's panel lies under the view's middle.
"""
import re
import sys


def re_text(text):
    """`text` as a regular expression in the test driver's quoted argument."""
    if "'" in text:
        raise RuntimeError("a quote in a text the test driver matches: " + text)
    return "".join("\\" + c if c in ".^$*+?()[]{}|\\" else c for c in text)


def number(value):
    """The regular expression of a number the model answers, within 0.01."""
    whole = abs(int(value))
    if whole == 0:
        # Rounding leaves a 0 as -0 or 1.2e-15.
        return "^-?(0([.]00[0-9]*|[.]0)?|[0-9.]+e-[0-9]+)$"
    below = "|%d[.]99[0-9]*" % (whole - 1)
    sign = "-" if value < 0 else ""
    return "^%s(%d([.]0+[0-9]{0,2}|[.]00[0-9]*)?%s)$" % (sign, whole, below)


# ---------------------------------------------------------------------------
# The page

def says(text, seconds=30):
    return "expect-log '^Tutorial page says: %s' %d" % (text, seconds)


def item_shown(item):
    """The page's item (`<part>.<number>`) is in the page with its buttons.
    "part N of M" is said before: the page adds a part's items only once
    MitCad has answered where the pane is."""
    return says("item %s shown$" % re_text(item))


def click(text, item=None):
    """A button of the page, once nothing computes. `item` is the item whose
    button it is, waited for first, anywhere in the log: the walk's own work
    may have set marks since it was shown. Without `item` the caller has
    waited for what the page says when it has the button."""
    lines = []
    if item is not None:
        lines = ["expect-ever '^Tutorial page says: item %s shown$' 30" % re_text(item)]
    return lines + ["wait-idle", "mark", "invoke-widget tutorialPage clickLink '%s'" % text]


def shown(step):
    """A guide step outlined or, where its target is in a menu, told."""
    return says("step %s shown$" % step)


def done(part, item, *then):
    """Done of a checkpoint, whose check passes; `then` what the page says
    next."""
    return click("Done", "%s.%d" % (part, item)) + [says("check %s\\.%d ok$" % (part, item))] + list(then)


def part(number_, count, name):
    return says("part %d of %d %s$" % (number_, count, name))


def finish(lesson, item):
    return click("Finish", item) + finished(lesson)


def finished(lesson):
    return [says("finished$"), "expect-log '^Tutorial: progress %s: done$' 30" % lesson]


# ---------------------------------------------------------------------------
# The model and the dialogs

def model(query, path, regex):
    return "expect-model-text '%s' '%s' '%s'" % (query, path, regex)


def typed(widget, text):
    """A field of the focused dialog or of the drawing's panel."""
    return ["focus-widget " + widget, "key ctrl+a", "type '%s'" % text]


def create_drawing():
    """The workspace selector's two guide steps and the Create Drawing dialog
    as the lessons tell them; Base View is on then."""
    return [
        "expect-log '^Guide: step selector started: ' 30",
        shown("selector"),
        "wait-idle",
        "mark",
        "click-logged '^Ribbon workspace at '",
        "wait-log '^Ribbon workspace menu: Design [(]current[)] [|] Simulate [|] Make [|] Render [|] Drawing$'",
        says("done selector$"),
        shown("workspace"),
        "mark",
        "key Down",
        "key Down",
        "key Down",
        "key Down",
        "key Return",
        "wait-log '^Ribbon workspace chosen: DRAWING$'",
        "focus-dialog '^Create Drawing$'",
        "wait-log '^Create Drawing dialog opened'",
        # The page still shows the step whose text names the dialog's choices.
        "expect-no-log '^Tutorial page says: done workspace$'",
        "qt-choice drawingTemplate 'ISO'",
        "expect-widget-property drawingProjection currentText 'First Angle'",
        "expect-widget-property drawingStandard currentText ISO",
        "button '^OK$'",
        "focus-main",
        "wait-log '^Create Drawing dialog: template iso, A3, first_angle, standard iso$'",
        "wait-log '^Drawing created: D1 '",
        "wait-log '^Drawing opened: D1 Drawing1, sheet 1 of 1'",
        "wait-log '^Drawing tool: Base View'",
        says("done workspace$"),
        "wait-idle",
    ]


def sheet_dialog(title, number_, author=None):
    """The Sheet dialog's title block values, OK."""
    lines = [
        "wait-log '^Drawing sheet dialog opened'",
        "focus-dialog '^Sheet$'",
    ]
    lines += typed("drawingSheetTitle", title) + typed("drawingSheetNumber", number_)
    if author:
        lines += typed("drawingSheetAuthor", author)
    return lines + [
        "button '^OK$'",
        "focus-main",
        "wait-log '^Drawing command: .*\"cmd\":\"edit_drawing_sheet\"'",
        "wait-log '^Drawing title block [(]iso[)]: TITLE=%s [|]'" % re_text(title),
        "expect-no-log '^Drawing command refused'",
        "wait-idle",
    ]


def export_pdf(pdf, sheets, before=()):
    """The PDF part: its guide step refused for the test's source, what the
    lesson does `before`, the export of every sheet, then both Dones."""
    return [
        says("step refused: pdf: "),
        *before,
        "wait-idle",
        "mark",
        "command drawing.export_pdf",
        "focus-dialog '^Export Drawing$'",
    ] + typed("fileNameEdit", pdf) + [
        "key Return",
        "expect-dialog-gone '^Export Drawing$'",
        "focus-main",
        "wait-log '^Exported .*%s: drawing Drawing1, %d sheets$' 60" % (re_text(pdf.rsplit("/", 1)[-1]), sheets),
    ] + done("pdf", 1) + done("pdf", 2)


# ---------------------------------------------------------------------------
# Drafting: the plate on the Model tab, Sheet1 at 1:1, Sheet2 at 1:2

def prompt(text):
    return "wait-log '^Drafting command line: (?=.*\"prompt\":\"%s\")'" % re_text(text)


ENDED = "wait-log '^Drafting command line: (?=.*\"ended\":\"finished\")'"


def enter(text, then):
    """`text` typed on the command line (None: a plain Enter), Enter, and
    what the line answers. The line has the keys: command_line() gave them,
    and they stay in it after an Enter."""
    return ["mark"] + (["type '%s'" % text] if text else []) + ["key Return", then]


def space(text, then):
    """The same with Space, which the line takes as Enter where it asks for
    no text. For values without letters and plain Enters: a letter can open
    the line's completion list, which has the keys then."""
    return ["mark", "type '%s '" % (text or ""), then]


def pick(x, y, then):
    """A click on the Model tab at a point of the model space, then the keys
    in the command line again."""
    return ["mark", "drafting-click %s %s" % (x, y), then, "focus-widget draft_command_field"]


def select(x, y, count):
    """A click on an entity at a selection prompt, which stays: `count`
    selected so far for the command."""
    return pick(x, y, "wait-log '^Drafting selection: %d selected by click, .*, for the command$'" % count)


def command_line():
    """The command line takes the keys."""
    return ["wait-idle", "mark", "click-logged '^Drawing command line at '", "focus-widget draft_command_field",
            "expect-focus-widget draft_command_field"]


def current_layer(name, button=False):
    """Current Layer of the Layers group: in the group's menu, which has it
    also where the toolbar is too narrow for the group's buttons, or by its
    own `button`."""
    if button:
        chosen = ["button '.*' ribbonExtra_draftingCurrentLayer",
                  "wait-log '^Drafting current layer menu: '",
                  "popup '%s'" % name]
    else:
        chosen = ["click-logged '^Ribbon DRAFTING/LAYERS at '",
                  "wait-log '^Ribbon menu DRAFTING/LAYERS: '",
                  "popup 'Current Layer/%s'" % name,
                  "wait-log '^Drafting current layer menu: '"]
    return [
        "wait-idle",
        "mark",
        *chosen,
        "wait-log '^Drawing command: (?=.*\"cmd\":\"drafting_current_layer\")'",
        "wait-idle",
        model(LAYERS, "current", "^%s$" % name),
    ]


LAYERS = '{"query":"drafting_layers","drawing":"D1"}'


def entity(x, y, path, regex, tolerance=0.5):
    return model('{"query":"drafting_pick","drawing":"D1","at":[%s,%s],"tolerance":%s}' % (x, y, tolerance),
                 "entity." + path, regex)


def snapped(override, x, y, asks, then):
    """An object snap typed for one pick (CEN, MID), then the pick, which
    must have snapped to it: a middle snaps within 10 pixels, about 2 mm of
    the walk's view, and a click farther away is a free point."""
    kind = {"CEN": "center", "MID": "midpoint"}[override]
    return enter(override, prompt(asks)) + [
        "mark", "drafting-click %s %s" % (x, y), "wait-log '^Drafting snap click: %s at '" % kind, then,
        "focus-widget draft_command_field"]


def drafting_2d(pdf):
    first = "First extension line origin or pick an object"
    second = "Second extension line origin"
    location = "Dimension line location"
    lines = click("Begin", "intro.1") + [part(2, 12, "blank")] + create_drawing()
    # The design has no bodies: Esc ends Base View.
    lines += ["mark", "key Escape", "wait-log '^Drawing tool: selection'"]
    lines += done("blank", 3, part(3, 12, "model-tab"), shown("model"))

    # The Model tab, clicked while its step is shown.
    lines += ["wait-idle", "mark", "click-logged '^Drawing Model tab at '",
              "wait-log '^Drawing model space shown: D1'", says("done model$")]
    lines += click("Continue", "model-tab.2") + [part(4, 12, "units")]

    # Units: Enter keeps each default but the precision, 1.
    lines += command_line()
    lines += enter("UN", prompt("Length format"))
    lines += enter("Decimal", prompt("Length precision (decimal places)"))
    lines += enter("1", prompt("Angle format"))
    lines += enter(None, prompt("Angle precision (decimal places)"))
    lines += enter(None, prompt("Direction of angle 0"))
    lines += enter(None, prompt("Angles measured"))
    lines += enter(None, prompt("Insertion unit"))
    lines += enter(None, ENDED)
    lines += done("units", 1, part(5, 12, "layers"))

    # Layers.
    option = prompt("Layer option (Enter to end)")
    lines += command_line()
    lines += enter("LA", option)
    lines += enter("New", prompt("Names of the new layers (separated by commas)"))
    lines += enter("Outline,Center,Dimensions", option)
    lines += enter("ltype", prompt("Line type (a loaded one)"))
    lines += enter("CENTER", prompt("Layers to change"))
    lines += enter("Center", option)
    for color, layer in (("1", "Center"), ("5", "Dimensions")):
        lines += enter("Color", "wait-log '^Drafting command line: (?=.*\"prompt\":\"Color [(]1 to 255)'")
        lines += enter(color, prompt("Layers to change"))
        lines += enter(layer, option)
    lines += enter("Set", prompt("Layer to make current"))
    lines += enter("Outline", option)
    lines += enter(None, ENDED)
    lines += ["wait-idle",
              model(LAYERS, "current", "^Outline$"),
              model(LAYERS, "layers.name=Center.linetype", "^(?i:center)$"),
              model(LAYERS, "layers.name=Center.color", "^1$"),
              model(LAYERS, "layers.name=Dimensions.color", "^5$")]
    lines += done("layers", 1, part(6, 12, "draw"))

    # The outline and two holes.
    lines += command_line()
    lines += enter("REC", prompt("First corner point"))
    lines += enter("F", prompt("Fillet radius"))
    lines += space("10", prompt("First corner point"))
    lines += space("0,0", prompt("Other corner point"))
    lines += space("@120,80", ENDED)
    # The plate and room for its dimensions in sight.
    lines += enter("Z", prompt("First corner of the window"))
    lines += ["type '-45,-40'", "key Return", "type '140,100'", "key Return",
              "wait-log '^Drafting view change: window on the model space'", "wait-idle",
              "wait-log '^Drafting view origin '"]
    lines += enter("C", prompt("Center point"))
    lines += space("15,15", prompt("Radius"))
    lines += space("5", ENDED)
    lines += enter("C", prompt("Center point"))
    lines += space("60,40", prompt("Radius"))
    lines += enter("D", prompt("Diameter"))
    lines += space("30", ENDED)
    lines += ["wait-idle",
              entity(20, 15, "radius", number(5)),
              entity(75, 40, "radius", number(15)),
              entity(60, 0, "type", "^LWPOLYLINE$")]
    lines += done("draw", 1)

    # Copy and Mirror with snaps: four holes.
    copies = "Select entities to copy"
    lines += command_line()
    lines += enter("CO", prompt(copies))
    lines += select(20, 15, 1)
    lines += space(None, prompt("Base point"))
    lines += snapped("CEN", 20, 15, "Base point", prompt("Second point"))
    lines += space("@0,50", prompt("Second point of the next copy"))
    lines += space(None, ENDED)
    mirrors = "Select entities to mirror"
    lines += enter("MI", prompt(mirrors))
    lines += select(20, 15, 1) + select(20, 65, 2)
    lines += space(None, prompt("First point of the mirror line"))
    lines += snapped("MID", 61, 80, "First point of the mirror line", prompt("Second point of the mirror line"))
    lines += snapped("MID", 61, 0, "Second point of the mirror line", prompt("Erase the source entities?"))
    lines += enter("N", ENDED)
    lines += ["wait-idle"]
    for x, y in ((15, 15), (15, 65), (105, 15), (105, 65)):
        lines += [entity(x + 5, y, "radius", number(5)),
                  entity(x + 5, y, "center.0", number(x)),
                  entity(x + 5, y, "center.1", number(y))]
    lines += done("draw", 2)

    # The center lines, on their layer.
    lines += current_layer("Center") + command_line()
    lines += enter("L", prompt("First point"))
    lines += snapped("MID", 0, 41, "First point", prompt("Next point"))
    lines += snapped("MID", 120, 41, "Next point", prompt("Next point"))
    lines += space(None, ENDED)
    lines += enter("L", prompt("First point"))
    lines += snapped("MID", 61, 80, "First point", prompt("Next point"))
    lines += snapped("MID", 61, 0, "Next point", prompt("Next point"))
    lines += space(None, ENDED)
    lines += ["wait-idle",
              entity(30, 40, "type", "^LINE$"), entity(30, 40, "start.1", number(40)),
              entity(30, 40, "end.0", "^(0|-?0[.]0+[0-9]*|120([.]0+[0-9]*)?|119[.]99[0-9]*)$"),
              entity(60, 70, "type", "^LINE$"), entity(60, 70, "start.0", number(60))]
    lines += done("draw", 3, part(7, 12, "dimensions"))

    # Dimensions, on theirs.
    # The button too, where the window is wide enough to show it.
    lines += current_layer("Dimensions", button=sys.platform != "win32") + command_line()
    for snap, a, b, place in (
            ("MID", (0, 41), (120, 41), (60, -23)),     # 120
            ("MID", (61, 0), (61, 80), (-32, 40)),      # 80
            ("CEN", (20, 15), (110, 15), (60, -10)),    # 90
            ("CEN", (20, 15), (20, 65), (-16, 40))):    # 50
        lines += enter("DLI", prompt(first))
        lines += snapped(snap, a[0], a[1], first, prompt(second))
        lines += snapped(snap, b[0], b[1], second, prompt(location))
        lines += pick(place[0], place[1], ENDED)
    arc = "Arc, circle or polyline's arc segment".replace("'", ".")
    arc = "wait-log '^Drafting command line: (?=.*\"prompt\":\"%s\")'" % arc
    for command, at, place in (("DDI", (70.6, 50.6), (83, 63.5)),        # diameter 30
                               ("DDI", (108.5, 68.5), (118, 87)),        # diameter 10
                               ("DRA", (117.07, 2.93), (128, -6))):      # radius 10
        lines += enter(command, arc)
        lines += pick(at[0], at[1], prompt(location))
        lines += pick(place[0], place[1], ENDED)
    lines += ["wait-idle",
              entity(30, -23, "measurement", number(120), 2),
              entity(-32, 15, "measurement", number(80), 2),
              entity(40, -10, "measurement", number(90), 2),
              entity(-16, 30, "measurement", number(50), 2)]
    # The round ones at their texts.
    for x, y, kind, value in ((83, 63.5, "diameter", 30), (118, 87, "diameter", 10), (128, -6, "radius", 10)):
        lines += [entity(x, y, "kind", "^%s$" % kind, 3), entity(x, y, "measurement", number(value), 3)]
    lines += done("dimensions", 1, part(8, 12, "paper"))
    lines += click("Continue", "paper.1") + [part(9, 12, "plot"), shown("plot")]

    # Plot to Sheet: the extents on Sheet1 at 1:1, left of the title block.
    lines += ["wait-idle", "mark", "command drafting.plot_to_sheet", says("done plot$"),
              prompt("First corner of the area"), "focus-widget draft_command_field"]
    lines += enter(None, prompt("Sheet to put it on"))
    lines += enter(None, "wait-log '^Drawing plot to sheet on sheet 1$'")
    lines += enter("1:1", prompt("Center of the view at 1:1"))
    lines += ["wait-idle", "mark", "drawing-sheet-click 130 170",
              "wait-log '^Drawing plot to sheet placed: view [0-9]+ at [-0-9.]+,[-0-9.]+, scale 1:1, frame '",
              "expect-no-log '^Drawing command refused'", "wait-idle",
              model(DRAWING, "sheets.0.views", '"subject":\\{[^{}]*"scale":1[,}]')]
    lines += done("plot", 2, part(10, 12, "check-scale"))

    # The scale checked, the title block, the note.
    lines += ["mark", "key Escape", "wait-idle", "drawing-sheet-click 100 175",
              "wait-log '^Drawing model space view [0-9]+ panel: scale 1:1'",
              "reveal-widget drawingViewportScale", "expect-widget-property drawingViewportScale currentText 1:1",
              "wait-idle", "mark", "click-logged '^Drawing Model tab at '",
              "wait-log '^Drawing model space shown: D1'"]
    lines += command_line()
    lines += enter("DI", prompt("First point"))
    lines += snapped("CEN", 20, 15, "First point", prompt("Second point"))
    lines += snapped("CEN", 110, 15, "Second point", ENDED)
    lines += ["wait-log '^Panel Drafting result values: Distance = 90([.]0+)?'",
              "wait-idle", "mark", "click-logged '^Drawing Sheet tab 1 at '",
              "wait-log '^Drawing model space left for sheet 1$'",
              "wait-idle", "mark", "command drawing.edit_sheet"]
    lines += sheet_dialog("Plate", "PL-001")
    lines += ["mark", "command drawing.text", "wait-log '^Drawing tool: Text'", "wait-idle"]
    lines += typed("drawingOption_text", "ALL DIMENSIONS IN MM. SCALE 1:1")
    lines += ["wait-log '^Drawing option text: ALL DIMENSIONS IN MM[.] SCALE 1:1$'", "wait-idle",
              "drawing-sheet-click 300 62",
              "wait-log '^Drawing annotations drawn: .*ALL DIMENSIONS IN MM[.] SCALE 1:1'",
              "expect-no-log '^Drawing command refused'", "wait-idle",
              "mark", "key Escape", "wait-log '^Drawing tool: selection'"]
    lines += done("check-scale", 1, part(11, 12, "msv"))

    # Sheet2: Model Space View at 1:2. The + shows the sheet it adds; its
    # tab and the canvas say so ("Drawing sheet 2 shown" is a chosen tab's).
    lines += ["wait-idle", "mark", "click-logged '^Drawing Add Sheet at '",
              "wait-log '^Drawing sheet dialog opened'", "focus-dialog '^Add Sheet$'", "button '^OK$'", "focus-main",
              "wait-log '^Drawing sheet tabs: Sheet1 [|] Sheet2; current 2 Sheet2; canvas Sheet2, views none$'",
              "wait-idle",
              "mark", "command drawing.model_space_view",
              "wait-log '^Drawing model space view started on sheet 2: '", "wait-idle",
              "reveal-widget plotScale", "qt-choice plotScale 1:2",
              "wait-log '^Drawing model space view scale 1:2$'", "wait-idle",
              "drawing-sheet-click 80 240", prompt("Opposite corner of the frame"),
              "drawing-sheet-click 200 140",
              "wait-log '^Drawing model space view placed: view [0-9]+ at [-0-9.]+,[-0-9.]+, scale 1:2, frame '",
              "expect-no-log '^Drawing command refused'", "wait-idle",
              model(DRAWING, "sheets.0.views", '"subject":\\{[^{}]*"scale":1[,}]'),
              model(DRAWING, "sheets.1.views", '"subject":\\{[^{}]*"scale":0[.]5[,}]'),
              # Into the frame and out of it again.
              "mark", "drawing-sheet-dblclick 140 190", "wait-log '^Drawing model space view [0-9]+ entered$'",
              "key Escape", "wait-log '^Drawing model space view [0-9]+ left: '"]
    lines += done("msv", 1, part(12, 12, "pdf"))

    # The PDF, from Sheet1's tab.
    sheet1 = ["wait-idle", "mark", "click-logged '^Drawing Sheet tab 1 at '", "wait-log '^Drawing sheet 1 shown$'"]
    return lines + export_pdf(pdf, 2, sheet1) + finished("drafting-2d")


DRAWING = '{"query":"drawing","drawing":"D1","geometry":false}'


# ---------------------------------------------------------------------------
# Drawing: the bracket's sheet

def drawn(value):
    """The dimension of that text among the annotations drawn."""
    return "(?=.*[0-9] = %s([.,]0+)?( [|]|$))" % value


def dimension(value, *clicks):
    lines = ["wait-idle", "mark"]
    for index, at in enumerate(clicks):
        lines += ["drawing-sheet-click %s %s" % at]
        if index < len(clicks) - 1:
            lines += ["wait-log '^Drawing picked [a-z ]+ [(]%d[)]'" % (index + 1), "wait-idle"]
    return lines + ["wait-log '^Drawing annotations drawn: %s'" % drawn(value),
                    "expect-no-log '^Drawing command refused'"]


def ended_tool():
    """Esc ends the tool, whether it is still on or ended with its view."""
    return ["wait-idle", "mark", "key Escape", "wait-idle"]


def drawing_part(pdf):
    lines = click("Begin", "intro.1") + [part(2, 11, "part")]
    lines += click("Open the bracket", "part.1") + [
        "expect-log '^Tutorial: works in its starting design bracket(-[0-9]{8}-[0-9]{6})?\\.mitcad$' 60",
        says("bracket volume 48403$", 60),
        says("opened designs/bracket\\.mitcad$", 60),
        part(3, 11, "create"),
    ]
    lines += create_drawing() + done("create", 3, part(4, 11, "base"), says("done base$"))

    # The front view at 1:1: 60 to 120 by 187 to 217 on the sheet.
    lines += ["qt-choice drawingOption_direction 'Front'", "qt-choice drawingOption_scale '1:1'", "wait-idle",
              "mark", "drawing-sheet-click 90 202",
              "wait-log '^Drawing command: (?=.*\"cmd\":\"add_drawing_view\")(?=.*\"type\":\"base\")'",
              "wait-log '^Drawing view 1 at '", "wait-log '^Drawing tool: Projected View'",
              "expect-no-log '^Drawing command refused'", "wait-idle"]
    lines += done("base", 2, part(5, 11, "projected"), says("done projected$"))

    # The view from above below it: 60 to 120 by 117 to 157.
    lines += ["wait-idle", "mark", "drawing-sheet-click 90 137",
              "wait-log '^Drawing command: (?=.*\"cmd\":\"add_drawing_view\")(?=.*\"type\":\"projected\")'",
              "wait-log '^Drawing view 2 at '", "expect-no-log '^Drawing command refused'"]
    lines += ended_tool() + [
        model(DRAWING, "sheets.0.views.0.scale", number(1)),
        model(DRAWING, "sheets.0.views.1.scale", number(1)),
    ]
    lines += done("projected", 2, part(6, 11, "section"), shown("section"))

    # SECTION A-A through the hole at (105, 137), then DETAIL B.
    lines += ["wait-idle", "mark", "command drawing.section_view", says("done section$"),
              "wait-log '^Drawing tool: Section View'", "wait-idle",
              "drawing-sheet-click 105 155", "wait-log '^Drawing point 1 at '",
              "drawing-sheet-click 105 119", "wait-log '^Drawing placing view'", "wait-idle",
              "drawing-sheet-click 200 137",
              "wait-log '^Drawing command: (?=.*\"cmd\":\"add_drawing_view\")(?=.*\"type\":\"section\")'",
              "wait-log '^Drawing view 3 at '", "expect-no-log '^Drawing command refused'"]
    lines += ended_tool() + done("section", 2, shown("detail"))
    lines += ["wait-idle", "mark", "command drawing.detail_view", says("done detail$"),
              "wait-log '^Drawing tool: Detail View'", "wait-idle",
              # The circle's middle logs nothing; its edge starts the placing.
              "drawing-sheet-click 70 217", "wait-idle",
              "drawing-sheet-click 64 219", "wait-log '^Drawing placing view'", "wait-idle",
              "drawing-sheet-click 250 227",
              "wait-log '^Drawing command: (?=.*\"cmd\":\"add_drawing_view\")(?=.*\"type\":\"detail\")'",
              "wait-log '^Drawing view 4 at '", "expect-no-log '^Drawing command refused'"]
    lines += ended_tool() + [model(DRAWING, "sheets.0.views.3.scale", number(2))]
    lines += done("section", 4, part(7, 11, "marks"))

    # The automatic center marks of the view from above off, one drawn.
    lines += ["wait-idle", "mark", "drawing-sheet-click 80 150", "wait-log '^Drawing view 2 selected'", "wait-idle",
              "reveal-widget drawingViewCenterMarks", "button '^Center Marks$' drawingViewCenterMarks",
              "wait-log '^Drawing command: (?=.*\"cmd\":\"edit_drawing_view\")(?=.*\"center_marks\":false)'",
              "wait-idle",
              model(DRAWING, "sheets.0.views.1.center_marks", "^false$"),
              model(DRAWING, "sheets.0.views.2.center_marks", "^(true|null)$")]
    lines += done("marks", 1, shown("center-mark"))
    lines += ["wait-idle", "mark", "command drawing.center_mark", says("done center-mark$"),
              "wait-log '^Drawing tool: Center Mark'", "wait-idle",
              "drawing-sheet-click 108.54 140.54",
              "wait-log '^Drawing command: (?=.*\"cmd\":\"add_drawing_annotation\")(?=.*\"type\":\"center_mark\")'",
              "expect-no-log '^Drawing command refused'"]
    lines += ended_tool() + done("marks", 3, part(8, 11, "dimensions"), shown("dimension"))

    # The five dimensions, each where the lesson puts it.
    lines += ["wait-idle", "mark", "command drawing.dimension", says("done dimension$"),
              "wait-log '^Drawing tool: Dimension'"]
    lines += dimension("60", (60, 130), (120, 130), (90, 100))
    lines += dimension("40", (60, 130), (40, 137))
    lines += dimension("30", (100, 187), (84, 217), (40, 202))
    lines += dimension("Ø10", (108.54, 140.54), (132, 150))
    lines += dimension("45", (60, 145), (105, 137), (82, 170))
    lines += ended_tool() + done("dimensions", 2, part(9, 11, "title"), shown("sheet"))

    # The title block, while the page's step points at Sheet….
    lines += ["wait-idle", "mark", "command drawing.edit_sheet"]
    lines += sheet_dialog("Bracket", "BR-001", "Test Author")
    lines += click("Done", "title.1") + [part(10, 11, "change")]

    # The block 80 mm wide: 60 reads 80, the hole's 45 stays.
    lines += ["wait-idle", "mark", "click-logged '^Drawing Edit Parameters at '",
              "wait-log '^Parameters dialog opened$'", "focus-dialog '^Parameters( |$)'",
              "expect-parameter-cell d1 2 '^60( mm)?$' visible",
              "click-parameter d1 2", "key F2", "key ctrl+a", "type '80'", "key Return",
              "wait-log '^Parameter d1 expression: 80( mm)? = 80 mm$'",
              "button '^OK$'", "focus-main", "wait-idle",
              "expect-model-bodies 1 64403.451",
              "wait-log '^Drawing annotations drawn: %s%s%s%s%s(?!.*[0-9] = 60([.,]0+)?( [|]|$))'"
              % tuple(drawn(value) for value in ("80", "40", "30", "Ø10", "45")),
              "expect-no-log '^Drawing command refused'"]
    lines += done("change", 1, says("bracket volume now 64403$"))
    lines += click("Continue", "change.2") + [part(11, 11, "pdf")]
    return lines + export_pdf(pdf, 1) + finished("drawing-part")


# ---------------------------------------------------------------------------
# The two assembly lessons

PLATE = 80 * 50 * 8
PIN_30 = 3.141592653589793 * 25 * 30
PIN_40 = 3.141592653589793 * 25 * 40
PLACED = '{"query":"instances","properties":true}'
JOINTS = '{"query":"joints"}'


def bodies(*volumes):
    return "expect-model-bodies %d %.3f" % (len(volumes), sum(volumes))


def placed(name, volume, **bounds):
    """An occurrence's body: its volume and the given bounds of its box
    (x0, y0, z0 its least, x1, y1, z1 its greatest)."""
    size = number(volume) if volume == int(volume) else "^%d[.][0-9]+$" % int(volume)
    lines = [model(PLACED, "occurrence=%s.volume" % name, size)]
    for key, value in bounds.items():
        side = "min" if key[1] == "0" else "max"
        lines += [model(PLACED, "occurrence=%s.bbox.%s.%d" % (name, side, "xyz".index(key[0])), number(value))]
    return lines


def context(row, entry):
    return ["wait-idle", "mark", "context-menu-logged '^Browser %s at ' '%s'" % (re_text(row), entry)]


def root_policy(preset, label):
    """Root's Design Policy with that preset."""
    return context("Root", "Design Policy") + [
        "focus-dialog '^Design Policy of Root$'",
        "button '^%s$' policyPreset_%s" % (label, preset),
        "button '^OK$'",
        "expect-dialog-gone '^Design Policy of Root$'",
        "focus-main",
    ]


def without_component1():
    """The empty Component1 a new design starts with, deleted."""
    return context("Root/Component1:1", "Delete") + [
        "wait-idle",
        model('{"query":"components"}', "components.name=Component1.uid", "^null$"),
    ]


def saved_in_new_project(projects, project, design):
    """Save to Project… > New Project…: a Local project of that name, the
    design in it under its name."""
    folder = projects + "/" + project
    return [
        "wait-idle",
        "mark",
        "command file.save_to_project",
        "focus-dialog '^Save to Project$'",
        "wait-log '^Project picker Save to Project: a place, reading the projects'",
        "button '^New Project'",
        "wait-log '^New Project dialog: folder '",
        "focus-dialog '^Save to Project$'",
    ] + typed("projectFolder", folder) + [
        "wait-log '^New Project dialog: folder %s'" % re_text(folder),
        "expect-widget-property projectStorageLocal checked true",
    ] + typed("projectAuthorName", "Test Author") + typed("projectAuthorEmail", "author@example.invalid") + [
        "button '^Create$'",
        "wait-log '^New Project: created %s: version ' 60" % re_text(folder),
        "focus-dialog '^Save in a Project$' 30",
        "wait-log '^Project picker row %s at ' 30" % re_text(project),
        "dialog-click-logged '^Project picker row %s at '" % re_text(project),
        "wait-log '^Project picker selected %s$'" % re_text(project),
        "dialog-click-logged '^Project picker name at '",
        "key ctrl+a",
        "type '%s'" % design,
        "wait-log '^Project picker target %s/%s[.]mitcad: free$'" % (re_text(project), design),
        "button '^Save$'",
        "focus-main",
        "wait-log '^Save to Project: %s/%s[.]mitcad saved in ' 60" % (re_text(folder), design),
        "wait-log '^Version recorded: %s[.]mitcad ' 60" % design,
        "expect-file '%s/%s.mitcad'" % (folder, design),
        "wait-idle",
        "expect-document-modified no",
        "wait-log '^Projects row %s/%s[.]mitcad at ' 30" % (re_text(project), design),
    ]


def new_component_design(project, name):
    """New Design… > Component, named in the Projects panel; its own tab."""
    return [
        "wait-idle",
        "mark",
        "command file.new_with_preset",
        "focus-dialog '^New Design$'",
        "button '^Component$' newDesignPresetComponent",
        "focus-main",
        "wait-log '^Projects panel: naming a new design in %s: '" % re_text(project),
        "wait-log '^Projects panel: name editor on .* focused, all selected, in sight$'",
        "type %s" % name,
        "key Return",
        "wait-log '^New Design: made .*/%s[.]mitcad in ' 60" % name,
        "wait-idle",
        "capture-document-window %s" % name,
        model('{"query":"components"}', "design_preset", "^part$"),
    ]


def primitive(name, origin, **sizes):
    """Box or Cylinder (the Create group's menu) on the XY plane of the
    Origin folder `origin` in the Browser."""
    lines = [
        "expect-ever '^Browser arrow %s at ' 30" % re_text(origin),
        "wait-idle",
        "mark",
        "command solid.%s" % name.lower(),
        "wait-log '^Command %s started$'" % name,
        "click-logged '^Browser arrow %s at '" % re_text(origin),
        "wait-log '^Browser %s/XY at '" % re_text(origin),
        "wait-idle",
        "click-logged '^Browser %s/XY at '" % re_text(origin),
        "wait-log '^Place %s: face plane xy'" % name,
        "wait-idle",
    ]
    for key, value in sizes.items():
        lines += ["type-in '^Panel %s input %s at ' '%d'" % (name, key, value)]
    return lines + [
        "wait-idle",
        "wait-log '^Preview %s: ok' 60" % name,
        "button '^OK$'",
        "wait-log '^Added %s ' 60" % name.lower(),
        "wait-idle",
    ]


def relogged(size):
    """The places of the window that shows now, logged again as it takes
    another `size`: another tab's may have been logged last. The size is one
    smaller than any screen of the tests, 1024 x 768 the least: where the
    screen holds the window smaller than asked, a larger one changes
    nothing."""
    return ["wait-idle", "window-resize " + size, "wait-idle"]


def taller_pin():
    """Cylinder1, double-clicked in the timeline: Height 40."""
    return ["mark", "dblclick-logged '^Timeline Cylinder1 at '",
            "wait-log '^Panel Cylinder input height at '", "wait-idle",
            "type-in '^Panel Cylinder input height at ' '40'", "wait-idle",
            "wait-log '^Preview Cylinder: ok' 60", "button '^OK$'", "wait-log '^Edited F[0-9]+' 60", "wait-idle"]


def aside(point, scale, right, up):
    """The view's middle, "x,y,z", that puts the model point `point` 150
    pixels left of it and 75 above it at `scale` mm a pixel; `right` and `up`
    are the view's directions. In a 1028 x 749 window the middle itself is
    within 6 pixels of Joint's panel; there, and in 1500 x 940, this place is
    clear of every card: between the Browser and the view cube, above the
    panel."""
    at = [float(value) for value in point.split(",")]
    return ",".join("%.4f" % (at[i] + scale * (150 * right[i] - 75 * up[i])) for i in range(3))


# The directions to the right and up in the views from the top and Isometric.
TOP = ((1, 0, 0), (0, 1, 0))
ISO = ((0.5 ** 0.5, 0.5 ** 0.5, 0), (-(6 ** -0.5), 6 ** -0.5, 2 * 6 ** -0.5))


def rigid_joint(pin_x, face, caption):
    """Joint: origin A on the round edge at the bottom of the pin standing at
    (pin_x, 0, 0), origin B at `face` on the plate's top face, seen from the
    top so that near a corner the face is under the pointer, not one of its
    edges; Rigid."""
    edge = "%.4f,-3.5355,0" % (pin_x + 3.5355)
    return [
        "wait-idle",
        "command view.iso",
        "wait-idle",
        "view-scale 0.1 " + aside(edge, 0.1, *ISO),
        "wait-idle",
        "mark",
        "command assemble.joint",
        "wait-log '^Command Joint started'",
        "wait-log '^Panel Joint OK at '",
        "wait-idle",
        "move-view-point " + edge,
        "wait-log '^Joint pick markers: Circle center provisional [(]a[)]$'",
        "click-view-point " + edge,
        "wait-log '^Joint Origin A: 1 edge '",
        "wait-idle",
        "command view.top",
        "wait-idle",
        "view-scale 0.25 " + aside(face, 0.25, *TOP),
        "wait-idle",
        "mark",
        "move-view-point " + face,
        "wait-log '^Joint pick markers: %s provisional [(]b[)]$'" % caption,
        "click-view-point " + face,
        "wait-log '^Joint (Origin B: 1 |origin b: %s on )'" % caption,
        "wait-log '^Preview Joint: ok' 60",
        "wait-idle",
        "expect-choice-text kind '^Rigid$'",
        "mark",
        "button '^OK$'",
        "wait-log '^Added joint .*[(]rigid[)]' 60",
        "wait-idle",
    ]


def two_rigid_joints():
    lines = []
    for index in (0, 1):
        lines += [model(JOINTS, "joints.%d.kind" % index, "^rigid$"),
                  model(JOINTS, "joints.%d.solved" % index, "^true$")]
    return lines + [model(JOINTS, "joints.2.kind", "^null$")]


def described(design, words):
    """Save with Description…."""
    return ["wait-idle", "mark", "command file.save_version", "focus-dialog '^Save with Description$'",
            "type '%s'" % words, "button '^Save$'", "focus-main",
            "wait-log '^Version recorded: %s[.]mitcad [0-9a-f]+ v[0-9]+: %s$' 60" % (design, re_text(words)),
            "wait-idle"]


def released(design, *descriptions):
    """Version History… lists the descriptions, the newest version compared,
    then marked as release R1."""
    return ["wait-idle", "mark", "command file.version_history",
            "focus-dialog '^Version History - %s[.]mitcad$' 30" % design,
            "wait-log '^Version History: [0-9]+ versions of %s[.]mitcad: %s'"
            % (design, "".join("(?=.*%s)" % re_text(words) for words in descriptions)),
            "wait-log '^Version History compare v[0-9]+ with v[0-9]+: ' 60",
            "button '^Mark as Release'",
            "wait-log '^Version History mark release dialog: .*, R1 offered$'",
            "focus-dialog '^Mark as Release$'", "key Return",
            "wait-log '^Release marked: R1 of %s[.]mitcad ' 60" % design,
            "wait-log '^Version History releases of %s[.]mitcad: R1 .*[(]current[)]$' 30" % design,
            "focus-dialog '^Version History - %s[.]mitcad$'" % design,
            "button '^Close$'", "focus-main", "wait-idle"]


def opened_again(design, opens, rows):
    """The closed design opened by the step `opens`, its Browser with those
    rows, the last of them after a turn of the wheel where the rows are
    more than the Browser shows. In the window it was closed in, it opens
    with its rows as left (mitcad#6572), where they were: the Browser, hidden
    by the Start page between, logs them again as it shows (mitcad#6943)."""
    seen = ["wait-log '^Browser Root/%s at ' 30" % re_text(row) for row in rows]
    return ["wait-idle", "mark", opens,
            "wait-log '^Opened .*/%s[.]mitcad' 60" % design, "wait-idle"] + seen[:-1] + [
                "wheel-logged '^Browser between rows at ' -10", "wait-idle", seen[-1]]


def assembly_bottom_up(projects):
    project = "Bottom Up Lesson"
    lines = ["capture-document-window assembly"]
    lines += click("Begin", "intro.1") + [part(2, 10, "assembly")]
    lines += root_policy("assembly", "Assembly") + ["wait-log '^Policy of Root set: assembly$'"]
    lines += without_component1()
    lines += [model('{"query":"components"}', "design_preset", "^assembly$")]
    lines += done("assembly", 1, part(3, 10, "project"))
    lines += saved_in_new_project(projects, project, "assembly")
    lines += done("project", 1, part(4, 10, "plate"))

    # The two Component designs, each in a tab of its own.
    lines += new_component_design(project, "plate")
    lines += primitive("Box", "Root/Origin", length=80, width=50, height=8)
    lines += [bodies(PLATE), "mark", "command file.save",
              "wait-log '^Version recorded: plate[.]mitcad [0-9a-f]+ v2: ' 60",
              "focus-document-window assembly"]
    lines += done("plate", 1, part(5, 10, "pin"))
    lines += new_component_design(project, "pin")
    lines += primitive("Cylinder", "Root/Origin", diameter=10, height=30)
    lines += [bodies(PIN_30), "mark", "command file.save",
              "wait-log '^Version recorded: pin[.]mitcad [0-9a-f]+ v2: ' 60",
              "focus-document-window assembly"]
    lines += done("pin", 1, part(6, 10, "insert"), shown("insert"))

    # Both Linked, then the pin once more as a Copy, moved aside.
    row = "^Project picker row %s/%%s[.]mitcad at " % re_text(project)
    lines += ["wait-idle", "mark", "command insert.component", "focus-dialog '^Insert from a Project$'",
              "wait-log '%s' 30" % (row % "plate"), "wait-log '%s' 30" % (row % "pin"),
              "dialog-click-logged '%s'" % (row % "plate"), "wait-log '^Project picker chosen 1: '",
              "dialog-click-logged '%s' left ctrl" % (row % "pin"), "wait-log '^Project picker chosen 2: '",
              "button '^Insert$'",
              "wait-log '^Insert Component asked: 2 designs: '",
              "focus-dialog '^Insert Component$'", "button '^Linked$'", "button '^OK$'", "focus-main",
              "wait-log '^Insert Component: 2 of 2 designs in: ' 60", "wait-idle",
              bodies(PLATE, PIN_30)]
    lines += click("Done", "insert.1")
    lines += ["wait-idle", "mark", "command insert.component", "focus-dialog '^Insert from a Project$'",
              "wait-log '%s' 30" % (row % "pin"), "dialog-click-logged '%s'" % (row % "pin"),
              "wait-log '^Project picker selected %s/pin[.]mitcad$'" % re_text(project),
              "button '^Insert$'", "wait-log '^Insert Component asked: pin[.]mitcad$'",
              "focus-dialog '^Insert Component$'", "button '^Copy$'", "button '^OK$'", "focus-main",
              "wait-log '^Inserted component pin [(]1[)] [(]copy[)] from pin[.]mitcad$' 60", "wait-idle",
              bodies(PLATE, PIN_30, PIN_30),
              "wait-log '^Browser Root/pin [(]1[)]:1 at ' 30"]
    lines += context("Root/pin (1):1", "Move/Copy")
    lines += ["wait-log '^Panel Move/Copy input tx at '", "wait-idle", "qt-type-now input_tx '-40 mm'",
              "wait-log '^Move/Copy X Distance: -40 mm = '", "wait-idle", "button '^OK$'", "wait-idle"]
    lines += placed("pin (1):1", PIN_30, x0=-45, z1=30)
    lines += done("insert", 2, part(7, 10, "join"))

    # The linked pin on the middle of the plate, the copy on a corner.
    # MitCad put the plate beside the pin as both came in, from x = 15 to 95,
    # and grounded the pin as the base: the first joint moves the plate, its
    # top face's middle to the pin's foot at the origin.
    lines += placed("plate:1", PLATE, x0=15, x1=95, y1=50, z1=8)
    lines += rigid_joint(0, "57,27,8", "Face center")
    plate = placed("plate:1", PLATE, x0=-40, x1=40, y0=-25, y1=25, z0=-8, z1=0)
    lines += plate + placed("pin:1", PIN_30, x0=-5, y0=-5, z0=0, z1=30)
    lines += rigid_joint(-40, "37.8,-22.8,0", "Corner")
    lines += two_rigid_joints() + plate
    lines += placed("pin:1", PIN_30, x0=-5, y0=-5, z0=0, z1=30)
    lines += placed("pin (1):1", PIN_30, x1=45, y1=-20, z0=0, z1=30)
    lines += described("assembly", "Plate and two pins joined")
    lines += done("join", 1, part(8, 10, "revise"))

    # The source revised in its own tab, taken by Update.
    lines += context("Root/pin:1", "Open Linked Design")
    lines += ["wait-log '^Open Linked Design: .*/pin[.]mitcad$'", "wait-idle",
              "expect-document-window-active pin", "expect-document-windows 3"]
    lines += relogged("1000 720") + relogged("1500 940") + taller_pin() + [bodies(PIN_40)]
    lines += described("pin", "Pin 40 mm long")
    lines += ["focus-document-window assembly", "expect-ever '^Message band: info pin[.]mitcad changed$' 60",
              "expect-ever '^Message band action Update at ' 30", bodies(PLATE, PIN_30, PIN_30)]
    lines += done("revise", 1)
    lines += ["wait-idle", "mark", "click-logged '^Message band action Update at '",
              "wait-log '^Update Link C[0-9]+: 1 updated' 60", "wait-idle", bodies(PLATE, PIN_40, PIN_30)]
    result = (plate + placed("pin:1", PIN_40, x0=-5, y0=-5, z0=0, z1=40)
              + placed("pin (1):1", PIN_30, x1=45, y1=-20, z0=0, z1=30) + two_rigid_joints())
    lines += result + done("revise", 2)
    lines += click("Continue", "revise.3") + [part(9, 10, "pdm")]

    # Versions and releases of the three designs.
    lines += described("assembly", "Pin updated to 40 mm")
    lines += released("assembly", "Pin updated to 40 mm", "Plate and two pins joined")
    lines += ["focus-document-window pin"] + released("pin", "Pin 40 mm long")
    lines += ["focus-document-window plate"] + released("plate")
    lines += ["focus-document-window assembly"] + done("pdm", 1)
    lines += click("Continue", "pdm.2") + [part(10, 10, "choose")] + finish("assembly-bottom-up", "choose.1")

    # Closed and opened again: images/tree.svg's rows, the sizes, the joints.
    lines += ["wait-idle", "mark", "command file.close", "expect-document-window-gone assembly",
              "focus-document-window plate"] + relogged("1000 720") + relogged("1500 940")
    lines += opened_again("assembly", "dblclick-logged '^Projects row %s/assembly[.]mitcad at '" % re_text(project),
                          ("pin:1", "plate:1", "pin (1):1"))
    for design in ("assembly", "pin", "plate"):
        lines += ["expect-ever '^Projects row %s/%s[.]mitcad at '" % (re_text(project), design)]
    lines += [model('{"query":"components"}', "components.name=plate.link", "plate[.]mitcad$"),
              model('{"query":"components"}', "components.name=pin.link", "pin[.]mitcad$"),
              model('{"query":"components"}', "components.name=pin (1).link", "^null$"),
              bodies(PLATE, PIN_40, PIN_30)]
    return lines + result


def assembly_hybrid(projects):
    project = "Hybrid Lesson"
    lines = click("Begin", "intro.1") + [part(2, 10, "design")]
    lines += root_policy("hybrid", "Hybrid") + without_component1()
    lines += saved_in_new_project(projects, project, "hybrid")
    lines += done("design", 1, part(3, 10, "plate"), shown("new-plate"))

    def new_component(name):
        return ["wait-idle", "mark", "command solid.new_component", "wait-log '^Command New Component started'",
                "wait-idle", "type-in '^Panel New Component input name at ' '%s'" % name, "wait-idle",
                "button '^OK$'", "wait-log '^Done New Component' 30", "wait-idle",
                model('{"query":"components"}', "components.name=%s.occurrences" % name, "^1$"),
                "wait-log '^Browser arrow Root/%s:1/Origin at ' 30" % name]

    def activate(row, name):
        return ["wait-idle", "mark", "click-logged '^Browser radio %s at '" % re_text(row),
                "wait-log '^Activated %s$'" % name, "wait-idle"]

    lines += new_component("Plate") + click("Done", "plate.1")
    lines += primitive("Box", "Root/Plate:1/Origin", length=80, width=50, height=8)
    lines += [bodies(PLATE)] + placed("Plate:1", PLATE, x1=80, y1=50, z1=8)
    lines += done("plate", 2, part(4, 10, "pin"))

    def fold(row):
        return ["wait-idle", "mark", "click-logged '^Browser arrow %s at '" % re_text(row),
                "wait-log '^Browser row collapsed: %s$'" % re_text(row)]

    # The plate's rows folded: the pin's Origin and its planes are in sight.
    lines += activate("Root", "Root") + fold("Root/Plate:1")
    lines += new_component("Pin")
    lines += primitive("Cylinder", "Root/Pin:1/Origin", diameter=10, height=30)
    lines += [bodies(PLATE, PIN_30)] + placed("Pin:1", PIN_30, x1=5, z1=30)
    lines += done("pin", 1, part(5, 10, "occurrence"))

    # The pin's rows folded too: the second occurrence's come into sight
    # without the Browser scrolling Root away, which is activated again.
    lines += fold("Root/Pin:1")

    # The second occurrence: Copy, Paste on Root, 40 mm along X.
    lines += activate("Root", "Root")
    lines += context("Root/Pin:1", "Copy") + ["wait-log '^Copied Pin:1$'"]
    lines += context("Root", "Paste")
    lines += ["wait-log '^Pasted Pin:1 as Pin:2$' 30", "wait-log '^Command Move/Copy started'",
              "wait-log '^Panel Move/Copy input tx at '", "wait-idle", "qt-type-now input_tx '40 mm'",
              "wait-log '^Move/Copy X Distance: 40 mm = '", "wait-idle", "mark", "button '^OK$'",
              "wait-log '^Placed Pin:2 at [(]40, 0, 0[)]$' 30", "wait-idle",
              model('{"query":"components"}', "components.name=Pin.occurrences", "^2$"),
              bodies(PLATE, PIN_30)]
    lines += placed("Pin:2", PIN_30, x1=45, z1=30)
    lines += done("occurrence", 1, part(6, 10, "shared"))

    # One edit, both occurrences.
    lines += activate("Root/Pin:1", "Pin") + taller_pin() + [bodies(PLATE, PIN_40)]
    lines += placed("Pin:1", PIN_40, z1=40) + placed("Pin:2", PIN_40, x1=45, z1=40)
    lines += done("shared", 1) + click("Continue", "shared.2") + [part(7, 10, "join")]

    # Pin:1 on the middle of the plate, Pin:2 on a corner.
    lines += activate("Root", "Root")
    lines += rigid_joint(0, "42,27,8", "Face center") + rigid_joint(40, "77.8,2.2,8", "Corner")
    result = (placed("Plate:1", PLATE, x1=80, y1=50, z1=8) + placed("Pin:1", PIN_40, x0=35, y0=20, z0=8, z1=48)
              + placed("Pin:2", PIN_40, x1=85, y1=5, z0=8, z1=48) + two_rigid_joints())
    lines += result + described("hybrid", "Plate and two pins, pins 40 mm")
    lines += done("join", 1, part(8, 10, "link"))
    lines += click("Continue", "link.1") + [part(9, 10, "pdm")]
    lines += released("hybrid", "Plate and two pins, pins 40 mm") + done("pdm", 1)
    lines += click("Continue", "pdm.2") + [part(10, 10, "compare")] + finish("assembly-hybrid", "compare.1")

    # Closed and opened again: images/tree.svg's rows, the sizes, the joints.
    lines += ["wait-idle", "mark", "command file.close", "wait-log '^Tutorial: pane closed$'",
              "wait-log '^Last design closed: Start page$'", "wait-idle",
              # The page lists the tutorials still, where the lesson was started.
              "mark", "button '^Recent designs$' tutorialsBack", "wait-log '^Start page section: designs$'",
              "wait-log '^Start page card hybrid[.]mitcad at ' 30"]
    lines += opened_again("hybrid", "click-logged '^Start page card hybrid[.]mitcad at '",
                          ("Plate:1", "Pin:1", "Pin:2"))
    lines += [model('{"query":"components"}', "components.name=Pin.occurrences", "^2$"), bodies(PLATE, PIN_40)]
    return lines + result


# ---------------------------------------------------------------------------
# The PDFs

def check_pdf(path, pages, present, absent=()):
    """The PDF has that many pages, the numbers and texts of `present` as
    texts of their own beginning, none of `absent`."""
    data = path.read_bytes()
    if not data.startswith(b"%PDF-"):
        raise RuntimeError("no PDF: %s" % path)
    found = len(re.findall(rb"/Type */Page(?![a-zA-Z])", data))
    if found != pages:
        raise RuntimeError("the PDF has %d pages, not %d: %s" % (found, pages, path))

    def holds(text):
        return re.search(rb"\(" + re.escape(text.encode("ascii")) + rb"(?:[.,]0+)?[ )]", data) is not None

    for text in present:
        if not holds(text):
            raise RuntimeError("the PDF does not show %r: %s" % (text, path))
    for text in absent:
        if holds(text):
            raise RuntimeError("the PDF still shows %r: %s" % (text, path))

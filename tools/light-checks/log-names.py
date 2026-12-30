#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Log lines that name a design, project or file without the mark a report's log is masked by (mitcad#6885).

A report's log holds no design's, project's or file's name because the name
is marked where it is logged: `logname::design(...)`, `project`, `file`
(app/mcp/LogNames.hpp). In a qDebug, qInfo, qWarning or qCritical statement
this finds, outside such a call,

- a call that gives a name: `documentName()`, `designCueName()`,
  `tabTitleOf(...)`, `QFileInfo(...).fileName()`, a project's `name()`, a
  project list's `keyOf(row)` (its mark: `loggedRowKey(keyOf(row))`), ...;
- a variable whose last value before the statement, in the same function,
  is such a call (`const QString name = QFileInfo(path).fileName();`);
- a variable without a value there (a parameter, a member) called `design`,
  `projectName`, `m_file`, ...;
- the words of an error or a refusal, `errorText(...)`,
  `errorMessageOf(...)`, `modelText(...)`, `modelMessage(...)`,
  `agentErrorText(...)` or `errorDetailOf(...)`, or a variable or member that
  got them before in the function: the model's messages can begin with a path
  or quote a name (their mark: `logname::text`, mitcad#7045, mitcad#7046), and
  what `agentText(...)` makes of them. A command's `result.log` is such a
  statement too: the panel logs it;
- the same words given back by a function, a member or a parameter, known by
  its name (mitcad#7048): `error`, `refused`, `why`, `m_lastError`,
  `built.error`, `m_host.lastError()`, `changeBlockedReason()`, ..., an
  exception's `e.what()`, an answer's `.value("error")` or `str(answer,
  "message")`; not a number, a `const char*` of the program, an error's class
  or what the kernel's `Standard_Failure` says;
- whatever a line that ends in `refused: %1`, `not read: %2`, `notice: %1`,
  `warnings: %1`, ..., or names a message's buttons after it (`dialog: %1
  [Take Over]`), puts there, called by any name (`text`, `told`, `note`);
- a mark in a statement without `noquote()`: QDebug's quoting writes it out.

  log-names.py [ROOT] [--base REF] [--files F...] [--all]

The files: app/'s .cpp, .hpp and .mm, without its tests and the UI test
driver; the lines the branch added, or with --all every one. Not seen: a
name that came another way (another parameter or member, a list built before);
the masker looks for the remembered names in every line as well. A name
that is no user's (a program's file, a font), and an error's words that can
hold no name, go into SAFE with why, a reason that is one of the program's
fixed words at each of its callers into FIXED. Nor is `errorString()` found:
the words of Qt and the system about a file, without its name.
Run with `python3 -I`.
"""

import bisect
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "log-names"
# The expressions that go through whole files begin with their letters, and look back for the word's beginning after
# them: one that begins with `\b` or a look back is tried at every character of the application (mitcad#7625).
LOG = re.compile(r"q(?<!\wq)(?:Debug|Info|Warning|Critical)\s*\(")
# loggedRowKey (app/projects/ProjectRowText.hpp) marks a project list's row key.
MARK = re.compile(r"\b(?:logname::(?:file|design|project|component|text)|loggedRowKey|statusLogLine)\s*\(")
# What gives a name, up to its opening parenthesis.
CALL = re.compile(r"\b(?:documentName|documentTitleName|designCueName|communityTabTitle|tabTitleOf|fileNameOf|"
                  r"publishedName|designName|projectName|placeName|completeBaseName|fileName|keyOf|keyOfPlace)\s*\("
                  r"|\b(?:m_project|project|state)(?:\.|->)name\s*\(")
# What gives an error's or a refusal's words; asked only whether it has any, or how many, it gives none.
WORDS = re.compile(r"(?:error(?<!\werror)(?:Text|MessageOf|DetailOf)|model(?<!\wmodel)(?:Text|Message)"
                   r"|agent(?<!\wagent)(?:ErrorText|Text))\s*\(")
# An error's words that a function, a member or a parameter gave back, by its name.
BACK = re.compile(
    r"(?<![\w.>:])(?!qWarning\b)(?:\w+(?:\(\))?(?:\.|->|::))*(?:m_)?"
    r"(?:errors?|problems?|reason|refusal|refused|blocked|why|what(?=\s*\()|warnings?|messages?|messageText|notice|noticeText|failure"
    r"|[a-z]\w*(?:Errors?|ErrorText|Problems?|Reason|Refusal|Refused|Why|Warnings?|Message|MessageText|Notice|NoticeText))\b")
# The same in an answer of the model: `answer.value(QStringLiteral("error")).toString()`, `str(answer, "message")`.
ANSWERED = re.compile(
    r"(?<![\w.>:])(?:\w+(?:\(\))?(?:\.|->))*(?:value\((?:QStringLiteral|QLatin1String)\(\"\w+\"\)\)\.toObject\(\)\.)*(?:value\(\s*(?:QStringLiteral|QLatin1String)\(\"(?:error|message|problem|warning)\"\)\s*\)"
    r"\s*\.\s*toString\(\)|(?:str|text|textOf)\([^()\"]*(?:\([^()\"]*\)[^()\"]*)*,\s*\"(?:error|message|problem|warning)\"\))")
# A line that ends with why, or with a message, or repeats a message and its buttons (`dialog: %1 [Take Over]`): the
# place after the colon takes the words, whatever the variable is called.
TELLS = re.compile(r"\b(?:refused|failed|failures?|notices?|hints?|remarks?|warnings?|messages?|error|status|problems?|banner|band|ended|undone"
                   r"|last line|not (?:[a-z-]+ ){0,4}[a-z-]+)(?: \([^()\"]*\))?: %(\d)\"\)|: %(\d) \[")
# What stays readable there: a number, the program's own words, a class or a code, how a worker process ended.
READABLE = re.compile(r"\s*(?:QString::number|workerEndText\(|QStringLiteral\([^()]*\)\s*$|QLatin1String|noticeLevelName|static_cast|cls\b|\w*(?:\.|->)?size\(\))"
                      r"|errorString\(\)|\"code\"|toInt\(\)\s*$")
# Asked or worked out from it, not written: `error ? a : b`, `error.value("class")`.
NOT_WRITTEN = re.compile(r"\s*(?:[?=!]|(?:\.|->)\s*(?!(?:join|section|left|mid|trimmed|simplified|toString|describe|first|"
                         r"constFirst|at)\b))")
# A declaration that holds no words, or the program's own: a number, a C string.
PLAIN = {"int", "double", "bool", "qint64", "quint64", "qsizetype", "size_t", "DWORD", "char", "void", "QLatin1String"}
# An error's class ("offline"), which stays readable: `const QString failure = errorClassOf(answer);`.
CLASS = re.compile(r"\b(?:cloudErrorClass|errorClassOf|errorClass)\s*\(")
ASKED = re.compile(r"\s*\.\s*(?:isEmpty|isNull|size|length|contains|startsWith|endsWith)\s*\(")
NAME_ADVICE = "logname::design, project or file"
WORDS_ADVICE = "logname::text"
ASSIGNED = re.compile(r"(?:QString(?<!\wQString)|auto(?<!\wauto))\s*&?\s+(\w+)\s*=\s*([^;]*);")
# A value given later, to a variable or a member: `why = ...;`, `run->error = ...;`.
GIVEN = re.compile(r"(?<![\w.>:])(\w+(?:(?:\.|->)\w+)*)\s*=(?!=)\s*([^;]*);")
# A command's line for the log, which the panel writes (CommandSession, "Inspect %1: %2").
RESULT_LOG = re.compile(r"result(?<!\wresult)\.log\s*\+?=(?!=)")
# The text left out before a match counts: strings, characters, comments.
TOKEN = re.compile(r'R"\((?:.|\n)*?\)"|"(?:[^"\\\n]|\\.)*"|\'(?<!\w\')(?:[^\'\\\n]|\\.)+\'|//[^\n]*|/\*(?:.|\n)*?\*/')
# (the file, a text of the statement): why the name is no user's.
SAFE = {
    ("app/cloud/MainWindowCloudLinks.cpp", "Cloud link: opened version"): "the file's id",
    ("app/cloud/CloudController.cpp", "Cloud: opening"): "the folder's path, which the masker leaves out",
    ("app/framework/CommandSession.cpp", "%1 set aside %2"): "why the panel waits, in the program's fixed words",
    ("app/framework/CommandSession.cpp", "Panel %1 asks: %2"): "the pick a command asks for, in the program's words",
    ("app/agent/ChatController.cpp", "was refused"): "the effort's level",
    ("app/agent/ChatController.cpp", "sent (undo depth"): "how many messages were sent",
    ("app/commands/FlexCommands.cpp", "type file(s) of the library"): "how many files",
    ("app/files/RecoveryFiles.cpp", "cannot lock"): "the lock's error number; the masker leaves the path out",
    ("app/framework/Application.cpp", "uncaughtErrorText("): "the program's classes; the error's own words are marked",
    ("app/MainWindowAnnotations.cpp", "Annotation pick ended"): "the annotation tool's name",
    ("app/files/LockController.cpp", 'Lock banner: %1").arg(plain)'): "a button of the banner",
    ("app/framework/CommandSearch.cpp", "Command search hint"): "a command's place in the program",
    ("app/sketch/SketchController.cpp", "Sketch tool ended"): "the tool's name",
    ("app/update/UpdateNotice.cpp", "%1 (%2): %3 ["): "MitCad's own words about its update",
    ("app/files/MainWindowVersions.cpp", "Version status: "): "its project and branch are marked where it is put together",
    ("app/files/RemoteController.cpp", "Remote status: "): "the remote's state in the program's fixed words",
    ("app/framework/CommandSession.cpp", "picks not drawn beside the marks"): "a command's own inputs",
    ("app/framework/CommandSessionCut.cpp", "removed material not worked out"): "the bodies' ids",
    ("app/framework/HangWatchdog.cpp", "Graphics failure"): "the program's fixed words",
    ("app/files/MainWindowPrint.cpp", "Send to Slicer: "): "the slicer's program; the design's name is marked",
    ("app/framework/SessionLog.cpp", "Previous session"): "MitCad's own log, named by time and process",
    ("app/framework/EndRecord.cpp", "describe("): "MitCad's own program and session log",
    ("app/framework/Language.cpp", "Qt's catalogue"): "a file of the program",
    ("app/materials/PolyHavenTextureSource.cpp", "Poly Haven: the cached list"): "the texture service's or the network's words",
    ("app/print/MaterialsDialog.cpp", "placeName("): "a library's place: the program's, the user's, the design's",
    ("app/print/ProfilesDialog.cpp", "placeName("): "a library's place, as the materials'",
    ("app/report/ReportCenter.cpp", "Crash report"): "MitCad's own file, named by time and process",
    ("app/sketch/SketchController.cpp", "errorText(ModelBusy())"): "the program's fixed words for a model being computed",
    ("app/report/ReportCenter.cpp", "Unexpected end notice not shown"): "MitCad's own log, named by time and process",
    ("app/report/ReportDialogs.cpp", "Feedback kinds"): "the kinds of a report",
    ("app/webbrowser/cef/CefEngine.cpp", "Component browser GPU failure"): "the browser component's line about the GPU",
    ("app/webbrowser/cef/CefEngine.cpp", "Tutorial page: the preference"): "the browser component's words about a preference of its own",
    ("app/render/MacFrameDisplay.cpp", "texture binding failed"): "the system's words for an error's number",
    ("app/tutorials/MainWindowTutorials.cpp", "Tutorial: "): "a published tutorial's id, its folder's name",
    ("app/update/UpdateControllerTrial.cpp", "Update failed:"): "why MitCad's own trial channel was not read",
    ("app/update/OpenSslConfiguration.cpp", "OpenSSL configuration failed"): "OpenSSL's own words",
    ("app/update/UpdateClient.cpp", "Update"): "why MitCad's own release service was not read",
    ("app/update/UpdateController.cpp", "the release notes since"): "why MitCad's own release service was not read",
    ("app/update/UpdateController.cpp", "Update rejected"): "why MitCad's own download is refused; the masker leaves its absolute path out",
}

# {file: a text of each statement} whose `why` or `reason` is one of the program's fixed words at each of its callers.
FIXED = {
    "app/MainWindowBodyCycle.cpp": ("Cycle Bodies ended",),
    "app/MainWindowJoints.cpp": ("Animation of %1: pass",),
    "app/MainWindowMovement.cpp": ("Mode: %1", "Play: components shown where"),
    "app/MainWindowParameterEdits.cpp": ("Sketch %1 dimensions",),
    "app/MainWindowContextMenu.cpp": ("Export disabled",),
    "app/MainWindowStart.cpp": ("Start action: %1 not run",),
    "app/OcctViewer.cpp": ("View body %1 not set aside", "View bodies set aside dropped", "raphics reset detected",
                           "3D view: no graphics", "3D view: drawn in its own EGL context", "Render image dropped"),
    "app/browser/BrowserController.cpp": ("Export disabled",),
    "app/cloud/CloudController.cpp": ("Cloud: %1 not taken for",),
    "app/cloud/CloudLinks.cpp": ("a later start's link refused",),
    "app/cloud/ComponentReportDialog.cpp": ("Component report sent",),
    "app/cloud/LinkScheme.cpp": ("Links: registration failed",),
    "app/cloud/MainWindowLinkScheme.cpp": ("Links: not asking",),
    "app/commands/BuildCommands.cpp": ("BUILD %1 starts with",),
    "app/drawings/DrawingPickList.cpp": ("Drawing pick list closed",),
    "app/drawings/DrawingSheetView.cpp": ("Drawing sheet painted", "Drawing %1 shown in"),
    "app/drawings/DrawingWorkspaceSketch.cpp": ("Drawing sketch left for",),
    "app/drawings/DrawingWorkspaceViewport.cpp": ("Drawing model space view %1 left",),
    "app/files/Autosave.cpp": ("Autosave skipped", "Recovery copy not written now"),
    "app/files/LiveController.cpp": ("the remote is checked", ": off (%2)"),
    "app/files/LockController.cpp": ("handing %1 over", "ending that for", "%1: %2 held by", "%1: %2 %3: %4",
                                     "Edit lock taken", "Edit lock lost",
                                     "Edit lock: none for"),
    "app/files/MainWindowProjectMenu.cpp": ("nothing to sync",),
    "app/files/MainWindowProjects.cpp": ("New work from the Start page",),
    "app/framework/CommandSessionHold.cpp": ("Preview hold refused", "Preview shown"),
    "app/framework/CommandSessionPreviewPicks.cpp": ("%1: %2 not taken",),
    "app/framework/CommandSessionProxy.cpp": ("Drag proxy",),
    "app/framework/Dialogs.cpp": ("Context menu closed",),
    "app/framework/DisabledShortcutNotice.cpp": ("Disabled shortcut cancelled",),
    "app/framework/FloatingPanelWindow.cpp": ("shown again after the system minimized",),
    "app/framework/HangWatchdog.cpp": ("<< warning",),
    "app/framework/Language.cpp": ("Language: %1 (%2)",),
    "app/framework/PaintWatch.cpp": ("Paint check",),
    "app/framework/ParameterField.cpp": ("button held stopped", "Parameter suggestions closed"),
    "app/framework/PreviewHold.cpp": ("Preview hold refused",),
    "app/framework/ShortcutSequenceWait.cpp": ("Shortcut sequence cancelled",),
    "app/framework/ShutdownSteps.cpp": ("Shutdown begins",),
    "app/main.cpp": ("Links: not asking",),
    "app/platform/windows/PresentDiagnostics.cpp": ("Present state", "Screen check"),
    "app/projects/ProjectBrowser.cpp": ("Project browser starts at",),
    "app/report/RegionPicker.cpp": ("Feedback region: canceled",),
    "app/simulate/MainWindowSimulateFlight.cpp": ("Test flight ended",),
    "app/sketch/SketchController.cpp": ("Sketch points released", "Sketch lines released"),
    "app/sketch/SketchHoverReveal.cpp": ("Sketch hover reveal",),
    "app/sketch/SketchPickListView.cpp": ("Sketch pick list closed",),
    "app/sketch/SketchReveal.cpp": ("Show Unconstrained Profile Curves says",),
    "app/sketch/WaitingPresses.cpp": ("Sketch presses that waited",),
    "app/tutorials/TutorialGuide.cpp": ("Guide: ",),
    "app/view/CameraMotionView.cpp": ("MCP camera motion ended",),
    "app/view/LiveTurntableView.cpp": ("View turntable off",),
    "app/view/PickListView.cpp": ("Pick list closed",),
    "app/view/Snapshot.cpp": ("the rendered image left out",),
    "app/view/SpaceMouseController.cpp": ("Navigation input ended",),
    "app/view/ViewPaintLayer.cpp": ("View paint layer",),
    "app/webbrowser/cef/CefEngine.cpp": ("the GPU failed", "WebGL in software"),
}


def blanked(text):
    """The text with its strings, characters and comments as spaces, so that every place stays."""
    return TOKEN.sub(lambda found: "\n".join(" " * len(line) for line in found.group().split("\n")), text)


def closing(text, at):
    """The place after the parenthesis that closes the one at `at`."""
    depth = 0
    for place in range(at, len(text)):
        if text[place] == "(":
            depth += 1
        elif text[place] == ")":
            depth -= 1
            if depth == 0:
                return place + 1
    return len(text)


def statement_end(text, at):
    depth = 0
    for place in range(at, len(text)):
        char = text[place]
        if char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
            if depth < 0:
                return place
        elif char == ";" and depth == 0:
            return place
    return len(text)


def unmarked(statement):
    """The statement with its marked names as spaces."""
    out, at = [], 0
    for found in MARK.finditer(statement):
        if found.start() < at:
            continue
        end = closing(statement, found.end() - 1)
        out.append(statement[at:found.start()] + " " * (end - found.start()))
        at = end
    return "".join(out) + statement[at:]


def function_start(text, at):
    """The place of the last line that is a lone `}` before `at`: a function begins after it."""
    return max(text.rfind("\n}", 0, at), 0)


def given_later(text):
    """The matches of GIVEN whose value has an error's words. None goes over a `;`, so only the statements with such a
    call are looked at, each once, instead of every word of the application."""
    out, last = [], None
    for call in WORDS.finditer(text):
        start, end = text.rfind(";", 0, call.start()) + 1, text.find(";", call.start())
        if start == last or end < 0:
            continue
        last = start
        found = GIVEN.search(text, start, end + 1)
        if found and words_in(unmarked(found.group(2))):
            out.append(found)
    return out


def findings_of(name, source):
    """(first line, last line, what, the mark to use) for each unmarked name in the file's log statements."""
    if not LOG.search(source) and not RESULT_LOG.search(source):
        return []
    text = blanked(source)
    ends = [found.start() for found in re.finditer("\n", text)]
    assigned = list(ASSIGNED.finditer(text))
    starts = [found.start() for found in assigned]
    given_words = given_later(text)
    out = []
    for found in RESULT_LOG.finditer(text):
        end = statement_end(text, found.start())
        if safe(name, source[found.start():end]):
            continue
        rest = unmarked(text[found.start():end])
        words = words_in(rest)
        back = None if words else given_back(rest, text, found.start(), source)
        if words or back:
            out.append((bisect.bisect_left(ends, found.start()) + 1, bisect.bisect_left(ends, end) + 1,
                        f"`{words}()` gives an error's words, which can hold a name" if words else
                        f"`{back}` gives an error's words back, which can hold a name", WORDS_ADVICE))
    for found in LOG.finditer(text):
        end = statement_end(text, found.start())
        statement = text[found.start():end]
        written = source[found.start():end]
        line = bisect.bisect_left(ends, found.start()) + 1
        last = bisect.bisect_left(ends, end) + 1
        if safe(name, written):
            continue
        if MARK.search(statement) and "noquote" not in statement:
            out.append((line, last, "a marked name without noquote(): the mark is written into the line",
                        NAME_ADVICE))
        rest = unmarked(statement)
        call = CALL.search(rest)
        if call:
            out.append((line, last, f"`{call.group().rstrip('(').strip()}()` gives a name", NAME_ADVICE))
            continue
        words = words_in(rest)
        if words:
            out.append((line, last, f"`{words}()` gives an error's words, which can hold a name", WORDS_ADVICE))
            continue
        back = given_back(rest, text, found.start(), source)
        if back:
            out.append((line, last, f"`{back}` gives an error's words back, which can hold a name", WORDS_ADVICE))
            continue
        used = set(re.findall(r"(?<![\w.>:])([A-Za-z_]\w*)(?!\s*[\w(:]|\s*(?:\.(?!join|section|left|trimmed)|->|\[))", rest))
        values = {}
        begin = bisect.bisect_left(starts, function_start(text, found.start()))
        for given in assigned[begin:bisect.bisect_left(starts, found.start())]:
            if given.end() <= found.start():
                values[given.group(1)] = given.group(2)
        named = sorted(word for word in used
                       if word in values and not MARK.search(values[word]) and names_itself(values[word]))
        # A parameter or a member that says what it is.
        named = named or told_in(rest, values)
        if named:
            out.append((line, last, f"`{named[0]}` is a name", NAME_ADVICE))
            continue
        told = sorted(word for word in used if word in values and words_in(unmarked(values[word])))
        since = function_start(text, found.start())
        told = told or [given.group(1) for given in given_words
                        if since <= given.start() and given.end() <= found.start() and writes(rest, given.group(1))]
        if told:
            out.append((line, last, f"`{told[0]}` holds an error's words, which can hold a name", WORDS_ADVICE))
    return out


def safe(name, written):
    """Whether the statement is one of SAFE's or FIXED's."""
    return (any(name == file and words in written for file, words in SAFE)
            or any(words in written for words in FIXED.get(name, ())))


def backs(statement, text, at, source):
    """The places (start, end) in the statement, `at` in the text, of the error's words it writes that were given back."""
    for found in ANSWERED.finditer(source[at:at + len(statement)]):
        if not statement[found.start()].isspace() and not ASKED.match(statement, found.end()):
            yield found.span()
    for found in BACK.finditer(statement):
        end = found.end()
        call = re.match(r"\s*\(", statement[end:])
        if call:
            end = closing(statement, end + call.end() - 1)
        if ASKED.match(statement, end) or NOT_WRITTEN.match(statement, end):
            continue
        if not call and re.fullmatch(r"\w+", found.group()) and declared_plain(found.group(), text, at):
            continue
        thrown = re.fullmatch(r"(\w+)\.what", found.group())
        if thrown and kernels_own(thrown.group(1), text, at):
            continue
        yield found.start(), end


def arguments(statement, at):
    """The places (start, end) of what the `.arg(...)`s after `at` put into a line, in the order of its %1, %2, ..."""
    out, chain = [], re.compile(r"[\s)]*\.arg\s*\(")
    call = chain.match(statement, at)
    while call:
        end = closing(statement, call.end() - 1)
        depth, start, given = 0, call.end(), []
        for place in range(start, end):
            depth += {"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(statement[place], 0)
            if depth < 0 or (statement[place] == "," and depth == 0):
                given.append((start, place))
                start = place + 1
        # `.arg(x, 0, 'f', 2)` puts one thing in, its other arguments say how.
        formatted = len(given) > 1 and re.fullmatch(r"\s*-?\d+\s*", statement[slice(*given[1])])
        out += given[:1] if formatted else given
        call = chain.match(statement, end)
    return out


def tells(statement, text, at, source):
    """The places (start, end) in the statement of the words its lines that tell why (TELLS) write without a mark."""
    written = source[at:at + len(statement)]
    for found in TELLS.finditer(written):
        quoted = found.start()
        while quoted < len(statement) and statement[quoted] != ")":
            quoted += 1
        given = arguments(statement, quoted)
        place = int(found.group(1) or found.group(2))
        if len(given) < place:
            continue
        start, end = given[place - 1]
        words = written[start:end]
        thrown = re.search(r"\b(\w+)\.what\(\)", words)
        if (MARK.search(words) or READABLE.search(words) or CLASS.search(words)
                or (thrown and kernels_own(thrown.group(1), text, at))
                or (re.fullmatch(r"\s*\w+\s*", words) and declared_plain(words.strip(), text, at))):
            continue
        yield start + len(words) - len(words.lstrip()), end - len(words) + len(words.rstrip())


def kernels_own(name, text, at):
    """Whether the last exception caught as `name` before `at` is one of the kernel's, whose words hold no user's name."""
    caught = re.findall(r"\bcatch\s*\(\s*(?:const\s+)?([\w:]+)\s*&\s*" + name + r"\s*\)", text[function_start(text, at):at])
    return bool(caught) and caught[-1] == "Standard_Failure"


def declared_plain(name, text, at):
    """Whether the last declaration of the variable or parameter before `at`, in its function, is one of PLAIN or a class."""
    last = None
    for last in re.finditer(r"\b(\w+)(?:\s+const)?[\s*&]+" + name + r"\s*(?:=(?!=)([^;]*)|[,;){])",
                            text[function_start(text, at):at]):
        pass
    value = last.group(2) or "" if last is not None else ""
    return last is not None and (bool(CLASS.search(value)) or (last.group(1) in PLAIN and "what" not in value))


def given_back(statement, text, at, source):
    """What gives an error's words back in the statement, or None."""
    found = [*backs(statement, text, at, source)] or [*tells(statement, text, at, source)]
    return re.sub(r"\s+", " ", source[at + found[0][0]:at + found[0][1]]) if found else None


def writes(statement, name):
    """Whether the statement writes the variable or member itself, not a part of it or a question about it."""
    for found in re.finditer(r"(?<![\w.>:])" + re.escape(name) + r"(?!\w|\s*(?:->|\(|\[))", statement):
        rest = statement[found.end():]
        if not ASKED.match(rest) and not re.match(r"\s*(?:\.\s*(?!join|section|left|trimmed|simplified)|[?=!])", rest):
            return True
    return False


def words_in(text):
    """The call in `text` that gives an error's words, or None."""
    for found in WORDS.finditer(text):
        if not ASKED.match(text, closing(text, found.end() - 1)):
            return found.group().rstrip("(").strip()
    return None


def told_in(statement, values):
    """The names the statement writes as they are (`.arg(design)`, `<< m_file`) that say what they are."""
    out = []
    for found in re.finditer(r"(?<![\w.>:])(?:m_)?(?:design|project|file)(?:Name)?(?=\s*(?:[,);]|<<|$))", statement):
        if found.group() in values:
            continue
        before, depth = statement[:found.start()], 0
        for place in range(len(before) - 1, -1, -1):
            depth += {")": 1, "(": -1}.get(before[place], 0)
            if depth < 0:
                before = before[:place + 1]
                break
        if (depth < 0 and re.search(r"\.arg\s*\($", before)) or (depth == 0 and re.search(r"<<\s*$", before)):
            out.append(found.group())
    return out


def names_itself(value):
    """Whether the value is the name, not something worked out from it: the call ends it, or a case of it."""
    for part in re.split(r"(?<!:)[?:](?!:)", value):
        call = CALL.search(part)
        if (call and re.fullmatch(r"\s*(?:QFileInfo\(.*\)\s*\.|[\w.:>-]*?)\s*", part[:call.start()], re.DOTALL)
                and re.fullmatch(r"\s*(?:\.trimmed\(\)\s*)?", part[closing(part, call.end() - 1):])):
            return True
    return False


def wanted(name):
    return (name.startswith("app/") and name.endswith((".cpp", ".hpp", ".mm")) and not name.startswith("app/tests/")
            and "/TestDriver" not in name)


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    findings = []
    for name in selection.files(wanted, lambda: lclib.walk(selection.root, "app", (".cpp", ".hpp", ".mm"))):
        found = findings_of(name, lclib.read_text(selection.root, name))
        lines = selection.lines(name) if found else None
        for first, last, what, mark in found:
            if lines is None or any(line in lines for line in range(first, last + 1)):
                findings.append(f"{name}:{first}: {what}: mark it for the reports' masker with {mark} "
                                "(app/mcp/LogNames.hpp)")
    return lclib.report(CHECK, findings, "log lines whose user's name a report would show")


if __name__ == "__main__":
    lclib.run(CHECK, main)

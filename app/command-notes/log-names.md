<!-- SPDX-License-Identifier: MIT -->
# The names in a report's log (mitcad#6885)

The application's log names designs, projects, components and files. The
log on disk, live MCP's `ui_log` and the UI tests show those names. A
report's log does not: the section Recent log of every report and
`mitcad-report/log.txt` in a design's zip have a placeholder there. (The
session log and the debug log that the user attaches go as they are on
disk; the preview says so.)

- **Marked where it is logged.** The statement that writes a name wraps it
  (`app/mcp/LogNames.hpp`):

  ```cpp
  qInfo().noquote() << QStringLiteral("Parameters window design cue: '%1' %2")
                           .arg(logname::design(design), designDotDescription(tag, override));
  ```

  | Mark | For | In a report |
  | --- | --- | --- |
  | `logname::design` | a design as its tab names it | `<file>` |
  | `logname::file` | a file's or folder's name or path | `<file>`, its extension kept (`<file>.step`; a path `<path>/<file>.step`) |
  | `logname::project` | a project, a space or folder of MitCad Cloud | `<project>` |
  | `logname::component` | a component | `<component>` |
  | `logname::text` | words that can hold any of them (the hang's `last line`, a refusal's or an error's message) | `<redacted>` |

  Each takes a `QString`; all but `text` also a `QStringList`, whose names it
  marks one by one. The statement needs `noquote()`.
- **How it works.** A mark is a pair of Unicode noncharacters round the
  name. The log ring's handler (`app/mcp/LogRing.cpp`) takes them out before
  the line goes to stderr, a file, the ring or the UI test driver, and keeps
  the names' places in `LogLine::names`. `report::LogMasker`
  (`app/report/ReportText.cpp`) replaces those places, whatever the line's
  words and the name's characters are. The handler reads every line whole,
  also one of megabytes that the ring cuts afterwards, so it finds the marks
  with one `memchr` pass and copies the text between them in runs, never
  character by character (mitcad#7530). Without the ring (the workers, most
  unit tests) the functions return the name as it is.
- **Names without a mark.** A browser row's path, a picked item or a message
  of the model can hold a name too. `logname::remember(kind, name)` keeps the
  names the application reads (the document's components, the projects and
  their designs, MitCad Cloud's spaces and items), as every mark does, and
  the masker looks for them, the recent files and the known projects as whole
  words in every line. A name that is also an ordinary word of the log
  (`Open`, `Body 2`) it masks there only in quotes. From an absolute path
  without a mark to the line's end the text is left out.
- **A project's folders are not remembered.** The masker knows the projects'
  and their files' names, not the folders' inside them, and a name just typed
  is known nowhere. A line with a place's or a design's key
  (`Garden/pumps/valve.mitcad`) or a typed name therefore marks it with
  `logname::file`, as the Start page's lines do (mitcad#7041), and a refusal
  whose words hold the name with `logname::text`.
- **Why no list of labels.** Until mitcad#6885 the masker knew the lines by
  their words. A label renamed in one place then showed the name again, and
  nobody noticed.
- **The project lists' keys (mitcad#7044).** The Projects panel, the project
  picker and the project browser log a row by its key (`Shop`, `Shop/parts/`,
  `Shop/parts/gear.mitcad`, `Shop (new)` while a name is typed below it).
  `loggedRowKey(key)` (`app/projects/ProjectRowText.hpp`) marks it: a
  project's as a project, a path as a file's. A line kept to compare the next
  one with is kept with its marks. A name that changes with each letter typed
  or with a column's width (the picker's target, a search, a name elided in
  its row) is `logname::text`, so that its pieces are not remembered.
- **An error's words (mitcad#7045).** The core's messages can begin with a path
  in the project or quote a typed name. A log line that writes `errorText(e)`,
  `errorMessageOf(answer)` or the whole text with the agents' detail
  (`modelText(e)`, `agentErrorText(e)`, `errorDetailOf(answer)`, mitcad#7046),
  itself or through a variable, puts them inside `logname::text`; the error's
  class and the line's own words stay readable:

  ```cpp
  qInfo().noquote() << QStringLiteral("Edit lock release failed (%1): %2")
                           .arg(cls, logname::text(errorMessageOf(answer)));
  ```

  The person who sees the message reads it without a mark. Words that can hold
  no name (the model is busy, the texture service's answer) stay as they are
  and are listed in the light check's `SAFE`. The words of a command's
  `result.log` have the mark too: the panel logs them (`Inspect %1: %2`).
- **The status message (mitcad#7046).** A message shown to the user holds a
  file's name and an error's words in one translated text, so every line that
  repeats it marks it whole and names its level outside the mark:
  `statusLogLine(level, message)` (`app/framework/NoticeLevel.hpp`), the
  message band's lines (`app/framework/MessageBand.cpp`) and the notice's at
  the pointer. A report has `Status error: <redacted>`.
- **An error a function gives back (mitcad#7048).** `QString& error`,
  `lastError()`, `result.error`, an exception's `e.what()`, an answer's
  `"error"` or `"message"`: the words go into `logname::text` where they are
  logged, in every file. The light check knows them by the name (`error`,
  `problem`, `reason`, `why`, `refusal`, `warning`, `notice`, `message`,
  `blocked`, ... and what ends in one of them), and by the line: what
  `refused: %1`, `not read: %1`, `hint: %1`, `banner: %1` or a dialog's
  `%1 [Take Over]` writes is marked under any name:

  ```cpp
  qWarning().noquote() << QStringLiteral("Recompute failed: %1").arg(logname::text(error));
  ```

  A number, an error's class, a `const char*` of the program, the words of the
  geometry kernel's own exception and `errorString()` (the system's words,
  without the file's name) stay readable. A line that writes the program's own
  fixed words under such a name goes into the check's `SAFE` with why, or into
  `FIXED` when it is a reason that is fixed at every caller. The check's test
  fails when a line named there is gone.
- **The web browser component (mitcad#7048).** Its module is a library of its
  own. On Linux the loader gives it the application's variables, the switch
  that turns the marks on among them; elsewhere it has its own copy, which
  nothing sets. So the application tells the module where its switch is
  (`mitcad_browser_log_marks`, `app/webbrowser/ComponentBrowserHost.hpp`) when
  it loads it. It hands over the switch's address, never a function that reads
  the address back: where the two share the variables, such a function calls
  itself without end. An installed component from before the entry point logs
  its lines without marks where it has its own copy, so the masker finds only
  the names it knows there.
- **Tests.** The unit test `app/tests/log_names.cpp` (every kind of line
  through the ring and the masker, the status message's and the message
  band's among them), and `app/tests/log_names_projects.cpp`
  the project lists' lines. The light check
  `tools/light-checks/log-names.py` finds a log line that names a design, a
  project or a file without a mark, or writes an error's words without one;
  it reads the text, so it does not see a component's name or a name that
  came through a list or another function. Its test runs it over every line
  of `app/`.

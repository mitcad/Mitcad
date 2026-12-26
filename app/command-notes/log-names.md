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
  words and the name's characters are. Without the ring (the workers, most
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
- **Tests.** The unit test `app/tests/log_names.cpp` (every kind of line
  through the ring and the masker). The light check
  `tools/light-checks/log-names.py` finds a log line that names a design, a
  project or a file without a mark; it reads the text, so it does not see a
  component's name or a name that came through a list or another function.
  Its test runs it over every line of `app/`.
